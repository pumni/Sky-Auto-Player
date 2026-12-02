#[cfg(test)]
use super::super::outcome::TerminalReleaseEvidence;
use super::super::outcome::{
    CleanupFocusWithheld, CleanupFocusWithheldStage, GuardedReleaseOutcome, PhysicalPacket,
    ReleaseAllOutcome, TerminalProbeVerdict, TerminalSendAttemptEvidence,
};
use super::super::packet::PreparedPhysicalPacket;
use super::super::physical::{ReconciledRelease, reconcile_logical_release_observation};
use super::{CleanupAttemptAdmission, TrackedKeyState};
#[cfg(any(test, feature = "test-support"))]
use super::{CleanupBackoffObserver, CleanupBackoffSeam};
use crate::event::OwnedEvent;
use crate::input::ReleaseOwnerProof;
use smallvec::SmallVec;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
#[cfg(any(test, feature = "test-support"))]
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
enum CleanupMonotonicMark {
    Instant(Instant),
    #[cfg(any(test, feature = "test-support"))]
    VirtualNs(u64),
}

impl CleanupMonotonicMark {
    fn checked_add(self, delay: Duration) -> Option<Self> {
        match self {
            Self::Instant(instant) => instant.checked_add(delay).map(Self::Instant),
            #[cfg(any(test, feature = "test-support"))]
            Self::VirtualNs(now_ns) => {
                let delta_ns = u64::try_from(delay.as_nanos()).ok()?;
                now_ns.checked_add(delta_ns).map(Self::VirtualNs)
            }
        }
    }

    fn remaining_until(self, deadline: Self) -> Option<Duration> {
        match (self, deadline) {
            (Self::Instant(now), Self::Instant(end)) => Some(end.saturating_duration_since(now)),
            #[cfg(any(test, feature = "test-support"))]
            (Self::VirtualNs(now_ns), Self::VirtualNs(end_ns)) => {
                Some(Duration::from_nanos(end_ns.saturating_sub(now_ns)))
            }
            #[cfg(any(test, feature = "test-support"))]
            _ => None,
        }
    }
}

enum ActiveBackoffWaiter<'a> {
    Event {
        event: &'a OwnedEvent,
        #[cfg(any(test, feature = "test-support"))]
        observer: Option<Arc<dyn CleanupBackoffObserver>>,
    },
    #[cfg(any(test, feature = "test-support"))]
    Custom(Arc<dyn CleanupBackoffSeam>),
}

impl ActiveBackoffWaiter<'_> {
    fn monotonic_now(&self) -> Option<CleanupMonotonicMark> {
        match self {
            Self::Event { .. } => Some(CleanupMonotonicMark::Instant(Instant::now())),
            #[cfg(any(test, feature = "test-support"))]
            Self::Custom(seam) => seam.monotonic_now_ns().map(CleanupMonotonicMark::VirtualNs),
        }
    }

    fn wait_timeout(&self, attempt_idx: usize, remaining: Duration) -> Result<bool, u32> {
        match self {
            Self::Event {
                event,
                #[cfg(any(test, feature = "test-support"))]
                observer,
            } => {
                #[cfg(not(any(test, feature = "test-support")))]
                let _ = attempt_idx;
                #[cfg(any(test, feature = "test-support"))]
                if let Some(obs) = observer.as_ref() {
                    obs.before_wait(attempt_idx, remaining);
                }
                let result = event.wait_timeout(remaining);
                #[cfg(any(test, feature = "test-support"))]
                if let Some(obs) = observer.as_ref() {
                    obs.after_wait(attempt_idx, result, event.signal_generation());
                }
                result
            }
            #[cfg(any(test, feature = "test-support"))]
            Self::Custom(seam) => seam.wait_timeout(remaining),
        }
    }

    fn fallback_sleep(&self, duration: Duration) {
        if duration.is_zero() {
            return;
        }
        match self {
            Self::Event { .. } => std::thread::sleep(duration),
            #[cfg(any(test, feature = "test-support"))]
            Self::Custom(seam) => seam.fallback_sleep(duration),
        }
    }
}

fn sleep_without_event(duration: Duration) {
    #[cfg(not(test))]
    if !duration.is_zero() {
        std::thread::sleep(duration);
    }
    #[cfg(test)]
    let _ = duration;
}

struct CleanupDrainState<'a> {
    drain_control:
        Option<&'a mut dyn FnMut() -> Result<super::super::outcome::CleanupDrainDecision, String>>,
    terminal_mode: bool,
    terminal_qpc_fallback: bool,
    allow_background_terminal_up: bool,
    share_worker_terminal_budget: bool,
    max_raw_up_calls: u8,
    start_terminal_raw_invocations: u8,
    start_terminal_background_invocations: u8,
    raw_up_invocations: u8,
    background_raw_up_invocations: u8,
    background_terminal_drain: bool,
    probe_authority_failure_observed: bool,
    foreground_match_observed: bool,
    last_probe_observation: Option<TerminalProbeVerdict>,
    withheld_reason: Option<String>,
    focus_withheld: Option<CleanupFocusWithheld>,
    wait_error: Option<String>,
}

impl CleanupDrainState<'_> {
    fn record_withheld_reason(&mut self, reason: String) {
        if self.withheld_reason.is_none() {
            self.withheld_reason = Some(reason);
        }
    }

    fn record_wait_error(&mut self, error: impl Into<String>) {
        if self.wait_error.is_none() {
            self.wait_error = Some(error.into());
        }
        self.terminal_qpc_fallback = true;
    }

    fn is_terminal_budget_active(&self) -> bool {
        self.share_worker_terminal_budget
            && (self.terminal_qpc_fallback || self.background_terminal_drain)
    }

    fn evaluate_control(&mut self, needs_up: u16) -> Option<u8> {
        let drain_decision = match self.drain_control.as_mut() {
            Some(control) => match control() {
                Ok(decision) => decision,
                Err(reason) => {
                    self.record_withheld_reason(reason);
                    return None;
                }
            },
            None => super::super::outcome::CleanupDrainDecision::default(),
        };
        self.terminal_mode |= drain_decision.terminal_requested;
        self.terminal_qpc_fallback |= self.terminal_mode;
        let effective_terminal = self.terminal_mode;
        let is_worker_terminal =
            self.share_worker_terminal_budget && (self.terminal_qpc_fallback || effective_terminal);
        let background_terminal = self.allow_background_terminal_up
            && effective_terminal
            && !drain_decision.origin_foreground;
        if !drain_decision.origin_foreground && !background_terminal {
            if self.probe_authority_failure_observed {
                // A later NotForeground sample cannot erase an earlier
                // non-focus authority failure from this bounded probe drain
                // and turn the mixed evidence into a resumable focus-only
                // deferral.
                return None;
            }
            self.record_withheld_reason("tracked cleanup origin is not foreground".into());
            if !effective_terminal && self.wait_error.is_none() {
                self.focus_withheld = Some(CleanupFocusWithheld {
                    stage: if needs_up != 0 {
                        CleanupFocusWithheldStage::BeforeUp
                    } else {
                        CleanupFocusWithheldStage::BeforeProbe
                    },
                    foreground_restored_before_loss: self.foreground_match_observed,
                    probe_observation: self.last_probe_observation,
                });
            }
            return None;
        }
        if drain_decision.origin_foreground {
            self.foreground_match_observed = true;
        }
        let background_raw_calls_total = if is_worker_terminal {
            self.start_terminal_background_invocations
                .saturating_add(self.background_raw_up_invocations)
        } else {
            self.background_raw_up_invocations
        };
        let total_raw_calls = if is_worker_terminal {
            self.start_terminal_raw_invocations
                .saturating_add(self.raw_up_invocations)
        } else {
            self.raw_up_invocations
        };
        let cumulative_raw_calls = if background_terminal {
            background_raw_calls_total
        } else {
            total_raw_calls
        };
        let raw_attempt_limit = if background_terminal {
            1
        } else {
            self.max_raw_up_calls
        };

        if background_terminal
            && (cumulative_raw_calls >= raw_attempt_limit
                || total_raw_calls >= self.max_raw_up_calls)
        {
            return None;
        }
        if needs_up != 0 && cumulative_raw_calls >= raw_attempt_limit {
            return None;
        }
        // A background Stop's one safety Up is best-effort transport only;
        // never use a background keyboard observation to discharge it.
        if background_terminal && needs_up == 0 {
            return None;
        }
        Some(cumulative_raw_calls)
    }

    /// D12: Always refresh control, authority, and budget BEFORE sleeping.
    /// If no eligible next action remains, exit immediately with exact
    /// residual and fault without sleeping.
    fn run_bounded_fallback(
        &mut self,
        waiter: Option<&ActiveBackoffWaiter<'_>>,
        delay: Duration,
        needs_up: u16,
    ) -> Option<u8> {
        self.evaluate_control(needs_up)?;
        match waiter {
            Some(active) => active.fallback_sleep(delay),
            None => sleep_without_event(delay),
        }
        self.evaluate_control(needs_up)
    }

    fn prepare_round(
        &mut self,
        waiter: Option<&ActiveBackoffWaiter<'_>>,
        attempt_idx: usize,
        delay: Duration,
        needs_up: u16,
    ) -> Option<u8> {
        if attempt_idx == 0 {
            return self.evaluate_control(needs_up);
        }
        let Some(active) = waiter.filter(|_| self.wait_error.is_none()) else {
            return self.run_bounded_fallback(waiter, delay, needs_up);
        };
        let Some(deadline) = active
            .monotonic_now()
            .and_then(|start| start.checked_add(delay))
        else {
            self.record_wait_error("cleanup backoff monotonic deadline unavailable");
            return self.run_bounded_fallback(Some(active), delay, needs_up);
        };

        let mut last_remaining = delay;
        loop {
            let cumulative_raw_calls = self.evaluate_control(needs_up)?;
            let Some(remaining) = active
                .monotonic_now()
                .and_then(|now| now.remaining_until(deadline))
            else {
                self.record_wait_error("cleanup backoff monotonic clock unavailable");
                return self.run_bounded_fallback(
                    Some(active),
                    last_remaining.min(delay),
                    needs_up,
                );
            };
            if remaining.is_zero() {
                return Some(cumulative_raw_calls);
            }
            last_remaining = remaining;
            match active.wait_timeout(attempt_idx, remaining) {
                Ok(_signalled) => continue,
                Err(win32_error) => {
                    self.record_wait_error(format!(
                        "cleanup interrupt wait failed (Win32 error {win32_error})"
                    ));
                    let fallback_remaining = active
                        .monotonic_now()
                        .and_then(|now| now.remaining_until(deadline))
                        .unwrap_or(remaining)
                        .min(delay);
                    return self.run_bounded_fallback(Some(active), fallback_remaining, needs_up);
                }
            }
        }
    }

    fn verify_probe_authority(
        &mut self,
        stage: CleanupFocusWithheldStage,
        probe_observation: Option<TerminalProbeVerdict>,
    ) -> Result<(), String> {
        let Some(control) = self.drain_control.as_mut() else {
            return Ok(());
        };
        let decision = control()?;
        self.terminal_mode |= decision.terminal_requested;
        self.terminal_qpc_fallback |= self.terminal_mode;
        if !decision.origin_foreground {
            if !self.terminal_mode && self.wait_error.is_none() {
                self.focus_withheld = Some(CleanupFocusWithheld {
                    stage,
                    foreground_restored_before_loss: self.foreground_match_observed,
                    probe_observation,
                });
            }
            return Err("tracked cleanup origin is not foreground for physical probe".into());
        }
        self.foreground_match_observed = true;
        Ok(())
    }

    /// Record a probe-authority failure while keeping mixed-authority evidence
    /// fail-stop. Returns `true` when focus loss should stop this drain.
    fn record_probe_authority_failure(&mut self, reason: String) -> bool {
        let focus_loss_observed = self.focus_withheld.is_some();
        if focus_loss_observed && self.probe_authority_failure_observed {
            self.focus_withheld = None;
        } else if focus_loss_observed {
            self.record_withheld_reason(reason);
        } else {
            self.probe_authority_failure_observed = true;
            self.record_withheld_reason(reason);
        }
        focus_loss_observed
    }
}

fn probe_verdict(reconciled: ReconciledRelease, unresolved_mask: u16) -> TerminalProbeVerdict {
    match reconciled {
        ReconciledRelease::VerifiedAllUp => TerminalProbeVerdict::AllUp,
        ReconciledRelease::Held(mask) if mask != 0 && mask & !unresolved_mask == 0 => {
            TerminalProbeVerdict::Held(mask)
        }
        ReconciledRelease::Held(_) | ReconciledRelease::Inconclusive(_) => {
            TerminalProbeVerdict::Inconclusive(unresolved_mask)
        }
    }
}

impl TrackedKeyState {
    fn resolve_backoff_waiter<'a>(
        &self,
        interrupt: Option<&'a OwnedEvent>,
    ) -> Option<ActiveBackoffWaiter<'a>> {
        #[cfg(any(test, feature = "test-support"))]
        if let Some(seam) = self.custom_cleanup_backoff.as_ref() {
            return Some(ActiveBackoffWaiter::Custom(Arc::clone(seam)));
        }
        interrupt.map(|event| ActiveBackoffWaiter::Event {
            event,
            #[cfg(any(test, feature = "test-support"))]
            observer: self.cleanup_backoff_observer.clone(),
        })
    }

    fn flush_terminal_budget_and_evidence(
        &mut self,
        start_terminal_raw_invocations: u8,
        start_terminal_background_invocations: u8,
        raw_up_invocations: u8,
        background_raw_up_invocations: u8,
        terminal_send_attempts: &[TerminalSendAttemptEvidence],
        flushed_terminal_attempts: &mut usize,
    ) {
        self.terminal_raw_up_invocations =
            start_terminal_raw_invocations.saturating_add(raw_up_invocations);
        self.terminal_background_raw_up_invocations =
            start_terminal_background_invocations.saturating_add(background_raw_up_invocations);
        if *flushed_terminal_attempts < terminal_send_attempts.len() {
            self.cumulative_terminal_send_attempts
                .extend_from_slice(&terminal_send_attempts[*flushed_terminal_attempts..]);
            *flushed_terminal_attempts = terminal_send_attempts.len();
        }
    }

    /// Terminal finalization may issue one bounded Up transport when QPC is
    /// unavailable, but it is restricted to this session's tracked mask.
    #[cfg(test)]
    pub(crate) fn release_terminal_tracked_scope_for_test(
        &mut self,
        target_hwnd: isize,
    ) -> TerminalReleaseEvidence {
        self.release_scope_with_qpc_fallback(target_hwnd, None, true, false, false, None, None, 4)
            .terminal_evidence()
    }

    /// Resumable cleanup shares its retry/probe reducer with terminal cleanup.
    /// Retry backoffs wait on the worker's existing lifecycle `OwnedEvent` with
    /// a fixed monotonic deadline per round so focus/control changes are
    /// observed promptly without shortening configured minimum delays.
    pub fn release_tracked_with_attempt_admission_and_drain_control(
        &mut self,
        target_hwnd: isize,
        interrupt: &OwnedEvent,
        mut admission: impl FnMut(u16, &ReleaseOwnerProof) -> Result<(), String>,
        mut drain_control: impl FnMut() -> Result<super::super::outcome::CleanupDrainDecision, String>,
    ) -> GuardedReleaseOutcome {
        self.release_scope_with_qpc_fallback(
            target_hwnd,
            Some(interrupt),
            false,
            true,
            true,
            Some(&mut admission),
            Some(&mut drain_control),
            4,
        )
    }

    /// Terminal cleanup with explicit per-attempt origin admission.
    /// Terminal QPC fallback remains available, but never bypasses the fresh
    /// per-attempt origin admission.
    #[cfg(test)]
    pub(crate) fn release_terminal_tracked_scope_with_attempt_admission(
        &mut self,
        target_hwnd: isize,
        mut admission: impl FnMut(u16, &ReleaseOwnerProof) -> Result<(), String>,
    ) -> GuardedReleaseOutcome {
        self.release_scope_with_qpc_fallback(
            target_hwnd,
            None,
            true,
            false,
            false,
            Some(&mut admission),
            None,
            4,
        )
    }

    /// Terminal cleanup with a fresh origin/foreground decision at each drain
    /// boundary and interruptible retry backoff on the worker's lifecycle
    /// event. The callback may classify a stop as background; this method
    /// then sends at most one best-effort Up and retains its residual.
    pub fn release_terminal_tracked_scope_with_attempt_admission_and_drain_control(
        &mut self,
        target_hwnd: isize,
        interrupt: &OwnedEvent,
        mut admission: impl FnMut(u16, &ReleaseOwnerProof) -> Result<(), String>,
        mut drain_control: impl FnMut() -> Result<super::super::outcome::CleanupDrainDecision, String>,
    ) -> GuardedReleaseOutcome {
        self.release_scope_with_qpc_fallback(
            target_hwnd,
            Some(interrupt),
            true,
            true,
            true,
            Some(&mut admission),
            Some(&mut drain_control),
            4,
        )
    }

    /// Recovery uses the same journal, sender admission and release reducer as
    /// worker cleanup, but each foreground transition is one finite attempt.
    /// The limit is deliberately capped at the worker's four-call budget and
    /// is applied to the whole drain invocation, including QPC fallback.
    pub fn release_terminal_tracked_scope_with_attempt_admission_and_drain_control_with_raw_call_budget(
        &mut self,
        target_hwnd: isize,
        mut admission: impl FnMut(u16, &ReleaseOwnerProof) -> Result<(), String>,
        mut drain_control: impl FnMut() -> Result<super::super::outcome::CleanupDrainDecision, String>,
        max_raw_up_calls: u8,
    ) -> GuardedReleaseOutcome {
        self.release_scope_with_qpc_fallback(
            target_hwnd,
            None,
            true,
            false,
            false,
            Some(&mut admission),
            Some(&mut drain_control),
            max_raw_up_calls.clamp(1, 4),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn release_scope_with_qpc_fallback(
        &mut self,
        target_hwnd: isize,
        interrupt: Option<&OwnedEvent>,
        terminal_qpc_fallback: bool,
        allow_background_terminal_up: bool,
        share_worker_terminal_budget: bool,
        mut admission: Option<&mut CleanupAttemptAdmission<'_>>,
        drain_control: Option<
            &mut dyn FnMut() -> Result<super::super::outcome::CleanupDrainDecision, String>,
        >,
        max_raw_up_calls: u8,
    ) -> GuardedReleaseOutcome {
        let requested_mask = self.release_obligation_mask();

        if requested_mask == 0 {
            let send_attempts = if share_worker_terminal_budget
                && !self.cumulative_terminal_send_attempts.is_empty()
            {
                self.cumulative_terminal_send_attempts.clone()
            } else {
                SmallVec::new()
            };
            return GuardedReleaseOutcome {
                release_outcome: ReleaseAllOutcome {
                    attempted_mask: 0,
                    transport_anomaly: false,
                    released_successfully: true,
                    stuck_mask: 0,
                    verification_inconclusive: false,
                    attempts: 0,
                },
                send_attempts,
                probe_verdict: TerminalProbeVerdict::NotRequired,
                withheld_reason: None,
                focus_withheld: None,
                wait_error: None,
                needs_up_mask: 0,
                needs_probe_mask: 0,
            };
        }

        let mut needs_probe = self.needs_probe_mask & requested_mask;
        let mut needs_up = self.needs_up_mask() & requested_mask;
        let mut prepared_up = if needs_up == 0 {
            None
        } else {
            PreparedPhysicalPacket::try_new_with_profile(
                PhysicalPacket::new(needs_up, 0),
                &self.instrument_key_profile,
            )
            .ok()
        };
        if needs_up != 0 && prepared_up.is_none() {
            self.last_error = Some("tracked Up packet preparation failed".into());
            return GuardedReleaseOutcome {
                release_outcome: ReleaseAllOutcome {
                    attempted_mask: 0,
                    transport_anomaly: true,
                    released_successfully: false,
                    stuck_mask: needs_up | needs_probe,
                    verification_inconclusive: true,
                    attempts: 0,
                },
                send_attempts: SmallVec::new(),
                probe_verdict: TerminalProbeVerdict::Inconclusive(needs_up | needs_probe),
                withheld_reason: Some("tracked Up packet preparation failed".into()),
                focus_withheld: None,
                wait_error: None,
                needs_up_mask: needs_up,
                needs_probe_mask: needs_probe,
            };
        }

        const RELEASE_RETRY_DELAYS_MS: [u64; 3] = [15, 50, 100];

        let backoff_waiter = self.resolve_backoff_waiter(interrupt);
        let mut drain = CleanupDrainState {
            drain_control,
            terminal_mode: terminal_qpc_fallback,
            terminal_qpc_fallback,
            allow_background_terminal_up,
            share_worker_terminal_budget,
            max_raw_up_calls,
            start_terminal_raw_invocations: self.terminal_raw_up_invocations,
            start_terminal_background_invocations: self.terminal_background_raw_up_invocations,
            raw_up_invocations: 0,
            background_raw_up_invocations: 0,
            background_terminal_drain: false,
            probe_authority_failure_observed: false,
            foreground_match_observed: false,
            last_probe_observation: None,
            withheld_reason: None,
            focus_withheld: None,
            wait_error: None,
        };
        let mut transport_anomaly = false;
        let mut final_probe_verdict = if needs_probe == 0 {
            TerminalProbeVerdict::NotRequired
        } else {
            TerminalProbeVerdict::Inconclusive(needs_probe)
        };
        let mut terminal_send_attempts = SmallVec::<[TerminalSendAttemptEvidence; 4]>::new();
        let mut flushed_terminal_attempts = 0usize;
        let mut attempted_mask = 0u16;
        let mut attempts = 0u8;

        let loop_result = catch_unwind(AssertUnwindSafe(|| {
            for attempt_idx in 0..usize::from(max_raw_up_calls) {
                let delay = if attempt_idx == 0 {
                    Duration::ZERO
                } else {
                    Duration::from_millis(RELEASE_RETRY_DELAYS_MS[attempt_idx - 1])
                };
                let Some(cumulative_raw_calls) =
                    drain.prepare_round(backoff_waiter.as_ref(), attempt_idx, delay, needs_up)
                else {
                    break;
                };

                if needs_up != 0 {
                    let previous_needs_up = needs_up;
                    let admission_required = admission.is_some();
                    let mut reborrowed_admission =
                        |mask, proof: &ReleaseOwnerProof| match admission.as_mut() {
                            Some(check) => check(mask, proof),
                            None => Ok(()),
                        };
                    let attempt_admission = admission_required.then_some(
                        &mut reborrowed_admission
                            as &mut dyn FnMut(u16, &ReleaseOwnerProof) -> Result<(), String>,
                    );
                    let Some(prepared) = prepared_up.as_ref() else {
                        unreachable!("nonempty needs_up was prepared before the drain")
                    };
                    let mut default_drain_control =
                        || Ok(super::super::outcome::CleanupDrainDecision::default());
                    let drain_control_callback: &mut dyn FnMut() -> Result<
                        super::super::outcome::CleanupDrainDecision,
                        String,
                    > = match drain.drain_control.as_mut() {
                        Some(control) => *control,
                        None => &mut default_drain_control,
                    };
                    let mut background_terminal_attempt = false;
                    let emitted = match self.do_emit_up_once(
                        prepared,
                        super::packet_send::CleanupSendContext {
                            terminal_mode: &mut drain.terminal_mode,
                            terminal_qpc_fallback: &mut drain.terminal_qpc_fallback,
                            wait_failed: drain.wait_error.is_some(),
                            allow_background_terminal_up,
                            admission: attempt_admission,
                            drain_control: drain_control_callback,
                            foreground_match_observed: &mut drain.foreground_match_observed,
                            focus_withheld: &mut drain.focus_withheld,
                            last_probe_observation: drain.last_probe_observation,
                            background_terminal_drain: &mut drain.background_terminal_drain,
                            background_terminal_attempt: &mut background_terminal_attempt,
                            raw_up_invocations: cumulative_raw_calls,
                            attempts: &mut attempts,
                        },
                    ) {
                        Ok(emitted) => emitted,
                        Err(reason) => {
                            drain.record_withheld_reason(reason);
                            break;
                        }
                    };
                    drain.raw_up_invocations = drain
                        .raw_up_invocations
                        .saturating_add(u8::from(emitted.evidence.attempts != 0));
                    if background_terminal_attempt && emitted.evidence.attempts != 0 {
                        drain.background_raw_up_invocations =
                            drain.background_raw_up_invocations.saturating_add(1);
                    }
                    if emitted.evidence.attempts != 0 {
                        attempted_mask |= previous_needs_up;
                    }
                    let packet = prepared.packet();
                    let raw_transport_complete = emitted.has_complete_raw_transport_for(packet);
                    transport_anomaly |= !emitted.has_complete_evidence_for(packet)
                        || emitted.evidence.timing_error.is_some();
                    let attempt_evidence = TerminalSendAttemptEvidence {
                        raw_calls: emitted.evidence.attempts,
                        requested_events: emitted.evidence.requested_mask.count_ones() as u8,
                        inserted_events: emitted.evidence.first_inserted,
                        win32_error: emitted
                            .evidence
                            .last_win32_error
                            .or(emitted.evidence.first_win32_error),
                        started_ticks: emitted.evidence.started_ticks,
                        completed_ticks: emitted.evidence.completed_ticks,
                        qpc_error: emitted.evidence.timing_error,
                    };
                    terminal_send_attempts.push(attempt_evidence);
                    if !drain.terminal_qpc_fallback && emitted.evidence.timing_error.is_some() {
                        self.timing_error = emitted.evidence.timing_error;
                    }
                    if emitted.evidence.timing_error.is_some() {
                        // A resumable drain whose QPC evidence fails may still
                        // perform bounded safety cleanup on a later iteration;
                        // its caller will withhold Resume admission and terminate.
                        drain.terminal_qpc_fallback = true;
                    }
                    if drain.is_terminal_budget_active() {
                        self.flush_terminal_budget_and_evidence(
                            drain.start_terminal_raw_invocations,
                            drain.start_terminal_background_invocations,
                            drain.raw_up_invocations,
                            drain.background_raw_up_invocations,
                            &terminal_send_attempts,
                            &mut flushed_terminal_attempts,
                        );
                    }

                    if drain.background_terminal_drain && emitted.evidence.attempts != 0 {
                        // Background terminal transport is retained as sender
                        // evidence only. It cannot discharge the original Up
                        // obligation or create a foreground-qualified probe-only
                        // residual.
                        self.active_mask &= !previous_needs_up;
                        self.possibly_active_mask &= !previous_needs_up;
                        self.failed_release_mask |= previous_needs_up;
                        self.in_flight_mask &= !previous_needs_up;
                        self.needs_probe_mask &= !previous_needs_up;
                    } else if raw_transport_complete {
                        self.active_mask &= !previous_needs_up;
                        self.possibly_active_mask &= !previous_needs_up;
                        self.failed_release_mask &= !previous_needs_up;
                        self.in_flight_mask &= !previous_needs_up;
                        self.needs_probe_mask |= previous_needs_up;
                        needs_up &= !previous_needs_up;
                        needs_probe |= previous_needs_up;
                        prepared_up = None;
                    }

                    if drain.background_terminal_drain && drain.raw_up_invocations != 0 {
                        break;
                    }
                }

                if needs_probe != 0 {
                    match drain.verify_probe_authority(
                        CleanupFocusWithheldStage::BeforeProbe,
                        drain.last_probe_observation,
                    ) {
                        Err(reason) => {
                            let focus_loss_observed = drain.record_probe_authority_failure(reason);
                            final_probe_verdict = TerminalProbeVerdict::Inconclusive(needs_probe);
                            if focus_loss_observed {
                                break;
                            }
                        }
                        Ok(()) => {
                            let physical_state =
                                self.resolve_release_probe(target_hwnd, needs_probe, needs_probe);
                            let reconciled = reconcile_logical_release_observation(
                                needs_probe,
                                needs_probe,
                                physical_state,
                            );
                            let observed_probe = probe_verdict(reconciled, needs_probe);
                            drain.last_probe_observation = Some(observed_probe);
                            match drain.verify_probe_authority(
                                CleanupFocusWithheldStage::AfterProbe,
                                Some(observed_probe),
                            ) {
                                Err(reason) => {
                                    let focus_loss_observed =
                                        drain.record_probe_authority_failure(reason);
                                    final_probe_verdict =
                                        TerminalProbeVerdict::Inconclusive(needs_probe);
                                    if focus_loss_observed {
                                        break;
                                    }
                                }
                                Ok(()) => match reconciled {
                                    ReconciledRelease::VerifiedAllUp => {
                                        self.needs_probe_mask &= !needs_probe;
                                        needs_probe = 0;
                                        final_probe_verdict = TerminalProbeVerdict::AllUp;
                                    }
                                    ReconciledRelease::Held(held_mask)
                                        if held_mask != 0 && held_mask & !needs_probe == 0 =>
                                    {
                                        final_probe_verdict = TerminalProbeVerdict::Held(held_mask);
                                    }
                                    ReconciledRelease::Held(_)
                                    | ReconciledRelease::Inconclusive(_) => {
                                        final_probe_verdict =
                                            TerminalProbeVerdict::Inconclusive(needs_probe);
                                    }
                                },
                            }
                        }
                    }
                }

                if needs_up == 0 && needs_probe == 0 {
                    break;
                }
            }
        }));

        if let Err(panic_payload) = loop_result {
            if (needs_up | needs_probe) != 0 {
                self.failed_release_mask |= needs_up;
                self.needs_probe_mask = (self.needs_probe_mask & !requested_mask) | needs_probe;
            }
            if share_worker_terminal_budget {
                self.flush_terminal_budget_and_evidence(
                    drain.start_terminal_raw_invocations,
                    drain.start_terminal_background_invocations,
                    drain.raw_up_invocations,
                    drain.background_raw_up_invocations,
                    &terminal_send_attempts,
                    &mut flushed_terminal_attempts,
                );
            }
            resume_unwind(panic_payload);
        }

        if drain.is_terminal_budget_active() {
            self.flush_terminal_budget_and_evidence(
                drain.start_terminal_raw_invocations,
                drain.start_terminal_background_invocations,
                drain.raw_up_invocations,
                drain.background_raw_up_invocations,
                &terminal_send_attempts,
                &mut flushed_terminal_attempts,
            );
        }

        let send_attempts =
            if share_worker_terminal_budget && !self.cumulative_terminal_send_attempts.is_empty() {
                self.cumulative_terminal_send_attempts.clone()
            } else {
                terminal_send_attempts
            };

        if needs_up == 0 && needs_probe == 0 {
            if self.failed_release_mask == 0 {
                self.last_error = None;
            }
            // D11: A later qualified AllUp probe reconciles the journal, but
            // MUST NOT erase a prior non-focus authority error or wait error.
            return GuardedReleaseOutcome {
                release_outcome: ReleaseAllOutcome {
                    attempted_mask,
                    transport_anomaly,
                    released_successfully: true,
                    stuck_mask: 0,
                    verification_inconclusive: false,
                    attempts,
                },
                send_attempts,
                probe_verdict: if attempted_mask == 0 {
                    TerminalProbeVerdict::AllUp
                } else {
                    final_probe_verdict
                },
                withheld_reason: drain.withheld_reason,
                focus_withheld: None,
                wait_error: drain.wait_error,
                needs_up_mask: 0,
                needs_probe_mask: 0,
            };
        }

        let stuck_mask = needs_up | needs_probe;
        if stuck_mask != 0 {
            self.last_error = Some("tracked release incomplete".to_string());
            self.failed_release_mask |= needs_up;
        }
        self.needs_probe_mask = (self.needs_probe_mask & !requested_mask) | needs_probe;
        if needs_probe != 0 && !matches!(final_probe_verdict, TerminalProbeVerdict::Held(_)) {
            final_probe_verdict = TerminalProbeVerdict::Inconclusive(needs_probe);
        }
        let verification_inconclusive =
            matches!(final_probe_verdict, TerminalProbeVerdict::Inconclusive(_));

        GuardedReleaseOutcome {
            release_outcome: ReleaseAllOutcome {
                attempted_mask,
                transport_anomaly,
                released_successfully: stuck_mask == 0,
                stuck_mask,
                verification_inconclusive,
                attempts,
            },
            send_attempts,
            probe_verdict: final_probe_verdict,
            withheld_reason: drain.withheld_reason,
            focus_withheld: drain.focus_withheld,
            wait_error: drain.wait_error,
            needs_up_mask: needs_up,
            needs_probe_mask: needs_probe,
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn release_all(&mut self, target_hwnd: isize) -> ReleaseAllOutcome {
        self.release_scope_with_qpc_fallback(target_hwnd, None, false, false, false, None, None, 4)
            .release_outcome
    }
}
