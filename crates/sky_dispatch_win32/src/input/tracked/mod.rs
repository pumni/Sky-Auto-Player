mod cleanup;
mod packet_send;
mod preflight;
mod state;

use super::ReleaseOwnerProof;
use super::outcome::TerminalSendAttemptEvidence;
use super::profile::MaterializedInstrumentKeyProfile;
use smallvec::SmallVec;

pub(super) type CleanupAttemptAdmission<'a> =
    dyn FnMut(u16, &ReleaseOwnerProof) -> Result<(), String> + 'a;

#[cfg(any(test, feature = "test-support"))]
pub type CustomEmitterFn =
    Box<dyn Fn(&[u16], bool) -> super::outcome::PlatformSendResult + Send + Sync>;

#[cfg(any(test, feature = "test-support"))]
pub type CustomPacketEmitterFn = Box<
    dyn Fn(super::outcome::PhysicalPacket) -> super::outcome::SendTransactionOutcome + Send + Sync,
>;

#[cfg(test)]
pub(crate) type CustomTerminalUpEmitterFn = Box<
    dyn Fn(super::outcome::PhysicalPacket) -> super::outcome::TerminalUpTransportResult
        + Send
        + Sync,
>;

/// Test-only deterministic physical probe used by the cleanup FSM.
///
/// The signature receives the still-unresolved mask and the transport-confirmed
/// mask so a test can model transport progress across retry attempts. When no
/// probe is installed, a custom emitter must never synthesize a physical
/// verdict; the probe resolves to Inconclusive (fail-closed).
#[cfg(any(test, feature = "test-support"))]
pub type CustomProbeFn =
    Box<dyn Fn(u16, u16) -> super::physical::InstrumentPhysicalState + Send + Sync>;

#[cfg(any(test, feature = "test-support"))]
pub type PhysicalStudyHook = Box<dyn Fn(u16) + Send + Sync>;

#[cfg(any(test, feature = "test-support"))]
pub type PreflightPhysicalMaskProbe = Box<dyn Fn() -> u16 + Send + Sync>;

#[cfg(any(test, feature = "test-support"))]
pub type ModifierKeyStateQuery = Box<dyn Fn(i32) -> i16 + Send + Sync>;

/// Test-only deterministic monotonic clock and event-wait seam for tracked
/// cleanup retry backoff. Production paths borrow the worker's `OwnedEvent`
/// directly and never install this seam.
#[cfg(any(test, feature = "test-support"))]
pub trait CleanupBackoffSeam: Send + Sync {
    /// Current monotonic time in nanoseconds, or `None` to simulate a
    /// monotonic clock/deadline fault.
    fn monotonic_now_ns(&self) -> Option<u64>;

    /// Wait up to `timeout` for a lifecycle interrupt. Returns `Ok(true)` on
    /// signal, `Ok(false)` on timeout, or `Err(win32_error)` on wait failure.
    fn wait_timeout(&self, timeout: std::time::Duration) -> Result<bool, u32>;

    /// Bounded remaining-delay sleep fallback invoked at most once per round
    /// after an event-wait or monotonic-deadline failure.
    fn fallback_sleep(&self, duration: std::time::Duration);
}

/// Test-only observation seam on the real `OwnedEvent::wait_timeout` call
/// during cleanup retry backoff. Observes real OS wait arming and returned
/// wait results (`Ok(true)` signal consumed vs `Ok(false)` timeout) without
/// replacing or altering the real `OwnedEvent` wait.
#[cfg(any(test, feature = "test-support"))]
pub trait CleanupBackoffObserver: std::fmt::Debug + Send + Sync {
    fn before_wait(&self, attempt_idx: usize, remaining: std::time::Duration);
    fn after_wait(
        &self,
        attempt_idx: usize,
        result: Result<bool, u32>,
        signal_generation_after: u64,
    );
}

#[cfg(any(test, feature = "test-support"))]
use std::sync::Arc;
#[cfg(any(test, feature = "test-support"))]
use std::sync::atomic::AtomicBool;

#[derive(Default)]
pub struct TrackedKeyState {
    pub(crate) instrument_key_profile: MaterializedInstrumentKeyProfile,
    /// One immutable owner proof retained by this worker/session. Key masks
    /// never carry their own copies of process authority.
    pub(crate) session_release_owner: Option<ReleaseOwnerProof>,
    pub active_mask: u16,
    pub possibly_active_mask: u16,
    pub failed_release_mask: u16,
    pub in_flight_mask: u16,
    /// Keys whose safety Up transport completed and now only need an
    /// independent physical-state probe. These bits are never resent.
    pub needs_probe_mask: u16,
    /// Cumulative release-FSM send attempts for this worker-owned backend.
    /// This includes distinct resumable and terminal cleanup operations.
    pub release_attempts_total: u64,
    /// Monotonic count of raw Up syscalls executed during terminal cleanup
    /// across the worker's terminal lifetime (in-loop anomaly drain + finalizer).
    pub(crate) terminal_raw_up_invocations: u8,
    /// Monotonic count of background raw Up syscalls executed during terminal cleanup
    /// across the worker's terminal lifetime.
    pub(crate) terminal_background_raw_up_invocations: u8,
    /// Cumulative send attempt evidence collected across terminal cleanup
    /// invocations for this worker session.
    pub(crate) cumulative_terminal_send_attempts: SmallVec<[TerminalSendAttemptEvidence; 4]>,
    pub last_error: Option<String>,
    pub keys_dropped: u64,
    pub chord_split_events: u64,
    pub sendinput_partial_events: u64,
    pub sendinput_zero_progress_failures: u64,
    pub chords_rejected: u64,
    pub authored_keys_rejected: u64,
    pub keys_inserted_before_failure: u64,
    pub keys_rolled_back: u64,
    pub rollback_residue_keys: u64,
    pub timing_error: Option<crate::clock::QpcError>,
    #[cfg(any(test, feature = "test-support"))]
    pub custom_emitter: Option<CustomEmitterFn>,
    #[cfg(any(test, feature = "test-support"))]
    pub custom_packet_emitter: Option<CustomPacketEmitterFn>,
    #[cfg(test)]
    pub(crate) custom_terminal_up_emitter: Option<CustomTerminalUpEmitterFn>,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) custom_probe: Option<CustomProbeFn>,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) physical_study_hook: Option<PhysicalStudyHook>,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) use_actual_pre_call_clock_for_test: bool,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) preflight_physical_mask_probe: Option<PreflightPhysicalMaskProbe>,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) modifier_key_state_query: Option<ModifierKeyStateQuery>,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) force_modifier_inconclusive: bool,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) force_preflight_failure: Option<Arc<AtomicBool>>,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) force_preflight_focus_loss: Option<Arc<AtomicBool>>,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) force_preflight_user_held_mask: Option<u16>,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) prepared_packet_ambiguity_mask: Option<u16>,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) prepared_send_panic_point: Option<PreparedSendPanicPoint>,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) custom_cleanup_backoff: Option<Arc<dyn CleanupBackoffSeam>>,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) cleanup_backoff_observer: Option<Arc<dyn CleanupBackoffObserver>>,
    qpc_clock: Option<crate::clock::QpcClock>,
}

#[cfg(any(test, feature = "test-support"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreparedSendPanicPoint {
    BeforeSenderAuthority,
    AfterJournalBeforeSyscall,
    AfterSenderReturn,
    AfterStateCommit,
}
