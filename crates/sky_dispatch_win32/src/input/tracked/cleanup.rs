#[cfg(test)]
use super::super::outcome::TerminalReleaseEvidence;
use super::super::outcome::{
    CleanupFocusWithheld, CleanupFocusWithheldStage, GuardedReleaseOutcome, PhysicalPacket,
    ReleaseAllOutcome, TerminalProbeVerdict, TerminalSendAttemptEvidence,
};
use super::super::packet::PreparedPhysicalPacket;
use super::super::physical::{ReconciledRelease, reconcile_logical_release_observation};
use super::{CleanupAttemptAdmission, TrackedKeyState, release_retry_sleep};
use crate::input::ReleaseOwnerProof;
use smallvec::SmallVec;

fn verify_cleanup_probe_authority(
    drain_control: &mut Option<
        &mut dyn FnMut() -> Result<super::super::outcome::CleanupDrainDecision, String>,
    >,
    foreground_match_observed: &mut bool,
    focus_withheld: &mut Option<CleanupFocusWithheld>,
    stage: CleanupFocusWithheldStage,
    probe_observation: Option<TerminalProbeVerdict>,
) -> Result<(), String> {
    let Some(control) = drain_control.as_mut() else {
        return Ok(());
    };
    let decision = control()?;
    if !decision.origin_foreground {
        if !decision.terminal_requested {
            *focus_withheld = Some(CleanupFocusWithheld {
                stage,
                foreground_restored_before_loss: *foreground_match_observed,
                probe_observation,
            });
        }
        return Err("tracked cleanup origin is not foreground for physical probe".into());
    }
    *foreground_match_observed = true;
    Ok(())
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
    /// Terminal finalization may issue one bounded Up transport when QPC is
    /// unavailable, but it is restricted to this session's tracked mask.
    #[cfg(test)]
    pub(crate) fn release_terminal_tracked_scope_for_test(
        &mut self,
        target_hwnd: isize,
    ) -> TerminalReleaseEvidence {
        self.release_scope_with_qpc_fallback(target_hwnd, true, false, false, None, None, 4)
            .terminal_evidence()
    }

    /// Resumable cleanup shares its retry/probe reducer with terminal cleanup.
    /// The worker callback is sampled after every delay and again immediately
    /// before an admitted physical send, allowing Stop to upgrade this drain.
    pub fn release_tracked_with_attempt_admission_and_drain_control(
        &mut self,
        target_hwnd: isize,
        mut admission: impl FnMut(u16, &ReleaseOwnerProof) -> Result<(), String>,
        mut drain_control: impl FnMut() -> Result<super::super::outcome::CleanupDrainDecision, String>,
    ) -> GuardedReleaseOutcome {
        self.release_scope_with_qpc_fallback(
            target_hwnd,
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
            true,
            false,
            false,
            Some(&mut admission),
            None,
            4,
        )
    }

    /// Terminal cleanup with a fresh origin/foreground decision at each drain
    /// boundary. The callback may classify a stop as background; this method
    /// then sends at most one best-effort Up and retains its residual.
    pub fn release_terminal_tracked_scope_with_attempt_admission_and_drain_control(
        &mut self,
        target_hwnd: isize,
        mut admission: impl FnMut(u16, &ReleaseOwnerProof) -> Result<(), String>,
        mut drain_control: impl FnMut() -> Result<super::super::outcome::CleanupDrainDecision, String>,
    ) -> GuardedReleaseOutcome {
        self.release_scope_with_qpc_fallback(
            target_hwnd,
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
        mut terminal_qpc_fallback: bool,
        allow_background_terminal_up: bool,
        share_worker_terminal_budget: bool,
        mut admission: Option<&mut CleanupAttemptAdmission<'_>>,
        mut drain_control: Option<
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
                needs_up_mask: needs_up,
                needs_probe_mask: needs_probe,
            };
        }

        const RELEASE_RETRY_DELAYS_MS: [u64; 3] = [15, 50, 100];

        let start_terminal_raw_invocations = self.terminal_raw_up_invocations;
        let start_terminal_background_invocations = self.terminal_background_raw_up_invocations;
        let mut transport_anomaly = false;
        let mut final_probe_verdict = if needs_probe == 0 {
            TerminalProbeVerdict::NotRequired
        } else {
            TerminalProbeVerdict::Inconclusive(needs_probe)
        };
        let mut terminal_send_attempts = SmallVec::<[TerminalSendAttemptEvidence; 4]>::new();
        let mut withheld_reason = None;
        let mut focus_withheld = None;
        let mut probe_authority_failure_observed = false;
        let mut foreground_match_observed = false;
        let mut last_probe_observation = None;
        let mut attempted_mask = 0u16;
        let mut attempts = 0u8;
        let mut raw_up_invocations = 0u8;
        let mut background_raw_up_invocations = 0u8;
        let mut background_terminal_drain = false;

        for attempt_idx in 0..usize::from(max_raw_up_calls) {
            let mut default_drain_control =
                || Ok(super::super::outcome::CleanupDrainDecision::default());
            let drain_decision = match drain_control.as_mut() {
                Some(control) => match control() {
                    Ok(decision) => decision,
                    Err(reason) => {
                        withheld_reason = Some(reason);
                        break;
                    }
                },
                None => default_drain_control().expect("default drain control is infallible"),
            };
            terminal_qpc_fallback |= drain_decision.terminal_requested;
            let is_worker_terminal = share_worker_terminal_budget
                && (terminal_qpc_fallback || drain_decision.terminal_requested);
            let background_terminal = allow_background_terminal_up
                && drain_decision.terminal_requested
                && !drain_decision.origin_foreground;
            if !drain_decision.origin_foreground && !background_terminal {
                if probe_authority_failure_observed {
                    // A later NotForeground sample cannot erase an earlier
                    // non-focus authority failure from this bounded probe
                    // drain and turn the mixed evidence into a resumable
                    // focus-only deferral.
                    break;
                }
                withheld_reason = Some("tracked cleanup origin is not foreground".into());
                if !drain_decision.terminal_requested {
                    focus_withheld = Some(CleanupFocusWithheld {
                        stage: if needs_up != 0 {
                            CleanupFocusWithheldStage::BeforeUp
                        } else {
                            CleanupFocusWithheldStage::BeforeProbe
                        },
                        foreground_restored_before_loss: foreground_match_observed,
                        probe_observation: last_probe_observation,
                    });
                }
                break;
            }
            if drain_decision.origin_foreground {
                foreground_match_observed = true;
            }
            let cumulative_raw_calls = if is_worker_terminal {
                if background_terminal {
                    start_terminal_background_invocations
                        .saturating_add(background_raw_up_invocations)
                } else {
                    start_terminal_raw_invocations.saturating_add(raw_up_invocations)
                }
            } else {
                if background_terminal {
                    background_raw_up_invocations
                } else {
                    raw_up_invocations
                }
            };

            let total_raw_calls = if is_worker_terminal {
                start_terminal_raw_invocations.saturating_add(raw_up_invocations)
            } else {
                raw_up_invocations
            };

            let raw_attempt_limit = if background_terminal {
                1
            } else {
                max_raw_up_calls
            };

            if background_terminal
                && (cumulative_raw_calls >= raw_attempt_limit
                    || total_raw_calls >= max_raw_up_calls)
            {
                break;
            }
            if needs_up != 0 && cumulative_raw_calls >= raw_attempt_limit {
                break;
            }
            // A background Stop's one safety Up is best-effort transport only;
            // never use a background keyboard observation to discharge it.
            if background_terminal && needs_up == 0 {
                break;
            }

            if attempt_idx > 0 {
                release_retry_sleep(RELEASE_RETRY_DELAYS_MS[attempt_idx - 1]);
            }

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
                let drain_control_callback: &mut dyn FnMut() -> Result<
                    super::super::outcome::CleanupDrainDecision,
                    String,
                > = match drain_control.as_mut() {
                    Some(control) => control,
                    None => &mut default_drain_control,
                };
                let mut background_terminal_attempt = false;
                let emitted = match self.do_emit_up_once(
                    prepared,
                    super::packet_send::CleanupSendContext {
                        terminal_qpc_fallback: &mut terminal_qpc_fallback,
                        allow_background_terminal_up,
                        admission: attempt_admission,
                        drain_control: drain_control_callback,
                        foreground_match_observed: &mut foreground_match_observed,
                        focus_withheld: &mut focus_withheld,
                        last_probe_observation,
                        background_terminal_drain: &mut background_terminal_drain,
                        background_terminal_attempt: &mut background_terminal_attempt,
                        raw_up_invocations: cumulative_raw_calls,
                        attempts: &mut attempts,
                    },
                ) {
                    Ok(emitted) => emitted,
                    Err(reason) => {
                        withheld_reason = Some(reason);
                        break;
                    }
                };
                raw_up_invocations =
                    raw_up_invocations.saturating_add(u8::from(emitted.evidence.attempts != 0));
                if background_terminal_attempt && emitted.evidence.attempts != 0 {
                    background_raw_up_invocations = background_raw_up_invocations.saturating_add(1);
                }
                let is_terminal_attempt = share_worker_terminal_budget
                    && (terminal_qpc_fallback || background_terminal_drain);
                if is_terminal_attempt && emitted.evidence.attempts != 0 {
                    self.terminal_raw_up_invocations =
                        start_terminal_raw_invocations.saturating_add(raw_up_invocations);
                    self.terminal_background_raw_up_invocations =
                        start_terminal_background_invocations
                            .saturating_add(background_raw_up_invocations);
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
                if !terminal_qpc_fallback && emitted.evidence.timing_error.is_some() {
                    self.timing_error = emitted.evidence.timing_error;
                }
                if emitted.evidence.timing_error.is_some() {
                    // A resumable drain whose QPC evidence fails may still
                    // perform bounded safety cleanup on a later iteration;
                    // its caller will withhold Resume admission and terminate.
                    terminal_qpc_fallback = true;
                    if share_worker_terminal_budget {
                        self.terminal_raw_up_invocations =
                            start_terminal_raw_invocations.saturating_add(raw_up_invocations);
                    }
                }

                if background_terminal_drain && emitted.evidence.attempts != 0 {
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

                if background_terminal_drain && raw_up_invocations != 0 {
                    break;
                }
            }

            if needs_probe != 0 {
                match verify_cleanup_probe_authority(
                    &mut drain_control,
                    &mut foreground_match_observed,
                    &mut focus_withheld,
                    CleanupFocusWithheldStage::BeforeProbe,
                    last_probe_observation,
                ) {
                    Err(reason) => {
                        let focus_loss_observed = focus_withheld.is_some();
                        if focus_loss_observed && probe_authority_failure_observed {
                            // Mixed authority evidence is fail-stop at every
                            // probe boundary. Keep the first non-focus reason.
                            focus_withheld = None;
                        } else if focus_loss_observed {
                            withheld_reason = Some(reason);
                        } else {
                            probe_authority_failure_observed = true;
                            if withheld_reason.is_none() {
                                withheld_reason = Some(reason);
                            }
                        }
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
                        last_probe_observation = Some(observed_probe);
                        match verify_cleanup_probe_authority(
                            &mut drain_control,
                            &mut foreground_match_observed,
                            &mut focus_withheld,
                            CleanupFocusWithheldStage::AfterProbe,
                            Some(observed_probe),
                        ) {
                            Err(reason) => {
                                let focus_loss_observed = focus_withheld.is_some();
                                if focus_loss_observed && probe_authority_failure_observed {
                                    // The post-probe observation cannot
                                    // downgrade an earlier authority failure.
                                    focus_withheld = None;
                                } else if focus_loss_observed {
                                    withheld_reason = Some(reason);
                                } else {
                                    probe_authority_failure_observed = true;
                                    if withheld_reason.is_none() {
                                        withheld_reason = Some(reason);
                                    }
                                }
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
                                ReconciledRelease::Held(_) | ReconciledRelease::Inconclusive(_) => {
                                    final_probe_verdict =
                                        TerminalProbeVerdict::Inconclusive(needs_probe);
                                }
                            },
                        }
                    }
                }
            }

            if needs_up == 0 && needs_probe == 0 {
                if self.failed_release_mask == 0 {
                    self.last_error = None;
                }
                if share_worker_terminal_budget
                    && (terminal_qpc_fallback || background_terminal_drain)
                {
                    self.terminal_raw_up_invocations =
                        start_terminal_raw_invocations.saturating_add(raw_up_invocations);
                    self.terminal_background_raw_up_invocations =
                        start_terminal_background_invocations
                            .saturating_add(background_raw_up_invocations);
                    self.cumulative_terminal_send_attempts
                        .extend(terminal_send_attempts.iter().cloned());
                }
                let send_attempts = if share_worker_terminal_budget
                    && !self.cumulative_terminal_send_attempts.is_empty()
                {
                    self.cumulative_terminal_send_attempts.clone()
                } else {
                    terminal_send_attempts
                };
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
                    withheld_reason: None,
                    focus_withheld: None,
                    needs_up_mask: 0,
                    needs_probe_mask: 0,
                };
            }
        }

        let stuck_mask = needs_up | needs_probe;
        let error_msg = "tracked release incomplete".to_string();
        if stuck_mask != 0 {
            self.last_error = Some(error_msg);
            self.failed_release_mask |= needs_up;
        }
        self.needs_probe_mask = (self.needs_probe_mask & !requested_mask) | needs_probe;
        if needs_probe != 0 && !matches!(final_probe_verdict, TerminalProbeVerdict::Held(_)) {
            final_probe_verdict = TerminalProbeVerdict::Inconclusive(needs_probe);
        }
        let verification_inconclusive =
            matches!(final_probe_verdict, TerminalProbeVerdict::Inconclusive(_));

        if share_worker_terminal_budget && (terminal_qpc_fallback || background_terminal_drain) {
            self.terminal_raw_up_invocations =
                start_terminal_raw_invocations.saturating_add(raw_up_invocations);
            self.terminal_background_raw_up_invocations =
                start_terminal_background_invocations.saturating_add(background_raw_up_invocations);
            self.cumulative_terminal_send_attempts
                .extend(terminal_send_attempts.iter().cloned());
        }
        let send_attempts =
            if share_worker_terminal_budget && !self.cumulative_terminal_send_attempts.is_empty() {
                self.cumulative_terminal_send_attempts.clone()
            } else {
                terminal_send_attempts
            };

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
            withheld_reason,
            focus_withheld,
            needs_up_mask: needs_up,
            needs_probe_mask: needs_probe,
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn release_all(&mut self, target_hwnd: isize) -> ReleaseAllOutcome {
        self.release_scope_with_qpc_fallback(target_hwnd, false, false, false, None, None, 4)
            .release_outcome
    }
}
