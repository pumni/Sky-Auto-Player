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
        #[serde(rename = "sourceAddress")]
        source_address: String,
        #[serde(rename = "remoteAddress")]
        remote_address: String,
        #[serde(rename = "remotePort")]
        remote_port: u16,
    },
    StopGateway,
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
        #[serde(rename = "sourceAddress")]
        source_address: String,
        #[serde(rename = "remoteAddress")]
        remote_address: String,
        #[serde(rename = "remotePort")]
        remote_port: u16,
    },
    StopGateway,
}

impl From<StrictNetworkProbeAction> for NetworkProbeAction {
    fn from(action: StrictNetworkProbeAction) -> Self {
        match action {
            StrictNetworkProbeAction::StartGateway {
                adapter_id,
                target_address,
                source_address,
                remote_address,
                remote_port,
            } => Self::StartGateway {
                adapter_id,
                target_address,
                source_address,
                remote_address,
                remote_port,
            },
            StrictNetworkProbeAction::StopGateway => Self::StopGateway,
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
    pub endpoint_status: NetworkEndpointStatus,
    pub endpoint_reason: Option<String>,
    pub tcp_connections: Vec<NetworkTcpDto>,
    pub gateway_probe: NetworkProbeDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct NetworkTcpDto {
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
    pub interface_id: Option<String>,
    pub interface_name: Option<String>,
    pub source_address: Option<String>,
    pub gateway_address: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct NetworkProbeDto {
    pub state: NetworkProbeState,
    pub target_address: Option<String>,
    pub reason: Option<String>,
    pub successful_count: u32,
    pub eligible_attempt_count: u32,
    pub timeout_count: u32,
    pub p50_ms: Option<f64>,
    pub p95_minus_p50_ms: Option<f64>,
    pub timeout_rate_percent: Option<f64>,
}
