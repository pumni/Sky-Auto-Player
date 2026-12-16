use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum NetworkCollectionStatus {
    Idle,
    Collecting,
    Available,
    Unavailable,
    PermissionDenied,
    Stale,
    Error,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum NetworkInterfaceStatus {
    Up,
    Down,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum NetworkEndpointStatus {
    NotObserved,
    Observed,
    Partial,
    Ambiguous,
    Unverified,
    PermissionDenied,
    Unavailable,
    Stale,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum NetworkRouteStatus {
    NotObserved,
    NotApplicable,
    LookupLimit,
    Invalidated,
    Available,
    Stale,
    NoRoute,
    PermissionDenied,
    Unavailable,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum NetworkProbeState {
    Idle,
    Starting,
    Running,
    Stopping,
    Stopped,
    Unavailable,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum NetworkProbeOutcome {
    Reply,
    Timeout,
    Unreachable,
    Error,
    Canceled,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct NetworkSnapshotRequest {
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub action: Option<NetworkProbeAction>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NetworkProbeAction {
    StartGateway {
        #[serde(rename = "adapterId")]
        adapter_id: String,
        #[serde(rename = "targetAddress")]
        target_address: String,
    },
    StopGateway,
    StartExternal {
        #[serde(rename = "adapterId")]
        adapter_id: String,
        #[serde(rename = "targetAddress")]
        target_address: String,
        authorized: bool,
    },
    StopExternal,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct NetworkStopRequest {
    pub session_id: String,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum StrictNetworkProbeAction {
    StartGateway {
        #[serde(rename = "adapterId")]
        adapter_id: String,
        #[serde(rename = "targetAddress")]
        target_address: String,
    },
    StopGateway,
    StartExternal {
        #[serde(rename = "adapterId")]
        adapter_id: String,
        #[serde(rename = "targetAddress")]
        target_address: String,
        authorized: bool,
    },
    StopExternal,
}

impl From<StrictNetworkProbeAction> for NetworkProbeAction {
    fn from(action: StrictNetworkProbeAction) -> Self {
        match action {
            StrictNetworkProbeAction::StartGateway {
                adapter_id,
                target_address,
            } => Self::StartGateway {
                adapter_id,
                target_address,
            },
            StrictNetworkProbeAction::StopGateway => Self::StopGateway,
            StrictNetworkProbeAction::StartExternal {
                adapter_id,
                target_address,
                authorized,
            } => Self::StartExternal {
                adapter_id,
                target_address,
                authorized,
            },
            StrictNetworkProbeAction::StopExternal => Self::StopExternal,
        }
    }
}

impl<'de> Deserialize<'de> for NetworkProbeAction {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        StrictNetworkProbeAction::deserialize(deserializer).map(Into::into)
    }
}

impl<'de> Deserialize<'de> for NetworkSnapshotRequest {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct StrictNetworkSnapshotRequest {
            session_id: String,
            #[serde(default)]
            action: Option<StrictNetworkProbeAction>,
        }

        let request = StrictNetworkSnapshotRequest::deserialize(deserializer)?;
        Ok(Self {
            session_id: request.session_id,
            action: request.action.map(Into::into),
        })
    }
}

impl<'de> Deserialize<'de> for NetworkStopRequest {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct StrictNetworkStopRequest {
            session_id: String,
        }

        let request = StrictNetworkStopRequest::deserialize(deserializer)?;
        Ok(Self {
            session_id: request.session_id,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct NetworkStartDto {
    pub session_id: String,
    pub snapshot: NetworkSnapshotDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct NetworkStopDto {
    pub session_id: String,
    pub stopped: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct NetworkSnapshotDto {
    pub session_id: String,
    pub generation: u64,
    pub sequence: u64,
    pub status: NetworkCollectionStatus,
    pub terminal_reason: Option<String>,
    pub adapter_status: NetworkCollectionStatus,
    pub adapter_reason: Option<String>,
    pub adapter_captured_at_ms: Option<u64>,
    pub adapter_age_ms: Option<u64>,
    pub adapters_truncated: bool,
    pub adapters: Vec<NetworkAdapterDto>,
    pub endpoint_status: NetworkEndpointStatus,
    pub endpoint_reason: Option<String>,
    pub endpoint_captured_at_ms: Option<u64>,
    pub endpoint_age_ms: Option<u64>,
    pub endpoints_truncated: bool,
    pub sky_processes: Vec<NetworkProcessDto>,
    pub tcp_connections: Vec<NetworkTcpDto>,
    pub udp_local_bindings: Vec<NetworkUdpDto>,
    pub gateway_probe: NetworkProbeDto,
    pub external_probe: NetworkProbeDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct NetworkAdapterDto {
    pub id: String,
    pub interface_index: u32,
    pub name: String,
    pub status: NetworkInterfaceStatus,
    pub link_speed_bps: Option<u64>,
    pub addresses: Vec<NetworkAddressDto>,
    pub gateways: Vec<NetworkAddressDto>,
    pub default_gateways: Vec<NetworkAddressDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct NetworkAddressDto {
    pub address: String,
    pub family: String,
    pub prefix_length: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct NetworkProcessDto {
    pub pid: u32,
    pub executable_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct NetworkTcpDto {
    pub process_pid: u32,
    pub local_address: String,
    pub local_port: u16,
    pub remote_address: Option<String>,
    pub remote_port: Option<u16>,
    pub state: String,
    pub route_context: NetworkRouteContextDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct NetworkRouteContextDto {
    pub status: NetworkRouteStatus,
    pub interface_name: Option<String>,
    pub interface_index: Option<u32>,
    pub source_address: Option<String>,
    pub gateway_address: Option<String>,
    pub captured_at_ms: Option<u64>,
    pub age_ms: Option<u64>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct NetworkUdpDto {
    pub process_pid: u32,
    pub local_address: String,
    pub local_port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct NetworkProbeDto {
    pub state: NetworkProbeState,
    pub target_address: Option<String>,
    pub source_address: Option<String>,
    pub route_gateway_address: Option<String>,
    pub reason: Option<String>,
    pub successful_count: u32,
    pub eligible_attempt_count: u32,
    pub timeout_count: u32,
    pub unreachable_count: u32,
    pub error_count: u32,
    pub canceled_count: u32,
    pub latest_success_ms: Option<f64>,
    pub latest_success_at_ms: Option<u64>,
    pub p50_ms: Option<f64>,
    pub p95_ms: Option<f64>,
    pub p95_minus_p50_ms: Option<f64>,
    pub timeout_rate_percent: Option<f64>,
    pub samples: Vec<NetworkProbeSampleDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct NetworkProbeSampleDto {
    pub age_ms: u64,
    pub outcome: NetworkProbeOutcome,
    pub round_trip_ms: Option<f64>,
}
