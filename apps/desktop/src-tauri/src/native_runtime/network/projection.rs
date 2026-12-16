use super::{EndpointRouteObservation, TcpEndpointKey};
use super::{ProbeRuntime, SessionState};
use crate::commands::{
    NetworkAdapterDto, NetworkAddressDto, NetworkCollectionStatus, NetworkEndpointStatus,
    NetworkInterfaceStatus, NetworkProbeDto, NetworkProbeOutcome, NetworkProbeSampleDto,
    NetworkProcessDto, NetworkRouteContextDto, NetworkRouteStatus, NetworkSnapshotDto,
    NetworkTcpDto, NetworkUdpDto,
};
use sky_native_adapters::network::{
    self, CollectionStatus, EndpointRouteStatus, EndpointStatus, NetworkAdapter, NetworkAddress,
    ProbeOutcomeKind,
};
use std::time::Instant;

pub(super) fn project_snapshot(
    state: &SessionState,
    session_id: &str,
    generation: u64,
    session_started: Instant,
    now: Instant,
) -> NetworkSnapshotDto {
    let elapsed_ms = u64::try_from(now.saturating_duration_since(session_started).as_millis())
        .unwrap_or(u64::MAX);
    let adapter_age = state
        .adapter_observed_at
        .map(|observed| now.saturating_duration_since(observed));
    let endpoint_age = state
        .endpoint_observed_at
        .map(|observed| now.saturating_duration_since(observed));
    NetworkSnapshotDto {
        session_id: session_id.to_owned(),
        generation,
        sequence: state.sequence,
        status: if adapter_age.is_some_and(|age| age > super::ADAPTER_STALE_AFTER) {
            NetworkCollectionStatus::Stale
        } else {
            state.status
        },
        terminal_reason: state
            .terminal_reason
            .as_ref()
            .map(|reason| super::truncate_reason(reason.clone(), 256)),
        adapter_status: match adapter_age {
            None => NetworkCollectionStatus::Idle,
            Some(age) if age > super::ADAPTER_STALE_AFTER => NetworkCollectionStatus::Stale,
            Some(_) => map_collection_status(state.adapters.status),
        },
        adapter_reason: state
            .adapters
            .reason
            .as_ref()
            .map(|reason| super::truncate_reason(reason.clone(), 256)),
        adapter_captured_at_ms: state.adapter_captured_at_ms,
        adapter_age_ms: adapter_age.map(duration_ms),
        adapters_truncated: state.adapters.truncated,
        adapters: state.adapters.adapters.iter().map(adapter_dto).collect(),
        endpoint_status: match endpoint_age {
            None => NetworkEndpointStatus::NotObserved,
            Some(age) if age > super::ENDPOINT_STALE_AFTER => NetworkEndpointStatus::Stale,
            Some(_) => map_endpoint_status(state.endpoints.status),
        },
        endpoint_reason: state
            .endpoints
            .reason
            .as_ref()
            .map(|reason| super::truncate_reason(reason.clone(), 256)),
        endpoint_captured_at_ms: state.endpoint_captured_at_ms,
        endpoint_age_ms: endpoint_age.map(duration_ms),
        endpoints_truncated: state.endpoints.truncated,
        sky_processes: state
            .endpoints
            .processes
            .iter()
            .map(|process| NetworkProcessDto {
                pid: process.pid,
                executable_name: process.executable_name.clone(),
            })
            .collect(),
        tcp_connections: state
            .endpoints
            .tcp
            .iter()
            .map(|connection| {
                let endpoint = TcpEndpointKey::from(connection);
                let route = state
                    .endpoint_routes
                    .iter()
                    .find(|observed| observed.endpoint == endpoint);
                NetworkTcpDto {
                    process_pid: connection.process.pid,
                    local_address: connection.local_address.display(),
                    local_port: connection.local_port,
                    remote_address: connection.remote_address.map(NetworkAddress::display),
                    remote_port: connection.remote_port,
                    state: format!("{:?}", connection.state),
                    route_context: project_endpoint_route(route, now),
                }
            })
            .collect(),
        udp_local_bindings: state
            .endpoints
            .udp
            .iter()
            .map(|binding| NetworkUdpDto {
                process_pid: binding.process.pid,
                local_address: binding.local_address.display(),
                local_port: binding.local_port,
            })
            .collect(),
        gateway_probe: project_probe(&state.probes[0], elapsed_ms),
        external_probe: project_probe(&state.probes[1], elapsed_ms),
    }
}

fn project_endpoint_route(
    route: Option<&EndpointRouteObservation>,
    now: Instant,
) -> NetworkRouteContextDto {
    let Some(route) = route else {
        return NetworkRouteContextDto {
            status: NetworkRouteStatus::NotObserved,
            interface_name: None,
            interface_index: None,
            source_address: None,
            gateway_address: None,
            captured_at_ms: None,
            age_ms: None,
            reason: Some("Route context has not been observed yet.".into()),
        };
    };
    let age = route
        .observed_at
        .map(|observed| now.saturating_duration_since(observed));
    let status = if age.is_some_and(|age| age > super::ENDPOINT_ROUTE_CACHE_TTL) {
        NetworkRouteStatus::Stale
    } else {
        match route.context.status {
            EndpointRouteStatus::NotApplicable => NetworkRouteStatus::NotApplicable,
            EndpointRouteStatus::LookupLimit => NetworkRouteStatus::LookupLimit,
            EndpointRouteStatus::Invalidated => NetworkRouteStatus::Invalidated,
            EndpointRouteStatus::Available => NetworkRouteStatus::Available,
            EndpointRouteStatus::NoRoute => NetworkRouteStatus::NoRoute,
            EndpointRouteStatus::PermissionDenied => NetworkRouteStatus::PermissionDenied,
            EndpointRouteStatus::Unavailable => NetworkRouteStatus::Unavailable,
            EndpointRouteStatus::Error => NetworkRouteStatus::Error,
        }
    };
    NetworkRouteContextDto {
        status,
        interface_name: route.context.interface_name.clone(),
        interface_index: route.context.interface_index,
        source_address: route.context.source_address.map(NetworkAddress::display),
        gateway_address: route.context.gateway_address.map(NetworkAddress::display),
        captured_at_ms: route.captured_at_ms,
        age_ms: age.map(duration_ms),
        reason: route
            .context
            .reason
            .as_ref()
            .map(|reason| super::truncate_reason(reason.clone(), 256)),
    }
}

fn duration_ms(duration: std::time::Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

fn project_probe(probe: &ProbeRuntime, now_elapsed_ms: u64) -> NetworkProbeDto {
    let samples = probe
        .samples
        .iter()
        .copied()
        .filter(|sample| now_elapsed_ms.saturating_sub(sample.elapsed_ms) <= 60_000)
        .collect::<Vec<_>>();
    let stats = network::probe_statistics(&samples, now_elapsed_ms);
    NetworkProbeDto {
        state: probe.state,
        target_address: probe.target.map(NetworkAddress::display),
        source_address: probe.route.as_ref().map(|route| route.source.display()),
        route_gateway_address: probe
            .route
            .as_ref()
            .and_then(|route| route.gateway)
            .map(NetworkAddress::display),
        reason: probe.reason.clone(),
        successful_count: stats.successful_count as u32,
        eligible_attempt_count: stats.eligible_attempt_count as u32,
        timeout_count: stats.timeout_count as u32,
        unreachable_count: stats.unreachable_count as u32,
        error_count: stats.error_count as u32,
        canceled_count: stats.canceled_count as u32,
        latest_success_ms: stats.latest_success_ms,
        latest_success_at_ms: stats.latest_success_at_ms,
        p50_ms: stats.p50_ms,
        p95_ms: stats.p95_ms,
        p95_minus_p50_ms: stats.p95_minus_p50_ms,
        timeout_rate_percent: stats.timeout_rate_percent,
        samples: samples
            .iter()
            .map(|sample| NetworkProbeSampleDto {
                age_ms: now_elapsed_ms.saturating_sub(sample.elapsed_ms),
                outcome: match sample.outcome {
                    ProbeOutcomeKind::Reply => NetworkProbeOutcome::Reply,
                    ProbeOutcomeKind::Timeout => NetworkProbeOutcome::Timeout,
                    ProbeOutcomeKind::Unreachable => NetworkProbeOutcome::Unreachable,
                    ProbeOutcomeKind::Error => NetworkProbeOutcome::Error,
                    ProbeOutcomeKind::Canceled => NetworkProbeOutcome::Canceled,
                },
                round_trip_ms: sample.round_trip_ms,
            })
            .collect(),
    }
}

fn adapter_dto(adapter: &NetworkAdapter) -> NetworkAdapterDto {
    NetworkAdapterDto {
        id: adapter.id.clone(),
        interface_index: adapter.interface_index,
        name: adapter.name.clone(),
        status: match adapter.status {
            network::InterfaceStatus::Up => NetworkInterfaceStatus::Up,
            network::InterfaceStatus::Down => NetworkInterfaceStatus::Down,
            network::InterfaceStatus::Unknown => NetworkInterfaceStatus::Unknown,
        },
        link_speed_bps: adapter.link_speed_bps,
        addresses: adapter
            .addresses
            .iter()
            .map(|address| NetworkAddressDto {
                address: address.address.display(),
                family: if address.address.ip.is_ipv4() {
                    "IPv4"
                } else {
                    "IPv6"
                }
                .into(),
                prefix_length: Some(address.prefix_length),
            })
            .collect(),
        gateways: adapter
            .gateways
            .iter()
            .map(|address| NetworkAddressDto {
                address: address.display(),
                family: if address.ip.is_ipv4() { "IPv4" } else { "IPv6" }.into(),
                prefix_length: None,
            })
            .collect(),
        default_gateways: adapter
            .default_gateways
            .iter()
            .map(|address| NetworkAddressDto {
                address: address.display(),
                family: if address.ip.is_ipv4() { "IPv4" } else { "IPv6" }.into(),
                prefix_length: None,
            })
            .collect(),
    }
}

pub(super) fn map_collection_status(status: CollectionStatus) -> NetworkCollectionStatus {
    match status {
        CollectionStatus::Available => NetworkCollectionStatus::Available,
        CollectionStatus::Unavailable => NetworkCollectionStatus::Unavailable,
        CollectionStatus::PermissionDenied => NetworkCollectionStatus::PermissionDenied,
        CollectionStatus::Error => NetworkCollectionStatus::Error,
    }
}

fn map_endpoint_status(status: EndpointStatus) -> NetworkEndpointStatus {
    match status {
        EndpointStatus::NotObserved => NetworkEndpointStatus::NotObserved,
        EndpointStatus::Observed => NetworkEndpointStatus::Observed,
        EndpointStatus::Partial => NetworkEndpointStatus::Partial,
        EndpointStatus::Ambiguous => NetworkEndpointStatus::Ambiguous,
        EndpointStatus::Unverified => NetworkEndpointStatus::Unverified,
        EndpointStatus::PermissionDenied => NetworkEndpointStatus::PermissionDenied,
        EndpointStatus::Unavailable => NetworkEndpointStatus::Unavailable,
        EndpointStatus::Error => NetworkEndpointStatus::Error,
    }
}
