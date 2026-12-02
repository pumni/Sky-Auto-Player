use super::profile::MaterializedInstrumentKeyProfile;
use super::scan_code::scan_codes_from_mask;
use crate::clock::QpcTicks;
use smallvec::SmallVec;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformSendResult {
    pub requested: u8,
    pub inserted: u8,
    pub started_ticks: QpcTicks,
    pub completed_ticks: Option<QpcTicks>,
    pub win32_error: u32,
    pub timing_error: Option<crate::clock::QpcError>,
}

/// Terminal Up transport evidence keeps a failed pre-call QPC sample absent
/// while still allowing the bounded safety release to reach SendInput.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TerminalUpTransportResult {
    pub requested: u8,
    pub inserted: u8,
    pub started_ticks: Option<QpcTicks>,
    pub completed_ticks: Option<QpcTicks>,
    pub win32_error: u32,
    pub timing_error: Option<crate::clock::QpcError>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalPacket {
    pub up_mask: u16,
    pub down_mask: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketPreparationError {
    Empty,
    InvalidMask,
    OverlappingDirections { overlap_mask: u16 },
}

impl fmt::Display for PacketPreparationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => formatter.write_str("physical packet is empty"),
            Self::InvalidMask => {
                formatter.write_str("physical packet contains an invalid key mask")
            }
            Self::OverlappingDirections { overlap_mask } => write!(
                formatter,
                "physical packet contains keys present in both directions: 0x{overlap_mask:04x}"
            ),
        }
    }
}

impl PhysicalPacket {
    pub const fn new(up_mask: u16, down_mask: u16) -> Self {
        Self { up_mask, down_mask }
    }

    pub const fn event_count(self) -> u8 {
        (self.up_mask.count_ones() + self.down_mask.count_ones()) as u8
    }

    pub const fn is_up_only(self) -> bool {
        self.down_mask == 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketRetryReason {
    None,
    ZeroProgress,
    PartialProgress { inserted_count: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendTransactionStatus {
    Complete,
    /// Packet validation failed before any Win32 syscall was attempted.
    PreparationRejected,
    ZeroProgress,
    PartialProgress,
    IntegrityLost,
    ClockFailureBeforeSend,
    ClockFailureAfterSend,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SendEvidence {
    pub requested_mask: u16,
    pub confirmed_mask: u16,
    pub skipped_mask: u16,
    pub first_inserted: u8,
    pub attempts: u8,
    pub zero_progress_retries: u8,
    pub retry_reason: PacketRetryReason,
    pub first_win32_error: Option<u32>,
    pub last_win32_error: Option<u32>,
    pub started_ticks: Option<QpcTicks>,
    pub completed_ticks: Option<QpcTicks>,
    pub timing_error: Option<crate::clock::QpcError>,
}

impl SendEvidence {
    pub fn duration_ticks(
        &self,
    ) -> Result<crate::clock::DurationTicks, sky_dispatch_core::time::TimeArithmeticError> {
        match (self.started_ticks, self.completed_ticks) {
            (Some(start), Some(end)) => end.checked_duration_since(start),
            _ => Err(sky_dispatch_core::time::TimeArithmeticError::NegativeOrder),
        }
    }
}

pub fn classify_send_status(
    inserted: usize,
    requested: usize,
    win32_error: u32,
    started_ticks: Option<QpcTicks>,
    completed_ticks: Option<QpcTicks>,
) -> SendTransactionStatus {
    let clock_missing = started_ticks.is_none() || completed_ticks.is_none();
    if clock_missing {
        if inserted > 0 {
            SendTransactionStatus::ClockFailureAfterSend
        } else {
            SendTransactionStatus::ClockFailureBeforeSend
        }
    } else if inserted != requested {
        if inserted == 0 {
            SendTransactionStatus::ZeroProgress
        } else {
            SendTransactionStatus::IntegrityLost
        }
    } else if win32_error != 0 {
        SendTransactionStatus::IntegrityLost
    } else {
        SendTransactionStatus::Complete
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SendTransactionOutcome {
    pub status: SendTransactionStatus,
    pub evidence: SendEvidence,
}

impl SendTransactionOutcome {
    pub fn is_success(&self) -> bool {
        matches!(self.status, SendTransactionStatus::Complete)
    }

    /// Transport is complete only when the sender's masks and single raw-call
    /// evidence account for every requested event. Callers that commit musical
    /// timing must also check `has_valid_sender_timing_evidence`.
    pub fn has_complete_evidence_for(&self, packet: PhysicalPacket) -> bool {
        let requested_mask = packet.up_mask | packet.down_mask;
        let requested = packet.event_count();
        self.status == SendTransactionStatus::Complete
            && requested != 0
            && self.evidence.requested_mask == requested_mask
            && self.evidence.confirmed_mask == requested_mask
            && self.evidence.skipped_mask == 0
            && self.evidence.first_inserted == requested
            && self.evidence.attempts == 1
            && self.evidence.zero_progress_retries == 0
            && self.evidence.retry_reason == PacketRetryReason::None
            && self.evidence.first_win32_error.is_none()
            && self.evidence.last_win32_error.is_none()
    }

    /// Raw transport can be complete even when the post-send QPC sample is
    /// absent. Cleanup keeps those dimensions independent: a full, internally
    /// consistent insertion moves keys to `needs_probe`, while musical timing
    /// still rejects the packet unless `has_valid_sender_timing_evidence` is
    /// also true.
    pub fn has_complete_raw_transport_for(&self, packet: PhysicalPacket) -> bool {
        let requested_mask = packet.up_mask | packet.down_mask;
        let requested_events = packet.event_count();
        requested_events != 0
            && matches!(
                self.status,
                SendTransactionStatus::Complete | SendTransactionStatus::ClockFailureAfterSend
            )
            && self.evidence.requested_mask == requested_mask
            && self.evidence.first_inserted == requested_events
            && self.evidence.attempts == 1
            && self.evidence.zero_progress_retries == 0
            && self.evidence.retry_reason == PacketRetryReason::None
            && self.evidence.skipped_mask == 0
            && self.evidence.first_win32_error.is_none()
            && self.evidence.last_win32_error.is_none()
    }

    /// Sender timing is usable only when both native QPC boundaries exist in
    /// order and the sender reported no timing error. This is independent of
    /// transport completeness so an inserted packet can remain tracked for
    /// cleanup while its timing proof is rejected.
    pub fn has_valid_sender_timing_evidence(&self) -> bool {
        self.evidence.timing_error.is_none() && self.evidence.duration_ticks().is_ok()
    }

    pub fn sent_scan_codes(&self) -> SmallVec<[u16; 15]> {
        scan_codes_from_mask(self.evidence.confirmed_mask)
    }

    pub fn skipped_duplicates(&self) -> SmallVec<[u16; 15]> {
        scan_codes_from_mask(self.evidence.skipped_mask)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAllOutcome {
    pub attempted_mask: u16,
    pub transport_anomaly: bool,
    pub released_successfully: bool,
    pub stuck_mask: u16,
    pub verification_inconclusive: bool,
    pub attempts: u8,
}

/// One bounded terminal cleanup attempt, with transport and clock evidence
/// kept independent. `raw_calls` is zero when preparation failed before the
/// Win32 syscall; otherwise it records the actual SendInput call count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerminalSendAttemptEvidence {
    pub raw_calls: u8,
    pub requested_events: u8,
    pub inserted_events: u8,
    pub win32_error: Option<u32>,
    pub started_ticks: Option<QpcTicks>,
    pub completed_ticks: Option<QpcTicks>,
    pub qpc_error: Option<crate::clock::QpcError>,
}

/// Physical-probe verdict after terminal cleanup. No obligations means no
/// probe was required; other variants reflect the final independent probe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalProbeVerdict {
    NotRequired,
    AllUp,
    Held(u16),
    Inconclusive(u16),
}

/// Positive foreground-loss observation made while a resumable cleanup drain
/// was otherwise valid. The physical probe result is retained when loss was
/// observed after probing so callers cannot downgrade Held/Inconclusive proof.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanupFocusWithheldStage {
    BeforeUp,
    BeforeProbe,
    AfterProbe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CleanupFocusWithheld {
    pub stage: CleanupFocusWithheldStage,
    /// True only when this drain positively observed the origin foreground
    /// before the later NotForeground result.
    pub foreground_restored_before_loss: bool,
    /// The actual independent probe result, if a probe ran before the loss.
    pub probe_observation: Option<TerminalProbeVerdict>,
}

/// State sampled by the worker-owned cleanup drain after each delay and at
/// the final sender boundary. A terminal drain in the background is limited
/// to one best-effort Up and retains the resulting journal residual.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CleanupDrainDecision {
    pub terminal_requested: bool,
    pub origin_foreground: bool,
}

impl Default for CleanupDrainDecision {
    fn default() -> Self {
        Self {
            terminal_requested: false,
            origin_foreground: true,
        }
    }
}

/// Terminal cleanup's three evidence dimensions without changing the public
/// release outcome or qualification/IPC schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalReleaseEvidence {
    pub release_outcome: ReleaseAllOutcome,
    pub send_attempts: SmallVec<[TerminalSendAttemptEvidence; 4]>,
    pub probe_verdict: TerminalProbeVerdict,
    pub needs_up_mask: u16,
    pub needs_probe_mask: u16,
}

/// Result of a tracked cleanup whose caller revalidates the immutable release
/// origin immediately before each physical Up attempt. A withheld attempt is
/// reported separately from `send_attempts`, which contains only admitted
/// sender calls and their raw transport/QPC evidence. Any interrupt/clock wait
/// failure during retry backoff is preserved in `wait_error` even if a bounded
/// terminal fallback subsequently reconciles the tracked release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuardedReleaseOutcome {
    pub release_outcome: ReleaseAllOutcome,
    pub send_attempts: SmallVec<[TerminalSendAttemptEvidence; 4]>,
    pub probe_verdict: TerminalProbeVerdict,
    pub withheld_reason: Option<String>,
    pub focus_withheld: Option<CleanupFocusWithheld>,
    pub wait_error: Option<String>,
    pub needs_up_mask: u16,
    pub needs_probe_mask: u16,
}

impl GuardedReleaseOutcome {
    pub fn terminal_evidence(&self) -> TerminalReleaseEvidence {
        TerminalReleaseEvidence {
            release_outcome: self.release_outcome.clone(),
            send_attempts: self.send_attempts.clone(),
            probe_verdict: self.probe_verdict,
            needs_up_mask: self.needs_up_mask,
            needs_probe_mask: self.needs_probe_mask,
        }
    }
}

impl ReleaseAllOutcome {
    pub fn attempted(&self) -> Vec<u16> {
        scan_codes_from_mask(self.attempted_mask)
            .into_iter()
            .collect()
    }

    pub fn stuck_keys(&self) -> Vec<u16> {
        scan_codes_from_mask(self.stuck_mask).into_iter().collect()
    }

    pub fn attempted_with_profile(&self, profile: &MaterializedInstrumentKeyProfile) -> Vec<u16> {
        profile.scan_codes_from_mask(self.attempted_mask).into_vec()
    }

    pub fn stuck_keys_with_profile(&self, profile: &MaterializedInstrumentKeyProfile) -> Vec<u16> {
        profile.scan_codes_from_mask(self.stuck_mask).into_vec()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhysicalKeyPreflightError {
    UserHeld(Vec<u16>),
    VerificationInconclusive,
    FocusLostDuringProbe,
}

impl fmt::Display for PhysicalKeyPreflightError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UserHeld(keys) => write!(
                f,
                "instrument keys are physically held before playback: {keys:?}"
            ),
            Self::VerificationInconclusive => {
                f.write_str("instrument key physical-state verification was inconclusive")
            }
            Self::FocusLostDuringProbe => {
                f.write_str("Sky lost foreground focus during instrument key preflight")
            }
        }
    }
}
