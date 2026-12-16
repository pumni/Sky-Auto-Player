//! Bounded, read-only network observations and user-requested ICMP probes.
//!
//! Pure address policy and probe statistics live here. Windows calls are
//! isolated in `windows.rs`; this module never sends traffic by itself.

use std::net::{IpAddr, Ipv4Addr};

#[cfg(windows)]
mod windows;

pub const MAX_ADAPTERS: usize = 64;
pub const MAX_ENDPOINTS: usize = 128;
pub const MAX_ENDPOINT_ROUTE_LOOKUPS_PER_CYCLE: usize = 32;
pub const MAX_PROCESS_CANDIDATES: usize = 128;
pub const MAX_TABLE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_PROBE_TIMEOUT_MS: u32 = 1_000;
pub const MAX_PROBE_REQUESTS_PER_SESSION: usize = 1;
pub const MAX_PROBE_SAMPLES_PER_TARGET: usize = 900;
pub const PROBE_WINDOW_MS: u64 = 60_000;

pub fn cap_tcp_rows(tcp: &mut Vec<TcpConnection>, truncated: &mut bool) {
    if tcp.len() > MAX_ENDPOINTS {
        tcp.truncate(MAX_ENDPOINTS);
        *truncated = true;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CollectionStatus {
    Available,
    Unavailable,
    PermissionDenied,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InterfaceStatus {
    Up,
    Down,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NetworkAddress {
    pub ip: IpAddr,
    pub scope_id: u32,
}

impl NetworkAddress {
    pub const fn new(ip: IpAddr) -> Self {
        Self {
            ip: canonical_ip(ip),
            scope_id: 0,
        }
    }

    pub const fn with_scope(ip: IpAddr, scope_id: u32) -> Self {
        let ip = canonical_ip(ip);
        Self {
            ip,
            scope_id: if matches!(ip, IpAddr::V4(_)) {
                0
            } else {
                scope_id
            },
        }
    }

    pub fn display(self) -> String {
        match self.ip {
            IpAddr::V6(ip) if self.scope_id != 0 => format!("{ip}%{}", self.scope_id),
            ip => ip.to_string(),
        }
    }
}

const fn canonical_ip(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(address) => match address.to_ipv4_mapped() {
            Some(mapped) => IpAddr::V4(mapped),
            None => IpAddr::V6(address),
        },
        IpAddr::V4(address) => IpAddr::V4(address),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterAddress {
    pub address: NetworkAddress,
    pub prefix_length: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkAdapter {
    /// Session-local display key. It is revalidated against current adapters
    /// before any probe begins and is not a persistent interface identifier.
    pub id: String,
    pub interface_index: u32,
    pub ipv6_interface_index: u32,
    pub name: String,
    pub status: InterfaceStatus,
    pub link_speed_bps: Option<u64>,
    pub addresses: Vec<AdapterAddress>,
    pub gateways: Vec<NetworkAddress>,
    /// Gateways selected by the operating system's IPv4/IPv6 default routes.
    pub default_gateways: Vec<NetworkAddress>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterSnapshot {
    pub status: CollectionStatus,
    pub adapters: Vec<NetworkAdapter>,
    pub truncated: bool,
    pub reason: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TcpState {
    Closed,
    Listen,
    SynSent,
    SynReceived,
    Established,
    FinWait1,
    FinWait2,
    CloseWait,
    Closing,
    LastAck,
    TimeWait,
    DeleteTcb,
    Unknown(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkyProcessIdentity {
    pub pid: u32,
    /// FILETIME creation value, retained to distinguish a reused PID.
    pub creation_time_filetime: u64,
    /// The full path is queried only to verify the basename, then discarded.
    /// Displaying this basename does not authenticate the process.
    pub executable_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TcpConnection {
    pub process: SkyProcessIdentity,
    pub local_address: NetworkAddress,
    pub local_port: u16,
    pub remote_address: Option<NetworkAddress>,
    pub remote_port: Option<u16>,
    pub state: TcpState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndpointStatus {
    NotObserved,
    Observed,
    Partial,
    Ambiguous,
    Unverified,
    PermissionDenied,
    Unavailable,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndpointSnapshot {
    pub status: EndpointStatus,
    pub tcp: Vec<TcpConnection>,
    pub truncated: bool,
    pub reason: Option<String>,
}

pub fn classify_process_candidates(
    verified_count: usize,
    unavailable_count: usize,
    access_denied_count: usize,
) -> EndpointStatus {
    if verified_count > 1 {
        return EndpointStatus::Ambiguous;
    }
    let incomplete = unavailable_count.saturating_add(access_denied_count) > 0;
    match (verified_count, incomplete, access_denied_count > 0) {
        (0, false, _) => EndpointStatus::NotObserved,
        (0, true, true) => EndpointStatus::PermissionDenied,
        (0, true, false) => EndpointStatus::Unverified,
        (1, true, _) => EndpointStatus::Partial,
        (1, false, _) => EndpointStatus::Observed,
        (_, _, _) => EndpointStatus::Ambiguous,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    pub destination: NetworkAddress,
    pub interface_id: String,
    pub interface_index: u32,
    pub source: NetworkAddress,
    pub gateway: Option<NetworkAddress>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndpointRouteStatus {
    NotApplicable,
    LookupLimit,
    Invalidated,
    Available,
    NoRoute,
    PermissionDenied,
    Unavailable,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndpointRoute {
    pub status: EndpointRouteStatus,
    pub interface_id: Option<String>,
    pub interface_name: Option<String>,
    pub interface_index: Option<u32>,
    pub source_address: Option<NetworkAddress>,
    pub gateway_address: Option<NetworkAddress>,
    pub reason: Option<String>,
}

impl EndpointRoute {
    pub fn unavailable(reason: impl Into<String>) -> Self {
        Self {
            status: EndpointRouteStatus::Unavailable,
            interface_id: None,
            interface_name: None,
            interface_index: None,
            source_address: None,
            gateway_address: None,
            reason: Some(reason.into()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeOutcomeKind {
    Reply,
    Timeout,
    Unreachable,
    Error,
    Canceled,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProbeOutcome {
    pub kind: ProbeOutcomeKind,
    pub round_trip_ms: Option<f64>,
    pub system_code: Option<u32>,
    pub reason: Option<String>,
}

impl ProbeOutcome {
    pub fn reply(round_trip_ms: f64) -> Self {
        Self {
            kind: ProbeOutcomeKind::Reply,
            round_trip_ms: Some(round_trip_ms),
            system_code: None,
            reason: None,
        }
    }

    pub fn timeout() -> Self {
        Self {
            kind: ProbeOutcomeKind::Timeout,
            round_trip_ms: None,
            system_code: None,
            reason: None,
        }
    }

    pub fn error(reason: impl Into<String>, system_code: Option<u32>) -> Self {
        Self {
            kind: ProbeOutcomeKind::Error,
            round_trip_ms: None,
            system_code,
            reason: Some(reason.into()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProbeRecord {
    pub elapsed_ms: u64,
    pub outcome: ProbeOutcomeKind,
    pub round_trip_ms: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ProbeStatistics {
    pub successful_count: usize,
    pub eligible_attempt_count: usize,
    pub timeout_count: usize,
    pub unreachable_count: usize,
    pub error_count: usize,
    pub canceled_count: usize,
    pub p50_ms: Option<f64>,
    pub p95_ms: Option<f64>,
    pub p95_minus_p50_ms: Option<f64>,
    pub timeout_rate_percent: Option<f64>,
}

pub fn validate_gateway_ipv4(address: Ipv4Addr) -> Result<(), String> {
    validate_unicast_address(IpAddr::V4(address))
}

fn validate_unicast_address(ip: IpAddr) -> Result<(), String> {
    match ip {
        IpAddr::V4(address) => {
            let octets = address.octets();
            if address.is_unspecified()
                || address.is_loopback()
                || address.is_multicast()
                || address.is_broadcast()
                || octets[0] == 0
                || octets[0] >= 240
            {
                return Err("Unspecified, loopback, multicast, broadcast, and reserved addresses cannot be probed.".into());
            }
        }
        IpAddr::V6(address) => {
            if address.is_unspecified()
                || address.is_loopback()
                || address.is_multicast()
                || address.is_unicast_link_local()
            {
                return Err("Unspecified, loopback, multicast, and scoped link-local addresses cannot be probed.".into());
            }
            if let Some(mapped) = address.to_ipv4_mapped() {
                validate_unicast_address(IpAddr::V4(mapped))?;
            }
        }
    }
    Ok(())
}

pub fn probe_statistics(samples: &[ProbeRecord], now_elapsed_ms: u64) -> ProbeStatistics {
    let window = samples
        .iter()
        .filter(|sample| now_elapsed_ms.saturating_sub(sample.elapsed_ms) <= PROBE_WINDOW_MS)
        .copied()
        .collect::<Vec<_>>();
    let mut rtts = Vec::new();
    let mut stats = ProbeStatistics::default();
    for sample in &window {
        match sample.outcome {
            ProbeOutcomeKind::Reply => {
                if let Some(rtt) = sample
                    .round_trip_ms
                    .filter(|value| value.is_finite() && *value >= 0.0)
                {
                    stats.successful_count += 1;
                    rtts.push(rtt);
                }
            }
            ProbeOutcomeKind::Timeout => {
                stats.timeout_count += 1;
                stats.eligible_attempt_count += 1;
            }
            ProbeOutcomeKind::Unreachable => stats.unreachable_count += 1,
            ProbeOutcomeKind::Error => stats.error_count += 1,
            ProbeOutcomeKind::Canceled => stats.canceled_count += 1,
        }
    }
    stats.eligible_attempt_count += stats.successful_count;
    if stats.successful_count >= 5 {
        rtts.sort_by(f64::total_cmp);
        let p50 = interpolated_percentile(&rtts, 0.50);
        let p95 = interpolated_percentile(&rtts, 0.95);
        stats.p50_ms = Some(p50);
        stats.p95_ms = Some(p95);
        stats.p95_minus_p50_ms = Some((p95 - p50).max(0.0));
    }
    if stats.eligible_attempt_count >= 5 {
        stats.timeout_rate_percent =
            Some((stats.timeout_count as f64 / stats.eligible_attempt_count as f64) * 100.0);
    }
    stats
}

fn interpolated_percentile(sorted: &[f64], percentile: f64) -> f64 {
    debug_assert!(!sorted.is_empty());
    let position = (sorted.len() - 1) as f64 * percentile;
    let lower = position.floor() as usize;
    let upper = position.ceil() as usize;
    let fraction = position - lower as f64;
    sorted[lower] + (sorted[upper] - sorted[lower]) * fraction
}

#[cfg(windows)]
pub use windows::{
    collect_adapters, collect_sky_endpoints, probe_icmp, route_to, route_to_destination,
};

#[cfg(windows)]
pub fn awake_time_100ns() -> Result<u64, String> {
    windows::awake_time_100ns()
}

#[cfg(not(windows))]
pub fn awake_time_100ns() -> Result<u64, String> {
    use std::sync::OnceLock;
    use std::time::Instant;

    static START: OnceLock<Instant> = OnceLock::new();
    let elapsed = START.get_or_init(Instant::now).elapsed().as_nanos() / 100;
    Ok(u64::try_from(elapsed).unwrap_or(u64::MAX))
}

#[cfg(not(windows))]
pub fn collect_adapters() -> AdapterSnapshot {
    AdapterSnapshot {
        status: CollectionStatus::Unavailable,
        adapters: Vec::new(),
        truncated: false,
        reason: Some("Network inspection is available only on Windows.".into()),
    }
}

#[cfg(not(windows))]
pub fn collect_sky_endpoints() -> EndpointSnapshot {
    EndpointSnapshot {
        status: EndpointStatus::Unavailable,
        tcp: Vec::new(),
        truncated: false,
        reason: Some("Network inspection is available only on Windows.".into()),
    }
}

#[cfg(not(windows))]
pub fn route_to_destination(
    _adapters: &AdapterSnapshot,
    _source: NetworkAddress,
    _destination: NetworkAddress,
) -> EndpointRoute {
    EndpointRoute::unavailable("Route lookup is available only on Windows.")
}

#[cfg(not(windows))]
pub fn route_to(_adapter: &NetworkAdapter, destination: NetworkAddress) -> Result<Route, String> {
    Err(format!(
        "No Windows route can be resolved for {}.",
        destination.display()
    ))
}

#[cfg(not(windows))]
pub fn probe_icmp(_route: &Route, _timeout_ms: u32) -> ProbeOutcome {
    ProbeOutcome::error("ICMP probing is available only on Windows.", None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv4_mapped_ipv6_addresses_share_the_ipv4_endpoint_identity() {
        let ipv4: IpAddr = "198.51.100.10".parse().unwrap();
        let mapped: IpAddr = "::ffff:198.51.100.10".parse().unwrap();
        assert_eq!(NetworkAddress::new(mapped), NetworkAddress::new(ipv4));
    }

    fn record(elapsed_ms: u64, outcome: ProbeOutcomeKind, rtt: Option<f64>) -> ProbeRecord {
        ProbeRecord {
            elapsed_ms,
            outcome,
            round_trip_ms: rtt,
        }
    }

    #[test]
    fn stats_use_independent_linear_interpolation_and_eligible_timeout_denominator() {
        let samples = vec![
            record(1_000, ProbeOutcomeKind::Reply, Some(10.0)),
            record(2_000, ProbeOutcomeKind::Reply, Some(20.0)),
            record(3_000, ProbeOutcomeKind::Reply, Some(30.0)),
            record(4_000, ProbeOutcomeKind::Reply, Some(40.0)),
            record(5_000, ProbeOutcomeKind::Reply, Some(50.0)),
            record(6_000, ProbeOutcomeKind::Timeout, None),
            record(7_000, ProbeOutcomeKind::Unreachable, None),
            record(8_000, ProbeOutcomeKind::Error, None),
            record(9_000, ProbeOutcomeKind::Canceled, None),
        ];
        let stats = probe_statistics(&samples, 10_000);
        assert_eq!(stats.successful_count, 5);
        assert_eq!(stats.eligible_attempt_count, 6);
        assert_eq!(stats.timeout_count, 1);
        assert_eq!(stats.unreachable_count, 1);
        assert_eq!(stats.error_count, 1);
        assert_eq!(stats.canceled_count, 1);
        assert_eq!(stats.p50_ms, Some(30.0));
        assert_eq!(stats.p95_ms, Some(48.0));
        assert_eq!(stats.p95_minus_p50_ms, Some(18.0));
        let timeout_rate_percent = stats
            .timeout_rate_percent
            .expect("six eligible attempts produce a timeout rate");
        assert!((timeout_rate_percent - 100.0 / 6.0).abs() < 1e-12);
    }

    #[test]
    fn stats_withhold_quantiles_and_rate_until_their_minimum_sample_counts() {
        let samples = vec![
            record(1_000, ProbeOutcomeKind::Reply, Some(1.0)),
            record(2_000, ProbeOutcomeKind::Reply, Some(2.0)),
            record(3_000, ProbeOutcomeKind::Reply, Some(3.0)),
            record(4_000, ProbeOutcomeKind::Reply, Some(4.0)),
            record(5_000, ProbeOutcomeKind::Timeout, None),
        ];
        let stats = probe_statistics(&samples, 5_000);
        assert_eq!(stats.p50_ms, None);
        assert_eq!(stats.p95_ms, None);
        assert_eq!(stats.p95_minus_p50_ms, None);
        assert_eq!(stats.timeout_rate_percent, Some(20.0));
        let four_eligible = probe_statistics(&samples[..4], 5_000);
        assert_eq!(four_eligible.timeout_rate_percent, None);
    }

    #[test]
    fn statistics_exclude_samples_older_than_the_sixty_second_window() {
        let samples = vec![
            record(1_000, ProbeOutcomeKind::Reply, Some(1.0)),
            record(2_000, ProbeOutcomeKind::Reply, Some(2.0)),
            record(3_000, ProbeOutcomeKind::Reply, Some(3.0)),
            record(4_000, ProbeOutcomeKind::Reply, Some(4.0)),
            record(5_000, ProbeOutcomeKind::Reply, Some(5.0)),
            record(10_000, ProbeOutcomeKind::Reply, Some(10.0)),
            record(20_000, ProbeOutcomeKind::Reply, Some(20.0)),
            record(30_000, ProbeOutcomeKind::Reply, Some(30.0)),
            record(40_000, ProbeOutcomeKind::Reply, Some(40.0)),
            record(50_000, ProbeOutcomeKind::Reply, Some(50.0)),
        ];
        let stats = probe_statistics(&samples, 120_001);
        assert_eq!(stats.successful_count, 0);
        assert_eq!(stats.p95_ms, None);
    }

    #[test]
    fn unrelated_window_identity_failures_do_not_hide_a_verified_sky_candidate() {
        assert_eq!(
            classify_process_candidates(1, 1, 0),
            EndpointStatus::Partial
        );
        assert_eq!(
            classify_process_candidates(1, 0, 1),
            EndpointStatus::Partial
        );
        assert_eq!(
            classify_process_candidates(0, 0, 1),
            EndpointStatus::PermissionDenied
        );
        assert_eq!(
            classify_process_candidates(0, 1, 0),
            EndpointStatus::Unverified
        );
        assert_eq!(
            classify_process_candidates(0, 0, 0),
            EndpointStatus::NotObserved
        );
        assert_eq!(
            classify_process_candidates(2, 1, 0),
            EndpointStatus::Ambiguous
        );
    }

    #[test]
    fn tcp_endpoint_rows_are_capped_by_the_native_limit() {
        let process = SkyProcessIdentity {
            pid: 10,
            creation_time_filetime: 20,
            executable_name: "Sky.exe".into(),
        };
        let address = NetworkAddress::new("192.0.2.1".parse().unwrap());
        let mut tcp = (0..u16::try_from(MAX_ENDPOINTS + 8).unwrap())
            .map(|port| TcpConnection {
                process: process.clone(),
                local_address: address,
                local_port: port,
                remote_address: Some(address),
                remote_port: Some(port),
                state: TcpState::Established,
            })
            .collect::<Vec<_>>();
        let mut truncated = false;
        cap_tcp_rows(&mut tcp, &mut truncated);
        assert!(truncated);
        assert_eq!(tcp.len(), MAX_ENDPOINTS);
    }
}
