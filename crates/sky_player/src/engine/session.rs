use super::config::{AdmittedNativeSessionOptions, EffectiveRuntimePolicy, NativeSessionOptions};
use super::shared::{
    PauseControl, SessionCommands, SessionLifecycle, SessionPublication, SessionShared,
    SessionTarget, StartupAbortReason, StartupPhase, SupervisorLeaseState, SystemPowerEndpoint,
};
use super::worker::Worker;
use super::*;
use crate::engine::config::{MIN_PRODUCTION_PREROLL_US, TimingOptions, validate_timing_constants};
use crate::engine::target::OwnerIdentityFailure;
use crate::engine::{EnginePollSnapshot, EnginePollStatus, WorkerProgressState};
#[cfg(any(test, feature = "test-support", feature = "real-input-acceptance"))]
use sky_dispatch_core::accounting::GenerationAccounting;
use sky_dispatch_win32::focus::foreground_watcher::ForegroundLossSink;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex as StdMutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerIdentityPollResult {
    CurrentValid,
    CurrentInvalid,
}

/// Lifecycle evidence exported only to the explicitly enabled native
/// acceptance executable. QPC values are observed by the playback worker;
/// caller-side process launch and post-join reporting timestamps are not
/// substituted for these event boundaries.
#[cfg(feature = "real-input-acceptance")]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NativeAcceptanceLifecycleEvidence {
    pub playback_armed_qpc_ticks: Option<u64>,
    pub worker_release_verified_qpc_ticks: Option<u64>,
    pub raw_up_syscall_count: Option<u64>,
}

fn join_thread_until(
    handle: &mut Option<std::thread::JoinHandle<()>>,
    started: Instant,
    timeout: Duration,
    panic_message: &'static str,
) -> Result<bool, String> {
    loop {
        match handle.as_ref() {
            None => return Ok(true),
            Some(thread) if thread.is_finished() => {
                handle
                    .take()
                    .expect("finished thread handle remains present")
                    .join()
                    .map_err(|_| panic_message.to_string())?;
                return Ok(true);
            }
            Some(_) => {}
        }

        let remaining = timeout.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return Ok(false);
        }
        // The completion condition is published immediately before the
        // wrapper thread returns. A waiter can observe that publication while
        // JoinHandle::is_finished is still false. Keep waiting within the
        // caller's original deadline instead of reporting a premature timeout.
        std::thread::sleep(remaining.min(Duration::from_millis(1)));
    }
}

fn publish_focus_hint(
    focus_active: &AtomicBool,
    pause_control: &PauseControl,
    interrupt: &OwnedEvent,
    focus_required: bool,
    active: bool,
    loss_already_recorded: bool,
) {
    let previous = focus_active.swap(active, Ordering::AcqRel);
    if focus_required && previous && !active && !loss_already_recorded {
        let _ = pause_control.observe_focus_loss();
    }
    if previous != active || (focus_required && previous && !active && loss_already_recorded) {
        let _ = interrupt.signal();
    }
}

struct SessionFocusLossSink {
    pause_control: Arc<PauseControl>,
    interrupt: Arc<OwnedEvent>,
    focus_required: bool,
}

impl ForegroundLossSink for SessionFocusLossSink {
    fn observed_focus_loss(&self) {
        if self.focus_required {
            let _ = self.pause_control.observe_focus_loss();
            let _ = self.interrupt.signal();
        }
    }
}

fn signal_supervisor_expiry(shared: &SessionShared) {
    signal_supervisor_expiry_with_reason(shared, "supervisor_lease_expired");
}

pub(crate) fn signal_supervisor_expiry_with_reason(
    shared: &SessionShared,
    reason: &'static str,
) -> bool {
    if shared
        .commands
        .supervisor_expiry_signaled
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return false;
    }
    let code = match reason {
        "supervisor_lease_expired" => crate::engine::shared::SUPERVISOR_EXPIRY_REASON_LEASE_EXPIRED,
        "supervisor_unwind_or_exit" => {
            crate::engine::shared::SUPERVISOR_EXPIRY_REASON_UNWIND_OR_EXIT
        }
        _ => 255,
    };
    shared
        .commands
        .supervisor_expiry_reason_code
        .store(code, Ordering::Release);
    shared
        .commands
        .system_power
        .cancel_prearm(StartupAbortReason::SupervisorLeaseExpired);
    shared.commands.supervisor_expired.latch_expired();
    shared
        .commands
        .panic_requested
        .store(true, Ordering::Release);
    // Prompt one-winner safety wake occurs BEFORE any lock acquisition or formatting:
    let _ = shared.commands.interrupt.signal();
    if let Some(wake) = shared
        .publication
        .supervisor_wake
        .lock()
        .as_ref()
        .and_then(std::sync::Weak::upgrade)
    {
        let _ = wake.signal();
    }

    // Publication of diagnostic metrics occurs after the safety interrupt has unblocked the worker:
    let metrics = &shared.publication.metrics;
    if let Some(mut trigger) = metrics.terminal_trigger_reason.try_lock()
        && trigger.is_none()
    {
        *trigger = Some(reason.to_string());
    }
    true
}

/// Minimal supervisor lifetime guard.
///
/// Detects unexpected exit, thread unwind, or unhandled panic while the
/// playback session is active. If dropped without being disarmed, it publishes
/// the terminal reason and signals panic-release exactly once.
pub struct SupervisorLifetimeGuard {
    shared: Arc<SessionShared>,
    disarmed: Arc<AtomicBool>,
}

impl SupervisorLifetimeGuard {
    pub(super) fn new(shared: Arc<SessionShared>, disarmed: Arc<AtomicBool>) -> Self {
        Self { shared, disarmed }
    }

    /// Disarm the lifetime guard on intentional shutdown (e.g. Quit, Skip,
    /// or normal completion).
    pub fn disarm(&self) {
        self.disarmed.store(true, Ordering::Release);
    }

    pub fn is_disarmed(&self) -> bool {
        self.disarmed.load(Ordering::Acquire)
    }
}

impl Drop for SupervisorLifetimeGuard {
    fn drop(&mut self) {
        if !self.disarmed.load(Ordering::Acquire) {
            signal_supervisor_expiry_with_reason(&self.shared, "supervisor_unwind_or_exit");
        }
    }
}

fn supervisor_watchdog_loop(
    shared: Arc<SessionShared>,
    qpc_clock: QpcClock,
    lease_timeout_ticks: DurationTicks,
) {
    let (done_lock, done_cv) = &shared.lifecycle.completed;
    let Ok(mut done) = done_lock.lock() else {
        signal_supervisor_expiry(&shared);
        return;
    };

    while !*done {
        let now_ticks = match qpc_clock.now() {
            Ok(ticks) => ticks,
            Err(_) => {
                signal_supervisor_expiry(&shared);
                return;
            }
        };
        match super::worker::supervisor_lease_expired(
            now_ticks,
            lease_timeout_ticks,
            &shared.commands.supervisor_expired,
        ) {
            Ok(true) | Err(_) => {
                signal_supervisor_expiry(&shared);
                return;
            }
            Ok(false) => {}
        }

        let heartbeat = shared.commands.supervisor_expired.last_progress_ticks();
        let remaining_ticks = if heartbeat == 0 || heartbeat >= now_ticks.as_u64() {
            lease_timeout_ticks.as_u64()
        } else {
            lease_timeout_ticks
                .as_u64()
                .saturating_sub(now_ticks.as_u64().saturating_sub(heartbeat))
        };
        let remaining_us = qpc_clock
            .duration_to_us(DurationTicks::from_raw(remaining_ticks))
            .unwrap_or(1)
            .max(1);
        let wait_result = done_cv.wait_timeout(done, Duration::from_micros(remaining_us));
        match wait_result {
            Ok((next_done, _)) => done = next_done,
            Err(_) => {
                signal_supervisor_expiry(&shared);
                return;
            }
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
fn wait_for_watchdog_release_or_completion(
    shared: &Arc<SessionShared>,
    hook: Option<&super::config::StartupOrderingHook>,
) {
    let Some(hook) = hook else { return };
    hook.hold_watchdog_before_check();
    if !hook.watchdog_is_held() {
        return;
    }

    let (done_lock, done_cv) = &shared.lifecycle.completed;
    let Ok(mut done) = done_lock.lock() else {
        signal_supervisor_expiry(shared);
        return;
    };
    while hook.watchdog_is_held() && !*done {
        match done_cv.wait_timeout(done, Duration::from_millis(1)) {
            Ok((next_done, _)) => done = next_done,
            Err(_) => {
                signal_supervisor_expiry(shared);
                return;
            }
        }
    }
}

pub(crate) fn validate_native_timing_contract(timing: &TimingOptions) -> Result<(), String> {
    let expected_min_hold_us = timing
        .frame_base_hold_us
        .checked_add(timing.timing_margin_us)
        .ok_or_else(|| {
            "native timing contract overflow: frame_base_hold_us + timing_margin_us".to_string()
        })?;
    if timing.min_hold_us != expected_min_hold_us {
        return Err(format!(
            "native timing contract mismatch: min_hold_us is {}, expected frame_base_hold_us + timing_margin_us = {expected_min_hold_us}",
            timing.min_hold_us
        ));
    }

    Ok(())
}

pub struct NativeDispatchSession {
    config: Mutex<Option<AdmittedNativeSessionOptions>>,
    qpc_clock: QpcClock,
    observer_enabled: bool,
    focus_required: bool,
    generation_count: u64,
    shared: Arc<SessionShared>,
    supervisor_lease_timeout_us: u64,
    supervisor_lease_timeout_ticks: AtomicU64,
    supervisor_disarmed: Arc<AtomicBool>,
    thread_handle: Mutex<Option<std::thread::JoinHandle<()>>>,
    watchdog_handle: Mutex<Option<std::thread::JoinHandle<()>>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemPowerSnapshot {
    pub suspended: bool,
    pub down_blocked: bool,
    pub suspend_notifications: u64,
    pub resume_notifications: u64,
    pub duplicate_notifications: u64,
}

impl NativeDispatchSession {
    fn startup_active(&self) -> bool {
        matches!(
            self.shared.lifecycle.lifecycle.load(Ordering::Acquire),
            LIFECYCLE_STARTING | LIFECYCLE_RUNNING
        )
    }

    pub fn new(options: NativeSessionOptions) -> Result<Self, String> {
        let endpoint = SystemPowerEndpoint::new()?;
        Self::new_with_power_endpoint(options, endpoint)
    }

    /// Construct a physical session with its exact target and retained owner
    /// process authority already bound. Production desktop callers use this
    /// constructor before Arm; the target cannot be rebound afterward.
    pub fn new_with_bound_window_identity(
        options: NativeSessionOptions,
        authority: sky_dispatch_win32::focus::WindowIdentityAuthority,
    ) -> Result<Self, String> {
        let endpoint = SystemPowerEndpoint::new()?;
        Self::new_with_bound_window_identity_and_power_endpoint(options, endpoint, authority)
    }

    /// Variant used when the owning desktop already has a process-level power
    /// endpoint. The HWND/PID/process object are admitted as one constructor
    /// value before worker startup.
    pub fn new_with_bound_window_identity_and_power_endpoint(
        options: NativeSessionOptions,
        power_endpoint: Arc<SystemPowerEndpoint>,
        authority: sky_dispatch_win32::focus::WindowIdentityAuthority,
    ) -> Result<Self, String> {
        Self::new_with_power_endpoint_and_authority(options, power_endpoint, Some(authority))
    }

    /// Test and native acceptance constructor for the same pre-bound target
    /// shape used by production.
    #[cfg(any(test, feature = "test-support"))]
    pub fn new_with_bound_window_identity_for_test(
        options: NativeSessionOptions,
        authority: sky_dispatch_win32::focus::WindowIdentityAuthority,
    ) -> Result<Self, String> {
        let endpoint = SystemPowerEndpoint::new()?;
        Self::new_with_bound_window_identity_and_power_endpoint(options, endpoint, authority)
    }

    pub fn new_with_power_endpoint(
        options: NativeSessionOptions,
        power_endpoint: Arc<SystemPowerEndpoint>,
    ) -> Result<Self, String> {
        Self::new_with_power_endpoint_and_authority(options, power_endpoint, None)
    }

    fn new_with_power_endpoint_and_authority(
        mut options: NativeSessionOptions,
        power_endpoint: Arc<SystemPowerEndpoint>,
        owner_authority: Option<sky_dispatch_win32::focus::WindowIdentityAuthority>,
    ) -> Result<Self, String> {
        power_endpoint.reset_for_new_session()?;
        validate_timing_constants()?;
        validate_native_timing_contract(&options.timing)?;
        // This is the authoritative native admission boundary. Direct native
        // callers must not be able to construct a session that can only fail
        // after the worker has started.
        let qpc_clock = QpcClock::initialize()
            .map_err(|error| format!("QPC admission failed before session creation: {error:?}"))?;
        if !options
            .schedule
            .is_compatible(qpc_clock.frequency_hz(), options.timing.min_hold_us)
        {
            return Err(
                "prepared dispatch plan no longer matches the QPC domain or hold policy"
                    .to_string(),
            );
        }
        let total_us = options.schedule.total_us();
        let generation_count = options.schedule.generation_count();
        if !cfg!(windows) && matches!(&options.backend, BackendConfig::Production) {
            return Err("production native dispatch is supported only on Windows".to_string());
        }
        let profile_spec = options
            .instrument_key_profile
            .take()
            .unwrap_or_else(sky_dispatch_win32::input::InstrumentKeyProfileSpec::canonical);
        let instrument_key_profile =
            sky_dispatch_win32::input::InstrumentKeyProfile::try_from_spec(profile_spec)
                .map(sky_dispatch_win32::input::MaterializedInstrumentKeyProfile::from_validated)
                .map_err(|error| format!("native instrument profile admission failed: {error}"))?;
        instrument_key_profile
            .validate_ordered_slot_mapping(options.schedule.key_registry().scan_codes())
            .map_err(|error| format!("native instrument profile admission failed: {error}"))?;
        let initial_heartbeat_ticks = qpc_clock
            .now()
            .map_err(|error| format!("QPC admission failed before session creation: {error:?}"))?;
        let supervisor_lease_timeout_us = options.wait.supervisor_lease_timeout_us;
        let interrupt = power_endpoint.interrupt();
        let observer_enabled = EffectiveRuntimePolicy::for_native(&options).observer_enabled;
        let require_owner_identity =
            options.focus.require_focus && matches!(&options.backend, BackendConfig::Production);
        #[cfg(not(any(test, feature = "test-support")))]
        if require_owner_identity && owner_authority.is_none() {
            return Err(
                "production focus sessions require a bound window identity at construction"
                    .to_string(),
            );
        }
        let target = if let Some(authority) = owner_authority {
            if !options.focus.require_focus {
                return Err(
                    "a bound window identity requires focus admission for this session".into(),
                );
            }
            let identity = authority.identity();
            let hwnd = identity.hwnd;
            let owner_pid = identity.owner_pid;
            if hwnd == 0 || owner_pid == 0 {
                return Err("bound window identity is missing its HWND or owner PID".into());
            }
            if authority.continuity()
                != sky_dispatch_win32::focus::WindowIdentityContinuity::Continuous
            {
                return Err("bound window process identity is not continuous".into());
            }
            let target = SessionTarget::new(hwnd, 1, options.focus.require_focus);
            target.require_owner_identity();
            if !target.bind_owner_identity_authority(hwnd, 1, owner_pid, Arc::new(authority)) {
                return Err("window identity could not bind during session construction".into());
            }
            target
        } else {
            let target = SessionTarget::new(0, 0, options.focus.require_focus);
            if require_owner_identity {
                target.require_owner_identity();
            }
            target
        };
        let metrics = Arc::new(SharedMetrics::default());
        metrics.configure_qpc_clock(qpc_clock);
        *metrics.requested_priority_mode.lock() = "unknown".to_string();
        *metrics.requested_wait_policy.lock() = "unknown".to_string();
        *metrics.effective_wait_policy.lock() = "unknown".to_string();
        let mut initial_metrics = metrics.snapshot.load(qpc_clock);
        initial_metrics.total_us = total_us;
        let _ = metrics.snapshot.try_publish_dispatch(initial_metrics);
        let shared = Arc::new(SessionShared {
            commands: SessionCommands {
                interrupt,
                system_power: power_endpoint.state(),
                pause_control: Arc::new(PauseControl::default()),
                quit_requested: AtomicBool::new(false),
                skip_requested: AtomicBool::new(false),
                panic_requested: AtomicBool::new(false),
                supervisor_expired: SupervisorLeaseState::new(initial_heartbeat_ticks),
                supervisor_expiry_signaled: AtomicBool::new(false),
                supervisor_expiry_reason_code: AtomicU8::new(0),
                // Supervisor-published focus state is the precision-path hint;
                // final admission revalidates target and bound owner atomics.
                focus_active: AtomicBool::new(true),
                #[cfg(any(test, feature = "test-support"))]
                command_timing: CommandTimingState::default(),
            },
            target,
            lifecycle: SessionLifecycle {
                lifecycle: AtomicU8::new(LIFECYCLE_NEW),
                terminal_outcome: AtomicU8::new(OUTCOME_NONE),
                completed: (StdMutex::new(false), Condvar::new()),
            },
            publication: SessionPublication {
                metrics,
                progress_clock: super::shared::SharedProgressClock::default(),
                telemetry_output: Mutex::new(None),
                priority_acquired: Mutex::new("pending".to_string()),
                startup_priority_mode_acquired: Mutex::new("pending".to_string()),
                startup_power_guard_acquired: AtomicBool::new(false),
                startup_requested_ticks: AtomicU64::new(0),
                epoch_qpc: AtomicU64::new(0),
                pre_roll_us: AtomicU64::new(0),
                startup_ready_ticks: AtomicU64::new(0),
                startup_latency_us: AtomicU64::new(0),
                worker_progress: AtomicU8::new(WorkerProgressState::Starting as u8),
                supervisor_wake: Mutex::new(None),
            },
        });
        let admitted_options = AdmittedNativeSessionOptions {
            options,
            instrument_key_profile,
        };
        Ok(Self {
            observer_enabled,
            qpc_clock,
            focus_required: admitted_options.options.focus.require_focus,
            config: Mutex::new(Some(admitted_options)),
            generation_count,
            shared,
            supervisor_lease_timeout_us,
            supervisor_lease_timeout_ticks: AtomicU64::new(0),
            supervisor_disarmed: Arc::new(AtomicBool::new(false)),
            thread_handle: Mutex::new(None),
            watchdog_handle: Mutex::new(None),
        })
    }

    /// Read the per-session worker evidence used by the native qualification
    /// binary. Missing QPC or sender evidence remains `None` and must not be
    /// interpreted as a zero-duration release or zero-syscall success.
    #[cfg(feature = "real-input-acceptance")]
    pub fn native_acceptance_lifecycle_evidence(&self) -> NativeAcceptanceLifecycleEvidence {
        let metrics = &self.shared.publication.metrics;
        let nonzero_ticks = |ticks: u64| (ticks != 0).then_some(ticks);
        NativeAcceptanceLifecycleEvidence {
            playback_armed_qpc_ticks: nonzero_ticks(
                metrics.playback_armed_qpc_ticks.load(Ordering::Acquire),
            ),
            worker_release_verified_qpc_ticks: nonzero_ticks(
                metrics
                    .terminal_release_verified_qpc_ticks
                    .load(Ordering::Acquire),
            ),
            raw_up_syscall_count: metrics
                .terminal_release_raw_up_syscall_count_available
                .load(Ordering::Acquire)
                .then(|| {
                    metrics
                        .terminal_release_raw_up_syscall_count
                        .load(Ordering::Acquire)
                }),
        }
    }

    fn live_projection(&self) -> (((u64, bool), u64), super::shared::StartupSnapshot) {
        let startup = self.shared.commands.system_power.startup_snapshot();
        let metrics_paused = self
            .shared
            .publication
            .metrics
            .is_paused
            .load(Ordering::Relaxed);
        let anchor = self.shared.publication.progress_clock.load();
        let exposed_paused = anchor
            .map(|value| value.paused && !value.frozen)
            .unwrap_or(metrics_paused);
        if !startup.armed_published {
            return (((0, exposed_paused), 0), startup);
        }
        let Ok(qpc_clock) = QpcClock::initialize() else {
            return (((0, exposed_paused), 0), startup);
        };
        let Ok(now_qpc) = qpc_clock.now() else {
            return (((0, exposed_paused), 0), startup);
        };
        let elapsed_us = anchor
            .map(|value| value.elapsed_us(now_qpc, qpc_clock))
            .unwrap_or_default();
        let pre_roll_remaining_us = self.pre_roll_remaining_at(now_qpc, anchor, qpc_clock);
        (
            ((elapsed_us, exposed_paused), pre_roll_remaining_us),
            startup,
        )
    }

    fn reject_target_admission(&self, reason: StartupAbortReason, error: String) -> String {
        self.shared.target.invalidate_target();
        self.shared.commands.system_power.cancel_prearm(reason);
        let _ = self.shared.commands.interrupt.signal();

        if self
            .shared
            .lifecycle
            .lifecycle
            .compare_exchange(
                LIFECYCLE_NEW,
                LIFECYCLE_STARTING,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
        {
            let metrics = &self.shared.publication.metrics;
            *metrics.last_error.lock() = Some(error.clone());
            *metrics.terminal_error.lock() = Some(error.clone());
            *metrics.terminal_trigger_reason.lock() = Some(match reason {
                StartupAbortReason::TargetInvalidated => {
                    "target_authority_invalidated_during_preparation".to_string()
                }
                StartupAbortReason::OwnerInvalidated => {
                    "owner_authority_invalidated_during_preparation".to_string()
                }
                _ => "target_admission_failed_before_arm".to_string(),
            });
            self.shared
                .lifecycle
                .terminal_outcome
                .store(OUTCOME_ERROR, Ordering::Release);
            self.shared
                .lifecycle
                .lifecycle
                .store(LIFECYCLE_FINISHED, Ordering::Release);
            self.config.lock().take();
            let (done_lock, done_cv) = &self.shared.lifecycle.completed;
            if let Ok(mut done) = done_lock.lock() {
                *done = true;
                done_cv.notify_all();
            }
        }

        error
    }

    fn validate_target_for_arm(&self) -> Result<(), (StartupAbortReason, String)> {
        let Some((hwnd, generation)) = self.shared.target.load_stable() else {
            return Err((
                StartupAbortReason::TargetInvalidated,
                "a fixed target HWND must be bound before Arm".into(),
            ));
        };
        if hwnd == 0 || generation == 0 || !self.shared.target.is_valid() {
            return Err((
                StartupAbortReason::TargetInvalidated,
                "the fixed session target is invalid before Arm".into(),
            ));
        }

        let owner_pid = match self.shared.target.owner_identity_status(generation) {
            super::target::OwnerIdentityStatus::Bound(pid) if pid != 0 => pid,
            _ => {
                return Err((
                    StartupAbortReason::OwnerInvalidated,
                    "a verified target owner must be bound before Arm".into(),
                ));
            }
        };

        if self.shared.target.owner_process_identity_required() {
            let Some(authority) = self
                .shared
                .target
                .owner_authority_for_generation(generation)
            else {
                return Err((
                    StartupAbortReason::OwnerInvalidated,
                    "a retained process identity must be bound before Arm".into(),
                ));
            };
            let identity = authority.identity();
            if identity.hwnd != hwnd || identity.owner_pid != owner_pid {
                return Err((
                    StartupAbortReason::OwnerInvalidated,
                    "the retained process identity does not match the bound HWND/PID".into(),
                ));
            }
            let continuity = authority.continuity();
            if continuity != sky_dispatch_win32::focus::WindowIdentityContinuity::Continuous {
                return Err((
                    StartupAbortReason::OwnerInvalidated,
                    format!(
                        "the bound process identity is not continuous before Arm: {continuity:?}"
                    ),
                ));
            }
        }

        if !self.shared.target.is_valid()
            || self.shared.target.load_stable() != Some((hwnd, generation))
            || !matches!(
                self.shared.target.owner_identity_status(generation),
                super::target::OwnerIdentityStatus::Bound(pid) if pid == owner_pid
            )
        {
            return Err((
                StartupAbortReason::OwnerInvalidated,
                "the bound target/owner proof changed during Arm admission".into(),
            ));
        }
        Ok(())
    }

    #[cfg(any(test, feature = "test-support"))]
    fn reject_owner_binding(&self, error: String) -> String {
        if self.focus_required {
            self.reject_target_admission(StartupAbortReason::OwnerInvalidated, error)
        } else {
            error
        }
    }

    pub fn arm(&self, requested_pre_roll_us: u64) -> Result<(), String> {
        // LIFECYCLE_STARTING records worker launch, not input activation. The
        // startup publication state remains the linearization gate until its
        // Ready-to-Armed CAS succeeds, so Quit/Skip accepted in New or during
        // preparation cannot be overwritten by this arm request.
        if self.shared.lifecycle.lifecycle.load(Ordering::Acquire) != LIFECYCLE_NEW {
            return Err("session cannot start after target admission has closed".into());
        }
        validate_timing_constants()?;
        let qpc_clock = QpcClock::initialize()
            .map_err(|error| format!("QPC arm admission failed: {error:?}"))?;
        let effective_pre_roll_us = requested_pre_roll_us.max(MIN_PRODUCTION_PREROLL_US);
        qpc_clock
            .duration_from_us(effective_pre_roll_us)
            .map_err(|error| format!("pre-roll conversion failed: {error:?}"))?;
        let requested_qpc = qpc_clock
            .now()
            .map_err(|error| format!("QPC arm sample failed: {error:?}"))?;
        let lease_timeout_ticks = qpc_clock
            .duration_from_us(self.supervisor_lease_timeout_us)
            .map_err(|error| format!("lease timeout conversion failed: {error:?}"))?;

        #[cfg(any(test, feature = "test-support"))]
        {
            let mock_focus_session = self.config.lock().as_ref().is_some_and(|admitted| {
                admitted.options.focus.require_focus
                    && matches!(&admitted.options.backend, BackendConfig::Mock { .. })
            });
            if self.focus_required
                && mock_focus_session
                && let Some((hwnd, generation)) = self.shared.target.load_stable()
                && matches!(
                    self.shared.target.owner_identity_status(generation),
                    super::target::OwnerIdentityStatus::NotRequired
                        | super::target::OwnerIdentityStatus::Missing
                )
            {
                let _ = self.shared.target.bind_owner_identity(hwnd, generation, 1);
            }
        }

        if self.focus_required
            && let Err((reason, error)) = self.validate_target_for_arm()
        {
            return Err(self.reject_target_admission(reason, error));
        }

        self.shared
            .lifecycle
            .lifecycle
            .compare_exchange(
                LIFECYCLE_NEW,
                LIFECYCLE_STARTING,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .map_err(|state| format!("session cannot start from lifecycle state {state}"))?;
        let Some(config) = self.config.lock().take() else {
            self.shared
                .lifecycle
                .lifecycle
                .store(LIFECYCLE_POISONED, Ordering::Release);
            let (done_lock, done_cv) = &self.shared.lifecycle.completed;
            if let Ok(mut done) = done_lock.lock() {
                *done = true;
                done_cv.notify_all();
            }
            return Err("session configuration is no longer available".to_string());
        };

        #[cfg(any(test, feature = "test-support"))]
        let timer_lifecycle_context = config.options.timer_lifecycle_context.clone();
        #[cfg(any(test, feature = "test-support"))]
        let watchdog_test_hook = config.options.startup_ordering_hook.clone();
        #[cfg(any(test, feature = "test-support"))]
        let worker_test_hook = config.options.startup_ordering_hook.clone();
        #[cfg(any(test, feature = "test-support"))]
        let fail_watchdog_spawn = config
            .options
            .startup_ordering_hook
            .as_ref()
            .is_some_and(|hook| hook.take_watchdog_spawn_failure());
        #[cfg(any(test, feature = "test-support"))]
        let fail_worker_spawn = config
            .options
            .startup_ordering_hook
            .as_ref()
            .is_some_and(|hook| hook.take_worker_spawn_failure());

        self.shared.commands.supervisor_expired.reset(requested_qpc);
        self.shared
            .commands
            .supervisor_expiry_signaled
            .store(false, Ordering::Release);
        self.supervisor_disarmed.store(false, Ordering::Release);
        self.supervisor_lease_timeout_ticks
            .store(lease_timeout_ticks.as_u64(), Ordering::Release);

        let watchdog_handle = if lease_timeout_ticks != DurationTicks::ZERO {
            let watchdog_shared = Arc::clone(&self.shared);
            let watchdog_thread = move || {
                #[cfg(any(test, feature = "test-support"))]
                wait_for_watchdog_release_or_completion(
                    &watchdog_shared,
                    watchdog_test_hook.as_deref(),
                );
                supervisor_watchdog_loop(watchdog_shared, qpc_clock, lease_timeout_ticks)
            };
            #[cfg(any(test, feature = "test-support"))]
            let watchdog_spawn_result = if fail_watchdog_spawn {
                drop(watchdog_thread);
                Err(std::io::Error::other(
                    "injected watchdog thread spawn failure",
                ))
            } else {
                std::thread::Builder::new()
                    .name("sky-supervisor-watchdog".to_string())
                    .spawn(watchdog_thread)
            };
            #[cfg(not(any(test, feature = "test-support")))]
            let watchdog_spawn_result = std::thread::Builder::new()
                .name("sky-supervisor-watchdog".to_string())
                .spawn(watchdog_thread);
            match watchdog_spawn_result {
                Ok(handle) => Some(handle),
                Err(error) => {
                    self.shared
                        .commands
                        .system_power
                        .fail_startup(StartupAbortReason::WorkerFailure);
                    let error_message = format!("failed to spawn supervisor watchdog: {error}");
                    *self.shared.publication.metrics.last_error.lock() =
                        Some(error_message.clone());
                    self.shared
                        .publication
                        .metrics
                        .terminal_error
                        .lock()
                        .replace(error_message);
                    *self
                        .shared
                        .publication
                        .metrics
                        .terminal_trigger_reason
                        .lock() = Some("startup_watchdog_spawn_failure".to_string());
                    self.shared
                        .lifecycle
                        .terminal_outcome
                        .store(OUTCOME_ERROR, Ordering::Release);
                    self.shared
                        .lifecycle
                        .lifecycle
                        .store(LIFECYCLE_FINISHED, Ordering::Release);
                    let (done_lock, done_cv) = &self.shared.lifecycle.completed;
                    if let Ok(mut done) = done_lock.lock() {
                        *done = true;
                        done_cv.notify_all();
                    }
                    return Err(format!("failed to spawn supervisor watchdog: {error}"));
                }
            }
        } else {
            None
        };

        let shared = Arc::clone(&self.shared);
        self.shared
            .publication
            .startup_requested_ticks
            .store(requested_qpc.as_u64(), Ordering::Release);
        self.shared
            .publication
            .pre_roll_us
            .store(effective_pre_roll_us, Ordering::Release);
        self.shared
            .lifecycle
            .lifecycle
            .store(LIFECYCLE_RUNNING, Ordering::Release);

        let worker_thread = move || {
            #[cfg(any(test, feature = "test-support"))]
            let worker_result = if let Some(context) = timer_lifecycle_context {
                sky_dispatch_win32::timer::test_support::with_context(&context, || {
                    catch_unwind(AssertUnwindSafe(|| {
                        Worker::new(config, shared.as_ref()).run()
                    }))
                })
            } else {
                catch_unwind(AssertUnwindSafe(|| {
                    Worker::new(config, shared.as_ref()).run()
                }))
            };
            #[cfg(not(any(test, feature = "test-support")))]
            let worker_result = catch_unwind(AssertUnwindSafe(|| {
                Worker::new(config, shared.as_ref()).run()
            }));
            let (worker_outcome, panic_message) = match worker_result {
                Ok(outcome) => (outcome, None),
                Err(payload) => {
                    let message = payload
                        .downcast_ref::<&str>()
                        .map(|value| (*value).to_string())
                        .or_else(|| payload.downcast_ref::<String>().cloned())
                        .unwrap_or_else(|| "native worker panicked".to_string());
                    (OUTCOME_ERROR, Some(message))
                }
            };
            let panicked = panic_message.is_some();
            if let Some(message) = panic_message {
                shared
                    .commands
                    .system_power
                    .fail_startup(StartupAbortReason::WorkerFailure);
                let metrics = &shared.publication.metrics;
                let mut terminal_error = metrics.terminal_error.lock();
                if terminal_error.is_none() {
                    *terminal_error = Some(message.clone());
                } else if !terminal_error
                    .as_deref()
                    .is_some_and(|error| error.contains(&message))
                {
                    let panic_error = format!("worker panic: {message}");
                    let mut secondary_errors = metrics.secondary_errors.lock();
                    if !secondary_errors.contains(&panic_error) {
                        secondary_errors.push(panic_error);
                    }
                }
                drop(terminal_error);
                let mut trigger_reason = metrics.terminal_trigger_reason.lock();
                trigger_reason.get_or_insert_with(|| "worker_panic".to_string());
            }
            shared
                .lifecycle
                .terminal_outcome
                .store(worker_outcome, Ordering::Release);
            shared
                .publication
                .metrics
                .panicked
                .store(panicked, Ordering::Release);
            if panicked {
                shared
                    .lifecycle
                    .lifecycle
                    .store(LIFECYCLE_POISONED, Ordering::Release);
            } else {
                let _ = shared.lifecycle.lifecycle.compare_exchange(
                    LIFECYCLE_RUNNING,
                    LIFECYCLE_FINISHED,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );
            }
            let (done_lock, done_cv) = &shared.lifecycle.completed;
            if let Ok(mut done) = done_lock.lock() {
                *done = true;
                done_cv.notify_all();
            }
            if let Some(wake) = shared
                .publication
                .supervisor_wake
                .lock()
                .as_ref()
                .and_then(std::sync::Weak::upgrade)
            {
                let _ = wake.signal();
            }
            #[cfg(any(test, feature = "test-support"))]
            if let Some(hook) = worker_test_hook.as_deref() {
                hook.visit_startup_checkpoint(
                    super::config::StartupCheckpoint::WorkerCompletionPublished,
                );
            }
        };
        #[cfg(any(test, feature = "test-support"))]
        let spawn_result = if fail_worker_spawn {
            drop(worker_thread);
            Err(std::io::Error::other(
                "injected worker thread spawn failure",
            ))
        } else {
            std::thread::Builder::new()
                .name("sky-native-dispatch".to_string())
                .spawn(worker_thread)
        };
        #[cfg(not(any(test, feature = "test-support")))]
        let spawn_result = std::thread::Builder::new()
            .name("sky-native-dispatch".to_string())
            .spawn(worker_thread);

        match spawn_result {
            Ok(handle) => {
                *self.thread_handle.lock() = Some(handle);
                *self.watchdog_handle.lock() = watchdog_handle;
                Ok(())
            }
            Err(error) => {
                self.shared
                    .commands
                    .system_power
                    .fail_startup(StartupAbortReason::WorkerFailure);
                let error_message = format!("failed to spawn native dispatch worker: {error}");
                *self.shared.publication.metrics.last_error.lock() = Some(error_message.clone());
                self.shared
                    .publication
                    .metrics
                    .terminal_error
                    .lock()
                    .replace(error_message);
                *self
                    .shared
                    .publication
                    .metrics
                    .terminal_trigger_reason
                    .lock() = Some("startup_worker_spawn_failure".to_string());
                self.shared
                    .lifecycle
                    .terminal_outcome
                    .store(OUTCOME_ERROR, Ordering::Release);
                self.shared
                    .lifecycle
                    .lifecycle
                    .store(LIFECYCLE_FINISHED, Ordering::Release);
                let (done_lock, done_cv) = &self.shared.lifecycle.completed;
                if let Ok(mut done) = done_lock.lock() {
                    *done = true;
                    done_cv.notify_all();
                }
                if let Some(handle) = watchdog_handle {
                    let _ = handle.join();
                }
                Err(format!("failed to spawn native dispatch worker: {error}"))
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn start(&self) -> Result<(), String> {
        self.arm(0)
    }

    #[cfg(test)]
    pub(crate) fn epoch_qpc_for_test(&self) -> QpcTicks {
        if !self
            .shared
            .commands
            .system_power
            .startup_snapshot()
            .armed_published
        {
            return QpcTicks::ZERO;
        }
        QpcTicks::from_raw(self.shared.publication.epoch_qpc.load(Ordering::Acquire))
    }

    #[cfg(test)]
    pub(crate) fn pre_roll_us_for_test(&self) -> u64 {
        if !self
            .shared
            .commands
            .system_power
            .startup_snapshot()
            .armed_published
        {
            return 0;
        }
        self.shared.publication.pre_roll_us.load(Ordering::Acquire)
    }

    #[cfg(test)]
    pub(crate) fn spawn_handles_present_for_test(&self) -> (bool, bool) {
        (
            self.thread_handle.lock().is_some(),
            self.watchdog_handle.lock().is_some(),
        )
    }

    fn pre_roll_remaining_at(
        &self,
        now: QpcTicks,
        anchor: Option<crate::engine::shared::ProgressClockSnapshot>,
        clock: QpcClock,
    ) -> u64 {
        let epoch = anchor.map(|a| a.epoch_qpc).unwrap_or_else(|| {
            QpcTicks::from_raw(self.shared.publication.epoch_qpc.load(Ordering::Acquire))
        });
        if epoch == QpcTicks::ZERO {
            return 0;
        }
        let reference_now = if let Some(anchor) = anchor
            && (anchor.paused || anchor.frozen)
        {
            anchor.pause_started_qpc.unwrap_or(now)
        } else {
            now
        };
        let Ok(remaining) = epoch.checked_duration_since(reference_now) else {
            return 0;
        };
        clock.duration_to_us(remaining).unwrap_or_default()
    }

    fn signal_worker(&self) -> Result<(), String> {
        match self.shared.lifecycle.lifecycle.load(Ordering::Acquire) {
            // A terminal request can win before arm() launches the worker.
            // Its sticky startup cancellation is observed by the worker if
            // arm races after this point, so there is nothing to wake yet.
            LIFECYCLE_NEW => return Ok(()),
            LIFECYCLE_STARTING | LIFECYCLE_RUNNING | LIFECYCLE_POISONED => {}
            _ => return Err("session commands require a running worker".to_string()),
        }
        let _ = self.shared.commands.interrupt.signal();
        self.signal_supervisor_wake();
        Ok(())
    }

    pub fn bind_supervisor_wake(&self, wake: Arc<OwnedEvent>) {
        *self.shared.publication.supervisor_wake.lock() = Some(Arc::downgrade(&wake));
    }

    fn signal_supervisor_wake(&self) {
        if let Some(wake) = self
            .shared
            .publication
            .supervisor_wake
            .lock()
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
        {
            let _ = wake.signal();
        }
    }

    pub fn pause(&self) -> Result<(), String> {
        #[cfg(any(test, feature = "test-support"))]
        {
            self.pause_with_timing_token().map(|_| ())
        }
        #[cfg(not(any(test, feature = "test-support")))]
        {
            self.pause_for_generation(self.pause_control_generation())
                .map(|_| ())
        }
    }

    /// Request Pause only for the pause generation observed by the caller.
    /// This lets a delayed explicit cancellation leave a newer Resume intact.
    pub fn pause_for_generation(&self, expected_generation: u64) -> Result<u64, String> {
        if self.shared.lifecycle.lifecycle.load(Ordering::Acquire) != LIFECYCLE_RUNNING {
            return Err("session commands require a running worker".to_string());
        }
        let generation = self
            .shared
            .commands
            .pause_control
            .request_manual_pause_for_generation(expected_generation)
            .map_err(str::to_string)?;
        let _ = self.shared.commands.interrupt.signal();
        self.signal_supervisor_wake();
        Ok(generation)
    }

    /// Snapshot the current pause episode before a caller enters its own
    /// command queue. Passing this value back to `resume_for_generation`
    /// prevents a delayed command from authorizing a later pause episode.
    pub fn pause_control_generation(&self) -> u64 {
        self.shared.commands.pause_control.generation()
    }

    /// Return the pause generation and whether Resume is still pending from
    /// one atomic pause-control snapshot.
    pub fn pause_control_projection(&self) -> (u64, bool) {
        self.shared.commands.pause_control.projection()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn pause_with_timing_token(&self) -> Result<u64, String> {
        if self.shared.lifecycle.lifecycle.load(Ordering::Acquire) != LIFECYCLE_RUNNING {
            return Err("session commands require a running worker".to_string());
        }
        let expected_pause_generation = self.pause_control_generation();
        let request_ticks = sky_dispatch_win32::clock::qpc_now_ticks_checked()
            .map_err(|error| format!("QPC pause request failed: {error:?}"))?;
        let generation = self
            .shared
            .commands
            .command_timing
            .request_pause(request_ticks)
            .map_err(|error| error.to_string())?;
        if let Err(error) = self
            .shared
            .commands
            .pause_control
            .request_manual_pause_for_generation(expected_pause_generation)
        {
            self.shared.commands.command_timing.cancel_pause_request();
            return Err(error.to_string());
        }
        let _ = self.shared.commands.interrupt.signal();
        self.signal_supervisor_wake();
        Ok(generation)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn pause_timing_result(
        &self,
        generation: u64,
    ) -> Result<Option<CommandTimingResult>, String> {
        if generation == 0 {
            return Err("pause timing generation must be non-zero".to_string());
        }
        let qpc_clock = QpcClock::initialize()
            .map_err(|error| format!("QPC pause timing conversion failed: {error:?}"))?;
        match self
            .shared
            .commands
            .command_timing
            .result(generation, qpc_clock)
            .map_err(|error| error.to_string())?
        {
            PauseTimingLookup::Pending => Ok(None),
            PauseTimingLookup::Complete(result) => Ok(Some(result)),
            PauseTimingLookup::Cancelled => Err(format!(
                "pause timing generation {generation} was cancelled"
            )),
            PauseTimingLookup::UnknownGeneration => {
                Err(format!("unknown pause timing generation {generation}"))
            }
        }
    }

    /// Return the playback worker's QPC and timeline position at its most
    /// recent committed manual Resume. Available only to test and native
    /// acceptance builds so caller-side command timestamps cannot stand in
    /// for worker evidence.
    #[cfg(any(test, feature = "test-support"))]
    pub fn manual_resume_commit_for_test(&self) -> Option<(u64, u64)> {
        self.shared.commands.command_timing.manual_resume_commit()
    }

    pub fn resume(&self) -> Result<(), String> {
        let expected_generation = self.pause_control_generation();
        self.resume_for_generation(expected_generation).map(|_| ())
    }

    /// Request Resume only for the pause episode captured by the command
    /// caller. Returns that episode token for generation-bound supervision.
    pub fn resume_for_generation(&self, expected_generation: u64) -> Result<u64, String> {
        if self.shared.lifecycle.lifecycle.load(Ordering::Acquire) != LIFECYCLE_RUNNING {
            return Err("session commands require a running worker".to_string());
        }
        if self.worker_progress() != WorkerProgressState::Paused {
            return Err("resume requires an acknowledged paused worker".to_string());
        }
        #[cfg(any(test, feature = "test-support"))]
        self.shared.commands.command_timing.cancel_pause_request();
        self.shared
            .commands
            .pause_control
            .request_resume(expected_generation)
            .map_err(str::to_string)?;
        let _ = self.shared.commands.interrupt.signal();
        self.signal_supervisor_wake();
        Ok(expected_generation)
    }

    pub fn skip(&self) -> Result<(), String> {
        if !matches!(
            self.shared.lifecycle.lifecycle.load(Ordering::Acquire),
            LIFECYCLE_NEW | LIFECYCLE_STARTING | LIFECYCLE_RUNNING | LIFECYCLE_POISONED
        ) {
            return Err("session commands require a running worker".to_string());
        }
        self.shared
            .commands
            .system_power
            .cancel_prearm(StartupAbortReason::Skip);
        self.supervisor_disarmed.store(true, Ordering::Release);
        self.shared
            .commands
            .skip_requested
            .store(true, Ordering::Release);
        self.signal_worker()
    }

    pub fn quit(&self) -> Result<(), String> {
        if !matches!(
            self.shared.lifecycle.lifecycle.load(Ordering::Acquire),
            LIFECYCLE_NEW | LIFECYCLE_STARTING | LIFECYCLE_RUNNING | LIFECYCLE_POISONED
        ) {
            return Err("session commands require a running worker".to_string());
        }
        self.shared
            .commands
            .system_power
            .cancel_prearm(StartupAbortReason::Quit);
        self.supervisor_disarmed.store(true, Ordering::Release);
        self.shared
            .commands
            .quit_requested
            .store(true, Ordering::Release);
        self.signal_worker()
    }

    pub fn panic_release(&self) -> Result<(), String> {
        if !matches!(
            self.shared.lifecycle.lifecycle.load(Ordering::Acquire),
            LIFECYCLE_NEW | LIFECYCLE_STARTING | LIFECYCLE_RUNNING | LIFECYCLE_POISONED
        ) {
            return Err("session commands require a running worker".to_string());
        }
        self.shared
            .commands
            .system_power
            .cancel_prearm(StartupAbortReason::PanicRelease);
        self.supervisor_disarmed.store(true, Ordering::Release);
        self.shared
            .commands
            .panic_requested
            .store(true, Ordering::Release);
        self.signal_worker()
    }

    /// Certify one completed iteration of the owning native playback supervisor.
    /// A late publication latches expiry and never renews the session lease.
    pub fn publish_supervisor_progress(&self) -> Result<(), String> {
        if self.shared.lifecycle.lifecycle.load(Ordering::Acquire) == LIFECYCLE_RUNNING {
            let now = match sky_dispatch_win32::clock::qpc_now_ticks_checked() {
                Ok(now) => now,
                Err(error) => {
                    signal_supervisor_expiry(&self.shared);
                    return Err(format!("QPC supervisor progress failed: {error:?}"));
                }
            };
            if !self.shared.commands.supervisor_expired.publish_progress(
                now,
                DurationTicks::from_raw(
                    self.supervisor_lease_timeout_ticks.load(Ordering::Acquire),
                ),
            ) {
                signal_supervisor_expiry(&self.shared);
                return Err("supervisor lease expired before progress publication".into());
            }
        }
        Ok(())
    }

    pub fn set_live_diagnostics_enabled(&self, enabled: bool) {
        let metrics = &self.shared.publication.metrics;
        if enabled {
            metrics.last_publish_ticks.store(0, Ordering::Relaxed);
        }
        metrics
            .live_diagnostics_enabled
            .store(enabled, Ordering::Release);
    }

    /// Publish the initial target only for deterministic tests. Attempting a
    /// second HWND intentionally invalidates the fixture's session.
    #[cfg(any(test, feature = "test-support"))]
    pub fn bind_initial_target_for_test(&self, hwnd: isize) {
        let bound = self.shared.target.set_initial_target(hwnd);
        if !bound {
            self.shared
                .commands
                .system_power
                .cancel_prearm(StartupAbortReason::TargetInvalidated);
        }
        if bound {
            let _ = self.shared.commands.interrupt.signal();
        } else {
            self.shared.target.invalidate_target();
            let _ = self.shared.commands.interrupt.signal();
        }
    }

    /// Exercise target retirement without exposing a production rebind API.
    #[cfg(any(test, feature = "test-support"))]
    pub fn invalidate_target_for_test(&self) {
        self.shared.target.invalidate_target();
        self.shared
            .commands
            .system_power
            .cancel_prearm(StartupAbortReason::TargetInvalidated);
        let _ = self.shared.commands.interrupt.signal();
    }

    /// Test-only seam for fixtures that need to exercise a missing or late
    /// owner proof. Production binds its proof in the session constructor.
    #[cfg(any(test, feature = "test-support"))]
    pub fn bind_window_identity_authority_for_test(
        &self,
        authority: sky_dispatch_win32::focus::WindowIdentityAuthority,
        expected_owner_pid: u32,
    ) -> Result<(), String> {
        self.bind_window_identity_authority_with_pid(authority, expected_owner_pid)
    }

    #[cfg(test)]
    pub(super) fn shared_arc_for_test(&self) -> Arc<SessionShared> {
        Arc::clone(&self.shared)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_window_process_identity_status_for_test(
        &self,
        status: sky_dispatch_win32::focus::WindowIdentityContinuity,
    ) -> bool {
        let Some((_, generation)) = self.shared.target.load_stable() else {
            return false;
        };
        let Some(authority) = self
            .shared
            .target
            .owner_authority_for_generation(generation)
        else {
            return false;
        };
        authority.set_process_identity_status_for_test(status);
        true
    }

    #[cfg(feature = "test-support")]
    pub fn window_identity_authority_weak_for_test(
        &self,
    ) -> Option<std::sync::Weak<sky_dispatch_win32::focus::WindowIdentityAuthority>> {
        let (_, generation) = self.shared.target.load_stable()?;
        self.shared
            .target
            .owner_authority_for_generation(generation)
            .map(Arc::downgrade)
    }

    #[cfg(any(test, feature = "test-support"))]
    fn bind_window_identity_authority_with_pid(
        &self,
        authority: sky_dispatch_win32::focus::WindowIdentityAuthority,
        expected_owner_pid: u32,
    ) -> Result<(), String> {
        if self.shared.lifecycle.lifecycle.load(Ordering::Acquire) != LIFECYCLE_NEW {
            let error = "window identity authority must be bound before Arm".to_string();
            return Err(self.reject_owner_binding(error));
        }
        let identity = authority.identity();
        let Some((hwnd, generation)) = self.shared.target.load_stable() else {
            let error = "target is unavailable while binding window identity".to_string();
            return Err(self.reject_owner_binding(error));
        };
        if hwnd != identity.hwnd
            || expected_owner_pid == 0
            || expected_owner_pid != identity.owner_pid
        {
            let error = "window identity HWND/PID does not match the fixed target".to_string();
            return Err(self.reject_owner_binding(error));
        }
        if authority.continuity() != sky_dispatch_win32::focus::WindowIdentityContinuity::Continuous
        {
            let error = "window process identity changed during startup binding".to_string();
            return Err(self.reject_owner_binding(error));
        }
        if !self.shared.target.bind_owner_identity_authority(
            hwnd,
            generation,
            expected_owner_pid,
            Arc::new(authority),
        ) {
            let error = "window identity could not bind to the current target generation".into();
            return Err(self.reject_owner_binding(error));
        }
        let _ = self.shared.commands.interrupt.signal();
        Ok(())
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn invalidate_window_identity_authority_for_test(&self) {
        if self.startup_active() {
            self.shared
                .commands
                .system_power
                .cancel_prearm(StartupAbortReason::OwnerInvalidated);
        }
        self.shared.target.invalidate_owner_identity();
        let _ = self.shared.commands.interrupt.signal();
    }

    /// Poll the immutable process object on the desktop supervisor thread.
    /// Failure latches this session terminally; it never replaces its target.
    pub fn poll_window_identity_authority_result(&self) -> OwnerIdentityPollResult {
        let Some((_, generation)) = self.shared.target.load_stable() else {
            return OwnerIdentityPollResult::CurrentInvalid;
        };
        match self.shared.target.owner_identity_status(generation) {
            super::target::OwnerIdentityStatus::NotRequired => {
                OwnerIdentityPollResult::CurrentValid
            }
            super::target::OwnerIdentityStatus::Bound(_) => {
                if !self.shared.target.owner_process_identity_required() {
                    return OwnerIdentityPollResult::CurrentValid;
                }
                match self.shared.target.owner_authority_continuity(generation) {
                    Some(sky_dispatch_win32::focus::WindowIdentityContinuity::Continuous) => {
                        if self.shared.target.polled_owner_is_current(generation) {
                            OwnerIdentityPollResult::CurrentValid
                        } else {
                            self.shared.target.invalidate_owner_identity_with(
                                OwnerIdentityFailure::QueryUnavailable,
                            );
                            self.fail_session_for_owner_loss();
                            OwnerIdentityPollResult::CurrentInvalid
                        }
                    }
                    Some(continuity) => {
                        let failure = match continuity {
                            sky_dispatch_win32::focus::WindowIdentityContinuity::Continuous => {
                                unreachable!()
                            }
                            sky_dispatch_win32::focus::WindowIdentityContinuity::ProcessTerminated => {
                                OwnerIdentityFailure::ProcessTerminated
                            }
                            sky_dispatch_win32::focus::WindowIdentityContinuity::OwnerMismatch => {
                                OwnerIdentityFailure::OwnerMismatch
                            }
                            sky_dispatch_win32::focus::WindowIdentityContinuity::WindowUnavailable => {
                                OwnerIdentityFailure::WindowUnavailable
                            }
                            sky_dispatch_win32::focus::WindowIdentityContinuity::ProcessIdentityMismatch => {
                                OwnerIdentityFailure::ProcessIdentityMismatch
                            }
                            sky_dispatch_win32::focus::WindowIdentityContinuity::QueryUnavailable => {
                                OwnerIdentityFailure::QueryUnavailable
                            }
                        };
                        self.shared
                            .target
                            .invalidate_polled_owner_if_current(generation, failure);
                        self.fail_session_for_owner_loss();
                        OwnerIdentityPollResult::CurrentInvalid
                    }
                    None => {
                        self.shared
                            .target
                            .invalidate_owner_identity_with(OwnerIdentityFailure::QueryUnavailable);
                        self.fail_session_for_owner_loss();
                        OwnerIdentityPollResult::CurrentInvalid
                    }
                }
            }
            _ => {
                self.shared
                    .target
                    .invalidate_owner_identity_with(OwnerIdentityFailure::QueryUnavailable);
                self.fail_session_for_owner_loss();
                OwnerIdentityPollResult::CurrentInvalid
            }
        }
    }

    fn fail_session_for_owner_loss(&self) {
        if self.startup_active() {
            self.shared
                .commands
                .system_power
                .cancel_prearm(StartupAbortReason::OwnerInvalidated);
        }
        let _ = self.shared.commands.interrupt.signal();
    }

    /// Publish a transition-only supervisor focus hint. This wakes the worker
    /// for prompt coarse-gate handling, but never authorizes physical input.
    pub fn set_focus_hint(&self, active: bool) {
        if self.startup_active() && self.focus_required && !active {
            self.shared
                .commands
                .system_power
                .cancel_prearm(StartupAbortReason::FocusInvalidated);
        }
        publish_focus_hint(
            &self.shared.commands.focus_active,
            &self.shared.commands.pause_control,
            &self.shared.commands.interrupt,
            self.focus_required,
            active,
            false,
        );
        // The bounded exact-foreground fallback also wakes a valid pending
        // Resume after a missed watcher edge or unchanged focus hint.
        if self.shared.commands.pause_control.resume_intent_pending() {
            let _ = self.shared.commands.interrupt.signal();
        }
    }

    /// Focus events from the existing out-of-context watcher have already
    /// recorded their target-loss edge in the generation-fenced pause state.
    /// This method updates only the coalesced current-focus hint.
    pub fn set_focus_event_hint(&self, active: bool) {
        publish_focus_hint(
            &self.shared.commands.focus_active,
            &self.shared.commands.pause_control,
            &self.shared.commands.interrupt,
            self.focus_required,
            active,
            true,
        );
    }

    /// Build the narrow callback sink used by the existing foreground watcher.
    /// The sink only latches a pause generation and wakes the worker; it does
    /// not grant sender authority.
    pub fn foreground_loss_sink(&self) -> Arc<dyn ForegroundLossSink> {
        Arc::new(SessionFocusLossSink {
            pause_control: Arc::clone(&self.shared.commands.pause_control),
            interrupt: Arc::clone(&self.shared.commands.interrupt),
            focus_required: self.focus_required,
        })
    }

    /// Inject a focus transition at a synchronized final-admission checkpoint.
    /// This unit-test-only seam changes only the sampled focus hint so the test
    /// can prove that final admission itself rejects an unreported focus edge.
    #[cfg(test)]
    pub(crate) fn set_focus_hint_for_final_admission_test(&self, active: bool) {
        self.shared
            .commands
            .focus_active
            .store(active, Ordering::Release);
        let _ = self.shared.commands.interrupt.signal();
    }

    /// Record a Windows suspend/resume transition without formatting, logging,
    /// locking, or publishing from the OS callback.
    pub fn notify_system_power(&self, suspended: bool) -> bool {
        self.shared
            .commands
            .system_power
            .notify(suspended, &self.shared.commands.interrupt)
    }

    pub fn notify_system_power_at(
        &self,
        suspended: bool,
        suspend_boundary_qpc: Option<QpcTicks>,
    ) -> bool {
        self.shared.commands.system_power.notify_at(
            suspended,
            suspend_boundary_qpc,
            &self.shared.commands.interrupt,
        )
    }

    /// Disable callback routing after the worker has completed cleanup. The
    /// process-level endpoint can then be reused by a later session without
    /// allowing a stale callback to wake an inactive worker.
    pub fn deactivate_system_power(&self) {
        self.shared
            .commands
            .system_power
            .deactivate(&self.shared.commands.interrupt);
    }

    pub fn system_power_snapshot(&self) -> SystemPowerSnapshot {
        let (
            suspended,
            down_blocked,
            suspend_notifications,
            resume_notifications,
            duplicate_notifications,
        ) = self.shared.commands.system_power.snapshot();
        SystemPowerSnapshot {
            suspended,
            down_blocked,
            suspend_notifications,
            resume_notifications,
            duplicate_notifications,
        }
    }

    fn poll_status(
        &self,
        lifecycle: u8,
        paused: bool,
        pre_roll_remaining_us: u64,
        startup: super::shared::StartupSnapshot,
    ) -> EnginePollStatus {
        match lifecycle {
            LIFECYCLE_NEW => EnginePollStatus::Ready,
            LIFECYCLE_STARTING => EnginePollStatus::Preparing,
            LIFECYCLE_RUNNING
                if startup.phase != StartupPhase::Armed || !startup.armed_published =>
            {
                EnginePollStatus::Preparing
            }
            LIFECYCLE_RUNNING if pre_roll_remaining_us > 0 => EnginePollStatus::Preroll,
            LIFECYCLE_RUNNING if paused => EnginePollStatus::Paused,
            LIFECYCLE_RUNNING => EnginePollStatus::Playing,
            LIFECYCLE_FINISHED => match self
                .shared
                .lifecycle
                .terminal_outcome
                .load(Ordering::Acquire)
            {
                OUTCOME_ERROR => EnginePollStatus::Error,
                OUTCOME_QUIT => EnginePollStatus::Quit,
                OUTCOME_SKIPPED => EnginePollStatus::Skipped,
                OUTCOME_SYSTEM_SUSPENDED => EnginePollStatus::SystemSuspended,
                _ => EnginePollStatus::Finished,
            },
            LIFECYCLE_POISONED
                if self
                    .shared
                    .publication
                    .metrics
                    .panicked
                    .load(Ordering::Acquire) =>
            {
                EnginePollStatus::Panicked
            }
            LIFECYCLE_POISONED => EnginePollStatus::Poisoned,
            _ => EnginePollStatus::Invalid,
        }
    }

    /// Return only lifecycle/progress state needed by the supervisor loop.
    ///
    /// In particular, this function must not load `SharedMetrics::snapshot`:
    /// diagnostic counters and recent latency samples belong to the slower
    /// HUD snapshot and terminal report paths.
    pub fn poll_state(&self) -> EnginePollSnapshot {
        let lifecycle = self.shared.lifecycle.lifecycle.load(Ordering::Acquire);
        let (((elapsed_us, paused), pre_roll_remaining_us), startup) = self.live_projection();
        EnginePollSnapshot {
            elapsed_us,
            pre_roll_remaining_us,
            is_finished: matches!(lifecycle, LIFECYCLE_FINISHED | LIFECYCLE_POISONED),
            is_paused: paused,
            status: self.poll_status(lifecycle, paused, pre_roll_remaining_us, startup),
            worker_progress: self.worker_progress(),
        }
    }

    pub fn snapshot_lite(&self) -> EngineProgressSnapshot {
        let projection = self.snapshot_projection();
        let lifecycle = projection.lifecycle;
        let poll_status = projection.status;
        let status = poll_status.as_str();
        let local = &projection.local;
        EngineProgressSnapshot {
            elapsed_us: projection.elapsed_us,
            total_us: local.total_us,
            pre_roll_remaining_us: projection.pre_roll_remaining_us,
            max_lateness_us: local.max_lateness_us,
            late_2ms: local.late_2ms,
            late_5ms: local.late_5ms,
            late_10ms: local.late_10ms,
            max_sendinput_pre_call_lateness_us: local.max_sendinput_pre_call_lateness_us,
            precision_packet_attempts: local.precision_packet_attempts,
            pre_call_qpc_unavailable_attempts: local.pre_call_qpc_unavailable_attempts,
            sendinput_completion_qpc_unavailable_attempts: local
                .sendinput_completion_qpc_unavailable_attempts,
            authored_lateness_samples: local.authored_lateness_samples,
            max_authored_lateness_ticks: local.max_authored_lateness_ticks,
            max_authored_lateness_abs_ticks: local.max_authored_lateness_abs_ticks,
            physical_floor_displacement_samples: local.physical_floor_displacement_samples,
            max_physical_floor_displacement_ticks: local.max_physical_floor_displacement_ticks,
            residual_lateness_samples: local.residual_lateness_samples,
            max_residual_lateness_ticks: local.max_residual_lateness_ticks,
            max_residual_lateness_abs_ticks: local.max_residual_lateness_abs_ticks,
            hol_delay_lower_bound_samples: local.hol_delay_lower_bound_samples,
            max_hol_delay_lower_bound_ticks: local.max_hol_delay_lower_bound_ticks,
            unattributed_lateness_samples: local.unattributed_lateness_samples,
            max_unattributed_lateness_ticks: local.max_unattributed_lateness_ticks,
            sendinput_envelope_samples: local.sendinput_envelope_samples,
            max_sendinput_envelope_ticks: local.max_sendinput_envelope_ticks,
            overdue_packet_observations: local.overdue_packet_observations,
            transport_anomalies: local.transport_anomalies,
            timing_arithmetic_anomalies: local.timing_arithmetic_anomalies,
            pre_call_lt_250us: local.pre_call_lt_250us,
            pre_call_250_500us: local.pre_call_250_500us,
            pre_call_500_750us: local.pre_call_500_750us,
            pre_call_750_1000us: local.pre_call_750_1000us,
            pre_call_1000_1500us: local.pre_call_1000_1500us,
            pre_call_1500_2000us: local.pre_call_1500_2000us,
            pre_call_ge_2000us: local.pre_call_ge_2000us,
            pre_call_late_2ms: local.pre_call_late_2ms,
            pre_call_late_5ms: local.pre_call_late_5ms,
            pre_call_late_10ms: local.pre_call_late_10ms,
            release_max_us: local.release_max_us,
            release_late_2ms: local.release_late_2ms,
            recent_latencies_us: local.recent_latencies.to_vec(),
            recent_latency_samples_available: self.observer_enabled,
            is_running: lifecycle == LIFECYCLE_RUNNING,
            is_finished: matches!(lifecycle, LIFECYCLE_FINISHED | LIFECYCLE_POISONED),
            is_paused: projection.paused,
            status: status.to_string(),
            terminal_outcome: poll_status.is_terminal().then_some(poll_status),
            has_terminal_error: projection.terminal_error.is_some(),
            active_count: local.active_count as usize,
            possibly_active_count: local.possibly_active_count as usize,
            failed_release_count: local.failed_release_count as usize,
            last_error: projection.last_error.clone(),
            keys_dropped: local.keys_dropped,
            chord_split_events: local.chord_split_events,
            sendinput_partial_events: local.sendinput_partial_events,
            sendinput_zero_progress_failures: local.sendinput_zero_progress_failures,
            chords_rejected: local.chords_rejected,
            authored_conflict_events: local.authored_conflict_events,
            authored_chords_rejected: local.authored_chords_rejected,
            authored_keys_rejected: local.authored_keys_rejected,
            // Compatibility-only DTO fields; the live DispatchExecutor has no missed-Down path.
            missed_down_boundaries: 0,
            missed_down_keys: 0,
            missed_unobserved_backlog_boundaries: 0,
            missed_physical_window_boundaries: 0,
            final_gate_control_rejections: local.final_gate_control_rejections,
            final_gate_target_changes: local.final_gate_target_changes,
            final_gate_focus_losses: local.final_gate_focus_losses,
            final_gate_lease_expirations: local.final_gate_lease_expirations,
            final_sender_window_expirations: 0,
            hold_floor_delay_boundaries: local.hold_floor_delay_boundaries,
            max_hold_floor_delay_us: local.max_hold_floor_delay_us,
            max_missed_lateness_ticks: 0,
            keys_inserted_before_failure: local.keys_inserted_before_failure,
            keys_rolled_back: local.keys_rolled_back,
            rollback_residue_keys: local.rollback_residue_keys,
            production_forensics_available: local.production_forensics_available,
            production_forensics_version: local.production_forensics_version,
            production_hold_pair_samples: local.production_hold_pair_samples,
            production_min_hold_start_after_down_completion_ticks: local
                .production_min_hold_start_after_down_completion_ticks,
            production_hold_floor_violation_count: local.production_hold_floor_violation_count,
            production_same_key_overlap_forensics_count: local
                .production_same_key_overlap_forensics_count,
            production_anchor_overwrite_count: local.production_anchor_overwrite_count,
            production_unmatched_up_count: local.production_unmatched_up_count,
            production_anomaly_ring_overwrite_count: local.production_anomaly_ring_overwrite_count,
            production_forensics_anomaly_count: local.production_forensics_anomaly_count,
            input_path_degraded: local.input_path_degraded,
            sendinput_path_degraded: local.sendinput_path_degraded,
            core_post_send_degraded: local.core_post_send_degraded,
            post_send_metrics_available: local.post_send_metrics_available,
            observer_degraded: local.observer_degraded,
            wait_path_degraded: local.wait_path_degraded,
            sendinput_warn_threshold_us: local.sendinput_warn_threshold_us,
            core_post_send_warn_threshold_us: local.core_post_send_warn_threshold_us,
            observer_warn_threshold_us: local.observer_warn_threshold_us,
            wait_warn_threshold_us: local.wait_warn_threshold_us,
            sendinput_degraded_samples: local.sendinput_degraded_samples,
            core_post_send_degraded_samples: local.core_post_send_degraded_samples,
            observer_degraded_samples: local.observer_degraded_samples,
            wait_degraded_samples: local.wait_degraded_samples,
            wait_backend_failures: local.wait_backend_failures,
            wait_clock_failures: local.wait_clock_failures,
            wait_interrupted_count: local.wait_interrupted_count,
            sendinput_window_bad_count: local.sendinput_window_bad_count,
            core_post_send_window_bad_count: local.core_post_send_window_bad_count,
            observer_window_bad_count: local.observer_window_bad_count,
            wait_window_bad_count: local.wait_window_bad_count,
            sendinput_window_sample_count: local.sendinput_window_sample_count,
            core_post_send_window_sample_count: local.core_post_send_window_sample_count,
            observer_window_sample_count: local.observer_window_sample_count,
            wait_window_sample_count: local.wait_window_sample_count,
            timeline_rebase_count: 0,
            timeline_rebase_total_us: 0,
            timeline_rebase_max_us: 0,
            core_post_send_max_us: local.core_post_send_max_us,
            wake_to_send_max_us: local.wake_to_send_max_us,
            observer_duration_max_us: local.observer_duration_max_us,
            observer_dropped_samples: local.observer_dropped_samples,
            observer_queue_high_watermark: local.observer_queue_high_watermark,
            dispatch_occupancy_max_us: local.dispatch_occupancy_max_us,
            recovered_zero_progress_but_late: local.recovered_zero_progress_but_late,
            recovered_zero_progress_retries: local.recovered_zero_progress_retries,
            recovered_partial_up_retries: local.recovered_partial_up_retries,
        }
    }

    #[cfg(any(test, feature = "test-support", feature = "real-input-acceptance"))]
    pub fn generation_accounting_for_test(&self) -> GenerationAccounting {
        *self.shared.publication.metrics.generation_accounting.lock()
    }

    pub fn join(&self, timeout: Duration) -> Result<bool, String> {
        let started = Instant::now();
        if self.shared.lifecycle.lifecycle.load(Ordering::Acquire) == LIFECYCLE_NEW {
            return Err("session has not been started".to_string());
        }
        let (done_lock, done_cv) = &self.shared.lifecycle.completed;
        let done = done_lock
            .lock()
            .map_err(|_| "session completion lock was poisoned".to_string())?;
        let (done, _) = done_cv
            .wait_timeout_while(done, timeout.saturating_sub(started.elapsed()), |done| {
                !*done
            })
            .map_err(|_| "session completion wait was poisoned".to_string())?;
        if !*done {
            return Ok(false);
        }
        drop(done);
        let mut worker_handle = self.thread_handle.lock();
        if !join_thread_until(
            &mut worker_handle,
            started,
            timeout,
            "native dispatch worker panicked",
        )? {
            return Ok(false);
        }
        drop(worker_handle);
        let mut watchdog_handle = self.watchdog_handle.lock();
        if !join_thread_until(
            &mut watchdog_handle,
            started,
            timeout,
            "supervisor watchdog panicked",
        )? {
            return Ok(false);
        }
        self.supervisor_disarmed.store(true, Ordering::Release);
        Ok(true)
    }

    /// Obtain a supervisor lifetime guard that disarms on intentional shutdown
    /// and triggers panic-release if the supervisor unexpectedly exits or unwinds.
    pub fn supervisor_lifetime_guard(&self) -> SupervisorLifetimeGuard {
        SupervisorLifetimeGuard::new(
            Arc::clone(&self.shared),
            Arc::clone(&self.supervisor_disarmed),
        )
    }

    /// Canonical four-state worker operational progress.
    pub fn worker_progress(&self) -> WorkerProgressState {
        match self
            .shared
            .publication
            .worker_progress
            .load(Ordering::Acquire)
        {
            2 => WorkerProgressState::Active,
            3 => WorkerProgressState::Paused,
            4 => WorkerProgressState::Draining,
            _ => WorkerProgressState::Starting,
        }
    }

    /// Worker acknowledgment for the exact pause episode that authorized a
    /// Resume request. This remains observable if progress publication is
    /// coalesced with a subsequent focus-loss pause.
    pub fn resume_disposition(&self, token: u64) -> super::ResumeDisposition {
        self.shared.commands.pause_control.resume_disposition(token)
    }

    /// Whether the worker's paused publication acknowledges this manual
    /// pause request or a later pause episode.
    pub fn pause_request_is_acknowledged(&self, token: u64) -> bool {
        self.shared
            .commands
            .pause_control
            .pause_request_is_acknowledged(token)
    }

    /// Whether terminal supervision has latched expiry authority. A latched
    /// expiry is never healed, so a supervisor must not certify progress.
    pub fn supervisor_expiry_is_latched(&self) -> bool {
        self.shared.commands.supervisor_expired.is_expired()
    }

    pub fn take_telemetry_json(&self) -> Result<String, String> {
        let (done_lock, _) = &self.shared.lifecycle.completed;
        let done = done_lock
            .lock()
            .map_err(|_| "session completion lock was poisoned".to_string())?;
        if !*done {
            return Err("telemetry is available only after worker termination".to_string());
        }
        drop(done);
        let output = self
            .shared
            .publication
            .telemetry_output
            .lock()
            .take()
            .ok_or_else(|| "telemetry has already been taken".to_string())?;
        serde_json::to_string(&output)
            .map_err(|error| format!("failed to serialize native telemetry: {error}"))
    }

    pub fn terminal_outcome(&self) -> Option<&'static str> {
        match self
            .shared
            .lifecycle
            .terminal_outcome
            .load(Ordering::Acquire)
        {
            OUTCOME_NONE => None,
            OUTCOME_FINISHED => Some("finished"),
            OUTCOME_QUIT => Some("quit"),
            OUTCOME_SKIPPED => Some("skipped"),
            OUTCOME_SYSTEM_SUSPENDED => Some("system_suspend"),
            OUTCOME_ERROR => Some("error"),
            _ => Some("error"),
        }
    }

    /// Return the worker's typed terminal state and any tracked physical
    /// release residual. It becomes available after finalization publishes it.
    pub fn terminal_result(&self) -> Option<WorkerTerminalResult> {
        self.shared
            .publication
            .metrics
            .terminal_result
            .lock()
            .clone()
    }
}

include!("session_snapshot.rs");

#[cfg(test)]
mod tests {
    use super::publish_focus_hint;
    use crate::engine::shared::PauseControl;
    use sky_dispatch_win32::event::OwnedEvent;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn focus_hint_signals_only_on_state_transition() {
        let focus_active = AtomicBool::new(true);
        let pause_control = PauseControl::default();
        let interrupt = OwnedEvent::new_auto_reset().expect("interrupt event");

        publish_focus_hint(&focus_active, &pause_control, &interrupt, true, true, false);
        assert_eq!(interrupt.signal_generation(), 0);
        assert!(!interrupt.try_take());

        publish_focus_hint(
            &focus_active,
            &pause_control,
            &interrupt,
            true,
            false,
            false,
        );
        assert_eq!(interrupt.signal_generation(), 1);
        assert!(pause_control.snapshot().focus);
        assert!(interrupt.try_take());

        publish_focus_hint(
            &focus_active,
            &pause_control,
            &interrupt,
            true,
            false,
            false,
        );
        assert_eq!(interrupt.signal_generation(), 1);
        assert!(!interrupt.try_take());
    }

    #[test]
    fn supervisor_watchdog_is_session_owned_control_plane_only() {
        let source = include_str!("session.rs").replace("\r\n", "\n");
        let watchdog = source
            .split("fn supervisor_watchdog_loop")
            .nth(1)
            .expect("session watchdog implementation");
        assert!(watchdog.contains("wait_timeout"));
        assert!(watchdog.contains("supervisor_expired"));
        assert!(watchdog.contains("panic_requested"));
        assert!(watchdog.contains("interrupt.signal"));
        assert!(source.contains("sky-supervisor-watchdog"));
        assert!(source.contains("watchdog_handle"));

        let heartbeat_store = source
            .find(".supervisor_expired.reset(requested_qpc)")
            .expect("arm supervisor lease publication");
        let watchdog_spawn = source
            .find(".name(\"sky-supervisor-watchdog\".to_string())")
            .expect("watchdog spawn");
        assert!(
            heartbeat_store < watchdog_spawn,
            "watchdog must not observe the construction-time heartbeat"
        );
    }
}
