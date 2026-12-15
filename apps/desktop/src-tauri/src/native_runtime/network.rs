use super::opaque_native_id;
use crate::commands::{
    NetworkAdapterDto, NetworkAddressDto, NetworkCollectionStatus, NetworkEndpointStatus,
    NetworkInterfaceStatus, NetworkProbeAction, NetworkProbeDto, NetworkProbeOutcome,
    NetworkProbeSampleDto, NetworkProbeState, NetworkProcessDto, NetworkSnapshotDto,
    NetworkStartDto, NetworkStopDto, NetworkTcpDto, NetworkUdpDto,
};
use sky_native_adapters::network::{
    self, AdapterSnapshot, CollectionStatus, EndpointSnapshot, EndpointStatus,
    MAX_PROBE_REQUESTS_PER_SESSION, MAX_PROBE_SAMPLES_PER_TARGET, MAX_PROBE_TIMEOUT_MS,
    NetworkAdapter, NetworkAddress, ProbeOutcomeKind, ProbeRecord, ProbeStatistics, Route,
};
use std::collections::VecDeque;
use std::net::IpAddr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const ADAPTER_INTERVAL: Duration = Duration::from_secs(5);
const ENDPOINT_INTERVAL: Duration = Duration::from_secs(2);
const PROBE_INTERVAL: Duration = Duration::from_secs(2);
const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(10);
const SUSPEND_TOLERANCE: Duration = Duration::from_secs(2);
const MAX_PENDING_ACTIONS: usize = MAX_PROBE_REQUESTS_PER_SESSION + 2;
const MAX_ADAPTER_ID_LENGTH: usize = 32;

pub(super) struct NetworkInspectorService {
    state: Mutex<ServiceState>,
    next_generation: AtomicU64,
}

#[derive(Default)]
struct ServiceState {
    active: Option<OwnedSession>,
    last_stopped_id: Option<String>,
}

struct OwnedSession {
    id: String,
    shared: Arc<SharedSession>,
    worker: Option<thread::JoinHandle<()>>,
}

struct SharedSession {
    state: Mutex<SessionState>,
    wake: Condvar,
}

struct SessionState {
    snapshot: NetworkSnapshotDto,
    adapters: AdapterSnapshot,
    endpoints: EndpointSnapshot,
    probes: [ProbeRuntime; 2],
    pending_actions: VecDeque<NetworkProbeAction>,
    heartbeat_at: Instant,
    session_started: Instant,
    last_observation: Instant,
    canceled: bool,
    finished: bool,
    sequence: u64,
}

struct ProbeRuntime {
    dto: NetworkProbeDto,
    adapter_id: Option<String>,
    target: Option<NetworkAddress>,
    route: Option<Route>,
    samples: VecDeque<ProbeRecord>,
    next_probe_at: Instant,
    series_id: u64,
}

impl NetworkInspectorService {
    pub(super) fn new() -> Self {
        Self {
            state: Mutex::new(ServiceState::default()),
            next_generation: AtomicU64::new(1),
        }
    }

    pub(super) fn start(&self) -> Result<NetworkStartDto, String> {
        let retired = {
            let mut state = self
                .state
                .lock()
                .map_err(|_| "Network Inspector lifecycle lock poisoned".to_string())?;
            if let Some(active) = state.active.as_ref() {
                let expired_or_finished = active
                    .shared
                    .state
                    .lock()
                    .map(|data| {
                        data.finished
                            || data.canceled
                            || Instant::now().duration_since(data.heartbeat_at) > HEARTBEAT_TIMEOUT
                    })
                    .unwrap_or(true);
                if !expired_or_finished {
                    return Err("A Network Inspector session is already active.".into());
                }
                let retired = state.active.take();
                if let Some(session) = retired.as_ref() {
                    state.last_stopped_id = Some(session.id.clone());
                }
                retired
            } else {
                None
            }
        };
        if let Some(mut retired) = retired
            && let Some(worker) = retired.worker.take()
        {
            let _ = worker.join();
        }
        let mut state = self
            .state
            .lock()
            .map_err(|_| "Network Inspector lifecycle lock poisoned".to_string())?;
        if state.active.is_some() {
            return Err("A Network Inspector session is already active.".into());
        }
        let id = opaque_native_id()?;
        let generation = self.next_generation.fetch_add(1, Ordering::Relaxed);
        let now = Instant::now();
        let snapshot = empty_snapshot(&id, generation, NetworkCollectionStatus::Collecting);
        let shared = Arc::new(SharedSession {
            state: Mutex::new(SessionState {
                snapshot: snapshot.clone(),
                adapters: empty_adapters(),
                endpoints: empty_endpoints(),
                probes: [ProbeRuntime::new(), ProbeRuntime::new()],
                pending_actions: VecDeque::new(),
                heartbeat_at: now,
                session_started: now,
                last_observation: now,
                canceled: false,
                finished: false,
                sequence: 0,
            }),
            wake: Condvar::new(),
        });
        let worker_shared = Arc::clone(&shared);
        let panic_shared = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("network-inspector".into())
            .spawn(move || {
                if catch_unwind(AssertUnwindSafe(|| inspector_worker(worker_shared))).is_err()
                    && let Ok(mut state) = panic_shared.state.lock()
                {
                    state.snapshot.status = NetworkCollectionStatus::Error;
                    state.snapshot.adapter_reason =
                        Some("The local network observer stopped unexpectedly.".into());
                    state.snapshot.gateway_probe.state = NetworkProbeState::Error;
                    state.snapshot.external_probe.state = NetworkProbeState::Error;
                    state.finished = true;
                }
            })
            .map_err(|error| format!("Could not start Network Inspector worker: {error}"))?;
        state.active = Some(OwnedSession {
            id: id.clone(),
            shared: Arc::clone(&shared),
            worker: Some(worker),
        });
        Ok(NetworkStartDto {
            session_id: id,
            snapshot,
        })
    }

    pub(super) fn snapshot(
        &self,
        session_id: &str,
        action: Option<NetworkProbeAction>,
    ) -> Result<NetworkSnapshotDto, String> {
        validate_session_id(session_id)?;
        let state = self
            .state
            .lock()
            .map_err(|_| "Network Inspector lifecycle lock poisoned".to_string())?;
        let active = state
            .active
            .as_ref()
            .filter(|session| session.id == session_id)
            .ok_or_else(|| "Network Inspector session is stale or stopped.".to_string())?;
        let mut session = active
            .shared
            .state
            .lock()
            .map_err(|_| "Network Inspector snapshot lock poisoned".to_string())?;
        if session.finished || session.canceled {
            return Err("Network Inspector session is stopped or expired.".into());
        }
        let now = Instant::now();
        if now.duration_since(session.heartbeat_at) > HEARTBEAT_TIMEOUT {
            session.canceled = true;
            active.shared.wake.notify_all();
            return Err("Network Inspector session expired after its heartbeat timed out.".into());
        }
        session.heartbeat_at = now;
        if let Some(action) = action {
            validate_action(&session, &action)?;
            if session.pending_actions.len() >= MAX_PENDING_ACTIONS {
                return Err(
                    "Network Inspector action queue is full; wait for the current action.".into(),
                );
            }
            session.pending_actions.push_back(action);
            active.shared.wake.notify_all();
        }
        refresh_snapshot_time(&mut session, now);
        Ok(session.snapshot.clone())
    }

    pub(super) fn stop(&self, session_id: &str) -> Result<NetworkStopDto, String> {
        validate_session_id(session_id)?;
        let mut state = self
            .state
            .lock()
            .map_err(|_| "Network Inspector lifecycle lock poisoned".to_string())?;
        if let Some(session) = state.active.as_ref()
            && session.id != session_id
        {
            return Err("Network Inspector session is stale; it cannot stop its successor.".into());
        }
        let Some(mut session) = state.active.take() else {
            if state.last_stopped_id.as_deref() == Some(session_id) {
                return Ok(NetworkStopDto {
                    session_id: session_id.to_string(),
                    stopped: true,
                });
            }
            return Err("Network Inspector session is stale or unknown.".into());
        };
        if let Ok(mut data) = session.shared.state.lock() {
            data.canceled = true;
            data.snapshot.status = NetworkCollectionStatus::Stopped;
            data.snapshot.gateway_probe.state = NetworkProbeState::Stopped;
            data.snapshot.external_probe.state = NetworkProbeState::Stopped;
        }
        session.shared.wake.notify_all();
        state.last_stopped_id = Some(session.id.clone());
        let id = session.id.clone();
        let worker = session.worker.take();
        drop(state);
        if let Some(worker) = worker {
            let _ = worker.join();
        }
        Ok(NetworkStopDto {
            session_id: id,
            stopped: true,
        })
    }

    pub(super) fn shutdown(&self) {
        let active = self.state.lock().ok().and_then(|mut state| {
            let active = state.active.take();
            if let Some(session) = active.as_ref() {
                state.last_stopped_id = Some(session.id.clone());
            }
            active
        });
        if let Some(mut session) = active {
            if let Ok(mut data) = session.shared.state.lock() {
                data.canceled = true;
                data.snapshot.status = NetworkCollectionStatus::Stopped;
                data.snapshot.gateway_probe.state = NetworkProbeState::Stopped;
                data.snapshot.external_probe.state = NetworkProbeState::Stopped;
            }
            session.shared.wake.notify_all();
            if let Some(worker) = session.worker.take() {
                let _ = worker.join();
            }
        }
    }
}

impl Default for NetworkInspectorService {
    fn default() -> Self {
        Self::new()
    }
}

impl ProbeRuntime {
    fn new() -> Self {
        Self {
            dto: empty_probe(),
            adapter_id: None,
            target: None,
            route: None,
            samples: VecDeque::new(),
            next_probe_at: Instant::now(),
            series_id: 0,
        }
    }

    fn reset(&mut self, adapter_id: String, target: NetworkAddress) {
        self.series_id = self.series_id.wrapping_add(1);
        self.adapter_id = Some(adapter_id);
        self.target = Some(target);
        self.route = None;
        self.samples.clear();
        self.next_probe_at = Instant::now();
        self.dto = empty_probe();
        self.dto.state = NetworkProbeState::Running;
        self.dto.target_address = Some(target.display());
    }

    fn clear(&mut self, state: NetworkProbeState) {
        self.series_id = self.series_id.wrapping_add(1);
        self.adapter_id = None;
        self.target = None;
        self.route = None;
        self.samples.clear();
        self.dto = empty_probe();
        self.dto.state = state;
    }
}

fn inspector_worker(shared: Arc<SharedSession>) {
    let mut next_adapter = Instant::now();
    let mut next_endpoint = Instant::now();
    let mut previous_tick = Instant::now();
    let mut previous_wall = SystemTime::now();
    let mut previous_awake = match network::awake_time_100ns() {
        Ok(value) => value,
        Err(reason) => {
            finish_worker_with_error(&shared, reason);
            return;
        }
    };
    loop {
        let now = Instant::now();
        let wall_now = SystemTime::now();
        let monotonic_elapsed = now.saturating_duration_since(previous_tick);
        let wall_elapsed = wall_now.duration_since(previous_wall).unwrap_or_default();
        let current_awake = match network::awake_time_100ns() {
            Ok(value) => value,
            Err(reason) => {
                finish_worker_with_error(&shared, reason);
                return;
            }
        };
        let awake_elapsed = duration_from_100ns(current_awake.saturating_sub(previous_awake));
        let suspended = sleep_or_resume_detected(monotonic_elapsed, awake_elapsed)
            || wall_elapsed.saturating_sub(monotonic_elapsed) > SUSPEND_TOLERANCE;
        previous_tick = now;
        previous_wall = wall_now;
        previous_awake = current_awake;
        let mut actions = VecDeque::new();
        {
            let Ok(mut state) = shared.state.lock() else {
                return;
            };
            if state.canceled || state.finished {
                state.finished = true;
                return;
            }
            if suspended {
                finish_worker_after_suspend(&mut state);
                return;
            }
            if now.duration_since(state.heartbeat_at) > HEARTBEAT_TIMEOUT {
                state.canceled = true;
                state.snapshot.status = NetworkCollectionStatus::Stopped;
                state.snapshot.gateway_probe.state = NetworkProbeState::Stopped;
                state.snapshot.external_probe.state = NetworkProbeState::Stopped;
                state.finished = true;
                return;
            }
            while let Some(action) = state.pending_actions.pop_front() {
                actions.push_back(action);
            }
        }

        while let Some(action) = actions.pop_front() {
            if !apply_action(&shared, action) {
                continue;
            }
        }

        let now = Instant::now();
        if now >= next_adapter {
            let adapters = network::collect_adapters();
            if let Ok(mut state) = shared.state.lock() {
                if state.canceled {
                    continue;
                }
                if adapter_identity_changed(&state.adapters, &adapters) {
                    state.probes[0].clear(NetworkProbeState::Stopped);
                    state.probes[1].clear(NetworkProbeState::Stopped);
                }
                state.adapters = adapters;
                update_adapter_dto(&mut state);
                state.last_observation = Instant::now();
                state.sequence = state.sequence.saturating_add(1);
                next_adapter = Instant::now() + ADAPTER_INTERVAL;
            }
        }
        let now = Instant::now();
        if now >= next_endpoint {
            let endpoints = network::collect_sky_endpoints();
            if let Ok(mut state) = shared.state.lock() {
                if state.canceled {
                    continue;
                }
                if process_identity_changed(&state.endpoints, &endpoints) {
                    state.probes[1].clear(NetworkProbeState::Stopped);
                }
                state.endpoints = endpoints;
                update_endpoint_dto(&mut state);
                state.last_observation = Instant::now();
                state.sequence = state.sequence.saturating_add(1);
                next_endpoint = Instant::now() + ENDPOINT_INTERVAL;
            }
        }

        for index in 0..MAX_PROBE_REQUESTS_PER_SESSION {
            let probe_due = shared.state.lock().ok().is_some_and(|state| {
                !state.canceled
                    && state.probes[index].dto.state == NetworkProbeState::Running
                    && Instant::now() >= state.probes[index].next_probe_at
            });
            if probe_due {
                run_probe(&shared, index);
            }
        }

        if let Ok(mut state) = shared.state.lock() {
            refresh_snapshot_time(&mut state, Instant::now());
            let (next, timeout) = shared
                .wake
                .wait_timeout(state, Duration::from_millis(100))
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            drop(next);
            if timeout.timed_out() {
                continue;
            }
        } else {
            return;
        }
    }
}

fn apply_action(shared: &SharedSession, action: NetworkProbeAction) -> bool {
    let Ok(mut state) = shared.state.lock() else {
        return false;
    };
    if state.canceled {
        return false;
    }
    match action {
        NetworkProbeAction::StartGateway {
            adapter_id,
            target_address,
        } => {
            let Some(adapter) = state
                .adapters
                .adapters
                .iter()
                .find(|item| item.id == adapter_id)
            else {
                return set_probe_error(
                    &mut state,
                    0,
                    "The selected adapter is no longer available.",
                );
            };
            let Ok(target) = parse_network_address(&target_address) else {
                return set_probe_error(&mut state, 0, "The selected gateway address is invalid.");
            };
            if !adapter.gateways.contains(&target) || adapter.status != network::InterfaceStatus::Up
            {
                return set_probe_error(
                    &mut state,
                    0,
                    "Choose a current gateway on an active adapter.",
                );
            }
            state.probes[0].reset(adapter_id, target);
        }
        NetworkProbeAction::StopGateway => state.probes[0].clear(NetworkProbeState::Stopped),
        NetworkProbeAction::StartExternal {
            adapter_id,
            target_address,
            authorized,
        } => {
            if !authorized {
                return set_probe_error(
                    &mut state,
                    1,
                    "Confirm that you are authorized to probe this address.",
                );
            }
            let Some(adapter) = state
                .adapters
                .adapters
                .iter()
                .find(|item| item.id == adapter_id)
            else {
                return set_probe_error(
                    &mut state,
                    1,
                    "The selected adapter is no longer available.",
                );
            };
            let target = match network::validate_probe_target(&target_address, adapter) {
                Ok(target) => target,
                Err(reason) => return set_probe_error(&mut state, 1, &reason),
            };
            let target = NetworkAddress::new(target);
            if state
                .endpoints
                .observed_remote_addresses()
                .contains(&target)
            {
                return set_probe_error(
                    &mut state,
                    1,
                    "Observed Sky endpoints cannot be used as external diagnostic targets.",
                );
            }
            state.probes[1].reset(adapter_id, target);
        }
        NetworkProbeAction::StopExternal => state.probes[1].clear(NetworkProbeState::Stopped),
    }
    state.sequence = state.sequence.saturating_add(1);
    true
}

fn set_probe_error(state: &mut SessionState, index: usize, reason: &str) -> bool {
    let probe = &mut state.probes[index];
    probe.clear(NetworkProbeState::Error);
    probe.dto.reason = Some(reason.to_string());
    state.sequence = state.sequence.saturating_add(1);
    true
}

fn run_probe(shared: &SharedSession, index: usize) {
    let (adapter, target, series_id, known_endpoints) = {
        let Ok(state) = shared.state.lock() else {
            return;
        };
        let probe = &state.probes[index];
        let (Some(adapter_id), Some(target)) = (&probe.adapter_id, probe.target) else {
            return;
        };
        let Some(adapter) = state
            .adapters
            .adapters
            .iter()
            .find(|item| item.id == *adapter_id)
            .cloned()
        else {
            drop(state);
            if let Ok(mut state) = shared.state.lock() {
                set_probe_error(
                    &mut state,
                    index,
                    "The selected adapter is no longer available.",
                );
            }
            return;
        };
        (
            adapter,
            target,
            probe.series_id,
            state.endpoints.observed_remote_addresses(),
        )
    };
    if index == 1 && known_endpoints.contains(&target) {
        if let Ok(mut state) = shared.state.lock()
            && state.probes[index].series_id == series_id
        {
            set_probe_error(
                &mut state,
                index,
                "This address is now an observed Sky endpoint and cannot be probed.",
            );
        }
        return;
    }
    let route = match network::route_to(&adapter, target) {
        Ok(route) if route.interface_id == adapter.id => route,
        Ok(_) => {
            if let Ok(mut state) = shared.state.lock()
                && state.probes[index].series_id == series_id
            {
                set_probe_error(
                    &mut state,
                    index,
                    "The current route does not use the selected adapter.",
                );
            }
            return;
        }
        Err(reason) => {
            if let Ok(mut state) = shared.state.lock()
                && state.probes[index].series_id == series_id
            {
                set_probe_error(&mut state, index, &reason);
            }
            return;
        }
    };
    let previous_route = shared
        .state
        .lock()
        .ok()
        .and_then(|state| state.probes[index].route.clone());
    if previous_route
        .as_ref()
        .is_some_and(|previous| previous != &route)
        && let Ok(mut state) = shared.state.lock()
        && state.probes[index].series_id == series_id
    {
        state.probes[index].samples.clear();
        state.probes[index].dto = empty_probe();
        state.probes[index].dto.state = NetworkProbeState::Running;
        state.probes[index].dto.target_address = Some(target.display());
    }
    if let Ok(mut state) = shared.state.lock()
        && state.probes[index].series_id == series_id
    {
        state.probes[index].route = Some(route.clone());
        state.probes[index].dto.source_address = Some(route.source.display());
        state.probes[index].dto.route_gateway_address = route.gateway.map(NetworkAddress::display);
    }
    let probe_started = Instant::now();
    let awake_before = match network::awake_time_100ns() {
        Ok(value) => value,
        Err(reason) => {
            finish_worker_with_error(shared, reason);
            return;
        }
    };
    let outcome = network::probe_icmp(&route, MAX_PROBE_TIMEOUT_MS);
    let probe_elapsed = probe_started.elapsed();
    let awake_after = match network::awake_time_100ns() {
        Ok(value) => value,
        Err(reason) => {
            finish_worker_with_error(shared, reason);
            return;
        }
    };
    let awake_elapsed = duration_from_100ns(awake_after.saturating_sub(awake_before));
    if sleep_or_resume_detected(probe_elapsed, awake_elapsed) {
        if let Ok(mut state) = shared.state.lock() {
            finish_worker_after_suspend(&mut state);
        }
        return;
    }
    let captured_at_ms = unix_time_ms();
    let Ok(mut state) = shared.state.lock() else {
        return;
    };
    if state.canceled || state.probes[index].series_id != series_id {
        return;
    }
    let elapsed_ms = u64::try_from(state.session_started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let record = ProbeRecord {
        elapsed_ms,
        captured_at_ms,
        outcome: outcome.kind,
        round_trip_ms: outcome.round_trip_ms,
    };
    let probe = &mut state.probes[index];
    probe.samples.push_back(record);
    while probe.samples.len() > MAX_PROBE_SAMPLES_PER_TARGET {
        probe.samples.pop_front();
    }
    while probe
        .samples
        .front()
        .is_some_and(|sample| elapsed_ms.saturating_sub(sample.elapsed_ms) > 60_000)
    {
        probe.samples.pop_front();
    }
    probe.dto.reason = outcome.reason.map(|reason| truncate_reason(reason, 256));
    let stats = network::probe_statistics(
        &probe.samples.iter().copied().collect::<Vec<_>>(),
        elapsed_ms,
    );
    apply_probe_statistics(probe, stats, elapsed_ms);
    probe.next_probe_at = Instant::now() + PROBE_INTERVAL;
    state.last_observation = Instant::now();
    state.sequence = state.sequence.saturating_add(1);
}

fn duration_from_100ns(ticks: u64) -> Duration {
    Duration::from_nanos(ticks.saturating_mul(100))
}

fn sleep_or_resume_detected(monotonic_elapsed: Duration, awake_elapsed: Duration) -> bool {
    monotonic_elapsed.saturating_sub(awake_elapsed) > SUSPEND_TOLERANCE
}

fn finish_worker_after_suspend(state: &mut SessionState) {
    state.canceled = true;
    state.finished = true;
    state.snapshot.status = NetworkCollectionStatus::Stopped;
    state.snapshot.adapter_reason =
        Some("Network inspection stopped after Windows resumed from a suspended interval.".into());
    state.probes[0].clear(NetworkProbeState::Stopped);
    state.probes[1].clear(NetworkProbeState::Stopped);
}

fn finish_worker_with_error(shared: &SharedSession, reason: String) {
    if let Ok(mut state) = shared.state.lock() {
        if state.canceled {
            return;
        }
        state.finished = true;
        state.canceled = true;
        state.snapshot.status = NetworkCollectionStatus::Error;
        state.snapshot.adapter_reason = Some(truncate_reason(reason, 256));
        state.probes[0].clear(NetworkProbeState::Error);
        state.probes[1].clear(NetworkProbeState::Error);
    }
}

fn apply_probe_statistics(probe: &mut ProbeRuntime, stats: ProbeStatistics, now_elapsed_ms: u64) {
    probe.dto.successful_count = stats.successful_count as u32;
    probe.dto.eligible_attempt_count = stats.eligible_attempt_count as u32;
    probe.dto.timeout_count = stats.timeout_count as u32;
    probe.dto.unreachable_count = stats.unreachable_count as u32;
    probe.dto.error_count = stats.error_count as u32;
    probe.dto.canceled_count = stats.canceled_count as u32;
    probe.dto.latest_success_ms = stats.latest_success_ms;
    probe.dto.latest_success_at_ms = stats.latest_success_at_ms;
    probe.dto.p50_ms = stats.p50_ms;
    probe.dto.p95_ms = stats.p95_ms;
    probe.dto.p95_minus_p50_ms = stats.p95_minus_p50_ms;
    probe.dto.timeout_rate_percent = stats.timeout_rate_percent;
    probe.dto.samples = probe
        .samples
        .iter()
        .filter(|sample| now_elapsed_ms.saturating_sub(sample.elapsed_ms) <= 60_000)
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
        .collect();
}

fn validate_action(state: &SessionState, action: &NetworkProbeAction) -> Result<(), String> {
    match action {
        NetworkProbeAction::StartGateway {
            adapter_id,
            target_address,
        } => {
            validate_adapter_id(adapter_id)?;
            if target_address.len() > 45 {
                return Err("Gateway address is too long.".into());
            }
            let adapter = state
                .adapters
                .adapters
                .iter()
                .find(|item| &item.id == adapter_id)
                .ok_or_else(|| "Select an available adapter.".to_string())?;
            let target = parse_network_address(target_address)
                .map_err(|_| "Select a valid gateway address.".to_string())?;
            if !adapter.gateways.contains(&target) {
                return Err("Select a gateway observed on the chosen adapter.".into());
            }
        }
        NetworkProbeAction::StartExternal {
            adapter_id,
            target_address,
            authorized,
        } => {
            validate_adapter_id(adapter_id)?;
            if !authorized {
                return Err("Confirm that you are authorized to probe this address.".into());
            }
            let adapter = state
                .adapters
                .adapters
                .iter()
                .find(|item| &item.id == adapter_id)
                .ok_or_else(|| "Select an available adapter.".to_string())?;
            let target = network::validate_probe_target(target_address, adapter)?;
            if state
                .endpoints
                .observed_remote_addresses()
                .contains(&NetworkAddress::new(target))
            {
                return Err(
                    "Observed Sky endpoints cannot be used as external diagnostic targets.".into(),
                );
            }
        }
        NetworkProbeAction::StopGateway | NetworkProbeAction::StopExternal => {}
    }
    Ok(())
}

fn validate_adapter_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > MAX_ADAPTER_ID_LENGTH || !id.starts_with("luid-") {
        return Err("The adapter identifier is invalid.".into());
    }
    Ok(())
}

fn validate_session_id(id: &str) -> Result<(), String> {
    if id.len() != 32 || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("invalid_params: session_id is invalid".into());
    }
    Ok(())
}

pub(super) fn validate_snapshot_request_value(value: &serde_json::Value) -> Result<(), String> {
    validate_exact_fields(value, &["sessionId"], &["action"])?;
    let Some(action) = value.get("action") else {
        return Ok(());
    };
    let kind = action
        .get("kind")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "invalid_params: network action requires a kind".to_string())?;
    let (required, optional) = match kind {
        "start_gateway" => (&["kind", "adapterId", "targetAddress"][..], &[][..]),
        "stop_gateway" | "stop_external" => (&["kind"][..], &[][..]),
        "start_external" => (
            &["kind", "adapterId", "targetAddress", "authorized"][..],
            &[][..],
        ),
        _ => return Err("invalid_params: unknown Network Inspector action".into()),
    };
    validate_exact_fields(action, required, optional)
}

pub(super) fn validate_stop_request_value(value: &serde_json::Value) -> Result<(), String> {
    validate_exact_fields(value, &["sessionId"], &[])
}

fn validate_exact_fields(
    value: &serde_json::Value,
    required: &[&str],
    optional: &[&str],
) -> Result<(), String> {
    let object = value
        .as_object()
        .ok_or_else(|| "invalid_params: request must be a JSON object".to_string())?;
    if required.iter().any(|key| !object.contains_key(*key))
        || object
            .keys()
            .any(|key| !required.contains(&key.as_str()) && !optional.contains(&key.as_str()))
    {
        return Err("invalid_params: request contains missing or unknown fields".into());
    }
    Ok(())
}

fn parse_network_address(value: &str) -> Result<NetworkAddress, String> {
    if let Some((address, scope)) = value.rsplit_once('%') {
        if scope.is_empty() || scope.len() > 10 {
            return Err("invalid IPv6 scope".into());
        }
        let ip = address
            .parse::<IpAddr>()
            .map_err(|error| error.to_string())?;
        if !ip.is_ipv6() {
            return Err("scope is only valid on IPv6".into());
        }
        let scope_id = scope.parse::<u32>().map_err(|error| error.to_string())?;
        Ok(NetworkAddress { ip, scope_id })
    } else {
        Ok(NetworkAddress::new(
            value.parse::<IpAddr>().map_err(|error| error.to_string())?,
        ))
    }
}

fn adapter_identity_changed(previous: &AdapterSnapshot, current: &AdapterSnapshot) -> bool {
    previous
        .adapters
        .iter()
        .map(|adapter| (&adapter.id, &adapter.addresses, &adapter.gateways))
        .ne(current
            .adapters
            .iter()
            .map(|adapter| (&adapter.id, &adapter.addresses, &adapter.gateways)))
}

fn process_identity_changed(previous: &EndpointSnapshot, current: &EndpointSnapshot) -> bool {
    previous.processes != current.processes
}

fn update_adapter_dto(state: &mut SessionState) {
    state.snapshot.adapter_status = map_collection_status(state.adapters.status);
    state.snapshot.adapter_reason = state
        .adapters
        .reason
        .as_deref()
        .map(|reason| truncate_reason(reason.to_string(), 256));
    state.snapshot.adapters_truncated = state.adapters.truncated;
    state.snapshot.adapters = state.adapters.adapters.iter().map(adapter_dto).collect();
    if state.adapters.status != CollectionStatus::Available {
        state.snapshot.status = map_collection_status(state.adapters.status);
    } else if state.snapshot.status != NetworkCollectionStatus::Stopped {
        state.snapshot.status = NetworkCollectionStatus::Available;
    }
}

fn update_endpoint_dto(state: &mut SessionState) {
    state.snapshot.endpoint_status = map_endpoint_status(state.endpoints.status);
    state.snapshot.endpoint_reason = state
        .endpoints
        .reason
        .as_deref()
        .map(|reason| truncate_reason(reason.to_string(), 256));
    state.snapshot.endpoints_truncated = state.endpoints.truncated;
    state.snapshot.sky_processes = state
        .endpoints
        .processes
        .iter()
        .map(|process| NetworkProcessDto {
            pid: process.pid,
            executable_name: process.executable_name.clone(),
        })
        .collect();
    state.snapshot.tcp_connections = state
        .endpoints
        .tcp
        .iter()
        .map(|connection| NetworkTcpDto {
            process_pid: connection.process.pid,
            local_address: connection.local_address.display(),
            local_port: connection.local_port,
            remote_address: connection.remote_address.map(NetworkAddress::display),
            remote_port: connection.remote_port,
            state: format!("{:?}", connection.state),
        })
        .collect();
    state.snapshot.udp_local_bindings = state
        .endpoints
        .udp
        .iter()
        .map(|binding| NetworkUdpDto {
            process_pid: binding.process.pid,
            local_address: binding.local_address.display(),
            local_port: binding.local_port,
        })
        .collect();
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
    }
}

fn map_collection_status(status: CollectionStatus) -> NetworkCollectionStatus {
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

fn empty_snapshot(
    id: &str,
    generation: u64,
    status: NetworkCollectionStatus,
) -> NetworkSnapshotDto {
    NetworkSnapshotDto {
        session_id: id.to_string(),
        generation,
        sequence: 0,
        captured_at_ms: unix_time_ms(),
        sample_age_ms: 0,
        status,
        adapter_status: NetworkCollectionStatus::Idle,
        adapter_reason: None,
        adapters_truncated: false,
        adapters: Vec::new(),
        endpoint_status: NetworkEndpointStatus::NotObserved,
        endpoint_reason: None,
        endpoints_truncated: false,
        sky_processes: Vec::new(),
        tcp_connections: Vec::new(),
        udp_local_bindings: Vec::new(),
        gateway_probe: empty_probe(),
        external_probe: empty_probe(),
    }
}

fn empty_probe() -> NetworkProbeDto {
    NetworkProbeDto {
        state: NetworkProbeState::Idle,
        target_address: None,
        source_address: None,
        route_gateway_address: None,
        reason: None,
        successful_count: 0,
        eligible_attempt_count: 0,
        timeout_count: 0,
        unreachable_count: 0,
        error_count: 0,
        canceled_count: 0,
        latest_success_ms: None,
        latest_success_at_ms: None,
        p50_ms: None,
        p95_ms: None,
        p95_minus_p50_ms: None,
        timeout_rate_percent: None,
        samples: Vec::new(),
    }
}

fn empty_adapters() -> AdapterSnapshot {
    AdapterSnapshot {
        status: CollectionStatus::Unavailable,
        adapters: Vec::new(),
        truncated: false,
        reason: None,
    }
}

fn empty_endpoints() -> EndpointSnapshot {
    EndpointSnapshot {
        status: EndpointStatus::NotObserved,
        processes: Vec::new(),
        tcp: Vec::new(),
        udp: Vec::new(),
        truncated: false,
        reason: None,
    }
}

fn refresh_snapshot_time(state: &mut SessionState, now: Instant) {
    state.snapshot.sequence = state.sequence;
    state.snapshot.captured_at_ms = unix_time_ms();
    state.snapshot.sample_age_ms =
        u64::try_from(now.duration_since(state.last_observation).as_millis()).unwrap_or(u64::MAX);
}

fn unix_time_ms() -> u64 {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    )
    .unwrap_or(u64::MAX)
}

fn truncate_reason(reason: String, max: usize) -> String {
    reason.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_identifiers_are_bounded_and_hex_only() {
        assert!(validate_session_id("0123456789abcdef0123456789abcdef").is_ok());
        assert!(validate_session_id("not-a-session").is_err());
        assert!(validate_adapter_id("luid-0000000000000001").is_ok());
        assert!(validate_adapter_id("arbitrary").is_err());
    }

    #[test]
    fn suspended_time_invalidates_the_session_without_counting_as_network_loss() {
        assert!(!sleep_or_resume_detected(
            Duration::from_secs(4),
            Duration::from_secs(4)
        ));
        assert!(!sleep_or_resume_detected(
            Duration::from_millis(2_500),
            Duration::from_millis(500)
        ));
        assert!(sleep_or_resume_detected(
            Duration::from_secs(5),
            Duration::from_secs(2)
        ));
    }

    #[test]
    fn ipc_shapes_reject_unknown_fields_and_unknown_actions() {
        assert!(
            validate_snapshot_request_value(&serde_json::json!({
                "sessionId": "0123456789abcdef0123456789abcdef",
                "action": {
                    "kind": "start_external",
                    "adapterId": "luid-0000000000000001",
                    "targetAddress": "198.51.100.1",
                    "authorized": true
                }
            }))
            .is_ok()
        );
        assert!(
            validate_snapshot_request_value(&serde_json::json!({
                "sessionId": "0123456789abcdef0123456789abcdef",
                "extra": true
            }))
            .is_err()
        );
        assert!(
            validate_snapshot_request_value(&serde_json::json!({
                "sessionId": "0123456789abcdef0123456789abcdef",
                "action": { "kind": "start_gateway", "adapter_id": "luid-1" }
            }))
            .is_err()
        );
        assert!(
            validate_stop_request_value(&serde_json::json!({
                "sessionId": "0123456789abcdef0123456789abcdef",
                "session_id": "second-field"
            }))
            .is_err()
        );
    }

    #[test]
    fn probe_statistics_are_only_eligible_for_reply_and_timeout() {
        let samples = [
            ProbeRecord {
                elapsed_ms: 0,
                captured_at_ms: 1,
                outcome: ProbeOutcomeKind::Reply,
                round_trip_ms: Some(10.0),
            },
            ProbeRecord {
                elapsed_ms: 1,
                captured_at_ms: 2,
                outcome: ProbeOutcomeKind::Timeout,
                round_trip_ms: None,
            },
            ProbeRecord {
                elapsed_ms: 2,
                captured_at_ms: 3,
                outcome: ProbeOutcomeKind::Error,
                round_trip_ms: None,
            },
        ];
        let stats = network::probe_statistics(&samples, 2);
        assert_eq!(stats.successful_count, 1);
        assert_eq!(stats.timeout_count, 1);
        assert_eq!(stats.error_count, 1);
        assert_eq!(stats.eligible_attempt_count, 2);
        assert_eq!(stats.timeout_rate_percent, None);
    }

    #[test]
    fn lifecycle_start_is_deliberate_duplicate_rejected_and_stop_idempotent() {
        let service = NetworkInspectorService::new();
        let started = service.start().unwrap();
        assert_eq!(started.snapshot.status, NetworkCollectionStatus::Collecting);
        assert!(service.start().is_err());
        let stopped = service.stop(&started.session_id).unwrap();
        assert!(stopped.stopped);
        assert!(service.stop(&started.session_id).unwrap().stopped);
        assert!(service.snapshot(&started.session_id, None).is_err());
    }
}
