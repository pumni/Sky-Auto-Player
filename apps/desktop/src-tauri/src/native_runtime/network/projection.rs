use super::{EndpointRouteObservation, ProbeRuntime, SessionState, TcpEndpointKey};
use crate::commands::{
    NetworkCollectionStatus, NetworkEndpointStatus, NetworkProbeDto, NetworkRouteContextDto,
    NetworkRouteStatus, NetworkSnapshotDto, NetworkTcpDto,
};
use sky_native_adapters::network::{
    self, CollectionStatus, EndpointRouteStatus, EndpointStatus, NetworkAddress,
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
        endpoint_observed: endpoint_age.is_some(),
        endpoint_truncated: state.endpoints.truncated,
        tcp_connections: state
            .endpoints
            .tcp
            .iter()
            .filter(|connection| {
                connection.remote_address.is_some() && connection.remote_port.is_some()
            })
            .map(|connection| {
                let endpoint = TcpEndpointKey::from(connection);
                let route = state
                    .endpoint_routes
                    .iter()
                    .find(|observed| observed.endpoint == endpoint);
                NetworkTcpDto {
                    remote_address: connection.remote_address.map(NetworkAddress::display),
                    remote_port: connection.remote_port,
                    state: format!("{:?}", connection.state),
                    route_context: project_endpoint_route(connection.local_address, route, now),
                }
            })
            .collect(),
        gateway_eligibility: super::project_gateway_eligibility(state, now),
        gateway_probe: project_probe(&state.probe, elapsed_ms),
    }
}

fn project_endpoint_route(
    local_source: NetworkAddress,
    route: Option<&EndpointRouteObservation>,
    now: Instant,
) -> NetworkRouteContextDto {
    let Some(route) = route else {
        return NetworkRouteContextDto {
            status: NetworkRouteStatus::NotObserved,
            interface_id: None,
            interface_name: None,
            source_address: None,
            gateway_address: None,
            reason: None,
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
    let source_address = route.context.source_address;
    let interface_id = (status == NetworkRouteStatus::Available
        && source_address == Some(local_source))
    .then(|| route.context.interface_id.clone())
    .flatten();
    NetworkRouteContextDto {
        status,
        interface_id,
        interface_name: route.context.interface_name.clone(),
        source_address: source_address.map(NetworkAddress::display),
        gateway_address: route.context.gateway_address.map(NetworkAddress::display),
        reason: route
            .context
            .reason
            .as_ref()
            .map(|reason| super::truncate_reason(reason.clone(), 256)),
    }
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
        target_address: probe
            .candidate
            .as_ref()
            .map(|candidate| candidate.target.display()),
        reason: probe.reason.clone(),
        successful_count: stats.successful_count as u32,
        eligible_attempt_count: stats.eligible_attempt_count as u32,
        timeout_count: stats.timeout_count as u32,
        p50_ms: stats.p50_ms,
        p95_minus_p50_ms: stats.p95_minus_p50_ms,
        timeout_rate_percent: stats.timeout_rate_percent,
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
