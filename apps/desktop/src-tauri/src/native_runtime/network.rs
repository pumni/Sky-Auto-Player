use super::opaque_native_id;
use crate::app_state::{ActivityCoordinator, NetworkInspectorActivityLease};
use crate::commands::{
    NetworkCollectionStatus, NetworkProbeAction, NetworkProbeState, NetworkSnapshotDto,
    NetworkStartDto, NetworkStopDto,
};
#[cfg(test)]
use sky_native_adapters::network::ProbeOutcomeKind;
use sky_native_adapters::network::{
    self, AdapterSnapshot, CollectionStatus, EndpointRoute, EndpointRouteStatus, EndpointSnapshot,
    EndpointStatus, InterfaceStatus, MAX_ENDPOINT_ROUTE_LOOKUPS_PER_CYCLE, MAX_ENDPOINTS,
    MAX_PROBE_SAMPLES_PER_TARGET, MAX_PROBE_TIMEOUT_MS, NetworkAdapter, NetworkAddress,
    ProbeOutcome, ProbeRecord, Route, TcpConnection, TcpState,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::net::IpAddr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

mod projection;
use projection::{map_collection_status, project_snapshot};

const ADAPTER_INTERVAL: Duration = Duration::from_secs(5);
const ENDPOINT_INTERVAL: Duration = Duration::from_secs(2);
const PROBE_INTERVAL: Duration = Duration::from_secs(2);
const ADAPTER_STALE_AFTER: Duration = Duration::from_secs(15);
const ENDPOINT_STALE_AFTER: Duration = Duration::from_secs(6);
const ENDPOINT_ROUTE_CACHE_TTL: Duration = Duration::from_secs(5);
const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(10);
const SUSPEND_TOLERANCE: Duration = Duration::from_secs(2);
const MAX_ADAPTER_ID_LENGTH: usize = 32;

pub(super) struct NetworkInspectorService {
    state: Mutex<ServiceState>,
    lifecycle_changed: Condvar,
    next_generation: AtomicU64,
    activity: ActivityCoordinator,
    backend: Arc<dyn NetworkBackend>,
}

trait NetworkBackend: Send + Sync {
    fn now(&self) -> Instant;
    fn wall_now(&self) -> SystemTime;
    fn awake_time_100ns(&self) -> Result<u64, String>;
    fn collect_adapters(&self) -> AdapterSnapshot;
    fn collect_endpoints(&self) -> EndpointSnapshot;
    fn route_to_destination(
        &self,
        adapters: &AdapterSnapshot,
        source: NetworkAddress,
        destination: NetworkAddress,
    ) -> EndpointRoute {
        let _ = (adapters, source, destination);
        EndpointRoute::unavailable("Route lookup is unavailable in this backend.")
    }
    fn route_to(&self, adapter: &NetworkAdapter, target: NetworkAddress) -> Result<Route, String>;
    fn probe_icmp(&self, route: &Route, timeout_ms: u32) -> ProbeOutcome;

    fn probe_interval(&self) -> Duration {
        PROBE_INTERVAL
    }
}

struct SystemNetworkBackend;

impl NetworkBackend for SystemNetworkBackend {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn wall_now(&self) -> SystemTime {
        SystemTime::now()
    }

    fn awake_time_100ns(&self) -> Result<u64, String> {
        network::awake_time_100ns()
    }

    fn collect_adapters(&self) -> AdapterSnapshot {
        network::collect_adapters()
    }

    fn collect_endpoints(&self) -> EndpointSnapshot {
        network::collect_sky_endpoints()
    }

    fn route_to_destination(
        &self,
        adapters: &AdapterSnapshot,
        source: NetworkAddress,
        destination: NetworkAddress,
    ) -> EndpointRoute {
        network::route_to_destination(adapters, source, destination)
    }

    fn route_to(&self, adapter: &NetworkAdapter, target: NetworkAddress) -> Result<Route, String> {
        network::route_to(adapter, target)
    }

    fn probe_icmp(&self, route: &Route, timeout_ms: u32) -> ProbeOutcome {
        network::probe_icmp(route, timeout_ms)
    }
}

#[derive(Default)]
struct ServiceState {
    active: Option<OwnedSession>,
    retiring: Option<String>,
    last_stopped_id: Option<String>,
    closed: bool,
}

struct OwnedSession {
    id: String,
    generation: u64,
    shared: Arc<SharedSession>,
    worker: Option<thread::JoinHandle<()>>,
    _activity: NetworkInspectorActivityLease,
}

struct SharedSession {
    state: Mutex<SessionState>,
    wake: Condvar,
    probe_gate: Mutex<()>,
}

struct SessionState {
    status: NetworkCollectionStatus,
    terminal_reason: Option<String>,
    adapters: AdapterSnapshot,
    endpoints: EndpointSnapshot,
    endpoint_routes: Vec<EndpointRouteObservation>,
    probe: ProbeRuntime,
    pending_actions: VecDeque<QueuedProbeAction>,
    adapter_observed_at: Option<Instant>,
    endpoint_observed_at: Option<Instant>,
    heartbeat_at: Instant,
    session_started: Instant,
    canceled: bool,
    finished: bool,
    sequence: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct TcpEndpointKey {
    process_pid: u32,
    process_incarnation: u64,
    local_address: NetworkAddress,
    local_port: u16,
    remote_address: Option<NetworkAddress>,
    remote_port: Option<u16>,
    state: TcpState,
}

impl From<&TcpConnection> for TcpEndpointKey {
    fn from(connection: &TcpConnection) -> Self {
        Self {
            process_pid: connection.process.pid,
            process_incarnation: connection.process.creation_time_filetime,
            local_address: connection.local_address,
            local_port: connection.local_port,
            remote_address: connection.remote_address,
            remote_port: connection.remote_port,
            state: connection.state,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct AdapterRouteIdentity {
    id: String,
    name: String,
    ipv4_index: u32,
    ipv6_index: u32,
    status: InterfaceStatus,
    addresses: Vec<NetworkAddress>,
    gateways: Vec<NetworkAddress>,
    default_gateways: Vec<NetworkAddress>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct AdapterRouteSetIdentity {
    snapshot_status: CollectionStatus,
    truncated: bool,
    adapters: Vec<AdapterRouteIdentity>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CachedEndpointRoute {
    observed_at: Instant,
    context: EndpointRoute,
}

#[derive(Default)]
struct EndpointRouteCache {
    adapter_identity: Option<AdapterRouteSetIdentity>,
    entries: HashMap<TcpEndpointKey, CachedEndpointRoute>,
    next_start_index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct RouteQueryKey {
    source: NetworkAddress,
    destination: NetworkAddress,
}

#[derive(Clone, Debug)]
struct EndpointRouteObservation {
    endpoint: TcpEndpointKey,
    observed_at: Option<Instant>,
    context: EndpointRoute,
}

struct ProbeRuntime {
    state: NetworkProbeState,
    reason: Option<String>,
    adapter_id: Option<String>,
    peer: Option<ProbePeer>,
    target: Option<NetworkAddress>,
    route: Option<Route>,
    samples: VecDeque<ProbeRecord>,
    next_probe_at: Instant,
    series_id: u64,
    action_generation: u64,
    pending_action: Option<ProbeActionIntent>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ProbePeer {
    source_address: NetworkAddress,
    remote_address: NetworkAddress,
    remote_port: u16,
}

struct QueuedProbeAction {
    generation: u64,
    intent: ProbeActionIntent,
    action: NetworkProbeAction,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProbeActionIntent {
    Start,
    Stop,
}

impl NetworkInspectorService {
    pub(super) fn new(activity: ActivityCoordinator) -> Self {
        Self::with_backend(activity, Arc::new(SystemNetworkBackend))
    }

    fn with_backend(activity: ActivityCoordinator, backend: Arc<dyn NetworkBackend>) -> Self {
        Self {
            state: Mutex::new(ServiceState::default()),
            lifecycle_changed: Condvar::new(),
            next_generation: AtomicU64::new(1),
            activity,
            backend,
        }
    }

    pub(super) fn start(&self) -> Result<NetworkStartDto, String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "Network Inspector lifecycle lock poisoned".to_string())?;
        loop {
            if state.closed {
                return Err("Network Inspector service is shut down.".into());
            }
            if state.retiring.is_some() {
                state = self
                    .lifecycle_changed
                    .wait(state)
                    .map_err(|_| "Network Inspector lifecycle lock poisoned".to_string())?;
                continue;
            }
            let expired = state.active.as_ref().is_some_and(|active| {
                active
                    .shared
                    .state
                    .lock()
                    .map(|data| {
                        data.finished
                            || data.canceled
                            || self.backend.now().duration_since(data.heartbeat_at)
                                > HEARTBEAT_TIMEOUT
                    })
                    .unwrap_or(true)
            });
            if !expired {
                break;
            }
            let retiring = state.active.take().expect("expired session exists");
            state.retiring = Some(retiring.id.clone());
            drop(state);
            self.retire_owned(retiring);
            state = self
                .state
                .lock()
                .map_err(|_| "Network Inspector lifecycle lock poisoned".to_string())?;
        }
        if state.active.is_some() {
            return Err("A Network Inspector session is already active.".into());
        }
        let id = opaque_native_id()?;
        let generation = self.next_generation.fetch_add(1, Ordering::Relaxed);
        let now = self.backend.now();
        let activity = self
            .activity
            .reserve_network_inspector(id.clone())
            .map_err(|error| error.to_string())?;
        let shared = Arc::new(SharedSession {
            state: Mutex::new(SessionState {
                status: NetworkCollectionStatus::Collecting,
                terminal_reason: None,
                adapters: empty_adapters(),
                endpoints: empty_endpoints(),
                endpoint_routes: Vec::new(),
                probe: ProbeRuntime::new(now),
                pending_actions: VecDeque::new(),
                adapter_observed_at: None,
                endpoint_observed_at: None,
                heartbeat_at: now,
                session_started: now,
                canceled: false,
                finished: false,
                sequence: 0,
            }),
            wake: Condvar::new(),
            probe_gate: Mutex::new(()),
        });
        let initial_snapshot = {
            let initial_state = shared
                .state
                .lock()
                .map_err(|_| "Network Inspector snapshot lock poisoned".to_string())?;
            project_snapshot(&initial_state, &id, generation, now, now)
        };
        let worker_shared = Arc::clone(&shared);
        let worker_backend = Arc::clone(&self.backend);
        let panic_shared = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("network-inspector".into())
            .spawn(move || {
                if catch_unwind(AssertUnwindSafe(|| {
                    inspector_worker(worker_shared, worker_backend)
                }))
                .is_err()
                    && let Ok(mut state) = panic_shared.state.lock()
                {
                    state.status = NetworkCollectionStatus::Error;
                    state.terminal_reason =
                        Some("The local network observer stopped unexpectedly.".into());
                    state.probe.clear(NetworkProbeState::Error);
                    state.finished = true;
                    state.sequence = state.sequence.saturating_add(1);
                }
            })
            .map_err(|error| format!("Could not start Network Inspector worker: {error}"))?;
        state.active = Some(OwnedSession {
            id: id.clone(),
            generation,
            shared: Arc::clone(&shared),
            worker: Some(worker),
            _activity: activity,
        });
        Ok(NetworkStartDto {
            snapshot: initial_snapshot,
            session_id: id,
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
        if session.finished && session.terminal_reason.is_some() {
            if action.is_some() {
                return Err(
                    "Network Inspector session has finished; start a new inspection.".into(),
                );
            }
            return Ok(project_snapshot(
                &session,
                &active.id,
                active.generation,
                session.session_started,
                self.backend.now(),
            ));
        }
        if session.finished || session.canceled {
            return Err("Network Inspector session is stopped or expired.".into());
        }
        let now = self.backend.now();
        if now.duration_since(session.heartbeat_at) > HEARTBEAT_TIMEOUT {
            session.canceled = true;
            session.finished = true;
            session.status = NetworkCollectionStatus::Stopped;
            session.terminal_reason =
                Some("Network inspection expired after its heartbeat timed out.".into());
            session.probe.clear(NetworkProbeState::Stopped);
            session.sequence = session.sequence.saturating_add(1);
            active.shared.wake.notify_all();
            return Ok(project_snapshot(
                &session,
                &active.id,
                active.generation,
                session.session_started,
                now,
            ));
        }
        session.heartbeat_at = now;
        if let Some(action) = action {
            validate_action(&session, &action, now)?;
            if queue_action(&mut session, action)? {
                active.shared.wake.notify_all();
            }
        }
        active.shared.wake.notify_all();
        Ok(project_snapshot(
            &session,
            &active.id,
            active.generation,
            session.session_started,
            now,
        ))
    }

    pub(super) fn stop(&self, session_id: &str) -> Result<NetworkStopDto, String> {
        validate_session_id(session_id)?;
        self.retire_session(Some(session_id), false)?;
        Ok(NetworkStopDto {
            session_id: session_id.to_owned(),
            stopped: true,
        })
    }

    pub(super) fn shutdown(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.closed = true;
            self.lifecycle_changed.notify_all();
        }
        let _ = self.retire_session(None, true);
    }

    /// Stop and join the current observer while keeping the service available
    /// for later sessions. Physical playback and update handoff use this drain.
    pub(super) fn drain(&self) -> Result<(), String> {
        self.retire_session(None, false).map(|_| ())
    }

    fn retire_session(&self, expected_id: Option<&str>, allow_closed: bool) -> Result<(), String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "Network Inspector lifecycle lock poisoned".to_string())?;
        loop {
            if expected_id
                .is_some_and(|expected| state.last_stopped_id.as_deref() == Some(expected))
            {
                return Ok(());
            }
            if state.closed && !allow_closed {
                return Err("Network Inspector service is shut down.".into());
            }
            if let Some(active) = state.active.as_ref() {
                if expected_id.is_some_and(|expected| expected != active.id) {
                    return Err(
                        "Network Inspector session is stale; it cannot stop its successor.".into(),
                    );
                }
                let retiring = state.active.take().expect("active session exists");
                state.retiring = Some(retiring.id.clone());
                drop(state);
                self.retire_owned(retiring);
                state = self
                    .state
                    .lock()
                    .map_err(|_| "Network Inspector lifecycle lock poisoned".to_string())?;
                continue;
            }
            if let Some(retiring_id) = state.retiring.as_deref() {
                if expected_id.is_some_and(|expected| {
                    expected != retiring_id && state.last_stopped_id.as_deref() != Some(expected)
                }) {
                    return Err(
                        "Network Inspector session is stale; it cannot stop its successor.".into(),
                    );
                }
                state = self
                    .lifecycle_changed
                    .wait(state)
                    .map_err(|_| "Network Inspector lifecycle lock poisoned".to_string())?;
                continue;
            }
            if let Some(expected) = expected_id
                && state.last_stopped_id.as_deref() != Some(expected)
            {
                return Err("Network Inspector session is stale or unknown.".into());
            }
            return Ok(());
        }
    }

    fn retire_owned(&self, mut session: OwnedSession) {
        {
            let _probe_gate = session
                .shared
                .probe_gate
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Ok(mut data) = session.shared.state.lock() {
                data.canceled = true;
                data.status = NetworkCollectionStatus::Stopped;
                data.terminal_reason = None;
                data.probe.clear(NetworkProbeState::Stopped);
                data.finished = true;
            }
        }
        session.shared.wake.notify_all();
        let join_panicked = session
            .worker
            .take()
            .is_some_and(|worker| worker.join().is_err());
        if join_panicked && let Ok(mut data) = session.shared.state.lock() {
            data.status = NetworkCollectionStatus::Error;
            data.terminal_reason =
                Some("The network observer worker panicked during retirement.".into());
        }
        let mut state = match self.state.lock() {
            Ok(state) => state,
            Err(poisoned) => poisoned.into_inner(),
        };
        state.last_stopped_id = Some(session.id.clone());
        state.retiring = None;
        drop(session);
        self.lifecycle_changed.notify_all();
    }
}

impl Default for NetworkInspectorService {
    fn default() -> Self {
        Self::new(ActivityCoordinator::default())
    }
}

impl ProbeRuntime {
    fn new(now: Instant) -> Self {
        Self {
            state: NetworkProbeState::Idle,
            reason: None,
            adapter_id: None,
            peer: None,
            target: None,
            route: None,
            samples: VecDeque::new(),
            next_probe_at: now,
            series_id: 0,
            action_generation: 0,
            pending_action: None,
        }
    }

    fn reset(&mut self, adapter_id: String, target: NetworkAddress, peer: ProbePeer, now: Instant) {
        self.series_id = self.series_id.wrapping_add(1);
        self.adapter_id = Some(adapter_id);
        self.target = Some(target);
        self.peer = Some(peer);
        self.route = None;
        self.samples.clear();
        self.next_probe_at = now;
        self.state = NetworkProbeState::Running;
        self.reason = None;
        self.pending_action = None;
    }

    fn clear(&mut self, state: NetworkProbeState) {
        self.series_id = self.series_id.wrapping_add(1);
        self.action_generation = self.action_generation.wrapping_add(1);
        self.adapter_id = None;
        self.peer = None;
        self.target = None;
        self.route = None;
        self.samples.clear();
        self.state = state;
        self.reason = None;
        self.pending_action = None;
    }

    fn stop_with_reason(&mut self, reason: &str) {
        self.series_id = self.series_id.wrapping_add(1);
        self.action_generation = self.action_generation.wrapping_add(1);
        self.route = None;
        self.peer = None;
        self.samples.clear();
        self.state = NetworkProbeState::Stopped;
        self.reason = Some(reason.to_owned());
        self.pending_action = None;
    }
}

fn observe_endpoint_routes(
    endpoints: &EndpointSnapshot,
    adapters: &AdapterSnapshot,
    cache: &mut EndpointRouteCache,
    backend: &dyn NetworkBackend,
    now: Instant,
    mut should_continue: impl FnMut() -> bool,
) -> Option<Vec<EndpointRouteObservation>> {
    observe_endpoint_routes_with(
        endpoints,
        adapters,
        cache,
        now,
        |source, destination| {
            let context = backend.route_to_destination(adapters, source, destination);
            CachedEndpointRoute {
                observed_at: backend.now(),
                context,
            }
        },
        &mut should_continue,
    )
}

fn observe_endpoint_routes_with(
    endpoints: &EndpointSnapshot,
    adapters: &AdapterSnapshot,
    cache: &mut EndpointRouteCache,
    now: Instant,
    mut lookup: impl FnMut(NetworkAddress, NetworkAddress) -> CachedEndpointRoute,
    mut should_continue: impl FnMut() -> bool,
) -> Option<Vec<EndpointRouteObservation>> {
    if !matches!(
        endpoints.status,
        EndpointStatus::Observed | EndpointStatus::Partial
    ) {
        cache.entries.clear();
        cache.next_start_index = 0;
        cache.adapter_identity = Some(adapter_route_identity(adapters));
        return Some(Vec::new());
    }

    let adapter_identity = adapter_route_identity(adapters);
    if cache.adapter_identity.as_ref() != Some(&adapter_identity) {
        cache.entries.clear();
        cache.next_start_index = 0;
        cache.adapter_identity = Some(adapter_identity);
    }

    let connections = endpoints.tcp.iter().take(MAX_ENDPOINTS).collect::<Vec<_>>();
    let endpoint_keys = connections
        .iter()
        .map(|connection| TcpEndpointKey::from(*connection))
        .collect::<HashSet<_>>();
    cache
        .entries
        .retain(|endpoint, _| endpoint_keys.contains(endpoint));

    if connections.is_empty() {
        cache.next_start_index = 0;
        return Some(Vec::new());
    }

    let mut output = vec![None; connections.len()];
    let mut by_destination = HashMap::<RouteQueryKey, CachedEndpointRoute>::new();
    let mut lookup_count = 0;
    let start_index = cache.next_start_index % connections.len();
    let mut last_queried = None;

    for offset in 0..connections.len() {
        let index = (start_index + offset) % connections.len();
        let connection = connections[index];
        let endpoint = TcpEndpointKey::from(connection);
        let Some(destination) = endpoint.remote_address.filter(|address| {
            endpoint.remote_port.is_some_and(|port| port != 0)
                && !address.ip.is_unspecified()
                && !address.ip.is_multicast()
                && !matches!(address.ip, IpAddr::V4(ip) if ip.is_broadcast())
        }) else {
            output[index] = Some(EndpointRouteObservation {
                endpoint,
                observed_at: None,
                context: route_context(
                    EndpointRouteStatus::NotApplicable,
                    "This TCP row has no usable remote destination.",
                ),
            });
            continue;
        };

        let cached = cache.entries.get(&endpoint).cloned();
        if let Some(cached) = cached.as_ref().filter(|cached| {
            now.saturating_duration_since(cached.observed_at) <= ENDPOINT_ROUTE_CACHE_TTL
        }) {
            output[index] = Some(EndpointRouteObservation {
                endpoint,
                observed_at: Some(cached.observed_at),
                context: cached.context.clone(),
            });
            continue;
        }

        let query = RouteQueryKey {
            source: connection.local_address,
            destination,
        };
        let route = if let Some(route) = by_destination.get(&query) {
            route.clone()
        } else if lookup_count < MAX_ENDPOINT_ROUTE_LOOKUPS_PER_CYCLE {
            if !should_continue() {
                return None;
            }
            lookup_count += 1;
            last_queried = Some(index);
            let mut route = lookup(query.source, query.destination);
            if let Some(reason) = route.context.reason.take() {
                route.context.reason = Some(truncate_reason(reason, 256));
            }
            by_destination.insert(query, route.clone());
            route
        } else {
            if let Some(cached) = cached {
                output[index] = Some(EndpointRouteObservation {
                    endpoint,
                    observed_at: Some(cached.observed_at),
                    context: cached.context,
                });
                continue;
            }
            output[index] = Some(EndpointRouteObservation {
                endpoint,
                observed_at: None,
                context: route_context(
                    EndpointRouteStatus::LookupLimit,
                    "Route lookup limit reached for this endpoint observation; this row is deferred.",
                ),
            });
            continue;
        };

        cache.entries.insert(endpoint.clone(), route.clone());
        output[index] = Some(EndpointRouteObservation {
            endpoint,
            observed_at: Some(route.observed_at),
            context: route.context,
        });
    }

    cache.next_start_index = last_queried
        .map(|index| (index + 1) % connections.len())
        .unwrap_or_else(|| (start_index + 1) % connections.len());
    Some(
        output
            .into_iter()
            .map(|observation| observation.expect("each endpoint receives a route observation"))
            .collect(),
    )
}

fn route_context(status: EndpointRouteStatus, reason: &str) -> EndpointRoute {
    EndpointRoute {
        status,
        interface_id: None,
        interface_name: None,
        interface_index: None,
        source_address: None,
        gateway_address: None,
        reason: Some(reason.to_owned()),
    }
}

fn invalidate_endpoint_routes(routes: &mut [EndpointRouteObservation]) {
    for route in routes {
        route.observed_at = None;
        route.context = route_context(
            EndpointRouteStatus::Invalidated,
            "Route prediction was invalidated after the adapter or default route changed.",
        );
    }
}

fn adapter_route_identity(adapters: &AdapterSnapshot) -> AdapterRouteSetIdentity {
    let mut adapter_identity = adapters
        .adapters
        .iter()
        .map(|adapter| {
            let mut addresses = adapter
                .addresses
                .iter()
                .map(|address| address.address)
                .collect::<Vec<_>>();
            addresses.sort_unstable();
            let mut gateways = adapter.gateways.clone();
            gateways.sort_unstable();
            let mut default_gateways = adapter.default_gateways.clone();
            default_gateways.sort_unstable();
            AdapterRouteIdentity {
                id: adapter.id.clone(),
                name: adapter.name.clone(),
                ipv4_index: adapter.interface_index,
                ipv6_index: adapter.ipv6_interface_index,
                status: adapter.status,
                addresses,
                gateways,
                default_gateways,
            }
        })
        .collect::<Vec<_>>();
    adapter_identity.sort_by(|left, right| left.id.cmp(&right.id));
    AdapterRouteSetIdentity {
        snapshot_status: adapters.status,
        truncated: adapters.truncated,
        adapters: adapter_identity,
    }
}

fn inspector_worker(shared: Arc<SharedSession>, backend: Arc<dyn NetworkBackend>) {
    let mut next_adapter = backend.now();
    let mut next_endpoint = backend.now();
    let mut endpoint_route_cache = EndpointRouteCache::default();
    let mut previous_tick = backend.now();
    let mut previous_wall = backend.wall_now();
    let mut previous_awake = match backend.awake_time_100ns() {
        Ok(value) => value,
        Err(reason) => {
            finish_worker_with_error(&shared, reason);
            return;
        }
    };
    loop {
        let now = backend.now();
        let wall_now = backend.wall_now();
        let monotonic_elapsed = now.saturating_duration_since(previous_tick);
        let wall_elapsed = wall_now.duration_since(previous_wall).unwrap_or_default();
        let current_awake = match backend.awake_time_100ns() {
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
                state.status = NetworkCollectionStatus::Stopped;
                state.terminal_reason =
                    Some("Network inspection expired after its heartbeat timed out.".into());
                state.probe.clear(NetworkProbeState::Stopped);
                state.finished = true;
                state.sequence = state.sequence.saturating_add(1);
                return;
            }
            while let Some(action) = state.pending_actions.pop_front() {
                actions.push_back(action);
            }
        }

        while let Some(action) = actions.pop_front() {
            if !apply_action(&shared, action, backend.now()) {
                continue;
            }
        }

        let now = backend.now();
        if now >= next_adapter {
            let adapters = backend.collect_adapters();
            if let Ok(mut state) = shared.state.lock() {
                if state.canceled {
                    continue;
                }
                if adapter_route_identity(&state.adapters) != adapter_route_identity(&adapters) {
                    invalidate_endpoint_routes(&mut state.endpoint_routes);
                }
                if adapter_identity_changed(&state.adapters, &adapters)
                    && matches!(
                        state.probe.state,
                        NetworkProbeState::Starting
                            | NetworkProbeState::Running
                            | NetworkProbeState::Stopping
                    )
                {
                    state.probe.stop_with_reason(
                        "The observed adapter identity changed. The local test stopped.",
                    );
                }
                state.adapters = adapters;
                state.status = if state.adapters.status == CollectionStatus::Available {
                    NetworkCollectionStatus::Available
                } else {
                    map_collection_status(state.adapters.status)
                };
                state.adapter_observed_at = Some(backend.now());
                state.sequence = state.sequence.saturating_add(1);
                next_adapter = backend.now() + ADAPTER_INTERVAL;
            }
        }
        let now = backend.now();
        if now >= next_endpoint {
            let adapters = shared
                .state
                .lock()
                .map(|state| state.adapters.clone())
                .unwrap_or_else(|_| empty_adapters());
            let endpoints = backend.collect_endpoints();
            if !worker_session_active(&shared, backend.now()) {
                continue;
            }
            let Some(endpoint_routes) = observe_endpoint_routes(
                &endpoints,
                &adapters,
                &mut endpoint_route_cache,
                backend.as_ref(),
                backend.now(),
                || worker_session_active(&shared, backend.now()),
            ) else {
                continue;
            };
            if !worker_session_active(&shared, backend.now()) {
                continue;
            }
            if let Ok(mut state) = shared.state.lock() {
                if state.canceled
                    || backend.now().saturating_duration_since(state.heartbeat_at)
                        > HEARTBEAT_TIMEOUT
                {
                    continue;
                }
                if process_identity_changed(&state.endpoints, &endpoints)
                    && matches!(
                        state.probe.state,
                        NetworkProbeState::Starting
                            | NetworkProbeState::Running
                            | NetworkProbeState::Stopping
                    )
                {
                    state.probe.stop_with_reason(
                        "The observed connection identity changed. The local test stopped.",
                    );
                }
                state.endpoints = endpoints;
                state.endpoint_routes = endpoint_routes;
                state.endpoint_observed_at = Some(backend.now());
                state.sequence = state.sequence.saturating_add(1);
                next_endpoint = backend.now() + ENDPOINT_INTERVAL;
            }
        }

        let probe_due = shared.state.lock().ok().is_some_and(|state| {
            !state.canceled
                && state.probe.state == NetworkProbeState::Running
                && backend.now() >= state.probe.next_probe_at
        });
        if probe_due {
            run_probe(&shared, backend.as_ref());
        }

        if let Ok(state) = shared.state.lock() {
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

fn worker_session_active(shared: &SharedSession, now: Instant) -> bool {
    let Ok(mut state) = shared.state.lock() else {
        return false;
    };
    if state.canceled || state.finished {
        return false;
    }
    if now.saturating_duration_since(state.heartbeat_at) > HEARTBEAT_TIMEOUT {
        state.canceled = true;
        state.status = NetworkCollectionStatus::Stopped;
        state.terminal_reason =
            Some("Network inspection expired after its heartbeat timed out.".into());
        state.probe.clear(NetworkProbeState::Stopped);
        state.finished = true;
        state.sequence = state.sequence.saturating_add(1);
        shared.wake.notify_all();
        return false;
    }
    true
}

fn apply_action(shared: &SharedSession, queued: QueuedProbeAction, now: Instant) -> bool {
    let Ok(mut state) = shared.state.lock() else {
        return false;
    };
    if state.canceled
        || state.probe.action_generation != queued.generation
        || state.probe.pending_action != Some(queued.intent)
    {
        return false;
    }
    state.probe.pending_action = None;
    match queued.action {
        NetworkProbeAction::StartGateway {
            adapter_id,
            target_address,
            source_address,
            remote_address,
            remote_port,
        } => {
            let Some(adapter) = state
                .adapters
                .adapters
                .iter()
                .find(|item| item.id == adapter_id)
            else {
                return set_probe_error(&mut state, "The connection route is no longer available.");
            };
            let (Ok(target), Ok(source), Ok(remote)) = (
                parse_network_address(&target_address),
                parse_network_address(&source_address),
                parse_network_address(&remote_address),
            ) else {
                return set_probe_error(&mut state, "The local connection test target is invalid.");
            };
            if validate_gateway_target(&target, adapter).is_err() {
                return set_probe_error(&mut state, "The local gateway is no longer available.");
            }
            let peer = ProbePeer {
                source_address: source,
                remote_address: remote,
                remote_port,
            };
            if validate_observed_gateway(&state, &adapter_id, target, peer, now).is_err() {
                return set_probe_error(
                    &mut state,
                    "The observed connection or its gateway changed. Start a new local test from the current route.",
                );
            }
            state.probe.reset(adapter_id, target, peer, now);
        }
        NetworkProbeAction::StopGateway => state.probe.clear(NetworkProbeState::Stopped),
    }
    state.sequence = state.sequence.saturating_add(1);
    true
}

fn queue_action(state: &mut SessionState, action: NetworkProbeAction) -> Result<bool, String> {
    let intent = match &action {
        NetworkProbeAction::StartGateway { .. } => ProbeActionIntent::Start,
        NetworkProbeAction::StopGateway => ProbeActionIntent::Stop,
    };
    let start_peer = match &action {
        NetworkProbeAction::StartGateway {
            source_address,
            remote_address,
            remote_port,
            ..
        } => Some(ProbePeer {
            source_address: parse_network_address(source_address)
                .map_err(|_| "The observed source address is invalid.".to_string())?,
            remote_address: parse_network_address(remote_address)
                .map_err(|_| "The observed peer address is invalid.".to_string())?,
            remote_port: *remote_port,
        }),
        NetworkProbeAction::StopGateway => None,
    };
    if let Some(pending) = state.probe.pending_action {
        match (pending, intent) {
            (ProbeActionIntent::Start, ProbeActionIntent::Start)
            | (ProbeActionIntent::Stop, ProbeActionIntent::Stop) => return Ok(false),
            (ProbeActionIntent::Stop, ProbeActionIntent::Start) => {
                return Err(
                    "Wait for the accepted local test stop before starting another test.".into(),
                );
            }
            (ProbeActionIntent::Start, ProbeActionIntent::Stop) => {
                state.pending_actions.clear();
            }
        }
    }
    let probe = &mut state.probe;
    if intent == ProbeActionIntent::Start {
        if matches!(
            probe.state,
            NetworkProbeState::Running | NetworkProbeState::Stopping
        ) {
            return Err("Stop the current local test before starting another test.".into());
        }
    } else if !matches!(
        probe.state,
        NetworkProbeState::Running | NetworkProbeState::Starting | NetworkProbeState::Stopping
    ) {
        return Ok(false);
    }

    probe.action_generation = probe.action_generation.wrapping_add(1);
    probe.pending_action = Some(intent);
    match (&action, intent) {
        (
            NetworkProbeAction::StartGateway {
                adapter_id,
                target_address,
                ..
            },
            ProbeActionIntent::Start,
        ) => {
            probe.series_id = probe.series_id.wrapping_add(1);
            probe.adapter_id = Some(adapter_id.clone());
            probe.target = parse_network_address(target_address).ok();
            probe.peer = start_peer;
            probe.route = None;
            probe.samples.clear();
            probe.state = NetworkProbeState::Starting;
            probe.reason = None;
        }
        (_, ProbeActionIntent::Stop) => {
            probe.series_id = probe.series_id.wrapping_add(1);
            probe.state = NetworkProbeState::Stopping;
            probe.reason = None;
        }
        _ => return Ok(false),
    }
    let generation = probe.action_generation;
    state.pending_actions.push_back(QueuedProbeAction {
        generation,
        intent,
        action,
    });
    state.sequence = state.sequence.saturating_add(1);
    Ok(true)
}

fn set_probe_error(state: &mut SessionState, reason: &str) -> bool {
    let probe = &mut state.probe;
    probe.clear(NetworkProbeState::Error);
    probe.reason = Some(reason.to_string());
    state.sequence = state.sequence.saturating_add(1);
    true
}

fn validate_observed_gateway(
    state: &SessionState,
    adapter_id: &str,
    target: NetworkAddress,
    peer: ProbePeer,
    now: Instant,
) -> Result<(), ()> {
    if target == peer.remote_address {
        return Err(());
    }
    let connection = state
        .endpoints
        .tcp
        .iter()
        .find(|connection| {
            connection.state == TcpState::Established
                && connection.local_address == peer.source_address
                && connection.remote_address == Some(peer.remote_address)
                && connection.remote_port == Some(peer.remote_port)
        })
        .ok_or(())?;
    let endpoint = TcpEndpointKey::from(connection);
    let route = state
        .endpoint_routes
        .iter()
        .find(|route| route.endpoint == endpoint)
        .ok_or(())?;
    if route.context.status != EndpointRouteStatus::Available
        || route.context.interface_id.as_deref() != Some(adapter_id)
        || route.context.source_address != Some(peer.source_address)
        || route.context.gateway_address != Some(target)
        || route.observed_at.is_none_or(|observed| {
            now.saturating_duration_since(observed) > ENDPOINT_ROUTE_CACHE_TTL
        })
    {
        return Err(());
    }
    Ok(())
}

fn run_probe(shared: &SharedSession, backend: &dyn NetworkBackend) {
    let (adapter, target, peer, series_id) = {
        let Ok(state) = shared.state.lock() else {
            return;
        };
        let probe = &state.probe;
        let (Some(adapter_id), Some(target), Some(peer)) =
            (&probe.adapter_id, probe.target, probe.peer)
        else {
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
                set_probe_error(&mut state, "The observed connection route is unavailable.");
            }
            return;
        };
        if validate_observed_gateway(&state, adapter_id, target, peer, backend.now()).is_err() {
            drop(state);
            stop_probe_for_route_change(
                shared,
                "The observed connection or gateway changed. The local test stopped.",
            );
            return;
        }
        (adapter, target, peer, probe.series_id)
    };
    let route = match backend.route_to(&adapter, target) {
        Ok(route) if route.interface_id == adapter.id && route.source == peer.source_address => {
            route
        }
        Ok(_) => {
            if let Ok(mut state) = shared.state.lock() {
                stop_probe_in_state(
                    &mut state,
                    "The local gateway route changed. The local test stopped.",
                );
            }
            return;
        }
        Err(reason) => {
            if let Ok(mut state) = shared.state.lock() {
                set_probe_error(&mut state, &reason);
            }
            return;
        }
    };
    let previous_route = shared
        .state
        .lock()
        .ok()
        .and_then(|state| state.probe.route.clone());
    if previous_route
        .as_ref()
        .is_some_and(|previous| previous != &route)
    {
        stop_probe_for_route_change(
            shared,
            "The operating-system route changed. The local test stopped.",
        );
        return;
    }
    if let Ok(mut state) = shared.state.lock()
        && state.probe.series_id == series_id
    {
        state.probe.route = Some(route.clone());
    }
    let probe_started = backend.now();
    let awake_before = match backend.awake_time_100ns() {
        Ok(value) => value,
        Err(reason) => {
            finish_worker_with_error(shared, reason);
            return;
        }
    };
    if !probe_is_current(shared, series_id, &adapter, target, peer, backend.now()) {
        return;
    }
    let outcome = {
        let _probe_gate = shared
            .probe_gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !probe_is_current(shared, series_id, &adapter, target, peer, backend.now()) {
            return;
        }
        backend.probe_icmp(&route, MAX_PROBE_TIMEOUT_MS)
    };
    let route_changed = !matches!(backend.route_to(&adapter, target), Ok(after) if after == route);
    let probe_finished = backend.now();
    let probe_elapsed = probe_finished.saturating_duration_since(probe_started);
    let awake_after = match backend.awake_time_100ns() {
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
    let Ok(mut state) = shared.state.lock() else {
        return;
    };
    if state.canceled || state.probe.series_id != series_id {
        return;
    }
    if validate_observed_gateway(&state, &adapter.id, target, peer, probe_finished).is_err() {
        stop_probe_in_state(
            &mut state,
            "The observed connection or gateway changed. The local test stopped.",
        );
        return;
    }
    let elapsed_ms = u64::try_from(
        probe_finished
            .saturating_duration_since(state.session_started)
            .as_millis(),
    )
    .unwrap_or(u64::MAX);
    let record = ProbeRecord {
        elapsed_ms,
        outcome: outcome.kind,
        round_trip_ms: outcome.round_trip_ms,
    };
    let probe = &mut state.probe;
    if route_changed {
        probe.stop_with_reason("The operating-system route changed during the local test.");
        state.sequence = state.sequence.saturating_add(1);
        return;
    }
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
    probe.reason = outcome.reason.map(|reason| truncate_reason(reason, 256));
    probe.next_probe_at = probe_finished + backend.probe_interval();
    state.sequence = state.sequence.saturating_add(1);
}

fn stop_probe_for_route_change(shared: &SharedSession, reason: &str) {
    if let Ok(mut state) = shared.state.lock() {
        stop_probe_in_state(&mut state, reason);
    }
}

fn stop_probe_in_state(state: &mut SessionState, reason: &str) {
    state.probe.stop_with_reason(reason);
    state.sequence = state.sequence.saturating_add(1);
}
fn probe_is_current(
    shared: &SharedSession,
    series_id: u64,
    adapter: &NetworkAdapter,
    target: NetworkAddress,
    peer: ProbePeer,
    now: Instant,
) -> bool {
    let Ok(mut state) = shared.state.lock() else {
        return false;
    };
    if now.saturating_duration_since(state.heartbeat_at) > HEARTBEAT_TIMEOUT {
        state.canceled = true;
        state.finished = true;
        state.status = NetworkCollectionStatus::Stopped;
        state.terminal_reason =
            Some("Network inspection expired after its heartbeat timed out.".into());
        state.probe.clear(NetworkProbeState::Stopped);
        state.sequence = state.sequence.saturating_add(1);
        drop(state);
        shared.wake.notify_all();
        return false;
    }
    !state.canceled
        && !state.finished
        && state.probe.series_id == series_id
        && state.probe.state == NetworkProbeState::Running
        && state.probe.target == Some(target)
        && state.probe.adapter_id.as_deref() == Some(adapter.id.as_str())
        && state.probe.peer == Some(peer)
        && validate_observed_gateway(&state, &adapter.id, target, peer, now).is_ok()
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
    state.status = NetworkCollectionStatus::Stopped;
    state.terminal_reason =
        Some("Network inspection stopped after Windows resumed from a suspended interval.".into());
    state.probe.clear(NetworkProbeState::Stopped);
}

fn finish_worker_with_error(shared: &SharedSession, reason: String) {
    if let Ok(mut state) = shared.state.lock() {
        if state.canceled {
            return;
        }
        state.finished = true;
        state.canceled = true;
        state.status = NetworkCollectionStatus::Error;
        state.terminal_reason = Some(truncate_reason(reason, 256));
        state.probe.clear(NetworkProbeState::Error);
        state.sequence = state.sequence.saturating_add(1);
    }
}

fn validate_action(
    state: &SessionState,
    action: &NetworkProbeAction,
    now: Instant,
) -> Result<(), String> {
    match action {
        NetworkProbeAction::StartGateway {
            adapter_id,
            target_address,
            source_address,
            remote_address,
            remote_port,
        } => {
            validate_adapter_id(adapter_id)?;
            if [target_address, source_address, remote_address]
                .iter()
                .any(|address| address.len() > 45)
                || *remote_port == 0
            {
                return Err("The local connection test target is invalid.".into());
            }
            let adapter = state
                .adapters
                .adapters
                .iter()
                .find(|item| &item.id == adapter_id)
                .ok_or_else(|| "The observed connection route is unavailable.".to_string())?;
            let target = parse_network_address(target_address)
                .map_err(|_| "The local gateway address is invalid.".to_string())?;
            let source = parse_network_address(source_address)
                .map_err(|_| "The observed source address is invalid.".to_string())?;
            let remote = parse_network_address(remote_address)
                .map_err(|_| "The observed peer address is invalid.".to_string())?;
            validate_gateway_target(&target, adapter)?;
            validate_observed_gateway(
                state,
                adapter_id,
                target,
                ProbePeer {
                    source_address: source,
                    remote_address: remote,
                    remote_port: *remote_port,
                },
                now,
            )
            .map_err(|()| {
                "The observed connection route changed. Refresh the inspection before starting a local test."
                    .to_string()
            })?;
        }
        NetworkProbeAction::StopGateway => {}
    }
    Ok(())
}
fn validate_adapter_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > MAX_ADAPTER_ID_LENGTH || !id.starts_with("luid-") {
        return Err("The adapter identifier is invalid.".into());
    }
    Ok(())
}

fn validate_gateway_target(
    target: &NetworkAddress,
    adapter: &NetworkAdapter,
) -> Result<(), String> {
    if adapter.status != network::InterfaceStatus::Up {
        return Err("The selected adapter is not currently up.".into());
    }
    if !adapter.default_gateways.contains(target) {
        return Err("Select a gateway from the current operating-system default route.".into());
    }
    match target.ip {
        IpAddr::V4(address) => {
            network::validate_gateway_ipv4(address)?;
            if target.scope_id != 0 {
                return Err("IPv4 gateways cannot have an interface scope.".into());
            }
        }
        IpAddr::V6(address) => {
            if address.is_unspecified() || address.is_loopback() || address.is_multicast() {
                return Err("The selected default route gateway is not a unicast address.".into());
            }
            if address.is_unicast_link_local() && target.scope_id != adapter.ipv6_interface_index {
                return Err("The scoped IPv6 gateway does not belong to this interface.".into());
            }
            if !address.is_unicast_link_local() && target.scope_id != 0 {
                return Err("The selected global IPv6 gateway has an invalid scope.".into());
            }
        }
    }
    Ok(())
}

fn validate_session_id(id: &str) -> Result<(), String> {
    if id.len() != 32 || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("invalid_params: session_id is invalid".into());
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
        let address = NetworkAddress::new(ip);
        if !address.ip.is_ipv6() {
            return Err("scope is only valid on IPv6".into());
        }
        let scope_id = scope.parse::<u32>().map_err(|error| error.to_string())?;
        Ok(NetworkAddress::with_scope(address.ip, scope_id))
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
        .map(|adapter| {
            (
                &adapter.id,
                adapter.interface_index,
                adapter.ipv6_interface_index,
                adapter.status,
                &adapter.addresses,
                &adapter.gateways,
                &adapter.default_gateways,
            )
        })
        .ne(current.adapters.iter().map(|adapter| {
            (
                &adapter.id,
                adapter.interface_index,
                adapter.ipv6_interface_index,
                adapter.status,
                &adapter.addresses,
                &adapter.gateways,
                &adapter.default_gateways,
            )
        }))
}

fn process_identity_changed(previous: &EndpointSnapshot, current: &EndpointSnapshot) -> bool {
    previous.status != current.status
        || previous.truncated != current.truncated
        || previous.tcp != current.tcp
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
        tcp: Vec::new(),
        truncated: false,
        reason: None,
    }
}

fn truncate_reason(reason: String, max: usize) -> String {
    reason.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{
        NetworkSnapshotDto, NetworkSnapshotRequest, NetworkStartDto, NetworkStopRequest,
    };
    use crate::native_runtime::NativeDesktopRuntime;
    use std::collections::VecDeque;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::mpsc;

    static NEXT_TEST_ROOT: AtomicU64 = AtomicU64::new(1);

    #[derive(Clone)]
    struct ControlledClock {
        monotonic_origin: Instant,
        offset_ms: Arc<AtomicU64>,
    }

    impl ControlledClock {
        fn new() -> Self {
            Self {
                monotonic_origin: Instant::now(),
                offset_ms: Arc::new(AtomicU64::new(0)),
            }
        }

        fn advance(&self, amount: Duration) {
            let milliseconds = u64::try_from(amount.as_millis()).unwrap_or(u64::MAX);
            self.offset_ms.fetch_add(milliseconds, Ordering::SeqCst);
        }

        fn offset(&self) -> Duration {
            Duration::from_millis(self.offset_ms.load(Ordering::SeqCst))
        }
    }

    struct ControlledNetworkBackend {
        clock: ControlledClock,
        adapters: AdapterSnapshot,
        endpoints: EndpointSnapshot,
        route: Route,
        outcomes: Mutex<VecDeque<ProbeOutcome>>,
        probe_count: AtomicU64,
        advance_clock_on_route_ms: AtomicU64,
        pause_next_route: AtomicBool,
        route_entered: AtomicBool,
        release_route: AtomicBool,
        pause_next_adapter_collection: AtomicBool,
        adapter_collection_entered: AtomicBool,
        release_adapter_collection: AtomicBool,
        panic_on_adapter_collection: AtomicBool,
    }

    impl NetworkBackend for ControlledNetworkBackend {
        fn now(&self) -> Instant {
            self.clock.monotonic_origin + self.clock.offset()
        }

        fn wall_now(&self) -> SystemTime {
            std::time::UNIX_EPOCH + self.clock.offset()
        }

        fn awake_time_100ns(&self) -> Result<u64, String> {
            Ok(u64::try_from(self.clock.offset().as_nanos() / 100).unwrap_or(u64::MAX))
        }

        fn collect_adapters(&self) -> AdapterSnapshot {
            assert!(
                !self
                    .panic_on_adapter_collection
                    .swap(false, Ordering::SeqCst),
                "controlled adapter collector panic"
            );
            if self
                .pause_next_adapter_collection
                .swap(false, Ordering::SeqCst)
            {
                self.adapter_collection_entered
                    .store(true, Ordering::SeqCst);
                let deadline = Instant::now() + Duration::from_secs(5);
                while !self.release_adapter_collection.load(Ordering::SeqCst) {
                    if Instant::now() >= deadline {
                        break;
                    }
                    thread::sleep(Duration::from_millis(1));
                }
            }
            self.adapters.clone()
        }

        fn collect_endpoints(&self) -> EndpointSnapshot {
            self.endpoints.clone()
        }

        fn route_to_destination(
            &self,
            _adapters: &AdapterSnapshot,
            source: NetworkAddress,
            _destination: NetworkAddress,
        ) -> EndpointRoute {
            if source != self.route.source {
                return EndpointRoute::unavailable("Controlled route source did not match.");
            }
            EndpointRoute {
                status: EndpointRouteStatus::Available,
                interface_id: Some(self.route.interface_id.clone()),
                interface_name: Some("Controlled adapter".into()),
                interface_index: Some(self.route.interface_index),
                source_address: Some(source),
                gateway_address: self.route.gateway,
                reason: None,
            }
        }

        fn route_to(
            &self,
            adapter: &NetworkAdapter,
            target: NetworkAddress,
        ) -> Result<Route, String> {
            if self.pause_next_route.swap(false, Ordering::SeqCst) {
                self.route_entered.store(true, Ordering::SeqCst);
                let deadline = Instant::now() + Duration::from_secs(5);
                while !self.release_route.load(Ordering::SeqCst) {
                    if Instant::now() >= deadline {
                        return Err("controlled route barrier timed out".into());
                    }
                    thread::sleep(Duration::from_millis(1));
                }
            }
            let route_delay = self.advance_clock_on_route_ms.swap(0, Ordering::SeqCst);
            if route_delay > 0 {
                self.clock.advance(Duration::from_millis(route_delay));
            }
            if adapter.id != self.route.interface_id || target != self.route.destination {
                return Err("controlled route does not match the requested target".into());
            }
            Ok(self.route.clone())
        }

        fn probe_icmp(&self, route: &Route, timeout_ms: u32) -> ProbeOutcome {
            assert_eq!(route, &self.route);
            assert_eq!(timeout_ms, MAX_PROBE_TIMEOUT_MS);
            self.probe_count.fetch_add(1, Ordering::SeqCst);
            self.outcomes
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(ProbeOutcome::timeout)
        }

        fn probe_interval(&self) -> Duration {
            if self.probe_count.load(Ordering::SeqCst) >= 7 {
                Duration::from_secs(3_600)
            } else {
                PROBE_INTERVAL
            }
        }
    }

    struct TestRoot(PathBuf);

    impl Drop for TestRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn create_test_root() -> TestRoot {
        let suffix = NEXT_TEST_ROOT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "sky-network-inspector-{}-{suffix}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create isolated runtime test root");
        TestRoot(root)
    }

    fn controlled_backend() -> (Arc<ControlledNetworkBackend>, ControlledClock) {
        let adapter_id = "luid-0000000000000001".to_string();
        let target = NetworkAddress::new("10.0.0.1".parse().unwrap());
        let source = NetworkAddress::new("10.0.0.4".parse().unwrap());
        let clock = ControlledClock::new();
        let backend = Arc::new(ControlledNetworkBackend {
            clock: clock.clone(),
            adapters: AdapterSnapshot {
                status: CollectionStatus::Available,
                adapters: vec![NetworkAdapter {
                    id: adapter_id.clone(),
                    interface_index: 1,
                    ipv6_interface_index: 1,
                    name: "Controlled adapter".into(),
                    status: network::InterfaceStatus::Up,
                    link_speed_bps: Some(1_000_000_000),
                    addresses: vec![network::AdapterAddress {
                        address: source,
                        prefix_length: 24,
                    }],
                    gateways: vec![target],
                    default_gateways: vec![target],
                }],
                truncated: false,
                reason: None,
            },
            endpoints: EndpointSnapshot {
                status: EndpointStatus::Observed,
                tcp: vec![TcpConnection {
                    process: network::SkyProcessIdentity {
                        pid: 77,
                        creation_time_filetime: 88,
                        executable_name: "Sky.exe".into(),
                    },
                    local_address: source,
                    local_port: 51_234,
                    remote_address: Some(NetworkAddress::new("198.51.100.42".parse().unwrap())),
                    remote_port: Some(443),
                    state: TcpState::Established,
                }],
                truncated: false,
                reason: None,
            },
            route: Route {
                destination: target,
                interface_id: adapter_id,
                interface_index: 1,
                source,
                gateway: Some(target),
            },
            outcomes: Mutex::new(VecDeque::from([
                ProbeOutcome::reply(10.0),
                ProbeOutcome::reply(11.0),
                ProbeOutcome::reply(12.0),
                ProbeOutcome::reply(13.0),
                ProbeOutcome::reply(14.0),
                ProbeOutcome::timeout(),
                ProbeOutcome::error("controlled native API failure", Some(5)),
            ])),
            probe_count: AtomicU64::new(0),
            advance_clock_on_route_ms: AtomicU64::new(0),
            pause_next_route: AtomicBool::new(false),
            route_entered: AtomicBool::new(false),
            release_route: AtomicBool::new(false),
            pause_next_adapter_collection: AtomicBool::new(false),
            adapter_collection_entered: AtomicBool::new(false),
            release_adapter_collection: AtomicBool::new(false),
            panic_on_adapter_collection: AtomicBool::new(false),
        });
        (backend, clock)
    }

    fn dispatch_snapshot(runtime: &NativeDesktopRuntime, session_id: &str) -> NetworkSnapshotDto {
        serde_json::from_value(
            runtime
                .dispatch(
                    "network.snapshot",
                    serde_json::json!({"sessionId": session_id}),
                )
                .expect("native network snapshot dispatch"),
        )
        .expect("native network snapshot DTO")
    }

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
    fn ipc_shapes_reject_retired_external_actions_and_unknown_fields() {
        assert!(
            serde_json::from_value::<NetworkSnapshotRequest>(serde_json::json!({
                "sessionId": "0123456789abcdef0123456789abcdef",
                "action": {
                    "kind": "start_external",
                    "adapterId": "luid-0000000000000001",
                    "targetAddress": "198.51.100.1",
                    "authorized": true
                }
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<NetworkSnapshotRequest>(serde_json::json!({
                "sessionId": "0123456789abcdef0123456789abcdef",
                "extra": true
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<NetworkSnapshotRequest>(serde_json::json!({
                "sessionId": "0123456789abcdef0123456789abcdef",
                "action": {
                    "kind": "start_gateway",
                    "adapterId": "luid-1",
                    "targetAddress": "192.0.2.1",
                    "sourceAddress": "192.0.2.2",
                    "remoteAddress": "198.51.100.42",
                    "remotePort": 443,
                    "payload": "unexpected"
                }
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<NetworkSnapshotRequest>(serde_json::json!({
                "sessionId": "0123456789abcdef0123456789abcdef",
                "action": {
                    "kind": "start_gateway",
                    "adapterId": "luid-1",
                    "targetAddress": "192.0.2.1",
                    "sourceAddress": "192.0.2.2",
                    "remoteAddress": "198.51.100.42",
                    "remotePort": 443
                }
            }))
            .is_ok()
        );
        assert!(
            serde_json::from_value::<NetworkStopRequest>(serde_json::json!({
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
                outcome: ProbeOutcomeKind::Reply,
                round_trip_ms: Some(10.0),
            },
            ProbeRecord {
                elapsed_ms: 1,
                outcome: ProbeOutcomeKind::Timeout,
                round_trip_ms: None,
            },
            ProbeRecord {
                elapsed_ms: 2,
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
        let activity = ActivityCoordinator::default();
        let service = NetworkInspectorService::new(activity.clone());
        let started = service.start().unwrap();
        assert_eq!(started.snapshot.status, NetworkCollectionStatus::Collecting);
        assert!(service.start().is_err());
        assert!(matches!(
            activity.reserve_playback("blocked-by-inspector"),
            Err(crate::app_state::ActivityReservationError::NetworkInspectorActive)
        ));
        let stopped = service.stop(&started.session_id).unwrap();
        assert!(stopped.stopped);
        assert!(service.stop(&started.session_id).unwrap().stopped);
        assert!(service.snapshot(&started.session_id, None).is_err());
        assert!(activity.reserve_playback("available-after-drain").is_ok());
        let restarted = service
            .start()
            .expect("temporary stop must keep service reusable");
        service.stop(&restarted.session_id).unwrap();
        service.shutdown();
        assert!(
            service.start().is_err(),
            "shutdown must permanently close the service"
        );
    }

    #[test]
    fn already_retired_stop_is_acknowledged_without_touching_successor() {
        let service = NetworkInspectorService::default();
        let retired = service.start().expect("first inspection starts");
        assert!(service.stop(&retired.session_id).unwrap().stopped);

        let successor = service.start().expect("service accepts a successor");
        let repeated = service
            .stop(&retired.session_id)
            .expect("matching retired ID remains authoritative");
        assert_eq!(repeated.session_id, retired.session_id);
        assert!(repeated.stopped);
        assert!(service.snapshot(&successor.session_id, None).is_ok());

        service.stop(&successor.session_id).unwrap();
        service.shutdown();
    }

    #[test]
    fn retirement_marks_session_before_blocking_and_releases_lifecycle_lock() {
        let service = Arc::new(NetworkInspectorService::default());
        let started = service.start().unwrap();
        let shared = Arc::clone(
            &service
                .state
                .lock()
                .unwrap()
                .active
                .as_ref()
                .unwrap()
                .shared,
        );
        let gate = shared.probe_gate.lock().unwrap();
        let stop_service = Arc::clone(&service);
        let session_id = started.session_id.clone();
        let stop = thread::spawn(move || stop_service.stop(&session_id));

        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let state = service.state.try_lock().expect(
                "retirement must not hold the service lifecycle mutex while waiting for probe quiescence",
            );
            if state.retiring.as_deref() == Some(&started.session_id) {
                assert!(state.active.is_none());
                break;
            }
            assert!(
                Instant::now() < deadline,
                "retirement did not publish its ownership transfer"
            );
            drop(state);
            thread::sleep(Duration::from_millis(5));
        }
        assert!(service.snapshot(&started.session_id, None).is_err());

        let second_stop_service = Arc::clone(&service);
        let second_session_id = started.session_id.clone();
        let (acknowledged, acknowledgement) = mpsc::channel();
        let second_stop = thread::spawn(move || {
            let _ = acknowledged.send(second_stop_service.stop(&second_session_id));
        });
        assert!(
            acknowledgement
                .recv_timeout(Duration::from_millis(25))
                .is_err(),
            "concurrent stop must wait until the owned worker is joined"
        );

        drop(gate);
        let stopped = stop.join().unwrap().unwrap();
        assert!(stopped.stopped);
        assert!(
            acknowledgement
                .recv_timeout(Duration::from_secs(2))
                .unwrap()
                .unwrap()
                .stopped
        );
        second_stop.join().unwrap();
        assert!(service.state.lock().unwrap().retiring.is_none());
        let successor = service.start().unwrap();
        assert_ne!(successor.session_id, started.session_id);
        let retired = service.stop(&started.session_id).unwrap();
        assert_eq!(retired.session_id, started.session_id);
        assert!(retired.stopped);
        assert!(service.snapshot(&successor.session_id, None).is_ok());
        service.stop(&successor.session_id).unwrap();
        service.shutdown();
    }

    #[test]
    fn permanent_shutdown_closes_admission_before_joining_the_worker() {
        let service = Arc::new(NetworkInspectorService::default());
        let started = service.start().unwrap();
        let shared = Arc::clone(
            &service
                .state
                .lock()
                .unwrap()
                .active
                .as_ref()
                .unwrap()
                .shared,
        );
        let gate = shared.probe_gate.lock().unwrap();
        let shutdown_service = Arc::clone(&service);
        let shutdown = thread::spawn(move || shutdown_service.shutdown());
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let state = service.state.try_lock().expect(
                "shutdown must release lifecycle ownership before waiting for probe quiescence",
            );
            if state.closed {
                assert!(state.retiring.is_some());
                break;
            }
            assert!(
                Instant::now() < deadline,
                "shutdown did not close admission"
            );
            drop(state);
            thread::sleep(Duration::from_millis(5));
        }
        assert!(
            service.start().is_err(),
            "closed service must reject a racing start"
        );
        assert!(service.snapshot(&started.session_id, None).is_err());
        drop(gate);
        shutdown.join().unwrap();
        let state = service.state.lock().unwrap();
        assert!(state.closed);
        assert!(state.active.is_none());
        assert!(state.retiring.is_none());
    }

    #[test]
    fn terminal_worker_panic_is_projected_and_joined_before_successor_start() {
        let activity = ActivityCoordinator::default();
        let (backend, _) = controlled_backend();
        backend
            .panic_on_adapter_collection
            .store(true, Ordering::SeqCst);
        let service = NetworkInspectorService::with_backend(activity, backend);
        let first = service.start().unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        let terminal = loop {
            match service.snapshot(&first.session_id, None) {
                Ok(snapshot) if snapshot.status == NetworkCollectionStatus::Error => {
                    break snapshot;
                }
                Ok(_) | Err(_) => {}
            }
            assert!(
                Instant::now() < deadline,
                "worker failure was not projected"
            );
            thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(terminal.gateway_probe.state, NetworkProbeState::Error);
        assert!(
            terminal
                .terminal_reason
                .as_deref()
                .is_some_and(|reason| reason.contains("observer stopped unexpectedly"))
        );
        assert!(
            service
                .snapshot(&first.session_id, Some(NetworkProbeAction::StopGateway))
                .is_err()
        );

        let successor = service
            .start()
            .expect("a new session starts after the panicked worker is joined");
        assert_ne!(successor.session_id, first.session_id);
        let retired = service.stop(&first.session_id).unwrap();
        assert_eq!(retired.session_id, first.session_id);
        assert!(retired.stopped);
        assert!(service.snapshot(&successor.session_id, None).is_ok());
        service.stop(&successor.session_id).unwrap();
        service.shutdown();
    }

    #[test]
    fn lost_heartbeat_expires_and_joins_before_a_successor_is_admitted() {
        let activity = ActivityCoordinator::default();
        let (backend, clock) = controlled_backend();
        let service = NetworkInspectorService::with_backend(activity, backend);
        let first = service.start().unwrap();
        clock.advance(HEARTBEAT_TIMEOUT + Duration::from_millis(1));
        let terminal = service
            .snapshot(&first.session_id, None)
            .expect("heartbeat expiration remains observable until native retirement");
        assert_eq!(terminal.status, NetworkCollectionStatus::Stopped);
        assert!(
            terminal
                .terminal_reason
                .as_deref()
                .is_some_and(|reason| reason.contains("heartbeat timed out"))
        );

        let successor = service
            .start()
            .expect("expired worker is retired before a successor starts");
        assert_ne!(successor.session_id, first.session_id);
        let retired = service.stop(&first.session_id).unwrap();
        assert_eq!(retired.session_id, first.session_id);
        assert!(retired.stopped);
        assert!(service.snapshot(&successor.session_id, None).is_ok());
        service.stop(&successor.session_id).unwrap();
        service.shutdown();
    }

    #[test]
    fn heartbeat_expiring_during_route_resolution_prevents_the_probe_send() {
        let activity = ActivityCoordinator::default();
        let (backend, clock) = controlled_backend();
        backend.advance_clock_on_route_ms.store(
            u64::try_from((HEARTBEAT_TIMEOUT + Duration::from_millis(1)).as_millis()).unwrap(),
            Ordering::SeqCst,
        );
        let service = NetworkInspectorService::with_backend(activity, backend.clone());
        let started = service.start().expect("start controlled service");

        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let snapshot = service
                .snapshot(&started.session_id, None)
                .expect("heartbeat is refreshed while waiting for initial observation");
            if !snapshot.tcp_connections.is_empty() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "adapter observation did not complete"
            );
            thread::sleep(Duration::from_millis(5));
        }
        service
            .snapshot(
                &started.session_id,
                Some(NetworkProbeAction::StartGateway {
                    adapter_id: "luid-0000000000000001".into(),
                    target_address: "10.0.0.1".into(),
                    source_address: "10.0.0.4".into(),
                    remote_address: "198.51.100.42".into(),
                    remote_port: 443,
                }),
            )
            .expect("dispatch a current gateway target");

        let deadline = Instant::now() + Duration::from_secs(2);
        while clock.offset() <= HEARTBEAT_TIMEOUT {
            assert!(
                Instant::now() < deadline,
                "route resolution did not exercise the expired-heartbeat path"
            );
            thread::sleep(Duration::from_millis(2));
        }
        let shared = service
            .state
            .lock()
            .unwrap()
            .active
            .as_ref()
            .unwrap()
            .shared
            .clone();
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if shared.state.lock().unwrap().finished {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "expired probe admission did not retire"
            );
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(backend.probe_count.load(Ordering::SeqCst), 0);
        let terminal = service
            .snapshot(&started.session_id, None)
            .expect("expired session keeps its terminal reason observable");
        assert!(terminal.terminal_reason.is_some());

        let successor = service
            .start()
            .expect("expired worker is joined before service reuse");
        service.stop(&successor.session_id).unwrap();
        service.shutdown();
    }

    #[test]
    fn drain_during_route_resolution_cancels_the_send_before_it_reaches_the_adapter() {
        let activity = ActivityCoordinator::default();
        let (backend, _) = controlled_backend();
        let service = Arc::new(NetworkInspectorService::with_backend(
            activity,
            backend.clone(),
        ));
        let started = service.start().expect("start controlled service");
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let snapshot = service
                .snapshot(&started.session_id, None)
                .expect("initial observation is active");
            if !snapshot.tcp_connections.is_empty() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "adapter observation did not complete"
            );
            thread::sleep(Duration::from_millis(5));
        }
        backend.pause_next_route.store(true, Ordering::SeqCst);
        service
            .snapshot(
                &started.session_id,
                Some(NetworkProbeAction::StartGateway {
                    adapter_id: "luid-0000000000000001".into(),
                    target_address: "10.0.0.1".into(),
                    source_address: "10.0.0.4".into(),
                    remote_address: "198.51.100.42".into(),
                    remote_port: 443,
                }),
            )
            .expect("dispatch a current gateway target");
        let deadline = Instant::now() + Duration::from_secs(2);
        while !backend.route_entered.load(Ordering::SeqCst) {
            assert!(
                Instant::now() < deadline,
                "worker did not enter route resolution"
            );
            thread::sleep(Duration::from_millis(2));
        }

        let shared = service
            .state
            .lock()
            .unwrap()
            .active
            .as_ref()
            .unwrap()
            .shared
            .clone();
        let stopping_service = Arc::clone(&service);
        let session_id = started.session_id.clone();
        let (stopped_sender, stopped_receiver) = mpsc::channel();
        let stopping = thread::spawn(move || {
            let _ = stopped_sender.send(stopping_service.stop(&session_id));
        });
        let deadline = Instant::now() + Duration::from_secs(2);
        while !shared.state.lock().unwrap().canceled {
            assert!(
                Instant::now() < deadline,
                "stop did not cancel the owned session"
            );
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(backend.probe_count.load(Ordering::SeqCst), 0);
        assert!(
            stopped_receiver
                .recv_timeout(Duration::from_millis(25))
                .is_err(),
            "stop must retain ownership until its worker exits"
        );

        backend.release_route.store(true, Ordering::SeqCst);
        assert!(
            stopped_receiver
                .recv_timeout(Duration::from_secs(2))
                .expect("stop completes after route resolution is released")
                .unwrap()
                .stopped
        );
        stopping.join().unwrap();
        assert_eq!(backend.probe_count.load(Ordering::SeqCst), 0);
        service.shutdown();
    }

    #[test]
    fn probe_stop_during_route_resolution_invalidates_the_queued_send() {
        let activity = ActivityCoordinator::default();
        let (backend, _) = controlled_backend();
        let service = NetworkInspectorService::with_backend(activity, backend.clone());
        let started = service.start().expect("start controlled service");
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let snapshot = service
                .snapshot(&started.session_id, None)
                .expect("initial observation is active");
            if !snapshot.tcp_connections.is_empty() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "adapter observation did not complete"
            );
            thread::sleep(Duration::from_millis(5));
        }

        backend.pause_next_route.store(true, Ordering::SeqCst);
        let accepted = service
            .snapshot(
                &started.session_id,
                Some(NetworkProbeAction::StartGateway {
                    adapter_id: "luid-0000000000000001".into(),
                    target_address: "10.0.0.1".into(),
                    source_address: "10.0.0.4".into(),
                    remote_address: "198.51.100.42".into(),
                    remote_port: 443,
                }),
            )
            .expect("dispatch a current gateway target");
        assert_eq!(accepted.gateway_probe.state, NetworkProbeState::Starting);
        let deadline = Instant::now() + Duration::from_secs(2);
        while !backend.route_entered.load(Ordering::SeqCst) {
            assert!(
                Instant::now() < deadline,
                "worker did not enter route resolution"
            );
            thread::sleep(Duration::from_millis(2));
        }

        let accepted_stop = service
            .snapshot(&started.session_id, Some(NetworkProbeAction::StopGateway))
            .expect("Stop supersedes route resolution");
        assert_eq!(
            accepted_stop.gateway_probe.state,
            NetworkProbeState::Stopping
        );
        backend.release_route.store(true, Ordering::SeqCst);

        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let snapshot = service
                .snapshot(&started.session_id, None)
                .expect("session remains active");
            if snapshot.gateway_probe.state == NetworkProbeState::Stopped {
                break;
            }
            assert!(Instant::now() < deadline, "probe Stop was not applied");
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(backend.probe_count.load(Ordering::SeqCst), 0);
        service.stop(&started.session_id).unwrap();
        service.shutdown();
    }

    #[test]
    fn native_dispatch_projects_local_gateway_statistics_and_freshness() {
        let root = create_test_root();
        let activity = ActivityCoordinator::default();
        let mut runtime =
            NativeDesktopRuntime::from_install_root_with_activity(root.0.clone(), activity.clone())
                .expect("native runtime");
        let (backend, clock) = controlled_backend();
        runtime.network_inspector = Arc::new(NetworkInspectorService::with_backend(
            activity,
            backend.clone(),
        ));

        let started: NetworkStartDto = serde_json::from_value(
            runtime
                .dispatch("network.start", serde_json::json!({}))
                .expect("network.start production dispatch"),
        )
        .expect("network start DTO");
        let id = started.session_id;
        assert_eq!(started.snapshot.gateway_probe.eligible_attempt_count, 0);

        let wait_until = |mut predicate: Box<dyn FnMut(&NetworkSnapshotDto) -> bool>| {
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                let snapshot = dispatch_snapshot(&runtime, &id);
                if predicate(&snapshot) {
                    return snapshot;
                }
                assert!(
                    Instant::now() < deadline,
                    "native worker did not reach expected state"
                );
                thread::sleep(Duration::from_millis(5));
            }
        };
        let available = wait_until(Box::new(|snapshot| {
            snapshot.status == NetworkCollectionStatus::Available
                && !snapshot.tcp_connections.is_empty()
        }));
        assert_eq!(
            available.tcp_connections[0].route_context.status,
            crate::commands::NetworkRouteStatus::Available
        );

        assert!(
            runtime
                .dispatch(
                    "network.snapshot",
                    serde_json::json!({"sessionId": id, "unexpected": true})
                )
                .is_err()
        );
        let accepted: NetworkSnapshotDto = serde_json::from_value(
            runtime
                .dispatch(
                    "network.snapshot",
                    serde_json::json!({
                        "sessionId": id,
                        "action": {
                            "kind": "start_gateway",
                            "adapterId": "luid-0000000000000001",
                            "targetAddress": "10.0.0.1",
                            "sourceAddress": "10.0.0.4",
                            "remoteAddress": "198.51.100.42",
                            "remotePort": 443
                        }
                    }),
                )
                .expect("dispatch user-started gateway action"),
        )
        .expect("accepted gateway snapshot DTO");
        assert_eq!(accepted.gateway_probe.state, NetworkProbeState::Starting);
        wait_until(Box::new(|snapshot| {
            snapshot.gateway_probe.state == NetworkProbeState::Running
        }));

        wait_until(Box::new(|snapshot| {
            snapshot.gateway_probe.eligible_attempt_count >= 1
        }));
        for attempt_count in 2..=6 {
            clock.advance(PROBE_INTERVAL);
            wait_until(Box::new(move |snapshot| {
                snapshot.gateway_probe.successful_count + snapshot.gateway_probe.timeout_count
                    >= attempt_count
            }));
        }
        clock.advance(PROBE_INTERVAL);
        let projected = wait_until(Box::new(|_| {
            backend.probe_count.load(Ordering::SeqCst) >= 7
        }));
        assert_eq!(backend.probe_count.load(Ordering::SeqCst), 7);
        assert_eq!(projected.gateway_probe.successful_count, 5);
        assert_eq!(projected.gateway_probe.timeout_count, 1);
        assert_eq!(projected.gateway_probe.eligible_attempt_count, 6);
        assert_eq!(projected.gateway_probe.p50_ms, Some(12.0));
        assert!((projected.gateway_probe.p95_minus_p50_ms.unwrap() - 1.8).abs() < 1e-9);
        assert!((projected.gateway_probe.timeout_rate_percent.unwrap() - 100.0 / 6.0).abs() < 1e-9);
        let projected_json = serde_json::to_value(&projected).expect("projected snapshot JSON");
        assert!(projected_json["gatewayProbe"].get("samples").is_none());
        assert!(projected_json["gatewayProbe"].get("outcomes").is_none());

        backend
            .pause_next_adapter_collection
            .store(true, Ordering::SeqCst);
        clock.advance(Duration::from_secs(5));
        let deadline = Instant::now() + Duration::from_secs(3);
        while !backend.adapter_collection_entered.load(Ordering::SeqCst) {
            assert!(
                Instant::now() < deadline,
                "adapter collection did not reach its controlled barrier"
            );
            thread::sleep(Duration::from_millis(2));
        }
        for _ in 1..13 {
            clock.advance(Duration::from_secs(5));
            let barrier_snapshot = dispatch_snapshot(&runtime, &id);
            assert_eq!(
                barrier_snapshot.gateway_probe.state,
                NetworkProbeState::Running
            );
        }
        let projected = dispatch_snapshot(&runtime, &id);
        assert_eq!(projected.status, NetworkCollectionStatus::Stale);
        assert_eq!(
            projected.endpoint_status,
            crate::commands::NetworkEndpointStatus::Stale
        );
        assert_eq!(projected.gateway_probe.eligible_attempt_count, 0);
        assert_eq!(projected.gateway_probe.successful_count, 0);
        assert_eq!(projected.gateway_probe.timeout_count, 0);
        backend
            .release_adapter_collection
            .store(true, Ordering::SeqCst);

        let accepted_stop: NetworkSnapshotDto = serde_json::from_value(
            runtime
                .dispatch(
                    "network.snapshot",
                    serde_json::json!({
                        "sessionId": id,
                        "action": {"kind": "stop_gateway"}
                    }),
                )
                .expect("dispatch probe stop"),
        )
        .expect("accepted probe stop DTO");
        assert_eq!(
            accepted_stop.gateway_probe.state,
            NetworkProbeState::Stopping
        );
        let stopped_probe = wait_until(Box::new(|snapshot| {
            snapshot.gateway_probe.state == NetworkProbeState::Stopped
        }));
        assert_eq!(stopped_probe.gateway_probe.eligible_attempt_count, 0);
        clock.advance(Duration::from_secs(2));
        dispatch_snapshot(&runtime, &id);
        assert_eq!(backend.probe_count.load(Ordering::SeqCst), 7);

        let stopped: crate::commands::NetworkStopDto = serde_json::from_value(
            runtime
                .dispatch("network.stop", serde_json::json!({"sessionId": id}))
                .expect("network.stop production dispatch"),
        )
        .expect("network stop DTO");
        assert!(stopped.stopped);
        runtime.shutdown();
    }

    fn route_test_endpoints(count: usize) -> EndpointSnapshot {
        let process = sky_native_adapters::network::SkyProcessIdentity {
            pid: 77,
            creation_time_filetime: 88,
            executable_name: "Sky.exe".into(),
        };
        EndpointSnapshot {
            status: EndpointStatus::Observed,
            tcp: (0..count)
                .map(|index| TcpConnection {
                    process: process.clone(),
                    local_address: NetworkAddress::new("127.0.0.1".parse().unwrap()),
                    local_port: 30_000 + u16::try_from(index).unwrap(),
                    remote_address: Some(NetworkAddress::new(
                        format!("198.51.100.{}", index + 1).parse().unwrap(),
                    )),
                    remote_port: Some(443),
                    state: TcpState::Established,
                })
                .collect(),
            truncated: false,
            reason: None,
        }
    }

    fn route_test_adapters(name: &str) -> AdapterSnapshot {
        AdapterSnapshot {
            status: CollectionStatus::Available,
            adapters: vec![NetworkAdapter {
                id: "luid-1".into(),
                interface_index: 2,
                ipv6_interface_index: 2,
                name: name.into(),
                status: InterfaceStatus::Up,
                link_speed_bps: Some(1_000_000),
                addresses: vec![sky_native_adapters::network::AdapterAddress {
                    address: NetworkAddress::new("127.0.0.1".parse().unwrap()),
                    prefix_length: 8,
                }],
                gateways: Vec::new(),
                default_gateways: Vec::new(),
            }],
            truncated: false,
            reason: None,
        }
    }

    fn available_endpoint_route(
        source: NetworkAddress,
        observed_at: Instant,
    ) -> CachedEndpointRoute {
        CachedEndpointRoute {
            observed_at,
            context: EndpointRoute {
                status: EndpointRouteStatus::Available,
                interface_id: Some("luid-1".into()),
                interface_name: Some("Owned test adapter".into()),
                interface_index: Some(2),
                source_address: Some(source),
                gateway_address: None,
                reason: None,
            },
        }
    }

    #[test]
    fn endpoint_route_cache_keys_process_tuple_and_adapter_identity_and_expires() {
        let started = Instant::now();
        let adapters = route_test_adapters("Owned adapter");
        let mut endpoints = route_test_endpoints(3);
        let mut cache = EndpointRouteCache::default();
        let calls = AtomicU64::new(0);
        let mut lookup = |source, _destination| {
            calls.fetch_add(1, Ordering::SeqCst);
            available_endpoint_route(source, started)
        };

        let first = observe_endpoint_routes_with(
            &endpoints,
            &adapters,
            &mut cache,
            started,
            &mut lookup,
            || true,
        )
        .expect("complete route observation");
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert!(
            first
                .iter()
                .all(|route| route.context.status == EndpointRouteStatus::Available)
        );

        let _cached = observe_endpoint_routes_with(
            &endpoints,
            &adapters,
            &mut cache,
            started + Duration::from_secs(1),
            &mut lookup,
            || true,
        );
        assert_eq!(
            calls.load(Ordering::SeqCst),
            3,
            "unchanged tuples reuse their bounded route results"
        );

        endpoints.tcp[0].process.creation_time_filetime += 1;
        let _process_changed = observe_endpoint_routes_with(
            &endpoints,
            &adapters,
            &mut cache,
            started + Duration::from_secs(2),
            &mut lookup,
            || true,
        );
        assert_eq!(
            calls.load(Ordering::SeqCst),
            4,
            "a new process incarnation invalidates its tuple route"
        );

        let changed_adapters = route_test_adapters("Replacement adapter");
        let _adapter_changed = observe_endpoint_routes_with(
            &endpoints,
            &changed_adapters,
            &mut cache,
            started + Duration::from_secs(3),
            &mut lookup,
            || true,
        );
        assert_eq!(
            calls.load(Ordering::SeqCst),
            7,
            "adapter identity changes invalidate cached route context"
        );

        let mut changed_default_route = changed_adapters.clone();
        changed_default_route.adapters[0].default_gateways =
            vec![NetworkAddress::new("192.0.2.1".parse().unwrap())];
        let _route_changed = observe_endpoint_routes_with(
            &endpoints,
            &changed_default_route,
            &mut cache,
            started + Duration::from_secs(4),
            &mut lookup,
            || true,
        );
        assert_eq!(
            calls.load(Ordering::SeqCst),
            10,
            "a changed OS default gateway invalidates route predictions"
        );

        let _expired = observe_endpoint_routes_with(
            &endpoints,
            &changed_default_route,
            &mut cache,
            started + Duration::from_secs(10),
            &mut lookup,
            || true,
        );
        assert_eq!(
            calls.load(Ordering::SeqCst),
            13,
            "route observations refresh after the five-second cache TTL"
        );
    }

    #[test]
    fn endpoint_route_lookup_is_capped_per_cycle_and_reuses_destination_queries() {
        let started = Instant::now();
        let adapters = route_test_adapters("Owned adapter");
        let endpoints = route_test_endpoints(MAX_ENDPOINT_ROUTE_LOOKUPS_PER_CYCLE + 8);
        let mut cache = EndpointRouteCache::default();
        let mut destinations = HashSet::new();
        let output = observe_endpoint_routes_with(
            &endpoints,
            &adapters,
            &mut cache,
            started,
            |_, destination| {
                destinations.insert(destination);
                available_endpoint_route(NetworkAddress::new("127.0.0.1".parse().unwrap()), started)
            },
            || true,
        )
        .expect("complete bounded route observation");
        assert_eq!(output.len(), endpoints.tcp.len());
        assert_eq!(destinations.len(), MAX_ENDPOINT_ROUTE_LOOKUPS_PER_CYCLE);
        assert_eq!(
            output
                .iter()
                .filter(|route| route.context.status == EndpointRouteStatus::LookupLimit)
                .count(),
            8
        );

        let mut shared_destination = route_test_endpoints(2);
        shared_destination.tcp[1].remote_address = shared_destination.tcp[0].remote_address;
        let mut shared_cache = EndpointRouteCache::default();
        let shared_calls = AtomicU64::new(0);
        let _shared = observe_endpoint_routes_with(
            &shared_destination,
            &adapters,
            &mut shared_cache,
            started,
            |source, _| {
                shared_calls.fetch_add(1, Ordering::SeqCst);
                available_endpoint_route(source, started)
            },
            || true,
        )
        .expect("complete shared-destination route observation");
        assert_eq!(
            shared_calls.load(Ordering::SeqCst),
            1,
            "one route is resolved per unique remote destination"
        );
    }

    #[test]
    fn endpoint_route_lookup_rotates_fairly_across_the_128_row_bound() {
        let started = Instant::now();
        let adapters = route_test_adapters("Owned adapter");
        let endpoints = route_test_endpoints(MAX_ENDPOINTS);
        let mut cache = EndpointRouteCache::default();
        let calls = AtomicU64::new(0);
        let mut queried_destinations = HashSet::new();
        let expected_cached = [32, 64, 96, 128, 128];
        let expected_stale = [0, 0, 0, 32, 32];
        let expected_deferred = [96, 64, 32, 0, 0];

        for cycle in 0..5 {
            let now = started + Duration::from_secs(cycle * 2);
            let output = observe_endpoint_routes_with(
                &endpoints,
                &adapters,
                &mut cache,
                now,
                |source, destination| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    queried_destinations.insert(destination);
                    available_endpoint_route(source, now)
                },
                || true,
            )
            .expect("complete fair route observation");
            let cached = output
                .iter()
                .filter(|route| {
                    route.context.status == EndpointRouteStatus::Available
                        && route.observed_at.is_some()
                })
                .count();
            let stale = output
                .iter()
                .filter(|route| {
                    route.observed_at.is_some_and(|observed| {
                        now.saturating_duration_since(observed) > ENDPOINT_ROUTE_CACHE_TTL
                    })
                })
                .count();
            let deferred = output
                .iter()
                .filter(|route| route.context.status == EndpointRouteStatus::LookupLimit)
                .count();
            assert_eq!(
                cached, expected_cached[cycle as usize],
                "route lookups advance across the bounded row set"
            );
            assert_eq!(
                stale, expected_stale[cycle as usize],
                "expired route observations retain their original age for stale projection"
            );
            assert_eq!(
                deferred, expected_deferred[cycle as usize],
                "uncached rows remain explicitly deferred until their rotating turn"
            );
        }
        assert_eq!(
            calls.load(Ordering::SeqCst),
            5 * MAX_ENDPOINT_ROUTE_LOOKUPS_PER_CYCLE as u64
        );
        assert_eq!(queried_destinations.len(), MAX_ENDPOINTS);
    }

    #[test]
    fn canceled_route_batch_stops_before_the_next_native_lookup() {
        let started = Instant::now();
        let adapters = route_test_adapters("Owned adapter");
        let endpoints = route_test_endpoints(MAX_ENDPOINT_ROUTE_LOOKUPS_PER_CYCLE);
        let mut cache = EndpointRouteCache::default();
        let calls = AtomicU64::new(0);
        let output = observe_endpoint_routes_with(
            &endpoints,
            &adapters,
            &mut cache,
            started,
            |source, _| {
                calls.fetch_add(1, Ordering::SeqCst);
                available_endpoint_route(source, started)
            },
            || calls.load(Ordering::SeqCst) < 3,
        );
        assert!(output.is_none(), "canceled route batch is not publishable");
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn adapter_change_marks_displayed_route_predictions_invalidated() {
        let started = Instant::now();
        let adapters = route_test_adapters("Owned adapter");
        let endpoints = route_test_endpoints(1);
        let mut cache = EndpointRouteCache::default();
        let mut routes = observe_endpoint_routes_with(
            &endpoints,
            &adapters,
            &mut cache,
            started,
            |source, _| available_endpoint_route(source, started),
            || true,
        )
        .expect("complete route observation");
        assert_eq!(routes[0].context.status, EndpointRouteStatus::Available);

        invalidate_endpoint_routes(&mut routes);
        assert_eq!(routes[0].context.status, EndpointRouteStatus::Invalidated);
        assert_eq!(routes[0].observed_at, None);
    }

    #[test]
    fn snapshot_projects_compact_peer_freshness_and_local_statistics() {
        let start = Instant::now();
        let endpoint = TcpConnection {
            process: sky_native_adapters::network::SkyProcessIdentity {
                pid: 55,
                creation_time_filetime: 66,
                executable_name: "Sky.exe".into(),
            },
            local_address: NetworkAddress::new("10.0.0.4".parse().unwrap()),
            local_port: 51_234,
            remote_address: Some(NetworkAddress::new("198.51.100.42".parse().unwrap())),
            remote_port: Some(443),
            state: TcpState::Established,
        };
        let mut state = SessionState {
            status: NetworkCollectionStatus::Available,
            terminal_reason: None,
            adapters: empty_adapters(),
            adapter_observed_at: Some(start - Duration::from_secs(30)),
            endpoints: EndpointSnapshot {
                status: EndpointStatus::Observed,
                tcp: vec![endpoint.clone()],
                ..empty_endpoints()
            },
            endpoint_routes: vec![EndpointRouteObservation {
                endpoint: TcpEndpointKey::from(&endpoint),
                observed_at: Some(start - Duration::from_secs(1)),
                context: EndpointRoute {
                    status: EndpointRouteStatus::Available,
                    interface_id: Some("luid-0000000000000001".into()),
                    interface_name: Some("Wi-Fi".into()),
                    interface_index: Some(7),
                    source_address: Some(NetworkAddress::new("10.0.0.4".parse().unwrap())),
                    gateway_address: Some(NetworkAddress::new("10.0.0.1".parse().unwrap())),
                    reason: None,
                },
            }],
            endpoint_observed_at: Some(start),
            probe: ProbeRuntime::new(start),
            pending_actions: VecDeque::new(),
            heartbeat_at: start,
            session_started: start,
            canceled: false,
            finished: false,
            sequence: 9,
        };
        let target = NetworkAddress::new("10.0.0.1".parse().unwrap());
        let source = NetworkAddress::new("10.0.0.4".parse().unwrap());
        let peer_address = NetworkAddress::new("198.51.100.42".parse().unwrap());
        let probe = &mut state.probe;
        probe.reset(
            "luid-0000000000000001".into(),
            target,
            ProbePeer {
                source_address: source,
                remote_address: peer_address,
                remote_port: 443,
            },
            start,
        );
        probe.route = Some(Route {
            destination: target,
            interface_id: "luid-0000000000000001".into(),
            interface_index: 3,
            source,
            gateway: Some(NetworkAddress::new("10.0.0.1".parse().unwrap())),
        });
        for (index, rtt_ms) in [10.0, 11.0, 12.0, 13.0, 14.0].into_iter().enumerate() {
            probe.samples.push_back(ProbeRecord {
                elapsed_ms: 800 + u64::try_from(index).unwrap(),
                outcome: ProbeOutcomeKind::Reply,
                round_trip_ms: Some(rtt_ms),
            });
        }
        probe.samples.push_back(ProbeRecord {
            elapsed_ms: 900,
            outcome: ProbeOutcomeKind::Timeout,
            round_trip_ms: None,
        });

        let projected = project_snapshot(
            &state,
            "0123456789abcdef0123456789abcdef",
            4,
            start,
            start + Duration::from_millis(1_250),
        );
        assert_eq!(projected.sequence, 9);
        assert_eq!(projected.status, NetworkCollectionStatus::Stale);
        assert_eq!(
            projected.endpoint_status,
            crate::commands::NetworkEndpointStatus::Observed
        );
        assert_eq!(projected.gateway_probe.state, NetworkProbeState::Running);
        assert_eq!(
            projected.gateway_probe.target_address.as_deref(),
            Some("10.0.0.1")
        );
        assert_eq!(projected.gateway_probe.successful_count, 5);
        assert_eq!(projected.gateway_probe.timeout_count, 1);
        assert_eq!(projected.gateway_probe.eligible_attempt_count, 6);
        assert_eq!(projected.gateway_probe.p50_ms, Some(12.0));
        assert!((projected.gateway_probe.p95_minus_p50_ms.unwrap() - 1.8).abs() < 1e-9);
        assert!((projected.gateway_probe.timeout_rate_percent.unwrap() - 100.0 / 6.0).abs() < 1e-9);
        assert_eq!(projected.tcp_connections.len(), 1);
        assert_eq!(
            projected.tcp_connections[0].remote_address.as_deref(),
            Some("198.51.100.42")
        );
        let stale_projection = project_snapshot(
            &state,
            "0123456789abcdef0123456789abcdef",
            4,
            start,
            start + Duration::from_secs(6),
        );
        assert_eq!(
            stale_projection.tcp_connections[0].route_context.status,
            crate::commands::NetworkRouteStatus::Stale
        );
        assert_eq!(
            projected.tcp_connections[0].route_context.status,
            crate::commands::NetworkRouteStatus::Available
        );
        assert_eq!(
            projected.tcp_connections[0]
                .route_context
                .interface_name
                .as_deref(),
            Some("Wi-Fi")
        );
        assert_eq!(
            projected.tcp_connections[0]
                .route_context
                .source_address
                .as_deref(),
            Some("10.0.0.4")
        );
        assert_eq!(
            projected.tcp_connections[0]
                .route_context
                .interface_id
                .as_deref(),
            Some("luid-0000000000000001")
        );
        let serialized = serde_json::to_value(&projected).expect("network snapshot JSON");
        assert!(serialized.get("adapters").is_none());
        assert!(serialized.get("udpLocalBindings").is_none());
        let peer = &serialized["tcpConnections"][0];
        assert!(peer.get("localAddress").is_none());
        assert!(peer.get("localPort").is_none());
        assert!(peer.get("processPid").is_none());
        assert!(peer["routeContext"].get("interfaceIndex").is_none());
    }

    #[test]
    fn unobserved_sources_stay_distinct_from_successful_empty_sources() {
        let start = Instant::now();
        let state = SessionState {
            status: NetworkCollectionStatus::Collecting,
            terminal_reason: None,
            adapters: empty_adapters(),
            adapter_observed_at: None,
            endpoints: EndpointSnapshot {
                status: EndpointStatus::Observed,
                ..empty_endpoints()
            },
            endpoint_routes: Vec::new(),
            endpoint_observed_at: Some(start),
            probe: ProbeRuntime::new(start),
            pending_actions: VecDeque::new(),
            heartbeat_at: start,
            session_started: start,
            canceled: false,
            finished: false,
            sequence: 1,
        };
        let snapshot = project_snapshot(
            &state,
            "0123456789abcdef0123456789abcdef",
            1,
            start,
            start + Duration::from_millis(200),
        );

        assert_eq!(snapshot.status, NetworkCollectionStatus::Collecting);
        assert_eq!(
            snapshot.endpoint_status,
            crate::commands::NetworkEndpointStatus::Observed
        );
        assert_eq!(snapshot.tcp_connections.len(), 0);
    }
}
