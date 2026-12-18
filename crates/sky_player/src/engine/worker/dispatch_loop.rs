use super::super::shared::{
    PauseControl, PauseSnapshot, SessionTarget, SupervisorLeaseState, SystemPowerState,
};
use super::super::{
    DurationTicks, TimelineTicks, publish_lifecycle_metrics, try_publish_metrics_with_update,
};
#[cfg(test)]
pub(crate) use super::admission::verify_final_down_admission;
use super::admission::{
    FinalControlAdmission, MusicalPacketKind, final_control_precheck, verify_final_packet_admission,
};
#[cfg(test)]
pub(crate) use super::wait::wait_for_next_boundary;
use super::{
    CommandControl, CommandControlInput, CommandControlRuntime, CommandControlSignals,
    FinalControlSignals, FinalDownAdmissionResult, TargetStamp, WaitBoundary, WaitBoundaryInput,
    WaitDeadline, WaitMutable, WaitSignals, Worker, ensure_preflight_for_target, focus_matches,
    focus_matches_hwnd, load_target_stamp, process_command_control, publish_backend_counters,
    publish_backend_metrics, record_wait_failure, target_stamp_still_current,
    wait_for_next_boundary_with_spin_once,
};
#[cfg(any(test, feature = "test-support"))]
use crate::engine::test_support::PacketSenderAttemptEvidence;
use sky_dispatch_core::clock::PauseReason;
use sky_dispatch_win32::input::PhysicalKeyPreflightError;
use smallvec::SmallVec;
use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};

fn publish_down_observation(
    observer: &crate::engine::worker::dispatch::observer::PendingObservationQueue,
    observation: crate::engine::worker::dispatch::observation::DispatchObservation,
    up_slot_count: usize,
    local_metrics: &mut super::WorkerMetricsLocal,
) {
    local_metrics.up_slot_records_expected = local_metrics
        .up_slot_records_expected
        .saturating_add(up_slot_count as u64);
    let up_slot_storage_present = match &observation {
        crate::engine::worker::dispatch::observation::DispatchObservation::Down(observation) => {
            observation.up_slots.is_some()
        }
        _ => up_slot_count == 0,
    };
    if !observer.push(observation, &mut local_metrics.observer_dropped_samples) {
        if up_slot_storage_present {
            local_metrics.observer_dropped_up_slot_records = local_metrics
                .observer_dropped_up_slot_records
                .saturating_add(up_slot_count as u64);
        } else {
            local_metrics.observer_dropped_up_slot_pool_records = local_metrics
                .observer_dropped_up_slot_pool_records
                .saturating_add(up_slot_count as u64);
        }
    }
}

fn account_unobserved_up_slots(
    local_metrics: &mut super::WorkerMetricsLocal,
    up_slot_count: usize,
) {
    let count = up_slot_count as u64;
    local_metrics.up_slot_records_expected =
        local_metrics.up_slot_records_expected.saturating_add(count);
    local_metrics.up_slot_records_not_captured_by_mode = local_metrics
        .up_slot_records_not_captured_by_mode
        .saturating_add(count);
}

#[allow(clippy::too_many_arguments)]
fn paused_wait_state_is_stable(
    pause_control: &PauseControl,
    expected_pause: PauseSnapshot,
    focus_active: &AtomicBool,
    expected_focus_active: bool,
    require_focus: bool,
    quit_requested: &AtomicBool,
    skip_requested: &AtomicBool,
    panic_requested: &AtomicBool,
    supervisor_expired: &SupervisorLeaseState,
    system_power: &SystemPowerState,
    target: &SessionTarget,
    expected_target: Option<(isize, u64)>,
    interrupt: &sky_dispatch_win32::event::OwnedEvent,
    expected_wake_generation: u64,
) -> bool {
    pause_control.snapshot() == expected_pause
        && focus_matches(require_focus, focus_active) == expected_focus_active
        && !quit_requested.load(Ordering::Acquire)
        && !skip_requested.load(Ordering::Acquire)
        && !panic_requested.load(Ordering::Acquire)
        && !supervisor_expired.is_expired()
        && !system_power.down_blocked()
        && target.load_stable() == expected_target
        && interrupt.signal_generation() == expected_wake_generation
}

#[allow(clippy::too_many_arguments)]
fn wait_for_blocked_resume_replan(
    control_signals: FinalControlSignals<'_>,
    expected_pause: PauseSnapshot,
    focus_active: &AtomicBool,
    expected_focus_active: bool,
    require_focus: bool,
    target: &SessionTarget,
    expected_target: Option<TargetStamp>,
    interrupt: &sky_dispatch_win32::event::OwnedEvent,
    terminal_error: &mut Option<String>,
) -> bool {
    let Some(system_power) = control_signals.system_power else {
        *terminal_error = Some("resume replan is missing system power state".to_string());
        return false;
    };
    let wake_generation = interrupt.signal_generation();
    if !paused_wait_state_is_stable(
        control_signals.pause_control,
        expected_pause,
        focus_active,
        expected_focus_active,
        require_focus,
        control_signals.quit_requested,
        control_signals.skip_requested,
        control_signals.panic_requested,
        control_signals.supervisor_expired,
        system_power,
        target,
        expected_target.map(|stamp| (stamp.hwnd, stamp.generation)),
        interrupt,
        wake_generation,
    ) {
        return true;
    }

    match interrupt.wait_indefinitely() {
        Ok(()) => true,
        Err(error) => {
            *terminal_error = Some(format!(
                "paused resume replan event wait failed (Win32 error {error})"
            ));
            false
        }
    }
}

fn publish_playback_progress_state(
    shared: &super::super::shared::SessionShared,
    playback: &super::PlaybackClockState,
) {
    let progress_state = if playback.is_paused() {
        crate::engine::WorkerProgressState::Paused
    } else {
        crate::engine::WorkerProgressState::Active
    };
    shared
        .publication
        .worker_progress
        .store(progress_state as u8, Ordering::Release);
    shared.publication.progress_clock.publish(playback);
}

enum ResumeTargetCheck {
    Ready(TargetStamp),
    Replan,
    Exit,
}

fn resolve_resume_target_or_wait(
    resume_wait_signals: FinalControlSignals<'_>,
    expected_pause: PauseSnapshot,
    focus_active: &AtomicBool,
    require_focus: bool,
    target: &SessionTarget,
    interrupt: &sky_dispatch_win32::event::OwnedEvent,
    runtime: &mut super::WorkerRuntime,
) -> ResumeTargetCheck {
    let Some(stamp) = load_target_stamp(target) else {
        runtime.verified_target = None;
        return if wait_for_blocked_resume_replan(
            resume_wait_signals,
            expected_pause,
            focus_active,
            focus_matches(require_focus, focus_active),
            require_focus,
            target,
            None,
            interrupt,
            &mut runtime.terminal_error,
        ) {
            ResumeTargetCheck::Replan
        } else {
            ResumeTargetCheck::Exit
        };
    };
    if !focus_matches(require_focus, focus_active) || !target_stamp_still_current(target, stamp) {
        runtime.verified_target = None;
        return if wait_for_blocked_resume_replan(
            resume_wait_signals,
            expected_pause,
            focus_active,
            focus_matches(require_focus, focus_active),
            require_focus,
            target,
            Some(stamp),
            interrupt,
            &mut runtime.terminal_error,
        ) {
            ResumeTargetCheck::Replan
        } else {
            ResumeTargetCheck::Exit
        };
    }
    ResumeTargetCheck::Ready(stamp)
}

struct PauseExitContext<'a> {
    pause_control: &'a PauseControl,
    expected_pause: PauseSnapshot,
    qpc_clock: sky_dispatch_win32::clock::QpcClock,
    supervisor_expired: &'a SupervisorLeaseState,
    quit_requested: &'a AtomicBool,
    skip_requested: &'a AtomicBool,
    panic_requested: &'a AtomicBool,
    system_power: &'a SystemPowerState,
    lease_timeout_ticks: DurationTicks,
    target: &'a SessionTarget,
    expected_target: TargetStamp,
    focus_active: &'a AtomicBool,
    require_focus: bool,
    backend: &'a sky_dispatch_win32::input::TrackedKeyState,
}

fn complete_pause_exit(
    context: PauseExitContext<'_>,
    playback: &mut super::PlaybackClockState,
    runtime: &mut super::WorkerRuntime,
) -> Result<Option<sky_dispatch_win32::clock::QpcTicks>, ()> {
    let PauseExitContext {
        pause_control,
        expected_pause,
        qpc_clock,
        supervisor_expired,
        quit_requested,
        skip_requested,
        panic_requested,
        system_power,
        lease_timeout_ticks,
        target,
        expected_target,
        focus_active,
        require_focus,
        backend,
    } = context;
    if pause_exit_terminal_requested(
        quit_requested,
        skip_requested,
        panic_requested,
        supervisor_expired,
        system_power,
    ) {
        return Ok(None);
    }
    let validation_ticks = match qpc_clock.now() {
        Ok(value) => value,
        Err(error) => {
            runtime.terminal_error = Some(format!("QPC runtime failure: {error:?}"));
            return Err(());
        }
    };
    if supervisor_expired.is_expired()
        || supervisor_expired.check_expired(validation_ticks, lease_timeout_ticks)
    {
        runtime.verified_target = None;
        runtime.terminal_error = Some("supervisor lease expired while paused".to_string());
        return Err(());
    }
    if let Err(error) = validate_resume_prerequisites(
        validation_ticks,
        target,
        expected_target,
        supervisor_expired,
        lease_timeout_ticks,
        require_focus,
        backend,
    ) {
        runtime.verified_target = None;
        runtime.terminal_error = Some(error);
        return Err(());
    }
    if !record_resume_focus_loss_if_observed(
        pause_control,
        focus_active,
        require_focus,
        expected_target.hwnd,
        expected_pause,
        true,
    )
    .unwrap_or_else(|error| {
        runtime.terminal_error = Some(error.to_string());
        false
    }) {
        runtime.verified_target = None;
        return if runtime.terminal_error.is_some() {
            Err(())
        } else {
            Ok(None)
        };
    }
    let resumed_ticks = match qpc_clock.now() {
        Ok(value) => value,
        Err(error) => {
            runtime.terminal_error = Some(format!("QPC runtime failure: {error:?}"));
            return Err(());
        }
    };
    let resumed_clock = match prepare_resume_clock_candidate(playback, resumed_ticks) {
        Ok(candidate) => candidate,
        Err(error) => {
            runtime.verified_target = None;
            runtime.terminal_error = Some(format!("playback clock failure: {error}"));
            return Err(());
        }
    };

    // This is the Resume commit boundary. The candidate clock transition is
    // already checked locally; terminal controls, lease, target, exact
    // foreground and the generation-bound intent are revalidated immediately
    // before the single atomic pause-state commit.
    if pause_exit_terminal_requested(
        quit_requested,
        skip_requested,
        panic_requested,
        supervisor_expired,
        system_power,
    ) {
        return Ok(None);
    }
    if supervisor_expired.is_expired()
        || supervisor_expired.check_expired(resumed_ticks, lease_timeout_ticks)
    {
        runtime.verified_target = None;
        runtime.terminal_error = Some("supervisor lease expired while paused".to_string());
        return Err(());
    }
    if !target_stamp_still_current(target, expected_target) {
        runtime.verified_target = None;
        return Ok(None);
    }
    if !record_resume_focus_loss_if_observed(
        pause_control,
        focus_active,
        require_focus,
        expected_target.hwnd,
        expected_pause,
        true,
    )
    .unwrap_or_else(|error| {
        runtime.terminal_error = Some(error.to_string());
        false
    }) {
        runtime.verified_target = None;
        return if runtime.terminal_error.is_some() {
            Err(())
        } else {
            Ok(None)
        };
    }
    if !pause_control.resume_intent_matches(expected_pause) {
        runtime.verified_target = None;
        return Ok(None);
    }
    match commit_resume_clock_candidate(pause_control, expected_pause, playback, resumed_clock) {
        Ok(true) => {}
        Ok(false) => return Ok(None),
        Err(error) => {
            runtime.terminal_error = Some(error.to_string());
            return Err(());
        }
    }
    Ok(Some(resumed_ticks))
}

fn pause_exit_terminal_requested(
    quit_requested: &AtomicBool,
    skip_requested: &AtomicBool,
    panic_requested: &AtomicBool,
    supervisor_expired: &SupervisorLeaseState,
    system_power: &SystemPowerState,
) -> bool {
    quit_requested.load(Ordering::Acquire)
        || skip_requested.load(Ordering::Acquire)
        || panic_requested.load(Ordering::Acquire)
        || supervisor_expired.is_expired()
        || system_power.system_suspend_terminal()
}

fn record_resume_focus_loss_if_observed(
    pause_control: &PauseControl,
    focus_active: &AtomicBool,
    require_focus: bool,
    expected_hwnd: isize,
    expected_pause: PauseSnapshot,
    confirmed_new_edge: bool,
) -> Result<bool, &'static str> {
    if focus_matches_hwnd(require_focus, focus_active, expected_hwnd) {
        return Ok(true);
    }
    if require_focus {
        pause_control.observe_resume_focus_loss(expected_pause, confirmed_new_edge)?;
    }
    Ok(false)
}

fn record_cleanup_focus_loss(
    pause_control: &PauseControl,
    expected_pause: PauseSnapshot,
    foreground_restored_before_loss: bool,
) -> Result<(), &'static str> {
    if foreground_restored_before_loss
        && pause_control.observe_resume_focus_loss(expected_pause, true)?
    {
        return Ok(());
    }
    // A fresh NotForeground sample before any positive foreground sample in
    // this drain is the first return gate, not a new loss edge. Preserve a
    // Resume that is waiting for that first return.
    let _ = pause_control.observe_focus_loss_for_snapshot(expected_pause)?;
    Ok(())
}

fn resume_preflight_focus_loss_requires_replan(
    pause_control: &PauseControl,
    expected_pause: PauseSnapshot,
    require_focus: bool,
    error: &PhysicalKeyPreflightError,
) -> Result<bool, &'static str> {
    if !require_focus || *error != PhysicalKeyPreflightError::FocusLostDuringProbe {
        return Ok(false);
    }
    // The typed result is emitted only when the real instrument probe positively
    // observes foreground loss. Other verification failures remain terminal.
    let _ = pause_control.observe_resume_focus_loss(expected_pause, true)?;
    Ok(true)
}

fn prepare_resume_clock_candidate(
    playback: &super::PlaybackClockState,
    resumed_ticks: sky_dispatch_win32::clock::QpcTicks,
) -> Result<super::PlaybackClockState, sky_dispatch_core::time::TimeArithmeticError> {
    let mut candidate = playback.clone();
    candidate.resume_pause(resumed_ticks)?;
    Ok(candidate)
}

fn commit_resume_clock_candidate(
    pause_control: &PauseControl,
    expected_pause: PauseSnapshot,
    playback: &mut super::PlaybackClockState,
    candidate: super::PlaybackClockState,
) -> Result<bool, &'static str> {
    if !pause_control.try_commit_resume(expected_pause)? {
        return Ok(false);
    }
    *playback = candidate;
    Ok(true)
}

pub(crate) fn publish_live_metrics_after_dispatch(
    local: &mut super::WorkerMetricsLocal,
    backend: &sky_dispatch_win32::input::TrackedKeyState,
    shared: &super::SharedMetrics,
    qpc_clock: sky_dispatch_win32::clock::QpcClock,
    now_qpc: sky_dispatch_win32::clock::QpcTicks,
) {
    let _ = try_publish_metrics_with_update(local, shared, qpc_clock, now_qpc, false, |local| {
        publish_backend_counters(backend, local)
    });
}

#[cfg(test)]
fn suspend_live_input_for_dispatch(
    backend: &mut sky_dispatch_win32::input::TrackedKeyState,
    scheduler: &mut sky_dispatch_core::executor::DispatchExecutor,
    cleanup_target: super::cleanup::CleanupTarget<'_>,
) -> Result<(), String> {
    let interrupt = sky_dispatch_win32::event::OwnedEvent::new_auto_reset()
        .expect("test cleanup interrupt event");
    suspend_live_input_for_dispatch_with_control(
        backend,
        scheduler,
        cleanup_target,
        &interrupt,
        || false,
    )
    .map_err(|error| error.to_string())
}

fn suspend_live_input_for_dispatch_with_control(
    backend: &mut sky_dispatch_win32::input::TrackedKeyState,
    scheduler: &mut sky_dispatch_core::executor::DispatchExecutor,
    cleanup_target: super::cleanup::CleanupTarget<'_>,
    interrupt: &sky_dispatch_win32::event::OwnedEvent,
    terminal_requested: impl Fn() -> bool,
) -> Result<(), super::cleanup::SchedulerCleanupError> {
    let session_release_owner = backend.session_release_owner_proof().cloned();
    let mut drain_control = || {
        let stamp = cleanup_target.expected_target.ok_or_else(|| {
            "target generation unavailable while draining tracked safety obligations".to_string()
        })?;
        let release_owner = session_release_owner.as_ref().ok_or_else(|| {
            "session release owner proof is missing while draining tracked obligations".to_string()
        })?;
        super::admission::safety_cleanup_drain_decision(
            cleanup_target.target,
            stamp,
            release_owner,
            cleanup_target.require_owner_identity,
            terminal_requested(),
        )
    };
    super::cleanup::suspend_scheduler_input(
        backend,
        scheduler,
        cleanup_target,
        interrupt,
        &mut drain_control,
    )
    .map(|_| ())
}

pub(crate) fn validate_resume_prerequisites(
    now_ticks: sky_dispatch_win32::clock::QpcTicks,
    target: &SessionTarget,
    target_stamp: TargetStamp,
    supervisor_expired: &SupervisorLeaseState,
    supervisor_lease_timeout_ticks: DurationTicks,
    require_focus: bool,
    backend: &sky_dispatch_win32::input::TrackedKeyState,
) -> Result<(), String> {
    if supervisor_expired.is_expired()
        || supervisor_expired.check_expired(now_ticks, supervisor_lease_timeout_ticks)
    {
        return Err("supervisor lease expired while paused".to_string());
    }
    if !target.is_valid() || !target.is_current(target_stamp.hwnd, target_stamp.generation) {
        return Err("target invalidated while paused".to_string());
    }
    if require_focus {
        let Some(release_owner) = backend.session_release_owner_proof() else {
            return Err("session release owner proof unavailable on resume".to_string());
        };
        if release_owner.target_hwnd() != target_stamp.hwnd
            || release_owner.target_generation() != target_stamp.generation
        {
            return Err(format!(
                "session release owner proof target mismatch on resume: proof has ({}, {}), target has ({}, {})",
                release_owner.target_hwnd(),
                release_owner.target_generation(),
                target_stamp.hwnd,
                target_stamp.generation
            ));
        }
        if target.owner_process_identity_required() {
            let Some(authority) = release_owner.authority() else {
                return Err("session release owner authority missing on resume".to_string());
            };
            if authority.identity().hwnd != target_stamp.hwnd {
                return Err("session release owner authority HWND mismatch on resume".to_string());
            }
            if let Some(target_authority) =
                target.owner_authority_for_generation(target_stamp.generation)
                && authority.identity().owner_pid != target_authority.identity().owner_pid
            {
                return Err("session release owner authority PID mismatch on resume".to_string());
            }
            let continuity = authority.continuity();
            if continuity != sky_dispatch_win32::focus::WindowIdentityContinuity::Continuous {
                return Err(format!(
                    "session release owner authority continuity broken on resume: {continuity:?}"
                ));
            }
        }
        if !target.release_owner_proof_is_current(release_owner) {
            return Err("session release owner proof is not current on resume".to_string());
        }
    } else if target.owner_process_identity_required() {
        let Some(authority) = target.owner_authority_for_generation(target_stamp.generation) else {
            return Err("target owner authority unavailable on resume".to_string());
        };
        let identity = authority.identity();
        if identity.hwnd != target_stamp.hwnd {
            return Err("target HWND mismatch on resume".to_string());
        }
        let continuity = authority.continuity();
        if continuity != sky_dispatch_win32::focus::WindowIdentityContinuity::Continuous {
            return Err(format!(
                "target process identity continuity broken on resume: {continuity:?}"
            ));
        }
    }
    Ok(())
}

#[cfg(any(test, feature = "test-support"))]
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_scheduler_resumable_lifecycle_transition_for_test(
    backend: &mut sky_dispatch_win32::input::TrackedKeyState,
    scheduler: &mut sky_dispatch_core::executor::DispatchExecutor,
    target: &SessionTarget,
    expected_target: Option<TargetStamp>,
    require_owner_identity: bool,
    target_hwnd: isize,
    interrupt: &sky_dispatch_win32::event::OwnedEvent,
) -> Result<(), String> {
    super::cleanup::suspend_scheduler_input(
        backend,
        scheduler,
        super::cleanup::CleanupTarget {
            verification_hwnd: target_hwnd,
            ..super::cleanup::CleanupTarget::for_session(
                target,
                expected_target,
                require_owner_identity,
            )
        },
        interrupt,
        || Ok(sky_dispatch_win32::input::CleanupDrainDecision::default()),
    )
    .map(|_| ())
    .map_err(|error| error.to_string())
}

#[derive(Debug)]
pub struct DispatchCandidate {
    pub(crate) intent: sky_dispatch_core::executor::DispatchSendIntent,
    pub(crate) prepared_packet: sky_dispatch_win32::input::PreparedPhysicalPacket,
    diagnostics: Option<DispatchCandidateDiagnostics>,
}

#[derive(Debug)]
struct DispatchCandidateDiagnostics {
    send: sky_dispatch_core::executor::DispatchSendDiagnostics,
    up_slot_timings: SmallVec<[sky_dispatch_core::executor::UpSlotTiming; 15]>,
}

impl DispatchCandidate {
    #[cfg(test)]
    #[inline]
    pub(crate) fn packet_masks(&self) -> sky_dispatch_win32::input::PhysicalPacket {
        self.prepared_packet.packet()
    }

    #[cfg(test)]
    #[inline]
    pub(crate) fn source_action_index(&self) -> Option<u32> {
        selected_source_action_index(
            self.intent,
            self.diagnostics
                .as_ref()
                .map(|diagnostics| diagnostics.send),
        )
    }

    #[cfg(test)]
    #[inline]
    pub(crate) fn up_only_timing_window(
        &self,
    ) -> Option<sky_dispatch_core::executor::DispatchTimingWindow> {
        let packet = self.prepared_packet.packet();
        if packet.up_mask == 0 || packet.down_mask == 0 {
            return None;
        }
        self.diagnostics
            .as_ref()
            .and_then(|diagnostics| diagnostics.send.up_summary)
            .filter(|summary| summary.slot_count != 0)
            .map(up_only_timing_window)
    }
}

#[inline]
fn selected_source_action_index(
    intent: sky_dispatch_core::executor::DispatchSendIntent,
    diagnostics: Option<sky_dispatch_core::executor::DispatchSendDiagnostics>,
) -> Option<u32> {
    intent
        .down_chord()
        .map(|chord| chord.source_action_index)
        .or_else(|| {
            diagnostics
                .and_then(|diagnostics| diagnostics.up_summary)
                .map(|summary| summary.first_source_action_index)
        })
}

#[inline]
fn trace_kind_for_packet(packet: sky_dispatch_win32::input::PhysicalPacket) -> u8 {
    match (packet.up_mask != 0, packet.down_mask != 0) {
        (true, true) => crate::engine::TRACE_KIND_MIXED,
        (false, true) => crate::engine::TRACE_KIND_DOWN,
        _ => crate::engine::TRACE_KIND_UP,
    }
}

#[derive(Clone, Copy)]
struct EffectivePacket<'a> {
    view: sky_dispatch_win32::input::PreparedPacketView<'a>,
    intent: sky_dispatch_core::executor::DispatchSendIntent,
    diagnostics: Option<sky_dispatch_core::executor::DispatchSendDiagnostics>,
    up_slot_timings: Option<&'a [sky_dispatch_core::executor::UpSlotTiming]>,
}

impl EffectivePacket<'_> {
    #[inline]
    fn packet(&self) -> sky_dispatch_win32::input::PhysicalPacket {
        self.view.packet()
    }

    #[inline]
    fn kind(&self) -> MusicalPacketKind {
        let packet = self.packet();
        MusicalPacketKind::from_masks(packet.down_mask, packet.up_mask)
            .expect("prepared effective packet has a non-zero mask")
    }

    #[inline]
    fn source_action_index(&self) -> Option<u32> {
        selected_source_action_index(self.intent, self.diagnostics)
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FinalAdmissionGateBoundary {
    Entered,
    Returned,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FinalAdmissionGateMarker {
    pub(crate) boundary: FinalAdmissionGateBoundary,
    pub(crate) packet: sky_dispatch_win32::input::PhysicalPacket,
    pub(crate) qpc: Option<sky_dispatch_win32::clock::QpcTicks>,
}

#[inline(always)]
fn sample_precision_gate_qpc(
    observer_enabled: bool,
    qpc_clock: sky_dispatch_win32::clock::QpcClock,
    runtime: Option<&mut super::WorkerRuntime>,
) -> Option<sky_dispatch_win32::clock::QpcTicks> {
    if !observer_enabled {
        return None;
    }

    #[cfg(test)]
    if let Some(runtime) = runtime {
        let sample_index = runtime.precision_gate_qpc_sample_count_for_test;
        runtime.precision_gate_qpc_sample_count_for_test = sample_index.saturating_add(1);
        if runtime.precision_gate_qpc_sample_failure_index_for_test == Some(sample_index) {
            return None;
        }
    }

    #[cfg(not(test))]
    let _ = runtime;

    qpc_clock.now().ok()
}

#[cfg(test)]
fn record_final_admission_gate_marker(
    runtime: &super::WorkerRuntime,
    boundary: FinalAdmissionGateBoundary,
    packet: sky_dispatch_win32::input::PhysicalPacket,
    qpc_clock: sky_dispatch_win32::clock::QpcClock,
) {
    if let Some(hook) = runtime.final_admission_gate_hook_for_test.as_ref() {
        hook(FinalAdmissionGateMarker {
            boundary,
            packet,
            qpc: qpc_clock.now().ok(),
        });
    }
}

fn effective_packet(candidate: &DispatchCandidate) -> EffectivePacket<'_> {
    EffectivePacket {
        view: candidate.prepared_packet.as_view(),
        intent: candidate.intent,
        diagnostics: candidate
            .diagnostics
            .as_ref()
            .map(|diagnostics| diagnostics.send),
        up_slot_timings: candidate
            .diagnostics
            .as_ref()
            .map(|diagnostics| diagnostics.up_slot_timings.as_slice()),
    }
}

fn effective_up_prefix(candidate: &DispatchCandidate) -> Result<EffectivePacket<'_>, String> {
    let original_packet = candidate.prepared_packet.packet();
    if original_packet.up_mask == 0 || original_packet.down_mask == 0 {
        return Err("Up-prefix fallback requires a prepared Mixed packet".to_string());
    }

    let intent = candidate
        .intent
        .up_prefix()
        .ok_or_else(|| "Up-prefix selection has no active scheduler Up slots".to_string())?;
    let view = candidate
        .prepared_packet
        .up_prefix_view()
        .ok_or_else(|| "prepared Mixed packet has no initialized Up prefix".to_string())?;
    let up_summary = candidate
        .diagnostics
        .as_ref()
        .and_then(|diagnostics| diagnostics.send.up_summary)
        .filter(|summary| summary.slot_count != 0);
    let diagnostics =
        up_summary.map(
            |summary| sky_dispatch_core::executor::DispatchSendDiagnostics {
                timing_window: up_only_timing_window(summary),
                up_summary: Some(summary),
            },
        );

    Ok(EffectivePacket {
        view,
        intent,
        diagnostics,
        up_slot_timings: candidate
            .diagnostics
            .as_ref()
            .map(|diagnostics| diagnostics.up_slot_timings.as_slice()),
    })
}

fn proven_raw_zero_down_only(
    candidate: &EffectivePacket<'_>,
    outcome: sky_dispatch_win32::input::SendTransactionOutcome,
) -> bool {
    let packet = candidate.packet();
    let evidence = outcome.evidence;
    let Some(started) = evidence.started_ticks else {
        return false;
    };
    let Some(completed) = evidence.completed_ticks else {
        return false;
    };

    packet.up_mask == 0
        && packet.down_mask != 0
        && candidate
            .intent
            .down_chord()
            .is_some_and(|chord| chord.key_mask == packet.down_mask)
        && packet.event_count() == packet.down_mask.count_ones() as u8
        && outcome.status == sky_dispatch_win32::input::SendTransactionStatus::ZeroProgress
        && evidence.requested_mask == packet.down_mask
        && evidence.confirmed_mask == 0
        && evidence.skipped_mask == 0
        && evidence.first_inserted == 0
        && evidence.attempts == 1
        && evidence.zero_progress_retries == 0
        && matches!(
            evidence.retry_reason,
            sky_dispatch_win32::input::PacketRetryReason::None
                | sky_dispatch_win32::input::PacketRetryReason::ZeroProgress
        )
        && evidence.first_win32_error == evidence.last_win32_error
        && evidence.timing_error.is_none()
        && completed.checked_duration_since(started).is_ok()
}

fn source_action_target(
    candidate: &EffectivePacket<'_>,
    diagnostics: Option<sky_dispatch_core::executor::DispatchSendDiagnostics>,
    epoch_qpc: sky_dispatch_win32::clock::QpcTicks,
) -> Option<(TimelineTicks, sky_dispatch_win32::clock::QpcTicks)> {
    if let Some(chord) = candidate.intent.down_chord() {
        return Some((chord.onset_ticks, candidate.intent.down_authored_qpc()?));
    }
    let summary = diagnostics?.up_summary?;
    let target_ticks = summary
        .authored_target_qpc
        .checked_duration_since(epoch_qpc)
        .ok()
        .map(|ticks| TimelineTicks::from_raw(ticks.as_u64()))?;
    Some((target_ticks, summary.authored_target_qpc))
}

include!("dispatch_loop_scheduler.rs");

#[cfg(any(test, feature = "test-support"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchOutcome {
    Dispatched,
    Replan,
    Exit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DispatchAttemptOutcome {
    Dispatched,
    ModifierHeld,
    Replan,
    Exit,
}

impl DispatchAttemptOutcome {
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn public_outcome(self) -> DispatchOutcome {
        match self {
            Self::Dispatched => DispatchOutcome::Dispatched,
            Self::ModifierHeld => DispatchOutcome::Replan,
            Self::Replan => DispatchOutcome::Replan,
            Self::Exit => DispatchOutcome::Exit,
        }
    }
}

pub(crate) struct DispatchControlSignals<'a> {
    pub(crate) interrupt: &'a sky_dispatch_win32::event::OwnedEvent,
    pub(crate) focus_active: &'a AtomicBool,
    pub(crate) quit_requested: &'a AtomicBool,
    pub(crate) skip_requested: &'a AtomicBool,
    pub(crate) panic_requested: &'a AtomicBool,
    pub(crate) pause_control: &'a PauseControl,
    pub(crate) supervisor_expired: &'a SupervisorLeaseState,
    pub(crate) system_power: &'a SystemPowerState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DispatchReplanAction {
    ContinueImmediately,
    WaitForModifier,
    Exit,
}

struct DispatchReplanWaitContext<'a> {
    target: &'a SessionTarget,
    control_signals: FinalControlSignals<'a>,
    modifier_held: bool,
    focus_active: bool,
    require_focus: bool,
}

/// Apply the worker-loop policy after final packet admission requests replan.
/// A target invalidation is terminal. Modifier-only rejection waits preserve
/// the scheduler's independent Up deadlines.
fn dispatch_replan_action(context: DispatchReplanWaitContext<'_>) -> DispatchReplanAction {
    let controls_allow_wait = matches!(
        final_control_precheck(context.control_signals),
        FinalControlAdmission::Allowed
    );
    if !controls_allow_wait {
        return DispatchReplanAction::ContinueImmediately;
    }
    if context.require_focus && !context.focus_active {
        return DispatchReplanAction::ContinueImmediately;
    }
    if !context.target.is_valid() {
        return DispatchReplanAction::Exit;
    }
    if context.modifier_held {
        return DispatchReplanAction::WaitForModifier;
    }
    DispatchReplanAction::ContinueImmediately
}

pub(crate) struct DispatchAttemptContext<'a> {
    pub(crate) target: &'a SessionTarget,
    pub(crate) config: &'a super::WorkerConfig,
    pub(crate) control: DispatchControlSignals<'a>,
    pub(crate) timing: &'a super::WorkerTimingState,
    pub(crate) qpc_clock: sky_dispatch_win32::clock::QpcClock,
    pub(crate) progress_clock: &'a crate::engine::shared::SharedProgressClock,
    pub(crate) metrics: &'a super::SharedMetrics,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_dispatch_candidate(
    intent: sky_dispatch_core::executor::DispatchSendIntent,
    capture_diagnostics: bool,
    target: &SessionTarget,
    resources: &mut super::WorkerResources,
    runtime: &mut super::WorkerRuntime,
    staged_payload: Option<StagedDispatchPayload>,
) -> Result<Option<DispatchCandidate>, String> {
    let up_mask = intent.up_mask();
    let down_chord = intent.down_chord();
    let down_mask = down_chord.map_or(0, |c| c.key_mask);
    let has_down = down_mask != 0;
    let packet_masks = sky_dispatch_win32::input::PhysicalPacket::new(up_mask, down_mask);
    let target_stamp = resources.target_stamp;

    // WorkerResources owns the target stamp captured at Armed. The session
    // target can only invalidate after that boundary, so runtime checks need
    // the one-way latch rather than repeatedly reloading the immutable stamp.
    if !target.is_valid() {
        runtime.verified_target = None;
        return Ok(None);
    }
    if has_down {
        if let Err(error) = ensure_preflight_for_target(
            &resources.backend,
            target_stamp,
            &mut runtime.verified_target,
        ) {
            runtime.verified_target = None;
            return Err(format!(
                "instrument key preflight failed before SendInput: {error}"
            ));
        }
        if !target.is_valid() {
            runtime.verified_target = None;
            return Ok(None);
        }
    }

    let diagnostics = if capture_diagnostics {
        let capture = resources
            .scheduler
            .capture_send_diagnostics(intent, resources.playback.epoch)
            .map_err(|error| match error {
                sky_dispatch_core::executor::DispatchSendDiagnosticsError::Structural(error) => {
                    format!("strict observer Send structure failed: {error}")
                }
                sky_dispatch_core::executor::DispatchSendDiagnosticsError::NominalTiming(error) => {
                    format!("strict observer Send attribution failed: {error}")
                }
            })?;
        let projected = capture.send;
        let up_slot_timings = capture.up_slot_timings;
        if up_mask != 0
            && projected.up_summary.is_none_or(|summary| {
                summary.slot_count == 0
                    || usize::from(summary.slot_count) != up_mask.count_ones() as usize
                    || Some(summary.musical_up_not_before_qpc) != intent.up_not_before_qpc()
                    || summary.hold_floor_mask & !up_mask != 0
            })
        {
            return Err(
                "missing or inconsistent Up slot timing summary from scheduler".to_string(),
            );
        }
        if projected.timing_window.packet_not_before_qpc != intent.packet_not_before_qpc()
            || up_mask != 0
                && projected.timing_window.musical_up_not_before_qpc != intent.up_not_before_qpc()
            || projected.timing_window.down_not_before_qpc != intent.down_authored_qpc()
        {
            return Err(format!(
                "observer timing projection disagrees with execution floors (projected packet floor {:?}, intent packet floor {:?}, projected Up floor {:?}, intent Up floor {:?})",
                projected.timing_window.packet_not_before_qpc,
                intent.packet_not_before_qpc(),
                projected.timing_window.musical_up_not_before_qpc,
                intent.up_not_before_qpc(),
            ));
        }
        if up_slot_timings.len()
            != usize::from(projected.up_summary.map_or(0, |summary| summary.slot_count))
        {
            return Err("Up slot timing summary disagrees with observer attribution".to_string());
        }
        Some(DispatchCandidateDiagnostics {
            send: projected,
            up_slot_timings,
        })
    } else {
        None
    };

    let prepared_packet = reuse_staged_payload_if_intent_matches(
        staged_payload,
        intent,
        packet_masks,
        &resources.backend,
    )?;

    Ok(Some(DispatchCandidate {
        intent,
        prepared_packet,
        diagnostics,
    }))
}

/// One payload forecast for the scheduler's `Wait` deadline, prepared inside
/// the waiter's existing spin window and retained only in the local dispatch
/// loop iteration. It carries no scheduler cursor, admission or diagnostics.
pub(crate) struct StagedDispatchPayload {
    intent: sky_dispatch_core::executor::DispatchSendIntent,
    prepared_packet: sky_dispatch_win32::input::PreparedPhysicalPacket,
}

/// The single physical packet builder used by forecast staging and the
/// authoritative post-wake path.
fn build_prepared_packet(
    packet_masks: sky_dispatch_win32::input::PhysicalPacket,
    backend: &sky_dispatch_win32::input::TrackedKeyState,
) -> Result<sky_dispatch_win32::input::PreparedPhysicalPacket, String> {
    #[cfg(any(test, feature = "test-support"))]
    record_staged_payload_build_for_test();
    match sky_dispatch_win32::input::PreparedPhysicalPacket::try_new_with_profile(
        packet_masks,
        backend.instrument_key_profile(),
    ) {
        Ok(prepared) => Ok(prepared),
        Err(err) => Err(format!("failed to prepare physical packet: {err}")),
    }
}

/// Forecast one candidate for the `Wait` deadline inside the waiter's spin
/// window. Only a scheduler `Send` whose packet builds successfully is kept.
/// Arithmetic or packet-build errors leave the local slot empty and never
/// record terminal state, cursor, metrics or retry.
pub(crate) fn stage_dispatch_payload_at_deadline(
    deadline_qpc: sky_dispatch_win32::clock::QpcTicks,
    scheduler: &sky_dispatch_core::executor::DispatchExecutor,
    epoch: sky_dispatch_win32::clock::QpcTicks,
    backend: &sky_dispatch_win32::input::TrackedKeyState,
) -> Option<StagedDispatchPayload> {
    let sky_dispatch_core::executor::DispatchDecision::Send(intent) =
        scheduler.evaluate_at(deadline_qpc, epoch).ok()?
    else {
        return None;
    };
    let down_mask = intent.down_chord().map_or(0, |chord| chord.key_mask);
    let packet_masks =
        sky_dispatch_win32::input::PhysicalPacket::new(intent.up_mask(), down_mask);
    let prepared_packet = build_prepared_packet(packet_masks, backend).ok()?;
    Some(StagedDispatchPayload {
        intent,
        prepared_packet,
    })
}

/// Reuse a staged payload only when the authoritative selector's full
/// `DispatchSendIntent` equals the forecast one (Up mask/floor and Down chord
/// plus authored target). Any other intent builds the current packet.
pub(crate) fn reuse_staged_payload_if_intent_matches(
    staged_payload: Option<StagedDispatchPayload>,
    intent: sky_dispatch_core::executor::DispatchSendIntent,
    packet_masks: sky_dispatch_win32::input::PhysicalPacket,
    backend: &sky_dispatch_win32::input::TrackedKeyState,
) -> Result<sky_dispatch_win32::input::PreparedPhysicalPacket, String> {
    match staged_payload {
        Some(staged) if staged.intent == intent => {
            #[cfg(any(test, feature = "test-support"))]
            record_staged_payload_reuse_for_test();
            Ok(staged.prepared_packet)
        }
        Some(_stale) => {
            #[cfg(any(test, feature = "test-support"))]
            record_staged_payload_drop_for_test();
            build_prepared_packet(packet_masks, backend)
        }
        None => build_prepared_packet(packet_masks, backend),
    }
}

// Test-only accounting for the forecast staging path. The counters live on the
// worker thread and are also compiled into `test-support` builds so the
// integration allocation gate and the A/B measurement harness can read them
// through `ProductionDispatchTestHarness`. They never reach a production
// build, which is compiled without `test-support`.
#[cfg(any(test, feature = "test-support"))]
std::thread_local! {
    static STAGED_PAYLOAD_BUILD_COUNT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static STAGED_PAYLOAD_REUSE_COUNT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static STAGED_PAYLOAD_DROP_COUNT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(any(test, feature = "test-support"))]
fn record_staged_payload_build_for_test() {
    STAGED_PAYLOAD_BUILD_COUNT.with(|count| count.set(count.get().saturating_add(1)));
}

#[cfg(any(test, feature = "test-support"))]
fn record_staged_payload_reuse_for_test() {
    STAGED_PAYLOAD_REUSE_COUNT.with(|count| count.set(count.get().saturating_add(1)));
}

#[cfg(any(test, feature = "test-support"))]
fn record_staged_payload_drop_for_test() {
    STAGED_PAYLOAD_DROP_COUNT.with(|count| count.set(count.get().saturating_add(1)));
}

#[cfg(any(test, feature = "test-support"))]
pub(crate) fn reset_staged_payload_counts_for_test() {
    STAGED_PAYLOAD_BUILD_COUNT.with(|count| count.set(0));
    STAGED_PAYLOAD_REUSE_COUNT.with(|count| count.set(0));
    STAGED_PAYLOAD_DROP_COUNT.with(|count| count.set(0));
}

#[cfg(any(test, feature = "test-support"))]
pub(crate) fn staged_payload_counts_for_test() -> (u64, u64, u64) {
    (
        STAGED_PAYLOAD_BUILD_COUNT.with(std::cell::Cell::get),
        STAGED_PAYLOAD_REUSE_COUNT.with(std::cell::Cell::get),
        STAGED_PAYLOAD_DROP_COUNT.with(std::cell::Cell::get),
    )
}

// Keep the live final-admission → deferred-send → scheduler-commit → journal-commit
// boundary emitted as a standalone symbol in `dist` builds so the assembly audit
// inspects it directly without ambiguity.
#[inline(never)]
pub(crate) fn dispatch_candidate(
    candidate: DispatchCandidate,
    ctx: DispatchAttemptContext<'_>,
    resources: &mut super::WorkerResources,
    runtime: &mut super::WorkerRuntime,
    local_metrics: &mut super::WorkerMetricsLocal,
    observer: Option<&super::dispatch::PendingObservationQueue>,
) -> DispatchAttemptOutcome {
    let target = ctx.target;
    let config = ctx.config;
    let interrupt = ctx.control.interrupt;
    let focus_active = ctx.control.focus_active;
    let quit_requested = ctx.control.quit_requested;
    let skip_requested = ctx.control.skip_requested;
    let panic_requested = ctx.control.panic_requested;
    let pause_control = ctx.control.pause_control;
    let supervisor_expired = ctx.control.supervisor_expired;
    let system_power = ctx.control.system_power;
    let timing = ctx.timing;
    let qpc_clock = ctx.qpc_clock;
    let progress_clock = ctx.progress_clock;
    let metrics = ctx.metrics;
    let prepared_candidate = candidate;
    let mut candidate = effective_packet(&prepared_candidate);

    #[cfg(any(test, feature = "test-support"))]
    if candidate.kind().has_down()
        && let Some(hook) = runtime.startup_ordering_hook.as_ref()
    {
        let down_target_qpc = candidate
            .intent
            .down_authored_qpc()
            .expect("selected Down intent retains its authored target");
        hook.record_down_window(
            down_target_qpc.as_u64(),
            candidate.intent.packet_not_before_qpc().as_u64(),
        );
        hook.visit_startup_checkpoint(super::super::config::StartupCheckpoint::FirstDownAdmission);
        hook.mark_first_physical_send_started();
        let source_idx = candidate
            .intent
            .down_chord()
            .map_or(0, |chord| chord.source_action_index);
        hook.maybe_inject_hol_stall(candidate.packet().down_mask, source_idx, qpc_clock);
    }

    if observer.is_some() && prepared_candidate.diagnostics.is_none() {
        runtime.terminal_error =
            Some("strict observer diagnostics missing from prepared candidate".to_string());
        return DispatchAttemptOutcome::Exit;
    }

    let control_signals = FinalControlSignals {
        quit_requested,
        skip_requested,
        panic_requested,
        pause_control,
        supervisor_expired,
        system_power: Some(system_power),
    };
    let expected_target = resources.target_stamp;

    // Keep one optional start for the complete final-admission sequence. A
    // Mixed modifier rejection and its Up-prefix re-admission are one measured
    // gate interval, even when this candidate arrived without a wake sample.
    let precision_gate_start_qpc =
        sample_precision_gate_qpc(observer.is_some(), qpc_clock, Some(&mut *runtime));
    let (admission_result, precision_gate_end_qpc) = loop {
        let packet_kind = candidate.kind();

        #[cfg(test)]
        record_final_admission_gate_marker(
            runtime,
            FinalAdmissionGateBoundary::Entered,
            candidate.packet(),
            qpc_clock,
        );

        if !packet_kind.has_down() {
            match final_control_precheck(control_signals) {
                FinalControlAdmission::Allowed => {}
                FinalControlAdmission::PauseRequested => return DispatchAttemptOutcome::Replan,
                FinalControlAdmission::SystemSuspendRequested => {
                    runtime.terminal_trigger = Some(super::control::TerminalTrigger::SystemSuspend);
                    return DispatchAttemptOutcome::Exit;
                }
                FinalControlAdmission::PanicRequested
                | FinalControlAdmission::QuitRequested
                | FinalControlAdmission::SkipRequested => return DispatchAttemptOutcome::Exit,
            }
        }

        let admission = verify_final_packet_admission(
            target,
            expected_target,
            config.focus.require_focus,
            focus_active,
            control_signals,
            timing.lease_timeout_ticks,
            qpc_clock,
            progress_clock,
            &resources.backend,
            &mut resources.playback,
            runtime,
            local_metrics,
            packet_kind,
        );
        #[cfg(test)]
        record_final_admission_gate_marker(
            runtime,
            FinalAdmissionGateBoundary::Returned,
            candidate.packet(),
            qpc_clock,
        );
        match admission {
            FinalDownAdmissionResult::ModifierHeld if packet_kind == MusicalPacketKind::Mixed => {
                // The modifier blocks only the Down half. Reuse the prepared
                // packet's initialized Up prefix, then run the complete fresh
                // Up-only admission contract before any sender effects.
                candidate = match effective_up_prefix(&prepared_candidate) {
                    Ok(candidate) => candidate,
                    Err(error) => {
                        runtime.terminal_error = Some(error);
                        return DispatchAttemptOutcome::Exit;
                    }
                };
            }
            other => {
                // This is the final admission in the sequence. Missing or
                // failed optional timing evidence remains unavailable and
                // cannot alter the already-computed admission result.
                let precision_gate_end_qpc =
                    sample_precision_gate_qpc(observer.is_some(), qpc_clock, Some(&mut *runtime));
                break (other, precision_gate_end_qpc);
            }
        }
    };

    match admission_result {
        FinalDownAdmissionResult::Allowed => {}
        FinalDownAdmissionResult::ModifierHeld => return DispatchAttemptOutcome::ModifierHeld,
        // Target, foreground, control, owner, and generation replans retain
        // their lifecycle meaning; they never authorize a fallback Up.
        FinalDownAdmissionResult::Replan => return DispatchAttemptOutcome::Replan,
        FinalDownAdmissionResult::Terminal(err) => {
            let (source_action_index, source_action_error) =
                if let Some(source_action_index) = candidate.source_action_index() {
                    (Some(source_action_index), None)
                } else {
                    match resources
                        .scheduler
                        .first_up_source_action_index(candidate.packet().up_mask)
                    {
                        Ok(source_action_index) => (source_action_index, None),
                        Err(error) => (None, Some(error)),
                    }
                };
            runtime.terminal_error = Some(gate_rejection_record(
                &candidate,
                &err,
                source_action_index,
                source_action_error.as_deref(),
            ));
            return DispatchAttemptOutcome::Exit;
        }
    }

    let physical_packet = candidate.packet();
    if resources.backend.session_release_owner_proof().is_none() {
        runtime.terminal_error = Some(
            "session release owner proof is missing at the prepared packet sender".to_string(),
        );
        return DispatchAttemptOutcome::Exit;
    }
    let send_result = resources
        .backend
        .send_prepared_physical_packet_at_final_boundary_deferred_commit_for_target(
            candidate.view,
            expected_target.hwnd,
            expected_target.generation,
        );
    let previous_sendinput_completion_qpc = runtime.last_physical_send_completion_qpc;
    let previous_sender_completion_known = previous_sendinput_completion_qpc.is_some();
    if physical_packet.down_mask != 0 && send_result.evidence.attempts != 0 {
        // Record the physical attempt before optional attribution can fail.
        // The sender owns the syscall evidence; later diagnostics cannot undo it.
        runtime.musical_physical_attempt_started = true;
    }

    // Production carries only the execution intent into the sender. Optional
    // timing attribution is projected here from one compact checked traversal,
    // while the executor still owns the selected Up slots and before
    // completion commit can clear them. The strict observer already captured
    // per-slot detail before transport.
    let mut diagnostic_structure_error = None;
    let mut checked_up_source_action_index = None;
    let send_diagnostics = if let Some(diagnostics) = candidate.diagnostics {
        Some(diagnostics)
    } else {
        match resources
            .scheduler
            .capture_send_attribution(candidate.intent, resources.playback.epoch)
        {
            Ok(attribution) => {
                checked_up_source_action_index = attribution.up_source_action_index;
                attribution.timing.ok()
            }
            Err(error) => {
                diagnostic_structure_error = Some(error);
                None
            }
        }
    };
    let source_action_index = selected_source_action_index(candidate.intent, send_diagnostics)
        .or(checked_up_source_action_index);
    let complete_transport_evidence = send_result.has_complete_evidence_for(physical_packet);
    let valid_sender_timing_evidence = send_result.has_valid_sender_timing_evidence();
    let healthy_completion_evidence = complete_transport_evidence
        && valid_sender_timing_evidence
        && diagnostic_structure_error.is_none();

    #[cfg(any(test, feature = "test-support"))]
    if send_result.evidence.attempts != 0
        && let Some(hook) = runtime.startup_ordering_hook.as_ref()
    {
        hook.record_packet_sender_attempt(PacketSenderAttemptEvidence {
            has_down: physical_packet.down_mask != 0,
            has_up: physical_packet.up_mask != 0,
            sender_start_qpc_ticks: send_result
                .evidence
                .started_ticks
                .map(|ticks| ticks.as_u64()),
            authored_target_qpc_ticks: candidate
                .intent
                .down_authored_qpc()
                .map(|target| target.as_u64())
                .or_else(|| {
                    send_diagnostics
                        .map(|diagnostics| diagnostics.timing_window.authored_target_qpc.as_u64())
                }),
            packet_not_before_qpc_ticks: candidate.intent.packet_not_before_qpc().as_u64(),
            wake_qpc_ticks: runtime
                .last_dispatch_deadline_wake_qpc
                .map(|ticks| ticks.as_u64()),
        });
    }

    let record_packet_metrics = |metrics: &mut super::WorkerMetricsLocal| {
        metrics.observe_precision_packet_result(
            crate::engine::telemetry::metrics::PrecisionPacketTimingObservation {
                sendinput_attempts: send_result.evidence.attempts,
                healthy_completion: healthy_completion_evidence,
                authored_target_qpc: send_diagnostics
                    .map(|diagnostics| diagnostics.timing_window.authored_target_qpc.as_u64()),
                packet_not_before_qpc: candidate.intent.packet_not_before_qpc().as_u64(),
                pre_call_qpc: send_result
                    .evidence
                    .started_ticks
                    .map(|ticks| ticks.as_u64()),
                sendinput_completion_qpc: send_result
                    .evidence
                    .completed_ticks
                    .map(|ticks| ticks.as_u64()),
                previous_sendinput_completion_qpc: previous_sendinput_completion_qpc
                    .map(|ticks| ticks.as_u64()),
                previous_sender_completion_known,
                transport_anomaly: !healthy_completion_evidence,
            },
        );
    };

    if send_result.evidence.attempts == 0 {
        record_packet_metrics(local_metrics);
        if system_power.system_suspend_terminal() {
            runtime.terminal_trigger = Some(super::control::TerminalTrigger::SystemSuspend);
            return DispatchAttemptOutcome::Exit;
        }
        let failure_record = sender_failure_record(&candidate, &send_result, source_action_index);
        let diagnostic_failure = diagnostic_structure_error
            .as_ref()
            .map_or_else(String::new, |error| {
                format!("; diagnostic structure error={error}")
            });
        runtime.terminal_error = Some(format!(
            "SendInput rejected before syscall; authored onset remains unattempted: {failure_record}{diagnostic_failure}"
        ));
        return DispatchAttemptOutcome::Exit;
    }

    if !healthy_completion_evidence {
        record_packet_metrics(local_metrics);
        runtime
            .terminal_trigger
            .get_or_insert(super::control::TerminalTrigger::SenderAnomaly);
        let anomaly_record = sender_failure_record(&candidate, &send_result, source_action_index);
        let anomaly_record = if let Some(error) = diagnostic_structure_error.as_ref() {
            format!("{anomaly_record}; diagnostic structure error={error}")
        } else {
            anomaly_record
        };
        runtime
            .attempted_dispatch_anomaly
            .record(format!("post-call attempted anomaly: {anomaly_record}"));
        // A prior successful sender timestamp is not evidence about this
        // anomalous syscall and must not be attributed to the next packet.
        runtime.last_physical_send_completion_qpc = None;

        if proven_raw_zero_down_only(&candidate, send_result) {
            let chord = candidate
                .intent
                .down_chord()
                .expect("proven raw-zero Down retains its authored chord identity");
            if let Err(error) = resources
                .scheduler
                .consume_attempted_down_after_proven_raw_zero(
                    chord.source_action_index,
                    chord.key_mask,
                )
            {
                let cleanup_suffix = match suspend_live_input_for_dispatch_with_control(
                    &mut resources.backend,
                    &mut resources.scheduler,
                    super::cleanup::CleanupTarget::for_session(
                        target,
                        Some(expected_target),
                        config.focus.require_focus,
                    ),
                    interrupt,
                    || true,
                ) {
                    Ok(()) => String::new(),
                    Err(cleanup_error) => format!("; cleanup_error={cleanup_error}"),
                };
                runtime.terminal_error = Some(format!(
                    "proven-zero Down could not consume its attempted scheduler identity ({error}); tracked cleanup was requested{cleanup_suffix}: {anomaly_record}"
                ));
                return DispatchAttemptOutcome::Exit;
            }
            if let Err(error) = resources
                .backend
                .clear_proven_raw_zero_down_attempt(chord.key_mask)
            {
                let cleanup_suffix = match suspend_live_input_for_dispatch_with_control(
                    &mut resources.backend,
                    &mut resources.scheduler,
                    super::cleanup::CleanupTarget::for_session(
                        target,
                        Some(expected_target),
                        config.focus.require_focus,
                    ),
                    interrupt,
                    || true,
                ) {
                    Ok(()) => String::new(),
                    Err(cleanup_error) => format!("; cleanup_error={cleanup_error}"),
                };
                runtime.terminal_error = Some(format!(
                    "proven-zero Down journal did not match its raw packet ({error}); tracked cleanup was requested{cleanup_suffix}: {anomaly_record}"
                ));
                return DispatchAttemptOutcome::Exit;
            }
            if resources.backend.release_obligation_mask() != 0
                && let Err(error) = suspend_live_input_for_dispatch_with_control(
                    &mut resources.backend,
                    &mut resources.scheduler,
                    super::cleanup::CleanupTarget::for_session(
                        target,
                        Some(expected_target),
                        config.focus.require_focus,
                    ),
                    interrupt,
                    || true,
                )
            {
                runtime.verified_target = None;
                runtime.terminal_error = Some(format!(
                    "proven-zero Down preserved prior obligations but cleanup failed ({error}): {anomaly_record}"
                ));
                return DispatchAttemptOutcome::Exit;
            }
            runtime.terminal_error = Some(format!(
                "musical playback terminated after proven raw-zero Down; no new release obligation was created: {anomaly_record}"
            ));
            return DispatchAttemptOutcome::Exit;
        }
        if resources.backend.release_obligation_mask() != 0
            && let Err(error) = suspend_live_input_for_dispatch_with_control(
                &mut resources.backend,
                &mut resources.scheduler,
                super::cleanup::CleanupTarget::for_session(
                    target,
                    Some(expected_target),
                    config.focus.require_focus,
                ),
                interrupt,
                || true,
            )
        {
            runtime.verified_target = None;
            runtime.terminal_error = Some(format!(
                "post-call anomaly tracked safety cleanup failed or was withheld ({error}): {anomaly_record}"
            ));
            return DispatchAttemptOutcome::Exit;
        }
        runtime
            .production_forensics
            .observe_lifecycle(super::dispatch::observation::ObserverLifecycle::ResetAll);

        if physical_packet.down_mask != 0 {
            let chord = candidate
                .intent
                .down_chord()
                .expect("Down-bearing packet retains its authored chord identity");
            if let Err(error) = resources
                .scheduler
                .consume_attempted_down_after_verified_cleanup(
                    chord.source_action_index,
                    chord.key_mask,
                )
            {
                runtime.terminal_error = Some(format!(
                    "verified cleanup could not consume attempted Down ({error}): {anomaly_record}"
                ));
                return DispatchAttemptOutcome::Exit;
            }
        }

        runtime.terminal_error = Some(format!(
            "musical playback terminated after first sender anomaly: {anomaly_record}"
        ));
        return DispatchAttemptOutcome::Exit;
    }

    let Some(completion_qpc) = send_result.evidence.completed_ticks else {
        record_packet_metrics(local_metrics);
        runtime.terminal_error = Some(format!(
            "healthy SendInput evidence lost its completion QPC: {}",
            sender_failure_record(&candidate, &send_result, source_action_index),
        ));
        return DispatchAttemptOutcome::Exit;
    };

    #[cfg(any(test, feature = "test-support"))]
    if physical_packet.down_mask != 0
        && let Some(hook) = runtime.startup_ordering_hook.as_ref()
    {
        hook.visit_startup_checkpoint(super::super::config::StartupCheckpoint::FirstDownCommitted);
    }
    runtime.last_physical_send_completion_qpc = Some(completion_qpc);

    let confirmed_up_mask = send_result.evidence.confirmed_mask & physical_packet.up_mask;
    let confirmed_down_mask = send_result.evidence.confirmed_mask & physical_packet.down_mask;

    // Close the scheduler/journal transaction before updating optional metrics.
    // Keep the transport attempt in the metrics even if a commit fails.
    let commit_result = match resources.scheduler.on_send_completed_at(
        confirmed_up_mask,
        confirmed_down_mask,
        completion_qpc,
    ) {
        Ok(()) => resources
            .backend
            .commit_physical_packet(physical_packet.up_mask | physical_packet.down_mask)
            .map_err(|error| format!("transport journal commit failed: {error}")),
        Err(error) => Err(format!("scheduler completion commit failed: {error}")),
    };
    record_packet_metrics(local_metrics);
    let source_target =
        source_action_target(&candidate, send_diagnostics, resources.playback.epoch);
    if let (Some(started_qpc), Some((_, source_action_target_qpc))) =
        (send_result.evidence.started_ticks, source_target)
    {
        let _ = super::health::record_sendinput_pre_call_lateness(
            source_action_target_qpc,
            started_qpc,
            timing,
            local_metrics,
        );
    }
    if let Err(error) = commit_result {
        runtime.terminal_error = Some(error);
        return DispatchAttemptOutcome::Exit;
    }

    if confirmed_down_mask != 0 {
        runtime.modifier_hold_started_ticks = None;
    }

    let pre_call_qpc = send_result.evidence.started_ticks;
    runtime.defer_production_packet_result(
        physical_packet,
        source_action_index,
        candidate.intent.packet_not_before_qpc(),
        pre_call_qpc,
        completion_qpc,
        send_result.status,
    );

    if let Some(observer) = observer {
        let observer_diagnostics = send_diagnostics
            .expect("strict observer diagnostic projection was required before transport");
        let timing_window = observer_diagnostics.timing_window;
        let up_summary = observer_diagnostics.up_summary;
        let up_slot_count = usize::from(up_summary.map_or(0, |summary| summary.slot_count));
        let up_slot_timings = candidate
            .up_slot_timings
            .expect("strict observer Up attribution was required before transport");
        let (source_action_target_ticks, _) = source_target
            .expect("strict observer source-action attribution was required before transport");
        let mut up_slots = if up_slot_count == 0 {
            None
        } else {
            observer.acquire_up_slots()
        };
        if up_slot_count != 0 && up_slots.is_none() {
            local_metrics.observer_dropped_samples =
                local_metrics.observer_dropped_samples.saturating_add(1);
        }
        if let Some(storage) = up_slots.as_mut() {
            for (slot, timing) in storage
                .slots
                .as_mut()
                .expect("owned slot storage")
                .iter_mut()
                .zip(up_slot_timings)
            {
                *slot = *timing;
            }
        }
        let wake_qpc = super::dispatch::take_deadline_wake_qpc(runtime);
        let precision_handoff = super::dispatch::precision_handoff(
            runtime,
            wake_qpc,
            precision_gate_start_qpc,
            precision_gate_end_qpc,
        );
        let observation = crate::engine::worker::dispatch::observation::DownObservation {
            wait_sequence: runtime
                .pending_wait_observation
                .map_or(0, |wait| wait.sequence),
            wait_spin_ticks: runtime
                .pending_wait_observation
                .map_or(0, |wait| wait.spin_ticks.as_u64()),
            up_slots,
            up_slot_count: up_slot_count as u8,
            up_pre_call_available: send_result.evidence.started_ticks.is_some(),
            epoch_qpc: resources.playback.epoch,
            allow_pre_epoch_startup_dispatch: runtime.allow_pre_epoch_startup_dispatch,
            physical_target_qpc: timing_window.authored_target_qpc,
            physical_timing_window: timing_window,
            final_policy_qpc: precision_gate_end_qpc,
            pre_call_qpc,
            sendinput_completion_qpc: completion_qpc,
            previous_sendinput_completion_qpc,
            previous_sender_completion_known,
            dispatch_ready_qpc: None,
            wake_qpc,
            precision_handoff,
            requested_packet: physical_packet,
            confirmed_mask: send_result.evidence.confirmed_mask,
            skipped_mask: send_result.evidence.skipped_mask,
            trace: crate::engine::worker::dispatch::observation::DownTraceObservation {
                event_index: candidate
                    .source_action_index()
                    .expect("strict observer source-action identity was required"),
                authored_down_chord_index: candidate
                    .intent
                    .down_chord()
                    .map(|chord| chord.chord_index as u64),
                trace_kind: trace_kind_for_packet(physical_packet),
                result_status: send_result.status,
                send_attempts: send_result.evidence.attempts,
                retry_reason: send_result.evidence.retry_reason,
                chord_integrity_lost: false,
                last_win32_error: send_result.evidence.last_win32_error.unwrap_or(0),
                authored_ticks: source_action_target_ticks,
                effective_deadline_ticks: source_action_target_ticks,
            },
        };
        publish_down_observation(
            observer,
            crate::engine::worker::dispatch::observation::DispatchObservation::Down(observation),
            up_slot_count,
            local_metrics,
        );
    } else if physical_packet.up_mask != 0 {
        account_unobserved_up_slots(local_metrics, physical_packet.up_mask.count_ones() as usize);
    }
    super::dispatch::publish_pending_wait_observation(runtime, observer, local_metrics);

    if metrics.live_diagnostics_enabled.load(Ordering::Relaxed) {
        publish_live_metrics_after_dispatch(
            local_metrics,
            &resources.backend,
            metrics,
            qpc_clock,
            completion_qpc,
        );
    }

    if system_power.system_suspend_terminal() {
        runtime.terminal_trigger = Some(super::control::TerminalTrigger::SystemSuspend);
        return DispatchAttemptOutcome::Exit;
    }

    DispatchAttemptOutcome::Dispatched
}

pub(super) fn dispatch(worker: &mut Worker<'_>) -> Result<(), Box<dyn Any + Send>> {
    let shared = worker.shared;
    let core = &mut worker.core;
    let config = &worker.config;
    let interrupt = &shared.commands.interrupt;
    let pause_control = &shared.commands.pause_control;
    let quit_requested = &shared.commands.quit_requested;
    let skip_requested = &shared.commands.skip_requested;
    let panic_requested = &shared.commands.panic_requested;
    let supervisor_expired = &shared.commands.supervisor_expired;
    let focus_active = &shared.commands.focus_active;
    let system_power = &shared.commands.system_power;
    let target = &shared.target;
    let metrics = &shared.publication.metrics;
    #[cfg(any(test, feature = "test-support"))]
    let command_timing = &shared.commands.command_timing;

    let timing = *core.timing.as_ref().expect("worker timing initialized");
    shared.publication.worker_progress.store(
        crate::engine::WorkerProgressState::Active as u8,
        Ordering::Release,
    );
    let qpc_clock = core
        .resources
        .as_ref()
        .expect("worker resources initialized")
        .clock;

    // Every QPC query after admission is part of the worker's correctness
    // boundary. A failed query is terminal and must take the cleanup path;
    // it must never become timestamp zero or a best-effort continuation.
    macro_rules! qpc_ticks_or_terminal {
        () => {{
            match qpc_clock.now() {
                Ok(value) => value,
                Err(error) => {
                    core.runtime.terminal_error = Some(format!("QPC runtime failure: {error:?}"));
                    break;
                }
            }
        }};
    }

    catch_unwind(AssertUnwindSafe(|| {
        if core.runtime.terminal_error.is_some() {
            return;
        }
        #[cfg(any(test, feature = "test-support"))]
        if let Some(hook) = core.runtime.startup_ordering_hook.as_ref() {
            hook.visit_startup_checkpoint(super::super::config::StartupCheckpoint::InitialWait);
        }
        let resources = core
            .resources
            .as_mut()
            .expect("worker resources initialized");
        let qpc_clock = resources.clock;
        let mut pending_modifier_up_deadline_wake: Option<(
            sky_dispatch_win32::clock::QpcTicks,
            sky_dispatch_win32::clock::QpcTicks,
        )> = None;
        while core.runtime.terminal_error.is_none() {
            // Reduce the previous packet's fixed-size forensic record outside
            // the post-send precision path and before this iteration can
            // admit another physical packet.
            core.runtime.drain_production_forensics(&mut core.metrics);
            // A deadline-wake sample belongs to exactly one physical send.
            // Re-entering the non-precision loop clears any stale sample
            // after interrupts, replans, command transitions, or failures.
            core.runtime.last_dispatch_deadline_wake_qpc = None;
            core.runtime.last_dispatch_deadline_target_qpc = None;
            if let CommandControl::Exit = process_command_control(CommandControlInput {
                signals: CommandControlSignals {
                    quit_requested,
                    skip_requested,
                    panic_requested,
                    supervisor_expired,
                    system_power,
                },
                runtime: CommandControlRuntime {
                    terminal_trigger: &mut core.runtime.terminal_trigger,
                },
            }) {
                break;
            }
            if !target.is_valid() {
                core.runtime.terminal_error.get_or_insert_with(|| {
                    "immutable session target or owner identity was invalidated".to_string()
                });
                break;
            }

            let now_ticks = qpc_ticks_or_terminal!();
            let focus_ok = focus_matches(config.focus.require_focus, focus_active);
            let mut pause_snapshot = pause_control.snapshot();
            if config.focus.require_focus && !focus_ok && !pause_snapshot.focus {
                if let Err(error) = pause_control.observe_focus_loss_for_snapshot(pause_snapshot) {
                    core.runtime.terminal_error = Some(error.to_string());
                    break;
                }
                pause_snapshot = pause_control.snapshot();
            }
            let resume_wait_signals = FinalControlSignals {
                quit_requested,
                skip_requested,
                panic_requested,
                pause_control,
                supervisor_expired,
                system_power: Some(system_power),
            };
            let cleanup_terminal_requested = || {
                pause_exit_terminal_requested(
                    quit_requested,
                    skip_requested,
                    panic_requested,
                    supervisor_expired,
                    system_power,
                )
            };
            #[cfg(any(test, feature = "test-support"))]
            if command_timing.needs_observation() {
                let observed_ticks = match qpc_clock.now() {
                    Ok(ticks) => ticks,
                    Err(error) => {
                        core.runtime.terminal_error =
                            Some(format!("QPC pause observation failed: {error:?}"));
                        break;
                    }
                };
                command_timing.observe_pause(observed_ticks);
            }

            if !focus_ok {
                #[cfg(any(test, feature = "test-support"))]
                if let Some(hook) = core.runtime.startup_ordering_hook.as_ref() {
                    hook.record_focus_gate_rejected();
                }
            }

            for (reason, requested) in [
                (PauseReason::Manual, pause_snapshot.manual),
                (PauseReason::Focus, pause_snapshot.focus),
            ] {
                if requested && !resources.playback.has_pause_reason(reason) {
                    if let Err(error) = resources.playback.enter_pause(reason, now_ticks) {
                        core.runtime.terminal_error =
                            Some(format!("playback clock failure: {error}"));
                        break;
                    }
                    core.runtime.pause_cleanup_pending = true;
                    core.runtime.verified_target = None;
                }
            }
            if core.runtime.terminal_error.is_some() {
                break;
            }
            let paused = resources.playback.is_paused();
            metrics.is_paused.store(paused, Ordering::Relaxed);
            if paused {
                core.runtime.modifier_hold_started_ticks = None;
                let mut cleanup_focus_withheld_generation = None;

                // Retire pending scheduler and tracked-input obligations as
                // soon as the exact target is foreground again. This is
                // independent of Resume and uses the same retained cleanup
                // authority as the existing worker path.
                if core.runtime.pause_cleanup_pending
                    && focus_matches(config.focus.require_focus, focus_active)
                    && let Some(cleanup_target) = load_target_stamp(target)
                    && focus_matches_hwnd(
                        config.focus.require_focus,
                        focus_active,
                        cleanup_target.hwnd,
                    )
                {
                    #[cfg(any(test, feature = "test-support"))]
                    if command_timing.needs_acknowledgment() {
                        command_timing.record_pause_cleanup_obligation_mask(
                            resources.backend.release_obligation_mask(),
                        );
                    }
                    #[cfg(any(test, feature = "test-support"))]
                    if let Some(hook) = core.runtime.startup_ordering_hook.as_ref() {
                        hook.visit_startup_checkpoint(
                            super::super::config::StartupCheckpoint::PauseCleanupAdmission,
                        );
                    }
                    let cleanup_wake_generation = interrupt.signal_generation();
                    match suspend_live_input_for_dispatch_with_control(
                        &mut resources.backend,
                        &mut resources.scheduler,
                        super::cleanup::CleanupTarget::for_session(
                            target,
                            Some(cleanup_target),
                            config.focus.require_focus,
                        )
                        .with_foreground_match_observed_before_drain(),
                        interrupt,
                        cleanup_terminal_requested,
                    ) {
                        Ok(()) => {
                            core.runtime.pause_cleanup_pending = false;
                            core.runtime.production_forensics.observe_lifecycle(
                                super::dispatch::observation::ObserverLifecycle::ResetAll,
                            );
                            if pause_snapshot.manual {
                                *core.errors.abort_counts.entry("manual_pause").or_insert(0) += 1;
                            }
                            if pause_snapshot.focus {
                                *core.errors.abort_counts.entry("focus_lost").or_insert(0) += 1;
                            }
                            publish_backend_metrics(
                                &resources.backend,
                                &mut core.metrics,
                                metrics,
                                &mut core.errors.last_published,
                            );
                            publish_lifecycle_metrics(
                                &core.metrics,
                                metrics,
                                qpc_ticks_or_terminal!(),
                            );
                        }
                        Err(super::cleanup::SchedulerCleanupError::FocusWithheld(observation)) => {
                            if cleanup_terminal_requested() {
                                continue;
                            }
                            if let Err(error) = record_cleanup_focus_loss(
                                pause_control,
                                pause_snapshot,
                                observation.foreground_restored_before_loss,
                            ) {
                                core.runtime.terminal_error = Some(error.to_string());
                                break;
                            }
                            core.runtime.verified_target = None;
                            core.runtime.pause_cleanup_pending = true;
                            cleanup_focus_withheld_generation = Some(cleanup_wake_generation);
                            pause_snapshot = pause_control.snapshot();
                            #[cfg(any(test, feature = "test-support"))]
                            if let Some(hook) = core.runtime.startup_ordering_hook.as_ref() {
                                hook.record_cleanup_focus_withheld();
                            }
                            publish_backend_metrics(
                                &resources.backend,
                                &mut core.metrics,
                                metrics,
                                &mut core.errors.last_published,
                            );
                            publish_lifecycle_metrics(
                                &core.metrics,
                                metrics,
                                qpc_ticks_or_terminal!(),
                            );
                            publish_playback_progress_state(shared, &resources.playback);
                        }
                        Err(super::cleanup::SchedulerCleanupError::Failed(error)) => {
                            core.runtime.verified_target = None;
                            core.runtime.terminal_error =
                                Some(format!("paused input cleanup failed: {error}"));
                            break;
                        }
                    }
                }

                // Publish Pause once required foreground cleanup has completed.
                // If cleanup must wait for focus to return, acknowledge the
                // latched pause while retaining the cleanup obligation.
                if resources.playback.is_paused()
                    && (!core.runtime.pause_cleanup_pending
                        || !focus_matches(config.focus.require_focus, focus_active)
                        || cleanup_focus_withheld_generation.is_some())
                {
                    publish_playback_progress_state(shared, &resources.playback);
                }

                #[cfg(any(test, feature = "test-support"))]
                if resources.playback.has_pause_reason(PauseReason::Manual)
                    && command_timing.needs_acknowledgment()
                {
                    let acknowledged_ticks = match qpc_clock.now() {
                        Ok(ticks) => ticks,
                        Err(error) => {
                            core.runtime.terminal_error =
                                Some(format!("QPC pause acknowledgment failed: {error:?}"));
                            break;
                        }
                    };
                    command_timing.acknowledge_pause(acknowledged_ticks);
                }

                if cleanup_focus_withheld_generation.is_none()
                    && pause_control.resume_intent_matches(pause_snapshot)
                    && focus_matches(config.focus.require_focus, focus_active)
                {
                    let preflight_target = match resolve_resume_target_or_wait(
                        resume_wait_signals,
                        pause_snapshot,
                        focus_active,
                        config.focus.require_focus,
                        target,
                        interrupt,
                        &mut core.runtime,
                    ) {
                        ResumeTargetCheck::Ready(stamp) => stamp,
                        ResumeTargetCheck::Replan => continue,
                        ResumeTargetCheck::Exit => break,
                    };
                    match record_resume_focus_loss_if_observed(
                        pause_control,
                        focus_active,
                        config.focus.require_focus,
                        preflight_target.hwnd,
                        pause_snapshot,
                        false,
                    ) {
                        Ok(true) => {}
                        Ok(false) => continue,
                        Err(error) => {
                            core.runtime.terminal_error = Some(error.to_string());
                            break;
                        }
                    }
                    if let Err(error) = validate_resume_prerequisites(
                        now_ticks,
                        target,
                        preflight_target,
                        supervisor_expired,
                        timing.lease_timeout_ticks,
                        config.focus.require_focus,
                        &resources.backend,
                    ) {
                        core.runtime.verified_target = None;
                        core.runtime.terminal_error = Some(error);
                        break;
                    }
                    match record_resume_focus_loss_if_observed(
                        pause_control,
                        focus_active,
                        config.focus.require_focus,
                        preflight_target.hwnd,
                        pause_snapshot,
                        true,
                    ) {
                        Ok(true) => {}
                        Ok(false) => continue,
                        Err(error) => {
                            core.runtime.terminal_error = Some(error.to_string());
                            break;
                        }
                    }
                    if resources.backend.release_obligation_mask() != 0 {
                        // Focus can return between the earlier paused-cleanup gate and
                        // Resume preflight. Expose the same test admission boundary
                        // before either path performs a fresh cleanup authority sample.
                        #[cfg(any(test, feature = "test-support"))]
                        if let Some(hook) = core.runtime.startup_ordering_hook.as_ref() {
                            hook.visit_startup_checkpoint(
                                super::super::config::StartupCheckpoint::PauseCleanupAdmission,
                            );
                        }
                        let cleanup_wake_generation = interrupt.signal_generation();
                        match suspend_live_input_for_dispatch_with_control(
                            &mut resources.backend,
                            &mut resources.scheduler,
                            super::cleanup::CleanupTarget::for_session(
                                target,
                                Some(preflight_target),
                                config.focus.require_focus,
                            )
                            .with_foreground_match_observed_before_drain(),
                            interrupt,
                            cleanup_terminal_requested,
                        ) {
                            Ok(()) => {}
                            Err(super::cleanup::SchedulerCleanupError::FocusWithheld(
                                observation,
                            )) => {
                                if cleanup_terminal_requested() {
                                    continue;
                                }
                                if let Err(error) = record_cleanup_focus_loss(
                                    pause_control,
                                    pause_snapshot,
                                    observation.foreground_restored_before_loss,
                                ) {
                                    core.runtime.terminal_error = Some(error.to_string());
                                    break;
                                }
                                core.runtime.verified_target = None;
                                core.runtime.pause_cleanup_pending = true;
                                cleanup_focus_withheld_generation = Some(cleanup_wake_generation);
                                pause_snapshot = pause_control.snapshot();
                                #[cfg(any(test, feature = "test-support"))]
                                if let Some(hook) = core.runtime.startup_ordering_hook.as_ref() {
                                    hook.record_cleanup_focus_withheld();
                                }
                                publish_backend_metrics(
                                    &resources.backend,
                                    &mut core.metrics,
                                    metrics,
                                    &mut core.errors.last_published,
                                );
                                publish_lifecycle_metrics(
                                    &core.metrics,
                                    metrics,
                                    qpc_ticks_or_terminal!(),
                                );
                                publish_playback_progress_state(shared, &resources.playback);
                            }
                            Err(super::cleanup::SchedulerCleanupError::Failed(error)) => {
                                core.runtime.verified_target = None;
                                core.runtime.terminal_error =
                                    Some(format!("resume journal cleanup failed: {error}"));
                                break;
                            }
                        }
                    }
                    if cleanup_focus_withheld_generation.is_none() {
                        match record_resume_focus_loss_if_observed(
                            pause_control,
                            focus_active,
                            config.focus.require_focus,
                            preflight_target.hwnd,
                            pause_snapshot,
                            true,
                        ) {
                            Ok(true) => {}
                            Ok(false) => continue,
                            Err(error) => {
                                core.runtime.terminal_error = Some(error.to_string());
                                break;
                            }
                        }
                        if let Err(error) = ensure_preflight_for_target(
                            &resources.backend,
                            preflight_target,
                            &mut core.runtime.verified_target,
                        ) {
                            core.runtime.verified_target = None;
                            match resume_preflight_focus_loss_requires_replan(
                                pause_control,
                                pause_snapshot,
                                config.focus.require_focus,
                                &error,
                            ) {
                                Ok(true) => continue,
                                Ok(false) => {}
                                Err(error) => {
                                    core.runtime.terminal_error = Some(error.to_string());
                                    break;
                                }
                            }
                            core.runtime.terminal_error = Some(format!(
                                "instrument key preflight failed on resume; release the 15 instrument keys before playback: {error}"
                            ));
                            break;
                        }
                        match record_resume_focus_loss_if_observed(
                            pause_control,
                            focus_active,
                            config.focus.require_focus,
                            preflight_target.hwnd,
                            pause_snapshot,
                            true,
                        ) {
                            Ok(true) => {}
                            Ok(false) => continue,
                            Err(error) => {
                                core.runtime.terminal_error = Some(error.to_string());
                                break;
                            }
                        }
                        let resumed_ticks = match complete_pause_exit(
                            PauseExitContext {
                                pause_control,
                                expected_pause: pause_snapshot,
                                qpc_clock,
                                supervisor_expired,
                                quit_requested,
                                skip_requested,
                                panic_requested,
                                system_power,
                                lease_timeout_ticks: timing.lease_timeout_ticks,
                                target,
                                expected_target: preflight_target,
                                focus_active,
                                require_focus: config.focus.require_focus,
                                backend: &resources.backend,
                            },
                            &mut resources.playback,
                            &mut core.runtime,
                        ) {
                            Ok(Some(ticks)) => ticks,
                            Ok(None) => continue,
                            Err(()) => break,
                        };
                        #[cfg(any(test, feature = "test-support"))]
                        if let Ok(elapsed_ticks) = resources.playback.get_elapsed(resumed_ticks) {
                            command_timing
                                .record_manual_resume_commit(resumed_ticks, elapsed_ticks.as_u64());
                        }
                        publish_playback_progress_state(shared, &resources.playback);
                        publish_backend_metrics(
                            &resources.backend,
                            &mut core.metrics,
                            metrics,
                            &mut core.errors.last_published,
                        );
                        publish_lifecycle_metrics(&core.metrics, metrics, resumed_ticks);
                        // Re-enter with a fresh QPC and pause snapshot before any
                        // scheduler action can be admitted.
                        continue;
                    }
                }

                #[cfg(any(test, feature = "test-support"))]
                if let Some(hook) = core.runtime.startup_ordering_hook.as_ref() {
                    hook.visit_startup_checkpoint(
                        super::super::config::StartupCheckpoint::PauseWait,
                    );
                }

                if let Some(cleanup_wake_generation) = cleanup_focus_withheld_generation {
                    if interrupt.signal_generation() == cleanup_wake_generation {
                        let target_snapshot = target.load_stable();
                        let focus_snapshot =
                            focus_matches(config.focus.require_focus, focus_active);
                        let wake_generation = interrupt.signal_generation();
                        if paused_wait_state_is_stable(
                            pause_control,
                            pause_snapshot,
                            focus_active,
                            focus_snapshot,
                            config.focus.require_focus,
                            quit_requested,
                            skip_requested,
                            panic_requested,
                            supervisor_expired,
                            system_power,
                            target,
                            target_snapshot,
                            interrupt,
                            wake_generation,
                        ) && let Err(win32_error) = interrupt.wait_indefinitely()
                        {
                            core.runtime.terminal_error = Some(format!(
                                "paused worker event wait failed (Win32 error {win32_error})"
                            ));
                            break;
                        }
                    }
                    // A signal during cleanup or the interruptible wait owns
                    // the next state reduction, including Stop and Resume.
                    continue;
                }

                let target_snapshot = target.load_stable();
                let focus_snapshot = focus_matches(config.focus.require_focus, focus_active);
                let wake_generation = interrupt.signal_generation();
                if !paused_wait_state_is_stable(
                    pause_control,
                    pause_snapshot,
                    focus_active,
                    focus_snapshot,
                    config.focus.require_focus,
                    quit_requested,
                    skip_requested,
                    panic_requested,
                    supervisor_expired,
                    system_power,
                    target,
                    target_snapshot,
                    interrupt,
                    wake_generation,
                ) {
                    continue;
                }
                if let Err(win32_error) = interrupt.wait_indefinitely() {
                    core.runtime.terminal_error = Some(format!(
                        "paused worker event wait failed (Win32 error {win32_error})"
                    ));
                    break;
                }
                // Control, focus, target, power and lease are rechecked after
                // every interrupt; a clean paused session has no polling timer.
                continue;
            }

            let decision = match evaluate_scheduler_action(
                &resources.scheduler,
                now_ticks,
                resources.playback.epoch,
            ) {
                Ok(decision) => decision,
                Err(error) => {
                    core.runtime.terminal_error = Some(error);
                    break;
                }
            };

            let mut staged_payload = None;
            let intent = match decision {
                sky_dispatch_core::executor::DispatchDecision::Finished => break,
                sky_dispatch_core::executor::DispatchDecision::Send(intent) => {
                    // Already due now; no timer wait armed.
                    // Carry an Up-deadline wake from modifier backoff for one
                    // pass only, attaching it only to an Up at that exact floor.
                    attribute_modifier_up_deadline_wake(
                        pending_modifier_up_deadline_wake.take(),
                        intent.up_mask(),
                        intent.up_not_before_qpc(),
                        &mut core.runtime,
                    );
                    intent
                }
                sky_dispatch_core::executor::DispatchDecision::Wait { deadline_qpc } => {
                    let _ = pending_modifier_up_deadline_wake.take();
                    if deadline_qpc <= now_ticks {
                        continue;
                    }
                    let control_signals = FinalControlSignals {
                        quit_requested,
                        skip_requested,
                        panic_requested,
                        pause_control,
                        supervisor_expired,
                        system_power: Some(system_power),
                    };
                    match pre_wait_admission(
                        target,
                        config.focus.require_focus,
                        focus_active,
                        control_signals,
                        &mut core.runtime,
                    ) {
                        PreWaitAdmission::Proceed => {}
                        PreWaitAdmission::Replan => continue,
                        PreWaitAdmission::Exit => break,
                    }

                    #[cfg(any(test, feature = "test-support"))]
                    if let Some(hook) = core.runtime.startup_ordering_hook.as_ref() {
                        hook.visit_startup_checkpoint(
                            super::super::config::StartupCheckpoint::DispatchWait,
                        );
                        if let Some(chord) = resources.scheduler.current_chord()
                            && (resources.scheduler.active_mask() & chord.key_mask) == 0
                            && let Ok(authored_down_qpc) =
                                resources.playback.epoch.checked_add_duration(
                                    DurationTicks::from_raw(chord.onset_ticks.as_u64()),
                                )
                            && authored_down_qpc == deadline_qpc
                        {
                            hook.record_down_window(
                                authored_down_qpc.as_u64(),
                                deadline_qpc.as_u64(),
                            );
                            hook.visit_startup_checkpoint(
                                super::super::config::StartupCheckpoint::PhysicalWait,
                            );
                        }
                    }

                    let authored_target_ticks = match wait_authored_target_ticks_for_observation(
                        core.observer.pending.is_some(),
                        &resources.scheduler,
                        deadline_qpc,
                        resources.playback.epoch,
                    ) {
                        Ok(ticks) => ticks,
                        Err(error) => {
                            core.runtime.terminal_error = Some(error);
                            break;
                        }
                    };
                    let spin_threshold_ticks = if resources.scheduler.has_physical_work() {
                        timing.effective_spin_threshold_ticks
                    } else {
                        DurationTicks::ZERO
                    };

                    match wait_for_next_boundary_with_spin_once(
                        WaitBoundaryInput {
                            deadline: WaitDeadline {
                                physical_target_qpc: deadline_qpc,
                                spin_threshold_ticks,
                                qpc_clock,
                            },
                            signals: WaitSignals {
                                waiter: &resources.waiter,
                                interrupt,
                            },
                            mutable: WaitMutable {
                                local_metrics: &mut core.metrics,
                                terminal_error: &mut core.runtime.terminal_error,
                            },
                        },
                        || {
                            // Forecast once inside the existing spin window.
                            // Only a local payload slot is filled; errors leave
                            // it empty and never touch admission, diagnostics,
                            // cursor, metrics or retry state.
                            staged_payload = stage_dispatch_payload_at_deadline(
                                deadline_qpc,
                                &resources.scheduler,
                                resources.playback.epoch,
                                &resources.backend,
                            );
                        },
                    ) {
                        WaitBoundary::Due {
                            wait_result,
                            target_qpc,
                            dispatch_qpc,
                            planned_wait_ticks,
                        } => {
                            super::dispatch::publish_pending_wait_observation(
                                &mut core.runtime,
                                core.observer.pending.as_ref(),
                                &mut core.metrics,
                            );
                            core.runtime.pending_wait_observation =
                                super::dispatch::record_wait_attempt(
                                    core.observer.pending.as_ref(),
                                    wait_result,
                                    target_qpc,
                                    planned_wait_ticks,
                                    authored_target_ticks,
                                    resources.playback.epoch,
                                    None,
                                    &mut core.metrics,
                                );
                            if let Some(wait_result) = wait_result {
                                core.runtime.last_dispatch_deadline_wake_qpc = wait_result.wake_qpc;
                                core.runtime.last_dispatch_deadline_target_qpc = Some(target_qpc);
                            } else {
                                core.runtime.last_dispatch_deadline_wake_qpc = Some(dispatch_qpc);
                                core.runtime.last_dispatch_deadline_target_qpc = Some(target_qpc);
                            }
                            match evaluate_scheduler_action(
                                &resources.scheduler,
                                dispatch_qpc,
                                resources.playback.epoch,
                            ) {
                                Ok(sky_dispatch_core::executor::DispatchDecision::Send(intent)) => {
                                    attribute_modifier_up_deadline_wake(
                                        pending_modifier_up_deadline_wake.take(),
                                        intent.up_mask(),
                                        intent.up_not_before_qpc(),
                                        &mut core.runtime,
                                    );
                                    intent
                                }
                                Ok(sky_dispatch_core::executor::DispatchDecision::Wait {
                                    ..
                                }) => continue,
                                Ok(sky_dispatch_core::executor::DispatchDecision::Finished) => {
                                    break;
                                }
                                Err(error) => {
                                    core.runtime.terminal_error = Some(error);
                                    break;
                                }
                            }
                        }
                        WaitBoundary::Interrupted(wait_result, target_qpc, planned_wait_ticks) => {
                            core.runtime.last_dispatch_deadline_wake_qpc = None;
                            core.runtime.last_dispatch_deadline_target_qpc = None;
                            super::dispatch::publish_interrupted_physical_wait(
                                &mut core.runtime,
                                core.observer.pending.as_ref(),
                                &mut core.metrics,
                                wait_result,
                                target_qpc,
                                planned_wait_ticks,
                                authored_target_ticks,
                                resources.playback.epoch,
                            );
                            let _ = interrupt.try_take();
                            continue;
                        }
                        WaitBoundary::Exit => {
                            super::dispatch::publish_pending_wait_observation(
                                &mut core.runtime,
                                core.observer.pending.as_ref(),
                                &mut core.metrics,
                            );
                            break;
                        }
                    }
                }
            };

            let candidate = match prepare_dispatch_candidate(
                intent,
                core.observer.pending.is_some(),
                target,
                resources,
                &mut core.runtime,
                staged_payload,
            ) {
                Ok(Some(candidate)) => candidate,
                Ok(None) => {
                    core.runtime.terminal_error.get_or_insert_with(|| {
                        if target.is_valid() {
                            "immediate packet preparation rejected the immutable session target"
                                .to_string()
                        } else {
                            "immutable session target or owner identity was invalidated".to_string()
                        }
                    });
                    break;
                }
                Err(error) => {
                    core.runtime.terminal_error = Some(error);
                    break;
                }
            };
            let ctx = DispatchAttemptContext {
                target,
                config,
                control: DispatchControlSignals {
                    interrupt,
                    focus_active,
                    quit_requested,
                    skip_requested,
                    panic_requested,
                    pause_control,
                    supervisor_expired,
                    system_power,
                },
                timing: &timing,
                qpc_clock,
                progress_clock: &shared.publication.progress_clock,
                metrics,
            };
            match dispatch_candidate(
                candidate,
                ctx,
                resources,
                &mut core.runtime,
                &mut core.metrics,
                core.observer.pending.as_ref(),
            ) {
                DispatchAttemptOutcome::Dispatched => {
                    continue;
                }
                DispatchAttemptOutcome::Replan => {
                    super::dispatch::publish_pending_wait_observation(
                        &mut core.runtime,
                        core.observer.pending.as_ref(),
                        &mut core.metrics,
                    );
                    let replan_action = dispatch_replan_action(DispatchReplanWaitContext {
                        target,
                        control_signals: FinalControlSignals {
                            quit_requested,
                            skip_requested,
                            panic_requested,
                            pause_control,
                            supervisor_expired,
                            system_power: Some(system_power),
                        },
                        modifier_held: false,
                        focus_active: focus_matches(config.focus.require_focus, focus_active),
                        require_focus: config.focus.require_focus,
                    });
                    match replan_action {
                        DispatchReplanAction::ContinueImmediately => {}
                        DispatchReplanAction::WaitForModifier => {
                            unreachable!("generic replans cannot request modifier-specific backoff")
                        }
                        DispatchReplanAction::Exit => {
                            if !target.is_valid() {
                                core.runtime.terminal_error.get_or_insert_with(|| {
                                    "immutable session target or owner identity was invalidated"
                                        .to_string()
                                });
                            }
                            break;
                        }
                    }
                    continue;
                }
                DispatchAttemptOutcome::ModifierHeld => {
                    super::dispatch::publish_pending_wait_observation(
                        &mut core.runtime,
                        core.observer.pending.as_ref(),
                        &mut core.metrics,
                    );
                    let now_qpc = qpc_ticks_or_terminal!();
                    let hold_started = *core
                        .runtime
                        .modifier_hold_started_ticks
                        .get_or_insert(now_qpc);
                    #[cfg(any(test, feature = "test-support"))]
                    if let Some(hook) = core.runtime.startup_ordering_hook.as_ref()
                        && timing.modifier_hold_timeout_ticks > DurationTicks::ZERO
                        && now_qpc
                            .checked_duration_since(hold_started)
                            .is_ok_and(|elapsed| elapsed >= timing.modifier_hold_timeout_ticks)
                    {
                        hook.visit_startup_checkpoint(
                            super::super::config::StartupCheckpoint::ModifierTimeoutBoundary,
                        );
                    }
                    let replan_action = dispatch_replan_action(DispatchReplanWaitContext {
                        target,
                        control_signals: FinalControlSignals {
                            quit_requested,
                            skip_requested,
                            panic_requested,
                            pause_control,
                            supervisor_expired,
                            system_power: Some(system_power),
                        },
                        modifier_held: true,
                        focus_active: focus_matches(config.focus.require_focus, focus_active),
                        require_focus: config.focus.require_focus,
                    });
                    match replan_action {
                        DispatchReplanAction::ContinueImmediately => {}
                        DispatchReplanAction::WaitForModifier => {
                            let hold_elapsed = match now_qpc.checked_duration_since(hold_started) {
                                Ok(duration) => duration,
                                Err(error) => {
                                    core.runtime.terminal_error =
                                        Some(format!("modifier hold clock failure: {error}"));
                                    break;
                                }
                            };
                            if timing.modifier_hold_timeout_ticks > DurationTicks::ZERO
                                && hold_elapsed >= timing.modifier_hold_timeout_ticks
                            {
                                core.runtime.terminal_error = Some(
                                    "modifier held exceeded bounded wait deadline".to_string(),
                                );
                                break;
                            }
                            let next_active_up_deadline =
                                resources.scheduler.earliest_active_up_due_qpc();
                            let max_hold_deadline = match hold_started
                                .checked_add_duration(timing.modifier_hold_timeout_ticks)
                            {
                                Ok(deadline) => deadline,
                                Err(error) => {
                                    core.runtime.terminal_error = Some(format!(
                                        "modifier hold deadline arithmetic overflow: {error}"
                                    ));
                                    break;
                                }
                            };
                            let modifier_wait = wait_after_modifier_held(
                                now_qpc,
                                next_active_up_deadline,
                                max_hold_deadline,
                                qpc_clock,
                                |clock, deadline, spin_threshold| {
                                    resources.waiter.wait_until_ticks_with_metrics_typed(
                                        clock,
                                        deadline,
                                        spin_threshold,
                                        interrupt,
                                    )
                                },
                            );
                            let modifier_wait = match modifier_wait {
                                Ok(wait) => wait,
                                Err(error) => {
                                    core.runtime.terminal_error = Some(error);
                                    break;
                                }
                            };
                            let interrupted = matches!(
                                modifier_wait,
                                ModifierWaitResult::Waited {
                                    result: sky_dispatch_win32::wait::WaitResult {
                                        outcome: sky_dispatch_win32::wait::WaitOutcome::Interrupted,
                                        ..
                                    },
                                    ..
                                }
                            );
                            match account_modifier_wait_result(
                                modifier_wait,
                                &mut core.runtime,
                                core.observer.pending.as_ref(),
                                &mut core.metrics,
                                resources.playback.epoch,
                            ) {
                                Ok(Some(wake)) => {
                                    pending_modifier_up_deadline_wake = Some(wake);
                                }
                                Ok(None) => {}
                                Err(failure) => {
                                    record_wait_failure(
                                        failure,
                                        &mut core.metrics,
                                        &mut core.runtime.terminal_error,
                                    );
                                    break;
                                }
                            }
                            if interrupted {
                                let _ = interrupt.try_take();
                            }
                        }
                        DispatchReplanAction::Exit => {
                            if !target.is_valid() {
                                core.runtime.terminal_error.get_or_insert_with(|| {
                                    "immutable session target or owner identity was invalidated"
                                        .to_string()
                                });
                            }
                            break;
                        }
                    }
                    continue;
                }
                DispatchAttemptOutcome::Exit => {
                    super::dispatch::publish_pending_wait_observation(
                        &mut core.runtime,
                        core.observer.pending.as_ref(),
                        &mut core.metrics,
                    );
                    break;
                }
            }
        }
        super::dispatch::publish_pending_wait_observation(
            &mut core.runtime,
            core.observer.pending.as_ref(),
            &mut core.metrics,
        );
        shared.publication.worker_progress.store(
            crate::engine::WorkerProgressState::Draining as u8,
            Ordering::Release,
        );
    }))
}

#[cfg(test)]
mod tests {
    #[path = "../../dispatch_loop_deadline_generation_projection_tests.rs"]
    mod deadline_hg_projection;
    #[path = "../../dispatch_loop_deadline_late_due_tests.rs"]
    mod deadline_late_due;
    #[path = "../../dispatch_loop_deadline_post_due_control_tests.rs"]
    mod deadline_post_due_control;
    #[path = "../../dispatch_loop_deadline_real_waiter_tests.rs"]
    mod deadline_real_waiter;
    #[path = "../../dispatch_loop_deadline_wake_evidence_tests.rs"]
    mod deadline_wake_evidence;
    #[path = "../../dispatch_loop_diagnostic_separation_tests.rs"]
    mod diagnostic_separation;
    #[path = "../../dispatch_loop_direct_dispatch_tests.rs"]
    mod direct_dispatch;
    #[path = "../../dispatch_loop_failure_tests.rs"]
    mod failure;
    #[path = "../../dispatch_loop_observer_tests.rs"]
    mod observer;
    #[path = "../../dispatch_loop_owner_proof_tests.rs"]
    mod owner_proof;
    #[path = "../../dispatch_loop_raw_zero_tests.rs"]
    mod raw_zero;
    #[path = "../../dispatch_loop_replan_timing_tests.rs"]
    mod replan_timing;
    #[path = "../../dispatch_loop_safety_tests.rs"]
    mod safety;
    #[path = "../../dispatch_loop_test_support.rs"]
    mod support;
    #[path = "../../dispatch_loop_transport_outcome_tests.rs"]
    mod transport_outcome;
}
