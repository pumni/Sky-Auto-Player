use super::replan_timing::prepare_from_worker_direct_evaluation;
use super::support::{qpc_offset, send_decision_at, test_chord};
use crate::engine::shared::{
    PauseControl, ResumeDisposition, SupervisorLeaseState, SystemPowerState,
};
use crate::engine::test_support::ProductionDispatchTestHarness;
use crate::engine::worker::{DispatchOutcome, FinalDownAdmissionResult};
use sky_dispatch_core::clock::{PauseReason, PlaybackClockState};
use sky_dispatch_core::executor::DispatchDecision;
use sky_dispatch_core::time::{DurationTicks, QpcTicks, TimelineTicks};
use sky_dispatch_win32::input::{
    InstrumentPhysicalState, PacketRetryReason, PhysicalPacket, SendEvidence,
    SendTransactionOutcome, SendTransactionStatus,
};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[test]
fn exact_foreground_mismatch_during_resume_supersedes_and_allows_a_fresh_request() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(2));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(202)));

    let focus_active = AtomicBool::new(true);
    let pause = PauseControl::default();
    pause.observe_focus_loss().expect("original focus loss");
    let original = pause.snapshot();
    pause
        .request_resume(original.generation)
        .expect("Resume for original pause");
    let mut clock = PlaybackClockState::new(QpcTicks::from_raw(10));
    clock
        .enter_pause(PauseReason::Focus, QpcTicks::from_raw(20))
        .unwrap();
    let candidate = super::super::prepare_resume_clock_candidate(&clock, QpcTicks::from_raw(30))
        .expect("checked local clock candidate");

    assert!(
        !super::super::record_resume_focus_loss_if_observed(
            &pause,
            &focus_active,
            true,
            1,
            original,
            true,
        )
        .expect("missed watcher edge becomes a pause generation")
    );
    assert!(
        !super::super::commit_resume_clock_candidate(&pause, original, &mut clock, candidate,)
            .expect("stale Resume cannot commit")
    );
    assert!(clock.is_paused());
    assert_eq!(
        pause.resume_disposition(original.generation),
        ResumeDisposition::Superseded
    );

    let latest = pause.snapshot();
    pause
        .request_resume(latest.generation)
        .expect("fresh Resume for observed exact mismatch");
    assert!(pause.resume_intent_matches(latest));
}

#[test]
fn actual_resume_preflight_focus_loss_replans_but_inconclusive_and_user_held_remain_terminal() {
    let mut focus_loss_harness = ProductionDispatchTestHarness::new_down_only();
    let forced_focus_loss = Arc::new(AtomicBool::new(true));
    focus_loss_harness
        .resources
        .backend
        .set_force_preflight_focus_loss(Arc::clone(&forced_focus_loss));
    let pause = &focus_loss_harness.pause_control;
    let original_generation = pause.observe_focus_loss().expect("initial focus pause");
    pause
        .request_resume(original_generation)
        .expect("Resume bound to focus pause");
    let old_request = pause.snapshot();
    let mut verified_target = None;
    let focus_loss = super::super::ensure_preflight_for_target(
        &focus_loss_harness.resources.backend,
        super::super::TargetStamp {
            hwnd: 1,
            generation: 0,
        },
        &mut verified_target,
    )
    .expect_err("real preflight seam reports foreground loss");
    assert_eq!(
        focus_loss,
        sky_dispatch_win32::input::PhysicalKeyPreflightError::FocusLostDuringProbe
    );
    assert!(
        super::super::resume_preflight_focus_loss_requires_replan(
            pause,
            old_request,
            true,
            &focus_loss,
        )
        .expect("confirmed preflight focus loss is resumable")
    );
    assert!(pause.is_paused());
    assert_eq!(
        pause.resume_disposition(original_generation),
        ResumeDisposition::Superseded
    );
    let fresh_generation = pause.snapshot().generation;
    pause
        .request_resume(fresh_generation)
        .expect("fresh Resume after confirmed focus loss");
    let fresh_request = pause.snapshot();
    let unfocused = AtomicBool::new(false);
    assert!(
        !super::super::record_resume_focus_loss_if_observed(
            pause,
            &unfocused,
            true,
            1,
            fresh_request,
            false,
        )
        .expect("repeated already-background observation is benign")
    );
    assert_eq!(
        pause.resume_disposition(fresh_generation),
        ResumeDisposition::Pending,
        "the first focus-loss observation must not supersede a fresh queued Resume"
    );

    for (user_held, expected) in [
        (
            true,
            sky_dispatch_win32::input::PhysicalKeyPreflightError::UserHeld(vec![0x15]),
        ),
        (
            false,
            sky_dispatch_win32::input::PhysicalKeyPreflightError::VerificationInconclusive,
        ),
    ] {
        let mut harness = ProductionDispatchTestHarness::new_down_only();
        if user_held {
            harness
                .resources
                .backend
                .set_force_preflight_user_held_mask(1);
        } else {
            harness
                .resources
                .backend
                .set_force_preflight_failure(Arc::new(AtomicBool::new(true)));
        }
        let pause = &harness.pause_control;
        let generation = pause.observe_focus_loss().expect("initial focus pause");
        pause
            .request_resume(generation)
            .expect("Resume before genuine preflight fault");
        let request = pause.snapshot();
        let mut verified_target = None;
        let error = super::super::ensure_preflight_for_target(
            &harness.resources.backend,
            super::super::TargetStamp {
                hwnd: 1,
                generation: 0,
            },
            &mut verified_target,
        )
        .expect_err("genuine instrument preflight failure");
        assert_eq!(error, expected);
        assert!(
            !super::super::resume_preflight_focus_loss_requires_replan(
                pause, request, true, &error,
            )
            .expect("non-focus preflight failures remain ordinary terminal errors")
        );
        assert_eq!(
            pause.resume_disposition(generation),
            ResumeDisposition::Pending,
            "instrument-held and inconclusive evidence must not be converted to focus loss"
        );
    }
}

#[test]
fn clock_failure_and_terminal_control_leave_resume_uncommitted() {
    let pause = PauseControl::default();
    pause.observe_focus_loss().expect("focus loss");
    let snapshot = pause.snapshot();
    pause
        .request_resume(snapshot.generation)
        .expect("Resume request");

    let mut overflowing_clock = PlaybackClockState::new(QpcTicks::from_raw(u64::MAX));
    overflowing_clock
        .enter_pause(PauseReason::Manual, QpcTicks::from_raw(0))
        .unwrap();
    assert!(
        super::super::prepare_resume_clock_candidate(&overflowing_clock, QpcTicks::from_raw(1),)
            .is_err()
    );
    assert_eq!(
        pause.resume_disposition(snapshot.generation),
        ResumeDisposition::Pending
    );
    assert!(overflowing_clock.is_paused());

    let quit = AtomicBool::new(false);
    let skip = AtomicBool::new(true);
    let panic = AtomicBool::new(false);
    let supervisor = SupervisorLeaseState::new(QpcTicks::ZERO);
    let power = SystemPowerState::default();
    assert!(super::super::pause_exit_terminal_requested(
        &quit,
        &skip,
        &panic,
        &supervisor,
        &power,
    ));
    assert!(pause.is_paused());
    assert_eq!(
        pause.resume_disposition(snapshot.generation),
        ResumeDisposition::Pending
    );
}

#[test]
fn attempted_mixed_down_terminates_after_one_packet_and_verified_cleanup() {
    let chords = [
        test_chord(10, 0, 0x15),
        test_chord(12, 20_000, 0x16),
        test_chord(13, 21_000, 0x17),
    ];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    let epoch = harness.qpc_now_for_test().expect("test epoch");
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor at current QPC");
    let first_capture = harness.configure_mock_packet_sender_for_test(&[0]);
    let cleanup_capture = harness.configure_mock_cleanup_emitter_for_test();
    harness.attach_executor_for_test().expect("attach executor");

    let first_now = harness.qpc_now_for_test().expect("first Down QPC");
    let first = harness
        .prepare_candidate_for_test(
            0,
            harness.current_executor_chord_for_test(),
            TimelineTicks::ZERO,
        )
        .expect("stage authored onset 10")
        .expect("first Down candidate");
    assert_eq!(first.source_action_index(), Some(10));
    harness.set_mock_sender_start_qpc_for_test(first_now);
    assert!(matches!(
        harness.dispatch_candidate_for_test(first, false),
        DispatchOutcome::Dispatched
    ));
    assert_eq!(harness.generation_accounting_for_test().activated, 1);

    let mixed_target = epoch
        .checked_add_duration(DurationTicks::from_raw(
            qpc_offset(&harness, 20_000).as_u64(),
        ))
        .expect("mixed packet target");
    while harness.qpc_now_for_test().expect("wait for mixed target") < mixed_target {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let (up_mask, down_chord, timing_window) = send_decision_at(&mut harness, mixed_target, epoch);
    assert_eq!(up_mask, 0b0001, "authored A Up stays before B Down");
    assert_eq!(down_chord.map(|chord| chord.source_action_index), Some(12));
    let mixed = harness
        .prepare_candidate_with_selected_intent_for_test(up_mask, down_chord, timing_window)
        .expect("stage mixed packet")
        .expect("mixed candidate");
    assert_eq!(mixed.source_action_index(), Some(12));
    assert_eq!(mixed.packet_masks(), PhysicalPacket::new(0b0001, 0b0010));

    let anomaly_packets = Arc::new(Mutex::new(Vec::with_capacity(1)));
    let captured_anomaly_packets = Arc::clone(&anomaly_packets);
    let anomaly_calls = Arc::new(AtomicUsize::new(0));
    let captured_calls = Arc::clone(&anomaly_calls);
    let clock = harness.resources.clock;
    harness.resources.backend.set_packet_emitter(move |packet| {
        captured_calls.fetch_add(1, Ordering::Relaxed);
        captured_anomaly_packets
            .lock()
            .expect("mixed packet syscall capture")
            .push(packet);
        let started = clock.now().expect("mixed pre-call QPC");
        SendTransactionOutcome {
            status: SendTransactionStatus::ClockFailureAfterSend,
            evidence: SendEvidence {
                requested_mask: packet.up_mask | packet.down_mask,
                // The first INPUT was Up(A); Down(B) may or may not have
                // reached the target, so the whole Down onset is consumed.
                confirmed_mask: packet.up_mask,
                skipped_mask: 0,
                first_inserted: 1,
                attempts: 1,
                zero_progress_retries: 0,
                retry_reason: PacketRetryReason::None,
                first_win32_error: Some(0),
                last_win32_error: Some(0),
                started_ticks: Some(started),
                completed_ticks: None,
                timing_error: Some(sky_dispatch_win32::clock::QpcError::CounterUnavailable),
            },
        }
    });
    assert!(matches!(
        harness.dispatch_candidate_for_test(mixed, false),
        DispatchOutcome::Exit
    ));
    assert_eq!(anomaly_calls.load(Ordering::Relaxed), 1);
    assert_eq!(
        anomaly_packets
            .lock()
            .expect("mixed packet capture")
            .as_slice(),
        &[PhysicalPacket::new(0b0001, 0b0010)]
    );
    assert_eq!(first_capture.lock().expect("first packet capture").len(), 1);
    assert_eq!(
        harness
            .current_executor_chord_for_test()
            .map(|c| c.source_action_index),
        Some(13)
    );
    assert_eq!(harness.generation_accounting_for_test().activated, 1);
    assert_eq!(harness.generation_accounting_for_test().cancelled, 2);
    assert_eq!(harness.generation_accounting_for_test().active, 0);
    assert_eq!(harness.release_obligation_mask_for_test(), 0);
    assert_eq!(harness.resources.backend.in_flight_mask, 0);
    let anomaly = harness
        .runtime
        .attempted_dispatch_anomaly
        .detail()
        .expect("preserved raw anomaly evidence");
    assert!(anomaly.contains("source_action=12"), "{anomaly}");
    assert!(
        anomaly.contains("up_mask=0x0001 down_mask=0x0002"),
        "{anomaly}"
    );
    assert!(
        anomaly.contains("attempts=1 status=ClockFailureAfterSend"),
        "{anomaly}"
    );
    assert!(anomaly.contains("completion_qpc=unavailable"), "{anomaly}");
    assert!(!cleanup_capture.lock().expect("cleanup capture").is_empty());

    assert_eq!(anomaly_calls.load(Ordering::Relaxed), 1);
    assert_eq!(first_capture.lock().expect("first packet capture").len(), 1);
    assert_eq!(
        harness.finalize_for_test().outcome_code,
        crate::engine::OUTCOME_ERROR
    );
}

#[test]
fn failed_post_call_cleanup_keeps_attempted_down_blocked_with_pending_release_obligation() {
    let mut harness = ProductionDispatchTestHarness::new_down_only();
    let _cleanup = harness.configure_mock_cleanup_emitter_for_test();
    harness.attach_executor_for_test().expect("attach executor");
    let candidate = harness
        .prepare_candidate_for_test(
            0,
            harness.current_executor_chord_for_test(),
            TimelineTicks::ZERO,
        )
        .expect("stage Down")
        .expect("Down candidate");
    let mask = candidate.packet_masks().down_mask;
    harness
        .resources
        .backend
        .set_probe(|_, _| InstrumentPhysicalState::Inconclusive);
    let calls = Arc::new(AtomicUsize::new(0));
    let captured_calls = Arc::clone(&calls);
    let clock = harness.resources.clock;
    harness.resources.backend.set_packet_emitter(move |packet| {
        captured_calls.fetch_add(1, Ordering::Relaxed);
        let now = clock.now().expect("attempt QPC");
        SendTransactionOutcome {
            status: SendTransactionStatus::ZeroProgress,
            evidence: SendEvidence {
                requested_mask: packet.up_mask | packet.down_mask,
                confirmed_mask: 0,
                skipped_mask: 0,
                first_inserted: 0,
                attempts: 1,
                zero_progress_retries: 0,
                retry_reason: PacketRetryReason::ZeroProgress,
                first_win32_error: Some(5),
                last_win32_error: Some(5),
                started_ticks: Some(now),
                // The raw count looks like zero progress, but contradictory
                // QPC ordering keeps this on the conservative cleanup path.
                completed_ticks: Some(QpcTicks::from_raw(now.as_u64().saturating_sub(1))),
                timing_error: None,
            },
        }
    });

    assert!(matches!(
        harness.dispatch_candidate_for_test(candidate, false),
        DispatchOutcome::Exit
    ));
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert_eq!(
        harness
            .current_executor_chord_for_test()
            .map(|c| c.source_action_index),
        Some(0)
    );
    assert_eq!(harness.resources.scheduler.accounting().activated, 0);
    assert_eq!(harness.resources.backend.in_flight_mask, 0);
    assert_eq!(harness.release_obligation_mask_for_test() & mask, mask);
    assert!(harness.runtime.musical_physical_attempt_started);
    assert!(
        harness
            .runtime
            .terminal_error
            .as_deref()
            .is_some_and(|error| error.contains("tracked safety cleanup failed"))
    );
    assert!(harness.runtime.attempted_dispatch_anomaly.is_recorded());
}

#[test]
fn musical_up_only_fresh_foreground_loss_pauses_without_crossing_sender_boundary() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;
    let chords = [test_chord(20, 0, 0x15)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    let epoch = harness.qpc_now_for_test().expect("test epoch");
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor playback");
    harness.configure_focus_owner_for_test(1, 101);
    let packets = harness.configure_mock_packet_sender_for_test(&[0, 0]);
    let cleanup = harness.configure_mock_cleanup_emitter_for_test();
    harness.attach_executor_for_test().expect("attach executor");
    let first_now = harness.qpc_now_for_test().expect("first Down QPC");
    let first = harness
        .prepare_candidate_for_test(
            0,
            harness.current_executor_chord_for_test(),
            TimelineTicks::ZERO,
        )
        .expect("stage initial Down")
        .expect("Down candidate");
    harness.set_mock_sender_start_qpc_for_test(first_now);
    assert!(matches!(
        harness.dispatch_candidate_for_test(first, false),
        DispatchOutcome::Dispatched
    ));

    let up_target = epoch
        .checked_add_duration(DurationTicks::from_raw(
            qpc_offset(&harness, 20_000).as_u64(),
        ))
        .expect("Up target");
    while harness.qpc_now_for_test().expect("wait for Up") < up_target {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let (up_mask, down, window) = send_decision_at(&mut harness, up_target, epoch);
    assert_eq!(up_mask, 1);
    assert!(down.is_none());
    let up = harness
        .prepare_candidate_with_selected_intent_for_test(up_mask, down, window)
        .expect("stage musical Up-only")
        .expect("Up candidate");
    assert_eq!(up.source_action_index(), None);
    harness.set_final_gate_before_syscall_hook(move || {
        sky_dispatch_win32::focus::set_foreground_window_for_test(Some(2));
        sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(202)));
    });
    harness.set_mock_sender_start_qpc_for_test(up_target);

    assert!(matches!(
        harness.dispatch_candidate_for_test(up, false),
        DispatchOutcome::Replan
    ));
    assert_eq!(packets.lock().expect("sender capture").len(), 1);
    assert_eq!(harness.release_obligation_mask_for_test(), 1);
    assert_eq!(harness.resources.scheduler.chord_cursor(), 1);
    assert_eq!(harness.local_metrics.final_gate_focus_losses, 1);
    assert!(harness.focus_active.load(Ordering::Acquire));
    assert!(
        harness
            .resources
            .playback
            .has_pause_reason(sky_dispatch_core::clock::PauseReason::Focus)
    );
    assert_eq!(harness.runtime.verified_target_for_test(), None);
    let finalized = harness.finalize_for_test();
    assert_eq!(finalized.attempted_mask, 1);
    assert_eq!(finalized.release_obligation_mask, 1);
    assert_eq!(
        cleanup.lock().expect("safety cleanup capture").as_slice(),
        &[(vec![0x15], true)],
        "terminal tracked safety Up remains available while musical focus is lost"
    );
}

#[test]
fn focus_loss_before_first_down_keeps_onset_unattempted_until_safe_resume() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;
    let chords = [test_chord(25, 0, 0x15)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    let epoch = harness.qpc_now_for_test().expect("test epoch");
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor playback");
    harness.configure_focus_owner_for_test(1, 125);
    let packets = harness.configure_mock_packet_sender_for_test(&[0]);
    harness.attach_executor_for_test().expect("attach executor");
    let candidate = harness
        .prepare_candidate_for_test(
            0,
            harness.current_executor_chord_for_test(),
            TimelineTicks::ZERO,
        )
        .expect("stage first Down")
        .expect("Down candidate");
    let focus = Arc::clone(&harness.focus_active);
    harness.set_final_gate_before_syscall_hook(move || {
        focus.store(false, Ordering::Release);
        sky_dispatch_win32::focus::set_foreground_window_for_test(Some(2));
        sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(202)));
    });

    assert!(matches!(
        harness.dispatch_candidate_for_test(candidate, false),
        DispatchOutcome::Replan
    ));
    assert!(packets.lock().expect("sender capture").is_empty());
    assert_eq!(harness.resources.scheduler.chord_cursor(), 0);
    assert_eq!(harness.release_obligation_mask_for_test(), 0);
    assert!(
        harness
            .resources
            .playback
            .has_pause_reason(sky_dispatch_core::clock::PauseReason::Focus)
    );

    harness.runtime.final_gate_before_syscall_hook = None;
    harness.focus_active.store(true, Ordering::Release);
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(1));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(125)));
    let pause_snapshot = harness.pause_control.snapshot();
    assert!(
        pause_snapshot.focus,
        "focus loss remains latched after focus returns"
    );
    assert!(harness.pause_control.is_paused());
    harness
        .pause_control
        .request_resume(pause_snapshot.generation)
        .expect("explicit Resume is accepted for the observed pause generation");
    assert!(
        harness
            .pause_control
            .try_commit_resume(pause_snapshot)
            .expect("explicit Resume generation fits")
    );
    let restored_at = harness.qpc_now_for_test().expect("focus restore QPC");
    harness
        .resources
        .playback
        .resume_pause(restored_at)
        .expect("close focus pause interval");
    harness.progress_clock.publish(&harness.resources.playback);
    let resumed = harness
        .prepare_candidate_for_test(
            0,
            harness.current_executor_chord_for_test(),
            TimelineTicks::ZERO,
        )
        .expect("re-stage same onset after focus restore")
        .expect("same unattempted Down");
    assert_eq!(resumed.source_action_index(), Some(25));
    harness.set_mock_sender_start_qpc_for_test(restored_at);
    assert!(matches!(
        harness.dispatch_candidate_for_test(resumed, false),
        DispatchOutcome::Dispatched
    ));
    assert_eq!(packets.lock().expect("sender capture").len(), 1);
    assert_eq!(harness.resources.scheduler.accounting().activated, 1);
}

#[test]
fn fresh_foreground_rejection_latches_focus_pause_until_explicit_resume() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;
    let chords = [test_chord(6660, 0, 0x15), test_chord(6661, 150_000, 0x16)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    let clock = harness.resources.clock;
    let sampled_now = clock.now().expect("current QPC");
    let historical_offset = clock
        .duration_from_us(250_000)
        .expect("historical playback offset");
    let epoch = QpcTicks::from_raw(
        sampled_now
            .as_u64()
            .checked_sub(historical_offset.as_u64())
            .expect("historical playback epoch"),
    );
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor playback before B is due");
    harness.configure_focus_owner_for_test(1, 101);
    let packets = harness.configure_mock_packet_sender_for_test(&[0, 0]);
    let cleanup = harness.configure_mock_cleanup_emitter_for_test();
    harness.attach_executor_for_test().expect("attach executor");

    let origin = super::super::load_target_stamp(&harness.target).expect("original owner stamp");
    let first = harness
        .prepare_candidate_for_test(
            0,
            harness.current_executor_chord_for_test(),
            TimelineTicks::ZERO,
        )
        .expect("stage committed A")
        .expect("A candidate");
    assert_eq!(first.packet_masks(), PhysicalPacket::new(0, 1));
    let first_now = clock.now().expect("first A QPC");
    harness.set_mock_sender_start_qpc_for_test(first_now);
    assert_eq!(
        harness.dispatch_candidate_for_test(first, false),
        DispatchOutcome::Dispatched
    );
    assert_eq!(harness.resources.backend.active_mask, 1);
    assert_eq!(harness.resources.scheduler.chord_cursor(), 1);
    let a_origin = harness
        .resources
        .backend
        .release_owner_proof_for_mask(1)
        .expect("A release proof lookup")
        .expect("A release proof committed")
        .clone();
    assert_eq!(a_origin.target_hwnd(), origin.hwnd);
    assert_eq!(a_origin.target_generation(), origin.generation);
    assert_eq!(a_origin.owner_pid(), Some(101));

    let b_eval_qpc = clock.now().expect("due B scheduler QPC");
    let (b, evaluations) = prepare_from_worker_direct_evaluation(&mut harness, b_eval_qpc);
    assert_eq!(evaluations, 1);
    assert_eq!(b.source_action_index(), Some(6661));
    assert_eq!(b.packet_masks(), PhysicalPacket::new(0, 2));
    assert!(b.intent.packet_not_before_qpc() <= b_eval_qpc);
    assert_eq!(
        harness.pre_wait_admission_for_test(),
        super::super::PreWaitAdmission::Proceed,
        "monitor-published focus is still the original HWND"
    );

    // The foreground leaves and returns before the monitor publishes a new
    // hint. The final owner proof observes the brief loss directly.
    sky_dispatch_win32::focus::reset_foreground_query_count();
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(2));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(202)));
    let admission = super::super::verify_final_down_admission(
        &harness.target,
        origin,
        true,
        &harness.focus_active,
        super::super::FinalControlSignals {
            quit_requested: &harness.quit_requested,
            skip_requested: &harness.skip_requested,
            panic_requested: &harness.panic_requested,
            pause_control: &harness.pause_control,
            supervisor_expired: &harness.supervisor_expired,
            system_power: Some(&harness.system_power),
        },
        harness.timing.lease_timeout_ticks,
        clock,
        &harness.progress_clock,
        &harness.resources.backend,
        &mut harness.resources.playback,
        &mut harness.runtime,
        &mut harness.local_metrics,
    );
    assert!(matches!(admission, FinalDownAdmissionResult::Replan));
    drop(admission);
    assert_eq!(
        sky_dispatch_win32::focus::foreground_query_count(),
        1,
        "the fresh gate performs one foreground-owner query"
    );
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(1));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(101)));

    assert!(harness.focus_active.load(Ordering::Acquire));
    assert!(
        harness
            .resources
            .playback
            .has_pause_reason(sky_dispatch_core::clock::PauseReason::Focus)
    );
    assert_eq!(harness.runtime.verified_target_for_test(), None);
    assert_eq!(harness.local_metrics.final_gate_focus_losses, 1);
    assert_eq!(harness.local_metrics.precision_packet_attempts, 1);
    assert_eq!(harness.resources.scheduler.chord_cursor(), 1);
    assert_eq!(harness.generation_accounting_for_test().activated, 1);
    assert_eq!(harness.resources.backend.active_mask, 1);
    assert_eq!(harness.resources.backend.possibly_active_mask, 0);
    assert_eq!(harness.resources.backend.in_flight_mask, 0);
    assert_eq!(harness.release_obligation_mask_for_test(), 1);
    assert!(
        harness
            .resources
            .backend
            .release_owner_proof_for_mask(1)
            .expect("A proof lookup after rejection")
            .expect("A proof remains after rejection")
            .same_owner(&a_origin),
        "A keeps the frozen original HWND/PID/generation proof"
    );
    {
        let sent = packets.lock().expect("packet capture");
        assert_eq!(sent.len(), 1, "B never reached the sender");
        assert_eq!(sent[0].0, PhysicalPacket::new(0, 1));
    }
    let paused_progress = harness
        .progress_clock
        .load()
        .expect("published Focus pause progress");
    assert!(paused_progress.paused);
    assert!(paused_progress.pause_started_qpc.is_some());

    // Focus restoration permits retained-authority cleanup, while playback
    // remains paused until the explicit generation-fenced Resume below.
    assert_eq!(cleanup.lock().expect("no early safety cleanup").len(), 0);

    let order = Arc::new(Mutex::new(Vec::with_capacity(2)));
    let order_for_cleanup = Arc::clone(&order);
    let cleanups = Arc::new(Mutex::new(Vec::with_capacity(1)));
    let cleanups_for_emitter = Arc::clone(&cleanups);
    harness
        .resources
        .backend
        .set_emitter(move |scan_codes, key_up| {
            order_for_cleanup
                .lock()
                .expect("recovery order lock")
                .push("cleanup");
            cleanups_for_emitter
                .lock()
                .expect("recovery cleanup capture")
                .push((scan_codes.to_vec(), key_up));
            let now = clock.now().expect("verified cleanup QPC");
            sky_dispatch_win32::input::PlatformSendResult {
                requested: scan_codes.len() as u8,
                inserted: scan_codes.len() as u8,
                started_ticks: now,
                completed_ticks: Some(now),
                win32_error: 0,
                timing_error: None,
            }
        });
    let preflight_calls = Arc::new(AtomicUsize::new(0));
    let preflight_calls_for_probe = Arc::clone(&preflight_calls);
    let order_for_preflight = Arc::clone(&order);
    harness.set_preflight_physical_mask_probe_for_test(move || {
        order_for_preflight
            .lock()
            .expect("recovery order lock")
            .push("preflight");
        preflight_calls_for_probe.fetch_add(1, Ordering::AcqRel);
        0
    });

    super::super::suspend_live_input_for_dispatch(
        &mut harness.resources.backend,
        &mut harness.resources.scheduler,
        super::super::super::cleanup::CleanupTarget::for_session(
            &harness.target,
            Some(origin),
            true,
        ),
    )
    .expect("verified cleanup under A's frozen owner proof");
    assert_eq!(
        cleanups
            .lock()
            .expect("verified cleanup capture")
            .as_slice(),
        &[(vec![0x15], true)]
    );
    assert_eq!(
        order.lock().expect("cleanup before preflight").as_slice(),
        &["cleanup"]
    );
    assert_eq!(harness.resources.backend.active_mask, 0);
    assert_eq!(harness.resources.backend.possibly_active_mask, 0);
    assert_eq!(harness.resources.backend.in_flight_mask, 0);
    assert_eq!(harness.release_obligation_mask_for_test(), 0);
    assert!(
        harness
            .resources
            .backend
            .release_owner_proof_for_mask(1)
            .expect("session owner proof lookup after verified cleanup")
            .expect("session owner proof remains after verified cleanup")
            .same_owner(&a_origin),
        "physical cleanup does not retire the session authority proof"
    );

    let current = super::super::load_target_stamp(&harness.target).expect("same restored owner");
    assert_eq!(current, origin);
    super::super::ensure_preflight_for_target(
        &harness.resources.backend,
        current,
        &mut harness.runtime.verified_target,
    )
    .expect("focus recovery preflight after cleanup");
    assert_eq!(preflight_calls.load(Ordering::Acquire), 1);
    assert_eq!(
        order.lock().expect("cleanup then preflight").as_slice(),
        &["cleanup", "preflight"]
    );
    assert_eq!(harness.runtime.verified_target_for_test(), Some(origin));

    let pause_snapshot = harness.pause_control.snapshot();
    harness
        .pause_control
        .request_resume(pause_snapshot.generation)
        .expect("explicit Resume from the observed focus pause");
    assert!(
        harness
            .pause_control
            .try_commit_resume(pause_snapshot)
            .expect("resume generation fits")
    );
    let resumed_at = clock.now().expect("resume clock QPC");
    harness
        .resources
        .playback
        .resume_pause(resumed_at)
        .expect("close the focus interval after verified cleanup and Resume");
    harness.progress_clock.publish(&harness.resources.playback);
    assert!(!harness.resources.playback.is_paused());
    assert!(
        !harness
            .progress_clock
            .load()
            .expect("resumed progress")
            .paused
    );
    assert_eq!(harness.resources.scheduler.chord_cursor(), 1);
    assert_eq!(harness.generation_accounting_for_test().cancelled, 1);
    assert_eq!(harness.resources.scheduler.active_mask(), 0);

    assert!(matches!(
        harness
            .evaluate_live_scheduler_for_test(resumed_at, harness.resources.playback.epoch)
            .expect("B after Resume commits"),
        DispatchDecision::Send(intent)
            if intent.up_mask() == 0
                && intent.down_chord().is_some_and(|chord| chord.source_action_index == 6661)
                && intent.packet_not_before_qpc() <= resumed_at
    ));
    let resumed_qpc = clock.now().expect("resumed B scheduler QPC");
    let (b, evaluations) = prepare_from_worker_direct_evaluation(&mut harness, resumed_qpc);
    assert_eq!(evaluations, 1);
    assert_eq!(b.source_action_index(), Some(6661));
    assert_eq!(b.packet_masks(), PhysicalPacket::new(0, 2));
    assert!(b.intent.packet_not_before_qpc() <= resumed_qpc);
    assert_eq!(
        harness.pre_wait_admission_for_test(),
        super::super::PreWaitAdmission::Proceed
    );
    harness.set_mock_sender_start_qpc_for_test(resumed_qpc);
    assert_eq!(
        harness.dispatch_candidate_for_test(b, false),
        DispatchOutcome::Dispatched
    );
    let sent = packets.lock().expect("A then recovered B capture");
    assert_eq!(sent.len(), 2, "B has no pre-recovery sender attempt");
    assert_eq!(sent[0].0, PhysicalPacket::new(0, 1));
    assert_eq!(sent[1].0, PhysicalPacket::new(0, 2));
    assert_eq!(sent[1].1.attempts, 1);
    assert!(sent[1].1.started_ticks.expect("B sender QPC") >= resumed_at);
    assert_eq!(harness.resources.scheduler.chord_cursor(), 2);
    assert_eq!(harness.resources.backend.active_mask, 2);
    assert_eq!(harness.resources.backend.possibly_active_mask, 0);
    assert_eq!(harness.resources.backend.in_flight_mask, 0);
    assert_eq!(harness.release_obligation_mask_for_test(), 2);
    let b_origin = harness
        .resources
        .backend
        .release_owner_proof_for_mask(2)
        .expect("B owner proof after recovery")
        .expect("B release obligation");
    assert_eq!(b_origin.target_hwnd(), origin.hwnd);
    assert_eq!(b_origin.target_generation(), origin.generation);
    assert_eq!(b_origin.owner_pid(), Some(101));
    assert!(harness.runtime.terminal_error.is_none());
}

#[test]
fn cleanup_probe_rechecks_owner_before_accepting_all_up() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
            sky_dispatch_win32::focus::set_window_live_for_test(None);
        }
    }
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;

    let chords = [test_chord(6668, 0, 0x15)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    harness.configure_focus_owner_for_test(1, 101);
    let cleanup = harness.configure_mock_cleanup_emitter_for_test();
    harness.resources.backend.active_mask = 1;

    let probe_calls = Arc::new(AtomicUsize::new(0));
    let probe_calls_for_probe = Arc::clone(&probe_calls);
    harness.resources.backend.set_probe(move |_, _| {
        match probe_calls_for_probe.fetch_add(1, Ordering::AcqRel) {
            0 => InstrumentPhysicalState::Inconclusive,
            1 => {
                // Model owner drift after the retry's pre-probe check but
                // before AllUp can be accepted.
                sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(202)));
                InstrumentPhysicalState::AllUp
            }
            _ => InstrumentPhysicalState::AllUp,
        }
    });
    let origin = super::super::load_target_stamp(&harness.target).expect("retained origin");

    let error = super::super::suspend_live_input_for_dispatch(
        &mut harness.resources.backend,
        &mut harness.resources.scheduler,
        super::super::super::cleanup::CleanupTarget::for_session(
            &harness.target,
            Some(origin),
            true,
        ),
    )
    .expect_err("owner drift during the probe cannot clear cleanup debt");

    assert!(error.contains("owner identity drifted"), "{error}");
    assert_eq!(probe_calls.load(Ordering::Acquire), 2);
    assert_eq!(cleanup.lock().expect("cleanup send capture").len(), 1);
    assert_eq!(harness.resources.backend.needs_up_mask(), 0);
    assert_eq!(harness.resources.backend.needs_probe_mask, 1);
    assert_eq!(harness.release_obligation_mask_for_test(), 1);
}

#[test]
fn prior_probe_authority_failure_is_not_downgraded_by_later_focus_loss() {
    use sky_dispatch_win32::input::CleanupDrainDecision;

    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
            sky_dispatch_win32::focus::set_window_live_for_test(None);
        }
    }

    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum FocusLossBoundary {
        OuterDrain,
        BeforeProbe,
        AfterProbe,
    }

    for authority_failure_after_probe in [false, true] {
        for focus_loss_boundary in [
            FocusLossBoundary::OuterDrain,
            FocusLossBoundary::BeforeProbe,
            FocusLossBoundary::AfterProbe,
        ] {
            let chords = [test_chord(6669, 0, 0x15)];
            let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
            harness.configure_focus_owner_for_test(1, 101);
            let cleanup = harness.configure_mock_cleanup_emitter_for_test();
            // Use a deterministic monotonic backoff seam so Windows timer-tick
            // rounding cannot add an extra pre-deadline control sample to this
            // exact sample-index script.
            struct DeterministicExactTimeoutSeam(std::sync::atomic::AtomicU64);
            impl sky_dispatch_win32::input::CleanupBackoffSeam for DeterministicExactTimeoutSeam {
                fn monotonic_now_ns(&self) -> Option<u64> {
                    Some(self.0.load(Ordering::Acquire))
                }
                fn wait_timeout(&self, timeout: std::time::Duration) -> Result<bool, u32> {
                    self.0
                        .fetch_add(timeout.as_nanos() as u64, Ordering::AcqRel);
                    Ok(false)
                }
                fn fallback_sleep(&self, duration: std::time::Duration) {
                    self.0
                        .fetch_add(duration.as_nanos() as u64, Ordering::AcqRel);
                }
            }
            harness.resources.backend.set_cleanup_backoff_seam(Arc::new(
                DeterministicExactTimeoutSeam(std::sync::atomic::AtomicU64::new(0)),
            ));
            harness.resources.backend.active_mask = 1;
            harness
                .resources
                .scheduler
                .on_send_completed(0, 1, TimelineTicks::from_raw(1))
                .expect("seed the scheduler's active generation");

            let probe_calls = Arc::new(AtomicUsize::new(0));
            let probe_calls_for_probe = Arc::clone(&probe_calls);
            harness.resources.backend.set_probe(move |_, _| {
                probe_calls_for_probe.fetch_add(1, Ordering::AcqRel);
                InstrumentPhysicalState::AllUp
            });
            let origin = super::super::load_target_stamp(&harness.target).expect("retained origin");
            let failure = "test cleanup probe owner query unavailable";
            let authority_failure_at = if authority_failure_after_probe { 3 } else { 2 };
            let next_attempt_at = authority_failure_at + 1;
            let focus_loss_at = match focus_loss_boundary {
                // Attempt 1 samples drain_control before waiting (next_attempt_at)
                // and again after the 15 ms backoff deadline (next_attempt_at + 1),
                // then brackets the physical probe (BeforeProbe / AfterProbe).
                FocusLossBoundary::OuterDrain => next_attempt_at,
                FocusLossBoundary::BeforeProbe => next_attempt_at + 2,
                FocusLossBoundary::AfterProbe => next_attempt_at + 3,
            };
            let mut drain_call = 0;
            let error = super::super::super::cleanup::suspend_scheduler_input(
                &mut harness.resources.backend,
                &mut harness.resources.scheduler,
                super::super::super::cleanup::CleanupTarget::for_session(
                    &harness.target,
                    Some(origin),
                    true,
                ),
                &harness.interrupt,
                || {
                    let current = drain_call;
                    drain_call += 1;
                    let foreground = |origin_foreground| {
                        Ok(CleanupDrainDecision {
                            terminal_requested: false,
                            origin_foreground,
                        })
                    };
                    if current == authority_failure_at {
                        Err(failure.into())
                    } else if current == focus_loss_at {
                        foreground(false)
                    } else if current < focus_loss_at {
                        foreground(true)
                    } else {
                        panic!("cleanup drain exceeded its deterministic sample script")
                    }
                },
            )
            .expect_err("mixed authority evidence must fail closed");

            let super::super::super::cleanup::SchedulerCleanupError::Failed(message) = error else {
                panic!(
                    "non-focus probe authority failure was misclassified as resumable focus loss"
                )
            };
            assert!(
                message.contains(failure),
                "original authority failure was lost: {message}"
            );
            assert_eq!(
                drain_call,
                focus_loss_at + 1,
                "focus loss was observed at {focus_loss_boundary:?}"
            );
            assert_eq!(
                probe_calls.load(Ordering::Acquire),
                usize::from(authority_failure_after_probe)
                    + usize::from(focus_loss_boundary == FocusLossBoundary::AfterProbe),
                "only complete foreground-authorized probes may run"
            );
            let cleanup_calls = cleanup.lock().expect("cleanup send capture");
            assert_eq!(
                cleanup_calls.len(),
                1,
                "probe-only recovery must not resend Up"
            );
            assert_eq!(cleanup_calls[0], (vec![0x15], true));
            assert_eq!(harness.resources.backend.needs_up_mask(), 0);
            assert_eq!(harness.resources.backend.needs_probe_mask, 1);
            assert_eq!(harness.release_obligation_mask_for_test(), 1);
            assert_eq!(harness.resources.scheduler.active_mask(), 1);
            assert_eq!(
                harness.generation_accounting_for_test().cancelled,
                0,
                "mixed evidence must not commit scheduler cleanup"
            );
        }
    }
}

#[test]
fn focus_recovery_cleanup_rejects_invalidated_session_target() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;

    for replacement_hwnd in [2, 1] {
        let chords = [test_chord(6670, 0, 0x15)];
        let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
        let epoch = harness.qpc_now_for_test().expect("owner recovery epoch");
        harness
            .reanchor_playback_clock_for_test(epoch)
            .expect("owner recovery epoch");
        harness.configure_focus_owner_for_test(1, 101);
        let packets = harness.configure_mock_packet_sender_for_test(&[0]);
        let cleanup = harness.configure_mock_cleanup_emitter_for_test();
        harness.attach_executor_for_test().expect("attach executor");
        let origin = super::super::load_target_stamp(&harness.target).expect("origin stamp");
        let first = harness
            .prepare_candidate_for_test(
                0,
                harness.current_executor_chord_for_test(),
                TimelineTicks::ZERO,
            )
            .expect("stage origin Down")
            .expect("origin Down candidate");
        harness.set_mock_sender_start_qpc_for_test(epoch);
        assert_eq!(
            harness.dispatch_candidate_for_test(first, false),
            DispatchOutcome::Dispatched
        );
        let original_proof = harness
            .resources
            .backend
            .release_owner_proof_for_mask(1)
            .expect("origin proof lookup")
            .expect("origin proof")
            .clone();

        // Neither a different HWND nor same-HWND reuse can replace the fixed
        // session target or authorize focus-recovery cleanup.
        harness.invalidate_focus_owner_for_test(replacement_hwnd, 202);
        let error = super::super::suspend_live_input_for_dispatch(
            &mut harness.resources.backend,
            &mut harness.resources.scheduler,
            super::super::super::cleanup::CleanupTarget::for_session(
                &harness.target,
                Some(origin),
                true,
            ),
        )
        .expect_err("recovery cannot release through an invalidated session target");
        assert!(error.contains("target HWND/generation changed"));
        assert!(cleanup.lock().expect("no cross-owner cleanup").is_empty());
        assert_eq!(packets.lock().expect("only original Down").len(), 1);
        assert_eq!(harness.resources.backend.active_mask, 1);
        assert_eq!(harness.release_obligation_mask_for_test(), 1);
        assert!(
            harness
                .resources
                .backend
                .release_owner_proof_for_mask(1)
                .expect("retained origin proof lookup")
                .expect("retained origin proof")
                .same_owner(&original_proof)
        );
    }
}
#[test]
fn fresh_focus_rejection_keeps_qpc_failure_terminal() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
            sky_dispatch_win32::clock::set_qpc_now_fault_for_test(false);
        }
    }
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;
    let chords = [test_chord(6688, 0, 0x15)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    let epoch = harness
        .qpc_now_for_test()
        .expect("QPC failure fixture epoch");
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("QPC failure fixture epoch");
    harness.configure_focus_owner_for_test(1, 101);
    let packets = harness.configure_mock_packet_sender_for_test(&[0]);
    harness.attach_executor_for_test().expect("attach executor");
    let expected = super::super::load_target_stamp(&harness.target).expect("current owner");
    let candidate = harness
        .prepare_candidate_for_test(
            0,
            harness.current_executor_chord_for_test(),
            TimelineTicks::ZERO,
        )
        .expect("stage pending onset")
        .expect("Down candidate");
    assert_eq!(candidate.source_action_index(), Some(6688));

    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(2));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(202)));
    sky_dispatch_win32::clock::set_qpc_now_fault_for_test(true);
    let admission = super::super::verify_final_down_admission(
        &harness.target,
        expected,
        true,
        &harness.focus_active,
        super::super::FinalControlSignals {
            quit_requested: &harness.quit_requested,
            skip_requested: &harness.skip_requested,
            panic_requested: &harness.panic_requested,
            pause_control: &harness.pause_control,
            supervisor_expired: &harness.supervisor_expired,
            system_power: Some(&harness.system_power),
        },
        harness.timing.lease_timeout_ticks,
        harness.resources.clock,
        &harness.progress_clock,
        &harness.resources.backend,
        &mut harness.resources.playback,
        &mut harness.runtime,
        &mut harness.local_metrics,
    );
    assert!(matches!(
        admission,
        FinalDownAdmissionResult::Terminal(error) if error.contains("QPC failure")
    ));
    assert!(
        !harness
            .resources
            .playback
            .has_pause_reason(sky_dispatch_core::clock::PauseReason::Focus)
    );
    assert!(
        packets
            .lock()
            .expect("no sender after QPC failure")
            .is_empty()
    );
    assert_eq!(harness.resources.scheduler.chord_cursor(), 0);
}

#[test]
fn attempted_musical_up_only_is_not_replayed_and_terminates_before_next_down() {
    let chords = [test_chord(40, 0, 0x15), test_chord(42, 30_000, 0x16)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    let epoch = harness.qpc_now_for_test().expect("test epoch");
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor playback");
    let first_capture = harness.configure_mock_packet_sender_for_test(&[0]);
    let cleanup_capture = harness.configure_mock_cleanup_emitter_for_test();
    harness.attach_executor_for_test().expect("attach executor");
    let first = harness
        .prepare_candidate_for_test(
            0,
            harness.current_executor_chord_for_test(),
            TimelineTicks::ZERO,
        )
        .expect("stage A Down")
        .expect("A candidate");
    let first_now = harness.qpc_now_for_test().expect("A sender QPC");
    harness.set_mock_sender_start_qpc_for_test(first_now);
    assert!(matches!(
        harness.dispatch_candidate_for_test(first, false),
        DispatchOutcome::Dispatched
    ));

    let up_target = epoch
        .checked_add_duration(DurationTicks::from_raw(
            qpc_offset(&harness, 20_000).as_u64(),
        ))
        .expect("authored A Up target");
    while harness.qpc_now_for_test().expect("wait for A Up") < up_target {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let (up_mask, down_chord, timing_window) = send_decision_at(&mut harness, up_target, epoch);
    assert_eq!(up_mask, 1);
    assert!(down_chord.is_none());
    let up = harness
        .prepare_candidate_with_selected_intent_for_test(up_mask, down_chord, timing_window)
        .expect("stage A Up-only")
        .expect("Up-only packet");
    assert_eq!(up.source_action_index(), None);

    let up_packets = Arc::new(Mutex::new(Vec::with_capacity(1)));
    let captured_up = Arc::clone(&up_packets);
    let clock = harness.resources.clock;
    harness.resources.backend.set_packet_emitter(move |packet| {
        captured_up
            .lock()
            .expect("Up-only sender capture")
            .push(packet);
        let started = clock.now().expect("Up-only pre-call QPC");
        SendTransactionOutcome {
            status: SendTransactionStatus::IntegrityLost,
            evidence: SendEvidence {
                requested_mask: packet.up_mask,
                confirmed_mask: 0,
                skipped_mask: 0,
                first_inserted: 0,
                attempts: 1,
                zero_progress_retries: 0,
                retry_reason: PacketRetryReason::PartialProgress { inserted_count: 0 },
                first_win32_error: Some(5),
                last_win32_error: Some(5),
                started_ticks: Some(started),
                completed_ticks: None,
                timing_error: Some(sky_dispatch_win32::clock::QpcError::CounterUnavailable),
            },
        }
    });
    assert!(matches!(
        harness.dispatch_candidate_for_test(up, false),
        DispatchOutcome::Exit
    ));
    assert_eq!(
        up_packets.lock().expect("Up-only capture").as_slice(),
        &[PhysicalPacket::new(1, 0)]
    );
    assert_eq!(first_capture.lock().expect("initial Down capture").len(), 1);
    assert_eq!(
        harness
            .current_executor_chord_for_test()
            .map(|c| c.source_action_index),
        Some(42)
    );
    assert_eq!(harness.generation_accounting_for_test().activated, 1);
    assert_eq!(harness.generation_accounting_for_test().released, 0);
    assert_eq!(harness.generation_accounting_for_test().cancelled, 1);
    assert_eq!(harness.generation_accounting_for_test().active, 0);
    assert_eq!(harness.release_obligation_mask_for_test(), 0);
    assert_eq!(harness.resources.backend.in_flight_mask, 0);
    let anomaly = harness
        .runtime
        .attempted_dispatch_anomaly
        .detail()
        .expect("Up anomaly");
    assert!(anomaly.contains("source_action=40"), "{anomaly}");
    assert!(
        anomaly.contains("up_mask=0x0001 down_mask=0x0000"),
        "{anomaly}"
    );
    assert!(
        anomaly.contains("attempts=1 status=IntegrityLost"),
        "{anomaly}"
    );
    assert!(!cleanup_capture.lock().expect("cleanup capture").is_empty());

    assert_eq!(up_packets.lock().expect("Up-only capture").len(), 1);
    assert_eq!(first_capture.lock().expect("initial Down capture").len(), 1);
    assert_eq!(
        harness.finalize_for_test().outcome_code,
        crate::engine::OUTCOME_ERROR
    );
}

#[test]
fn target_invalidation_keeps_down_unattempted_and_cannot_restage() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;
    let chords = [test_chord(30, 0, 0x15)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    let epoch = harness.qpc_now_for_test().expect("test epoch");
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor playback");
    harness.configure_focus_owner_for_test(1, 111);
    let packets = harness.configure_mock_packet_sender_for_test(&[0]);
    harness.attach_executor_for_test().expect("attach executor");
    let stale = harness
        .prepare_candidate_for_test(
            0,
            harness.current_executor_chord_for_test(),
            TimelineTicks::ZERO,
        )
        .expect("stage target-bound Down")
        .expect("Down candidate");
    harness.invalidate_focus_owner_for_test(2, 222);
    assert_eq!(
        harness.dispatch_candidate_for_test(stale, false),
        DispatchOutcome::Replan
    );
    assert!(packets.lock().expect("sender capture").is_empty());
    assert_eq!(harness.resources.scheduler.chord_cursor(), 0);
    assert_eq!(harness.release_obligation_mask_for_test(), 0);
}
#[test]
fn mixed_packet_with_final_modifier_rejection_replans_as_up_only() {
    let chords = [test_chord(32, 0, 0x15), test_chord(34, 20_000, 0x16)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    let epoch = harness.qpc_now_for_test().expect("test epoch");
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor playback");
    let packets = harness.configure_mock_packet_sender_for_test(&[0, 0]);
    harness.attach_executor_for_test().expect("attach executor");

    let first = harness
        .prepare_candidate_for_test(
            0,
            harness.current_executor_chord_for_test(),
            TimelineTicks::ZERO,
        )
        .expect("stage first Down")
        .expect("first Down candidate");
    let first_now = harness.qpc_now_for_test().expect("first Down QPC");
    harness.set_mock_sender_start_qpc_for_test(first_now);
    assert!(matches!(
        harness.dispatch_candidate_for_test(first, false),
        DispatchOutcome::Dispatched
    ));
    let mixed_target = epoch
        .checked_add_duration(DurationTicks::from_raw(
            qpc_offset(&harness, 20_000).as_u64(),
        ))
        .expect("mixed target");
    while harness.qpc_now_for_test().expect("wait for mixed target") < mixed_target {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let (up_mask, down_chord, timing_window) = send_decision_at(&mut harness, mixed_target, epoch);
    assert_eq!(up_mask, 1);
    assert_eq!(down_chord.map(|chord| chord.source_action_index), Some(34));
    let mixed = harness
        .prepare_candidate_with_selected_intent_for_test(up_mask, down_chord, timing_window)
        .expect("stage mixed packet")
        .expect("mixed candidate");
    assert_eq!(mixed.packet_masks(), PhysicalPacket::new(1, 2));

    let modifier_held = Arc::new(AtomicBool::new(false));
    let held_for_query = Arc::clone(&modifier_held);
    harness
        .resources
        .backend
        .set_modifier_key_state_query_for_test(move |_| {
            if held_for_query.load(Ordering::Acquire) {
                i16::MIN
            } else {
                0
            }
        });
    let held_for_gate = Arc::clone(&modifier_held);
    harness.set_final_gate_before_syscall_hook(move || {
        held_for_gate.store(true, Ordering::Release);
    });
    harness.set_mock_sender_start_qpc_for_test(mixed_target);

    assert!(
        matches!(
            harness.dispatch_candidate_for_test(mixed, false),
            DispatchOutcome::Dispatched
        ),
        "modifier rejection of mixed Down replans the independent Up"
    );
    assert_eq!(
        packets
            .lock()
            .expect("mixed fallback packet capture")
            .iter()
            .map(|(packet, _)| *packet)
            .collect::<Vec<_>>(),
        vec![PhysicalPacket::new(0, 1), PhysicalPacket::new(1, 0)],
        "the rejected B Down is absent and A Up remains authored before any later Down"
    );
    assert_eq!(
        harness
            .current_executor_chord_for_test()
            .map(|chord| chord.source_action_index),
        Some(34)
    );
    assert_eq!(harness.generation_accounting_for_test().activated, 1);
    assert_eq!(harness.generation_accounting_for_test().released, 1);
    assert_eq!(harness.generation_accounting_for_test().active, 0);
    assert_eq!(harness.release_obligation_mask_for_test(), 0);
}

#[test]
fn terminal_control_races_at_final_gate_do_not_attempt_or_advance_down_onset() {
    #[derive(Clone, Copy)]
    enum Race {
        Quit,
        Skip,
        PanicRelease,
        SystemSuspend,
        LeaseExpiry,
    }

    for race in [
        Race::Quit,
        Race::Skip,
        Race::PanicRelease,
        Race::SystemSuspend,
        Race::LeaseExpiry,
    ] {
        let mut harness = ProductionDispatchTestHarness::new_down_only();
        let packets = harness.configure_mock_packet_sender_for_test(&[0]);
        harness.attach_executor_for_test().expect("attach executor");
        let candidate = harness
            .prepare_candidate_for_test(
                0,
                harness.current_executor_chord_for_test(),
                TimelineTicks::ZERO,
            )
            .expect("stage Down")
            .expect("Down candidate");
        match race {
            Race::Quit | Race::Skip | Race::SystemSuspend => {
                let interrupt = Arc::clone(&harness.interrupt);
                harness.set_post_focus_revalidation_race_hook(
                    move |_, _, quit, skip, _, _, power| match race {
                        Race::Quit => quit.store(true, Ordering::Release),
                        Race::Skip => skip.store(true, Ordering::Release),
                        Race::SystemSuspend => {
                            assert!(power.notify(true, &interrupt));
                        }
                        Race::PanicRelease => unreachable!(),
                        Race::LeaseExpiry => unreachable!(),
                    },
                );
            }
            Race::PanicRelease => harness.panic_requested.store(true, Ordering::Release),
            Race::LeaseExpiry => harness.supervisor_expired.latch_expired(),
        }
        assert!(matches!(
            harness.dispatch_candidate_for_test(candidate, false),
            DispatchOutcome::Replan
        ));
        assert!(packets.lock().expect("sender capture").is_empty());
        assert_eq!(harness.resources.scheduler.chord_cursor(), 0);
        assert_eq!(harness.local_metrics.precision_packet_attempts, 0);
        assert!(
            harness.process_command_control_for_test(),
            "{race_name}: terminal control is still fail-closed after final gate",
            race_name = match race {
                Race::Quit => "quit",
                Race::Skip => "skip",
                Race::PanicRelease => "panic release",
                Race::SystemSuspend => "system suspend",
                Race::LeaseExpiry => "lease expiry",
            }
        );
    }
}

#[test]
fn terminal_control_races_at_final_gate_do_not_attempt_up_only() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;

    #[derive(Clone, Copy)]
    enum Race {
        Quit,
        Skip,
        PanicRelease,
        SystemSuspend,
        LeaseExpiry,
    }

    for race in [
        Race::Quit,
        Race::Skip,
        Race::PanicRelease,
        Race::SystemSuspend,
        Race::LeaseExpiry,
    ] {
        let chords = [test_chord(1, 0, 0x15)];
        let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
        let epoch = harness.qpc_now_for_test().expect("test epoch");
        harness
            .reanchor_playback_clock_for_test(epoch)
            .expect("reanchor playback");
        harness.configure_focus_owner_for_test(1, 101);
        let packets = harness.configure_mock_packet_sender_for_test(&[]);
        harness.attach_executor_for_test().expect("attach executor");

        let first = harness
            .prepare_candidate_for_test(
                0,
                harness.current_executor_chord_for_test(),
                TimelineTicks::ZERO,
            )
            .expect("stage Down")
            .expect("Down candidate");
        harness.set_mock_sender_start_qpc_for_test(epoch);
        assert_eq!(
            harness.dispatch_candidate_for_test(first, false),
            DispatchOutcome::Dispatched
        );
        assert_eq!(packets.lock().expect("packet capture").len(), 1);

        let up_offset = qpc_offset(&harness, 20_000);
        let up_epoch = epoch
            .checked_add_duration(DurationTicks::from_raw(up_offset.as_u64()))
            .expect("Up QPC");
        let candidate = harness
            .prepare_candidate_for_test(0x0001, None, up_offset)
            .expect("prepare Up")
            .expect("Up candidate");
        harness.set_mock_sender_start_qpc_for_test(up_epoch);

        match race {
            Race::Quit | Race::Skip | Race::PanicRelease | Race::SystemSuspend => {
                let interrupt = Arc::clone(&harness.interrupt);
                harness.set_post_focus_revalidation_race_hook(
                    move |_, _, quit, skip, panic, _, power| match race {
                        Race::Quit => quit.store(true, Ordering::Release),
                        Race::Skip => skip.store(true, Ordering::Release),
                        Race::PanicRelease => panic.store(true, Ordering::Release),
                        Race::SystemSuspend => {
                            assert!(power.notify(true, &interrupt));
                        }
                        Race::LeaseExpiry => unreachable!(),
                    },
                );
            }
            Race::LeaseExpiry => harness.supervisor_expired.latch_expired(),
        }

        let outcome = harness.dispatch_candidate_for_test(candidate, false);
        match race {
            Race::Quit | Race::Skip | Race::PanicRelease | Race::SystemSuspend => {
                assert!(
                    matches!(outcome, DispatchOutcome::Replan),
                    "expected Replan for race {race_name}, got {outcome:?}",
                    race_name = match race {
                        Race::Quit => "Quit",
                        Race::Skip => "Skip",
                        Race::PanicRelease => "PanicRelease",
                        Race::SystemSuspend => "SystemSuspend",
                        _ => unreachable!(),
                    }
                );
            }
            Race::LeaseExpiry => {
                assert!(
                    matches!(outcome, DispatchOutcome::Exit),
                    "expected Exit for LeaseExpiry, got {outcome:?}"
                );
            }
        }
        assert_eq!(
            packets.lock().expect("packet capture").len(),
            1,
            "terminal control race must not send Up packet"
        );
        assert_eq!(
            harness.release_obligation_mask_for_test(),
            1,
            "release obligation must remain latched"
        );
    }
}

#[test]
fn up_only_target_invalidated_or_owner_mismatch_at_crossing_fails_closed() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;

    // Case 1: Owner mismatch at crossing
    {
        let chords = [test_chord(1, 0, 0x15)];
        let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
        let epoch = harness.qpc_now_for_test().expect("test epoch");
        harness
            .reanchor_playback_clock_for_test(epoch)
            .expect("reanchor playback");
        harness.configure_focus_owner_for_test(1, 101);
        let packets = harness.configure_mock_packet_sender_for_test(&[]);
        harness.attach_executor_for_test().expect("attach executor");

        let first = harness
            .prepare_candidate_for_test(
                0,
                harness.current_executor_chord_for_test(),
                TimelineTicks::ZERO,
            )
            .expect("stage Down")
            .expect("Down candidate");
        harness.set_mock_sender_start_qpc_for_test(epoch);
        assert_eq!(
            harness.dispatch_candidate_for_test(first, false),
            DispatchOutcome::Dispatched
        );

        let up_offset = qpc_offset(&harness, 20_000);
        let up_epoch = epoch
            .checked_add_duration(DurationTicks::from_raw(up_offset.as_u64()))
            .expect("Up QPC");
        let candidate = harness
            .prepare_candidate_for_test(0x0001, None, up_offset)
            .expect("prepare Up")
            .expect("Up candidate");
        harness.set_mock_sender_start_qpc_for_test(up_epoch);

        // Owner PID drifts to 999
        sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(999)));

        assert_eq!(
            harness.dispatch_candidate_for_test(candidate, false),
            DispatchOutcome::Exit
        );
        assert_eq!(packets.lock().expect("packet capture").len(), 1);
        assert!(
            harness
                .runtime
                .terminal_error
                .as_ref()
                .unwrap()
                .contains("prepared_down_owner_mismatch")
        );
    }

    // Case 2: Target invalidated at crossing
    {
        let chords = [test_chord(1, 0, 0x15)];
        let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
        let epoch = harness.qpc_now_for_test().expect("test epoch");
        harness
            .reanchor_playback_clock_for_test(epoch)
            .expect("reanchor playback");
        harness.configure_focus_owner_for_test(1, 101);
        let packets = harness.configure_mock_packet_sender_for_test(&[]);
        harness.attach_executor_for_test().expect("attach executor");

        let first = harness
            .prepare_candidate_for_test(
                0,
                harness.current_executor_chord_for_test(),
                TimelineTicks::ZERO,
            )
            .expect("stage Down")
            .expect("Down candidate");
        harness.set_mock_sender_start_qpc_for_test(epoch);
        assert_eq!(
            harness.dispatch_candidate_for_test(first, false),
            DispatchOutcome::Dispatched
        );

        let up_offset = qpc_offset(&harness, 20_000);
        let up_epoch = epoch
            .checked_add_duration(DurationTicks::from_raw(up_offset.as_u64()))
            .expect("Up QPC");
        let candidate = harness
            .prepare_candidate_for_test(0x0001, None, up_offset)
            .expect("prepare Up")
            .expect("Up candidate");
        harness.set_mock_sender_start_qpc_for_test(up_epoch);

        harness.target.invalidate_target();

        assert_eq!(
            harness.dispatch_candidate_for_test(candidate, false),
            DispatchOutcome::Replan
        );
        assert_eq!(packets.lock().expect("packet capture").len(), 1);
        assert!(!harness.target.is_valid());
    }
}

#[test]
fn up_only_process_exit_at_crossing_fails_closed() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;

    let chords = [test_chord(1, 0, 0x15)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    let epoch = harness.qpc_now_for_test().expect("test epoch");
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor playback");
    harness.configure_focus_owner_for_test(1, 101);
    let packets = harness.configure_mock_packet_sender_for_test(&[]);
    harness.attach_executor_for_test().expect("attach executor");

    let first = harness
        .prepare_candidate_for_test(
            0,
            harness.current_executor_chord_for_test(),
            TimelineTicks::ZERO,
        )
        .expect("stage Down")
        .expect("Down candidate");
    harness.set_mock_sender_start_qpc_for_test(epoch);
    assert_eq!(
        harness.dispatch_candidate_for_test(first, false),
        DispatchOutcome::Dispatched
    );

    let up_offset = qpc_offset(&harness, 20_000);
    let up_epoch = epoch
        .checked_add_duration(DurationTicks::from_raw(up_offset.as_u64()))
        .expect("Up QPC");
    let candidate = harness
        .prepare_candidate_for_test(0x0001, None, up_offset)
        .expect("prepare Up")
        .expect("Up candidate");
    harness.set_mock_sender_start_qpc_for_test(up_epoch);

    let (_, generation) = harness.target.load_stable().unwrap();
    if let Some(authority) = harness.target.owner_authority_for_generation(generation) {
        authority.set_process_identity_status_for_test(
            sky_dispatch_win32::focus::WindowIdentityContinuity::ProcessTerminated,
        );
    }

    assert_eq!(
        harness.dispatch_candidate_for_test(candidate, false),
        DispatchOutcome::Exit
    );
    assert_eq!(packets.lock().expect("packet capture").len(), 1);
    assert!(
        harness
            .runtime
            .terminal_error
            .as_ref()
            .unwrap()
            .contains("prepared_down_owner_process_terminated")
    );
}

#[test]
fn post_focus_race_hook_flips_focus_active_aborts_down_only() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;

    let chords = [test_chord(1, 0, 0x15)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    let epoch = harness.qpc_now_for_test().expect("test epoch");
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor playback");
    harness.configure_focus_owner_for_test(1, 101);
    let packets = harness.configure_mock_packet_sender_for_test(&[]);
    harness.attach_executor_for_test().expect("attach executor");

    let first = harness
        .prepare_candidate_for_test(
            0,
            harness.current_executor_chord_for_test(),
            TimelineTicks::ZERO,
        )
        .expect("stage Down")
        .expect("Down candidate");

    harness.set_post_focus_revalidation_race_hook(|focus_active, _target, _, _, _, _, _| {
        focus_active.store(false, Ordering::Release);
    });
    harness.set_mock_sender_start_qpc_for_test(epoch);

    assert_eq!(
        harness.dispatch_candidate_for_test(first, false),
        DispatchOutcome::Replan
    );
    assert_eq!(packets.lock().expect("packet capture").len(), 0);
    assert_eq!(harness.local_metrics.final_gate_focus_losses, 1);
    assert!(
        harness
            .resources
            .playback
            .has_pause_reason(sky_dispatch_core::clock::PauseReason::Focus)
    );
    assert_eq!(harness.runtime.verified_target_for_test(), None);
}

#[test]
fn post_focus_race_hook_invalidates_target_fails_closed_down_only() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;

    let chords = [test_chord(1, 0, 0x15)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    let epoch = harness.qpc_now_for_test().expect("test epoch");
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor playback");
    harness.configure_focus_owner_for_test(1, 101);
    let packets = harness.configure_mock_packet_sender_for_test(&[]);
    harness.attach_executor_for_test().expect("attach executor");

    let first = harness
        .prepare_candidate_for_test(
            0,
            harness.current_executor_chord_for_test(),
            TimelineTicks::ZERO,
        )
        .expect("stage Down")
        .expect("Down candidate");

    harness.set_post_focus_revalidation_race_hook(|_focus_active, target, _, _, _, _, _| {
        target.invalidate_target();
    });
    harness.set_mock_sender_start_qpc_for_test(epoch);

    assert_eq!(
        harness.dispatch_candidate_for_test(first, false),
        DispatchOutcome::Exit
    );
    assert_eq!(packets.lock().expect("packet capture").len(), 0);
    assert_eq!(harness.local_metrics.final_gate_target_changes, 1);
    assert!(
        harness
            .runtime
            .terminal_error
            .as_ref()
            .unwrap()
            .contains("prepared_down_target_changed")
    );
}

#[test]
fn post_focus_race_hook_flips_focus_active_mixed_dispatches_safe_up_and_aborts_down() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;

    let chords = [test_chord(32, 0, 0x15), test_chord(34, 20_000, 0x16)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    let epoch = harness.qpc_now_for_test().expect("test epoch");
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor playback");
    harness.configure_focus_owner_for_test(1, 101);
    let packets = harness.configure_mock_packet_sender_for_test(&[0, 0]);
    let cleanup = harness.configure_mock_cleanup_emitter_for_test();
    harness.attach_executor_for_test().expect("attach executor");

    let first = harness
        .prepare_candidate_for_test(
            0,
            harness.current_executor_chord_for_test(),
            TimelineTicks::ZERO,
        )
        .expect("stage first Down")
        .expect("first Down candidate");
    let first_now = harness.qpc_now_for_test().expect("first Down QPC");
    harness.set_mock_sender_start_qpc_for_test(first_now);
    assert!(matches!(
        harness.dispatch_candidate_for_test(first, false),
        DispatchOutcome::Dispatched
    ));

    let mixed_target = epoch
        .checked_add_duration(DurationTicks::from_raw(
            qpc_offset(&harness, 20_000).as_u64(),
        ))
        .expect("mixed target");
    while harness.qpc_now_for_test().expect("wait for mixed target") < mixed_target {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let (up_mask, down_chord, timing_window) = send_decision_at(&mut harness, mixed_target, epoch);
    assert_eq!(up_mask, 1);
    assert_eq!(down_chord.map(|chord| chord.source_action_index), Some(34));
    let mixed = harness
        .prepare_candidate_with_selected_intent_for_test(up_mask, down_chord, timing_window)
        .expect("stage mixed packet")
        .expect("mixed candidate");
    assert_eq!(mixed.packet_masks(), PhysicalPacket::new(1, 2));

    harness.set_post_focus_revalidation_race_hook(|focus_active, _target, _, _, _, _, _| {
        focus_active.store(false, Ordering::Release);
    });
    harness.set_mock_sender_start_qpc_for_test(mixed_target);

    let outcome = harness.dispatch_candidate_for_test(mixed, false);
    assert_eq!(
        outcome,
        DispatchOutcome::Replan,
        "focus rejection of mixed Down replans without sending Down while focus is lost"
    );
    assert_eq!(
        packets
            .lock()
            .expect("packet capture")
            .iter()
            .map(|(packet, _)| *packet)
            .collect::<Vec<_>>(),
        vec![PhysicalPacket::new(0, 1)],
        "the rejected Down key is absent and musical Up is held until focus restore or safety cleanup"
    );
    assert_eq!(harness.release_obligation_mask_for_test(), 1);
    assert_eq!(harness.local_metrics.final_gate_focus_losses, 1);
    assert!(
        harness
            .resources
            .playback
            .has_pause_reason(sky_dispatch_core::clock::PauseReason::Focus)
    );
    let finalized = harness.finalize_for_test();
    assert_eq!(finalized.attempted_mask, 1);
    assert_eq!(finalized.release_obligation_mask, 0);
    assert_eq!(
        cleanup.lock().expect("safety cleanup capture").as_slice(),
        &[(vec![0x15], true)],
        "terminal tracked safety Up remains available while musical focus is lost"
    );
}

#[test]
fn post_focus_race_hook_invalidates_target_mixed_fails_closed_without_down() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;

    let chords = [test_chord(32, 0, 0x15), test_chord(34, 20_000, 0x16)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    let epoch = harness.qpc_now_for_test().expect("test epoch");
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor playback");
    harness.configure_focus_owner_for_test(1, 101);
    let packets = harness.configure_mock_packet_sender_for_test(&[0, 0]);
    let cleanup = harness.configure_mock_cleanup_emitter_for_test();
    harness.attach_executor_for_test().expect("attach executor");

    let first = harness
        .prepare_candidate_for_test(
            0,
            harness.current_executor_chord_for_test(),
            TimelineTicks::ZERO,
        )
        .expect("stage first Down")
        .expect("first Down candidate");
    let first_now = harness.qpc_now_for_test().expect("first Down QPC");
    harness.set_mock_sender_start_qpc_for_test(first_now);
    assert!(matches!(
        harness.dispatch_candidate_for_test(first, false),
        DispatchOutcome::Dispatched
    ));
    // Keep this case focused on generation revalidation. Separate focus-required
    // target races cover fresh HWND/PID admission; the shared test foreground
    // override must not make the target-generation assertion scheduling-sensitive.
    harness.config.focus.require_focus = false;

    let mixed_target = epoch
        .checked_add_duration(DurationTicks::from_raw(
            qpc_offset(&harness, 20_000).as_u64(),
        ))
        .expect("mixed target");
    while harness.qpc_now_for_test().expect("wait for mixed target") < mixed_target {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let (up_mask, down_chord, timing_window) = send_decision_at(&mut harness, mixed_target, epoch);
    let mixed = harness
        .prepare_candidate_with_selected_intent_for_test(up_mask, down_chord, timing_window)
        .expect("stage mixed packet")
        .expect("mixed candidate");
    assert_eq!(mixed.packet_masks(), PhysicalPacket::new(1, 2));

    harness.set_post_focus_revalidation_race_hook(|_focus_active, target, _, _, _, _, _| {
        target.invalidate_target();
    });
    harness.set_mock_sender_start_qpc_for_test(mixed_target);

    assert_eq!(
        harness.dispatch_candidate_for_test(mixed, false),
        DispatchOutcome::Exit
    );
    assert_eq!(
        packets
            .lock()
            .expect("packet capture")
            .iter()
            .map(|(packet, _)| *packet)
            .collect::<Vec<_>>(),
        vec![PhysicalPacket::new(0, 1)],
        "zero Down packets sent after target invalidation"
    );
    assert_eq!(harness.local_metrics.final_gate_target_changes, 1);
    assert!(
        harness
            .runtime
            .terminal_error
            .as_ref()
            .unwrap()
            .contains("prepared_down_target_changed")
    );
    let finalized = harness.finalize_for_test();
    assert_eq!(finalized.attempted_mask, 0);
    assert_eq!(finalized.release_obligation_mask, 1);
    assert_eq!(finalized.failed_release_mask, 1);
    assert!(
        cleanup.lock().expect("safety cleanup capture").is_empty(),
        "invalid target prevents unsafe key emission during terminal cleanup"
    );
}

#[test]
fn post_focus_race_hook_flips_focus_active_up_only_focus_required_replans_and_aborts_up() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;

    let chords = [test_chord(40, 0, 0x15)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    let epoch = harness.qpc_now_for_test().expect("test epoch");
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor playback");
    harness.configure_focus_owner_for_test(1, 101);
    let packets = harness.configure_mock_packet_sender_for_test(&[0, 0]);
    let cleanup = harness.configure_mock_cleanup_emitter_for_test();
    harness.attach_executor_for_test().expect("attach executor");

    let first = harness
        .prepare_candidate_for_test(
            0,
            harness.current_executor_chord_for_test(),
            TimelineTicks::ZERO,
        )
        .expect("stage first Down")
        .expect("first Down candidate");
    let first_now = harness.qpc_now_for_test().expect("first Down QPC");
    harness.set_mock_sender_start_qpc_for_test(first_now);
    assert!(matches!(
        harness.dispatch_candidate_for_test(first, false),
        DispatchOutcome::Dispatched
    ));
    assert_eq!(harness.release_obligation_mask_for_test(), 1);

    let up_target = epoch
        .checked_add_duration(DurationTicks::from_raw(
            qpc_offset(&harness, 20_000).as_u64(),
        ))
        .expect("up target");
    let (up_mask, down_chord, timing_window) = send_decision_at(&mut harness, up_target, epoch);
    assert_eq!(up_mask, 1);
    assert_eq!(down_chord, None);
    let up_only = harness
        .prepare_candidate_with_selected_intent_for_test(up_mask, down_chord, timing_window)
        .expect("stage up-only packet")
        .expect("up-only candidate");
    assert_eq!(up_only.packet_masks(), PhysicalPacket::new(1, 0));

    harness.set_post_focus_revalidation_race_hook(|focus_active, _target, _, _, _, _, _| {
        focus_active.store(false, Ordering::Release);
    });
    harness.set_mock_sender_start_qpc_for_test(up_target);

    let outcome = harness.dispatch_candidate_for_test(up_only, false);
    assert_eq!(
        outcome,
        DispatchOutcome::Replan,
        "focus rejection of Up-only replans without sending raw Up while focus is lost"
    );
    assert_eq!(
        packets
            .lock()
            .expect("packet capture")
            .iter()
            .map(|(packet, _)| *packet)
            .collect::<Vec<_>>(),
        vec![PhysicalPacket::new(0, 1)],
        "zero musical Up sent after focus lost"
    );
    assert_eq!(harness.release_obligation_mask_for_test(), 1);
    assert_eq!(harness.local_metrics.final_gate_focus_losses, 1);
    assert!(
        harness
            .resources
            .playback
            .has_pause_reason(sky_dispatch_core::clock::PauseReason::Focus)
    );
    let finalized = harness.finalize_for_test();
    assert_eq!(finalized.attempted_mask, 1);
    assert_eq!(finalized.release_obligation_mask, 0);
    assert_eq!(
        cleanup.lock().expect("safety cleanup capture").as_slice(),
        &[(vec![0x15], true)],
        "terminal tracked safety Up cleans up retained obligation safely"
    );
}

#[test]
fn post_focus_race_hook_invalidates_target_up_only_focus_required_fails_closed_without_up() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;

    let chords = [test_chord(50, 0, 0x15)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    let epoch = harness.qpc_now_for_test().expect("test epoch");
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor playback");
    harness.configure_focus_owner_for_test(1, 101);
    let packets = harness.configure_mock_packet_sender_for_test(&[0, 0]);
    let cleanup = harness.configure_mock_cleanup_emitter_for_test();
    harness.attach_executor_for_test().expect("attach executor");

    let first = harness
        .prepare_candidate_for_test(
            0,
            harness.current_executor_chord_for_test(),
            TimelineTicks::ZERO,
        )
        .expect("stage first Down")
        .expect("first Down candidate");
    let first_now = harness.qpc_now_for_test().expect("first Down QPC");
    harness.set_mock_sender_start_qpc_for_test(first_now);
    assert!(matches!(
        harness.dispatch_candidate_for_test(first, false),
        DispatchOutcome::Dispatched
    ));
    assert_eq!(harness.release_obligation_mask_for_test(), 1);

    let up_target = epoch
        .checked_add_duration(DurationTicks::from_raw(
            qpc_offset(&harness, 20_000).as_u64(),
        ))
        .expect("up target");
    let (up_mask, down_chord, timing_window) = send_decision_at(&mut harness, up_target, epoch);
    assert_eq!(up_mask, 1);
    let up_only = harness
        .prepare_candidate_with_selected_intent_for_test(up_mask, down_chord, timing_window)
        .expect("stage up-only packet")
        .expect("up-only candidate");
    assert_eq!(up_only.packet_masks(), PhysicalPacket::new(1, 0));

    harness.set_post_focus_revalidation_race_hook(|_focus_active, target, _, _, _, _, _| {
        target.invalidate_target();
    });
    harness.set_mock_sender_start_qpc_for_test(up_target);

    assert_eq!(
        harness.dispatch_candidate_for_test(up_only, false),
        DispatchOutcome::Exit
    );
    assert_eq!(
        packets
            .lock()
            .expect("packet capture")
            .iter()
            .map(|(packet, _)| *packet)
            .collect::<Vec<_>>(),
        vec![PhysicalPacket::new(0, 1)],
        "zero Up packets sent after target invalidation"
    );
    assert_eq!(harness.local_metrics.final_gate_target_changes, 1);
    assert!(
        harness
            .runtime
            .terminal_error
            .as_ref()
            .unwrap()
            .contains("prepared_down_target_changed")
    );
    let finalized = harness.finalize_for_test();
    assert_eq!(finalized.attempted_mask, 0);
    assert_eq!(finalized.release_obligation_mask, 1);
    assert_eq!(finalized.failed_release_mask, 1);
    assert!(
        cleanup.lock().expect("safety cleanup capture").is_empty(),
        "invalid target prevents unsafe key emission during terminal cleanup"
    );
}

#[test]
fn post_focus_race_hook_invalidates_target_up_only_focus_not_required_fails_closed_without_up() {
    let chords = [test_chord(60, 0, 0x15)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    harness.config.focus.require_focus = false;
    let epoch = harness.qpc_now_for_test().expect("test epoch");
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor playback");
    let packets = harness.configure_mock_packet_sender_for_test(&[0, 0]);
    let cleanup = harness.configure_mock_cleanup_emitter_for_test();
    harness.attach_executor_for_test().expect("attach executor");

    let first = harness
        .prepare_candidate_for_test(
            0,
            harness.current_executor_chord_for_test(),
            TimelineTicks::ZERO,
        )
        .expect("stage first Down")
        .expect("first Down candidate");
    let first_now = harness.qpc_now_for_test().expect("first Down QPC");
    harness.set_mock_sender_start_qpc_for_test(first_now);
    assert!(matches!(
        harness.dispatch_candidate_for_test(first, false),
        DispatchOutcome::Dispatched
    ));
    assert_eq!(harness.release_obligation_mask_for_test(), 1);

    let up_target = epoch
        .checked_add_duration(DurationTicks::from_raw(
            qpc_offset(&harness, 20_000).as_u64(),
        ))
        .expect("up target");
    let (up_mask, down_chord, timing_window) = send_decision_at(&mut harness, up_target, epoch);
    assert_eq!(up_mask, 1);
    let up_only = harness
        .prepare_candidate_with_selected_intent_for_test(up_mask, down_chord, timing_window)
        .expect("stage up-only packet")
        .expect("up-only candidate");

    harness.set_post_focus_revalidation_race_hook(|_focus_active, target, _, _, _, _, _| {
        target.invalidate_target();
    });
    harness.set_mock_sender_start_qpc_for_test(up_target);

    assert_eq!(
        harness.dispatch_candidate_for_test(up_only, false),
        DispatchOutcome::Exit
    );
    assert_eq!(
        packets
            .lock()
            .expect("packet capture")
            .iter()
            .map(|(packet, _)| *packet)
            .collect::<Vec<_>>(),
        vec![PhysicalPacket::new(0, 1)],
        "zero Up packets sent after target invalidation"
    );
    assert_eq!(harness.local_metrics.final_gate_target_changes, 1);
    assert!(
        harness
            .runtime
            .terminal_error
            .as_ref()
            .unwrap()
            .contains("prepared_down_target_changed")
    );
    let finalized = harness.finalize_for_test();
    assert_eq!(finalized.attempted_mask, 0);
    assert_eq!(finalized.release_obligation_mask, 1);
    assert_eq!(finalized.failed_release_mask, 1);
    assert!(
        cleanup.lock().expect("safety cleanup capture").is_empty(),
        "invalid target prevents unsafe key emission during terminal cleanup"
    );
}

#[test]
fn suspend_scheduler_input_refuses_resume_after_cleanup_wait_failure_even_when_released() {
    use sky_dispatch_win32::input::{CleanupBackoffSeam, CleanupDrainDecision};
    use std::sync::atomic::AtomicU64;
    use std::time::Duration;

    struct SingleWaitFailureSeam {
        now_ns: AtomicU64,
        fallback_sleeps_ms: std::sync::Mutex<Vec<u64>>,
    }

    impl CleanupBackoffSeam for SingleWaitFailureSeam {
        fn monotonic_now_ns(&self) -> Option<u64> {
            Some(self.now_ns.load(Ordering::Acquire))
        }

        fn wait_timeout(&self, _timeout: Duration) -> Result<bool, u32> {
            self.now_ns.fetch_add(1_000_000, Ordering::AcqRel);
            Err(6)
        }

        fn fallback_sleep(&self, duration: Duration) {
            self.fallback_sleeps_ms
                .lock()
                .expect("fallback sleeps")
                .push(duration.as_millis() as u64);
            self.now_ns
                .fetch_add(duration.as_nanos() as u64, Ordering::AcqRel);
        }
    }

    let seam = Arc::new(SingleWaitFailureSeam {
        now_ns: AtomicU64::new(0),
        fallback_sleeps_ms: std::sync::Mutex::new(Vec::new()),
    });
    let chords = [test_chord(60, 0, 0x15)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    harness
        .resources
        .backend
        .set_cleanup_backoff_seam(seam.clone());
    harness.resources.backend.active_mask = 1;
    harness
        .resources
        .scheduler
        .on_send_completed(0, 1, TimelineTicks::from_raw(1))
        .expect("seed active generation");
    let attempts = Arc::new(AtomicUsize::new(0));
    let attempts_for_emitter = Arc::clone(&attempts);
    harness.resources.backend.set_emitter(move |codes, _| {
        let idx = attempts_for_emitter.fetch_add(1, Ordering::AcqRel);
        sky_dispatch_win32::input::PlatformSendResult {
            requested: codes.len() as u8,
            inserted: if idx == 0 { 0 } else { codes.len() as u8 },
            started_ticks: QpcTicks::ZERO,
            completed_ticks: Some(QpcTicks::ZERO),
            win32_error: if idx == 0 { 5 } else { 0 },
            timing_error: None,
        }
    });
    harness
        .resources
        .backend
        .set_probe(|_, _| InstrumentPhysicalState::AllUp);

    let origin = super::super::load_target_stamp(&harness.target).expect("origin");
    let error = super::super::super::cleanup::suspend_scheduler_input(
        &mut harness.resources.backend,
        &mut harness.resources.scheduler,
        super::super::super::cleanup::CleanupTarget::for_session(
            &harness.target,
            Some(origin),
            harness.target.owner_process_identity_required(),
        ),
        &harness.interrupt,
        || Ok(CleanupDrainDecision::default()),
    )
    .expect_err("wait failure must block resumable success even after clean release");

    let super::super::super::cleanup::SchedulerCleanupError::Failed(message) = error else {
        panic!("wait failure must not be downgraded to FocusWithheld");
    };
    assert!(
        message.contains("cleanup interrupt wait failed (Win32 error 6)"),
        "unexpected error message: {message}"
    );
    assert_eq!(harness.release_obligation_mask_for_test(), 0);
    assert_eq!(*seam.fallback_sleeps_ms.lock().expect("sleeps"), vec![14]);
}

#[test]
fn finalize_worker_preserves_cleanup_wait_failure_even_when_release_reconciles() {
    use sky_dispatch_win32::input::CleanupBackoffSeam;
    use std::sync::atomic::AtomicU64;
    use std::time::Duration;

    struct FinalizerWaitFailureSeam {
        now_ns: AtomicU64,
        fallback_sleeps_ms: std::sync::Mutex<Vec<u64>>,
    }

    impl CleanupBackoffSeam for FinalizerWaitFailureSeam {
        fn monotonic_now_ns(&self) -> Option<u64> {
            Some(self.now_ns.load(Ordering::Acquire))
        }

        fn wait_timeout(&self, _timeout: Duration) -> Result<bool, u32> {
            self.now_ns.fetch_add(2_000_000, Ordering::AcqRel);
            Err(6)
        }

        fn fallback_sleep(&self, duration: Duration) {
            self.fallback_sleeps_ms
                .lock()
                .expect("fallback sleeps")
                .push(duration.as_millis() as u64);
            self.now_ns
                .fetch_add(duration.as_nanos() as u64, Ordering::AcqRel);
        }
    }

    let seam = Arc::new(FinalizerWaitFailureSeam {
        now_ns: AtomicU64::new(0),
        fallback_sleeps_ms: std::sync::Mutex::new(Vec::new()),
    });
    let chords = [test_chord(60, 0, 0x15)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    harness
        .resources
        .backend
        .set_cleanup_backoff_seam(seam.clone());
    harness.resources.backend.active_mask = 1;
    let attempts = Arc::new(AtomicUsize::new(0));
    let attempts_for_emitter = Arc::clone(&attempts);
    harness.resources.backend.set_emitter(move |codes, _| {
        let idx = attempts_for_emitter.fetch_add(1, Ordering::AcqRel);
        sky_dispatch_win32::input::PlatformSendResult {
            requested: codes.len() as u8,
            inserted: if idx == 0 { 0 } else { codes.len() as u8 },
            started_ticks: QpcTicks::ZERO,
            completed_ticks: Some(QpcTicks::ZERO),
            win32_error: if idx == 0 { 5 } else { 0 },
            timing_error: None,
        }
    });
    harness
        .resources
        .backend
        .set_probe(|_, _| InstrumentPhysicalState::AllUp);

    let mut observation = super::super::super::FinalizeTestObservation::default();
    let outcome_code = harness.finalize_worker_for_test(false, &mut observation);

    assert_eq!(
        outcome_code,
        crate::engine::OUTCOME_ERROR,
        "terminal outcome must remain Error when cleanup wait failed"
    );
    assert_eq!(
        observation.release_obligation_mask, 0,
        "bounded fallback still reconciled the tracked release"
    );
    assert!(
        observation
            .terminal_error
            .as_deref()
            .is_some_and(|err| err.contains("cleanup interrupt wait failed (Win32 error 6)")),
        "terminal_error must retain wait failure: {:?}",
        observation.terminal_error
    );
    assert_eq!(*seam.fallback_sleeps_ms.lock().expect("sleeps"), vec![13]);
}

#[test]
fn finalize_worker_real_event_backoff_wakes_on_target_invalidation_without_physical_send() {
    use sky_dispatch_win32::event::OwnedEvent;
    use std::time::Duration;

    let chords = [test_chord(60, 0, 0x15)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    harness.resources.backend.active_mask = 1;
    let entered_second_backoff = Arc::new(OwnedEvent::new_auto_reset().expect("sync event"));
    let entered_for_emitter = Arc::clone(&entered_second_backoff);
    let attempts = Arc::new(AtomicUsize::new(0));
    let attempts_for_emitter = Arc::clone(&attempts);
    harness.resources.backend.set_emitter(move |codes, _| {
        let idx = attempts_for_emitter.fetch_add(1, Ordering::AcqRel);
        if idx == 1 {
            entered_for_emitter.signal();
        }
        sky_dispatch_win32::input::PlatformSendResult {
            requested: codes.len() as u8,
            inserted: 0,
            started_ticks: QpcTicks::ZERO,
            completed_ticks: Some(QpcTicks::ZERO),
            win32_error: 5,
            timing_error: None,
        }
    });

    let target = Arc::clone(&harness.target);
    let interrupt = Arc::clone(&harness.interrupt);
    let signaller = std::thread::spawn(move || {
        assert_eq!(
            entered_second_backoff.wait_timeout(Duration::from_secs(5)),
            Ok(true)
        );
        target.invalidate_target();
        assert!(interrupt.signal());
    });

    let mut observation = super::super::super::FinalizeTestObservation::default();
    let outcome_code = harness.finalize_worker_for_test(false, &mut observation);
    signaller.join().expect("signaller joined");

    assert_eq!(outcome_code, crate::engine::OUTCOME_ERROR);
    assert_eq!(
        attempts.load(Ordering::Acquire),
        2,
        "invalidating target and signalling interrupt during 50 ms backoff stops further retries"
    );
    assert_eq!(observation.release_obligation_mask, 1);
    assert!(
        observation.terminal_error.as_deref().is_some_and(|err| err
            .contains("terminal tracked cleanup attempt withheld")
            || err.contains("terminal release verification failed")),
        "unexpected terminal error: {:?}",
        observation.terminal_error
    );
}

#[test]
fn transient_non_focus_probe_error_then_all_up_blocks_resumable_commit() {
    use sky_dispatch_win32::input::CleanupDrainDecision;

    for fail_after_probe in [false, true] {
        let chords = [test_chord(60, 0, 0x15)];
        let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
        let cleanup = harness.configure_mock_cleanup_emitter_for_test();
        harness.resources.backend.active_mask = 1;
        harness
            .resources
            .scheduler
            .on_send_completed(0, 1, TimelineTicks::from_raw(1))
            .expect("seed active generation");
        harness
            .resources
            .backend
            .set_probe(|_, _| InstrumentPhysicalState::AllUp);
        let origin = super::super::load_target_stamp(&harness.target).expect("origin");
        let expected_error = if fail_after_probe {
            "transient non-focus error after probe"
        } else {
            "transient non-focus error before probe"
        };
        let fail_at = if fail_after_probe { 3 } else { 2 };
        let mut sample = 0usize;
        let error = super::super::super::cleanup::suspend_scheduler_input(
            &mut harness.resources.backend,
            &mut harness.resources.scheduler,
            super::super::super::cleanup::CleanupTarget::for_session(
                &harness.target,
                Some(origin),
                harness.target.owner_process_identity_required(),
            ),
            &harness.interrupt,
            || {
                let current = sample;
                sample += 1;
                if current == fail_at {
                    Err(expected_error.into())
                } else {
                    Ok(CleanupDrainDecision::default())
                }
            },
        )
        .expect_err("D11: prior non-focus authority error must block resumable commit");

        let super::super::super::cleanup::SchedulerCleanupError::Failed(message) = error else {
            panic!("prior non-focus authority error must not become FocusWithheld");
        };
        assert!(
            message.contains(expected_error),
            "exact authority error must survive: {message}"
        );
        assert_eq!(
            harness.release_obligation_mask_for_test(),
            0,
            "later qualified AllUp still reconciles backend journal"
        );
        assert_eq!(
            harness.resources.scheduler.active_mask(),
            1,
            "resumable scheduler cleanup must NOT commit after authority error"
        );
        assert_eq!(
            cleanup.lock().expect("cleanup capture").len(),
            1,
            "probe-only retry must not resend Up"
        );
    }
}

#[test]
fn unwind_after_returned_cleanup_attempt_preserves_evidence_and_budget_in_finalizer() {
    use sky_dispatch_win32::input::{CleanupBackoffSeam, CleanupDrainDecision};
    use std::time::Duration;

    struct PanicOnWaitSeam;
    impl CleanupBackoffSeam for PanicOnWaitSeam {
        fn monotonic_now_ns(&self) -> Option<u64> {
            Some(0)
        }
        fn wait_timeout(&self, _timeout: Duration) -> Result<bool, u32> {
            panic!("injected worker cleanup backoff unwind")
        }
        fn fallback_sleep(&self, _duration: Duration) {}
    }

    let chords = [test_chord(60, 0, 0x15)];
    let mut harness = ProductionDispatchTestHarness::create_harness(&chords);
    harness
        .resources
        .backend
        .set_cleanup_backoff_seam(Arc::new(PanicOnWaitSeam));
    harness.resources.backend.active_mask = 1;
    let raw_calls = Arc::new(AtomicUsize::new(0));
    let raw_calls_for_emitter = Arc::clone(&raw_calls);
    harness.resources.backend.set_emitter(move |codes, _| {
        raw_calls_for_emitter.fetch_add(1, Ordering::AcqRel);
        sky_dispatch_win32::input::PlatformSendResult {
            requested: codes.len() as u8,
            inserted: 0,
            started_ticks: QpcTicks::ZERO,
            completed_ticks: Some(QpcTicks::ZERO),
            win32_error: 5,
            timing_error: None,
        }
    });

    let origin = super::super::load_target_stamp(&harness.target).expect("origin");
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = super::super::super::cleanup::suspend_scheduler_input(
            &mut harness.resources.backend,
            &mut harness.resources.scheduler,
            super::super::super::cleanup::CleanupTarget::for_session(
                &harness.target,
                Some(origin),
                harness.target.owner_process_identity_required(),
            ),
            &harness.interrupt,
            || Ok(CleanupDrainDecision::default()),
        );
    }));
    assert!(caught.is_err(), "backoff panic must unwind");
    assert_eq!(raw_calls.load(Ordering::Acquire), 1);

    struct InstantTestSeam(std::sync::atomic::AtomicU64);
    impl CleanupBackoffSeam for InstantTestSeam {
        fn monotonic_now_ns(&self) -> Option<u64> {
            Some(self.0.load(Ordering::Acquire))
        }
        fn wait_timeout(&self, timeout: Duration) -> Result<bool, u32> {
            self.0
                .fetch_add(timeout.as_nanos() as u64, Ordering::AcqRel);
            Ok(false)
        }
        fn fallback_sleep(&self, duration: Duration) {
            self.0
                .fetch_add(duration.as_nanos() as u64, Ordering::AcqRel);
        }
    }
    harness
        .resources
        .backend
        .set_cleanup_backoff_seam(Arc::new(InstantTestSeam(
            std::sync::atomic::AtomicU64::new(0),
        )));

    let mut observation = super::super::super::FinalizeTestObservation::default();
    let finalized = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        harness.finalize_worker_for_test(true, &mut observation)
    }));
    assert!(
        finalized.is_err(),
        "finalizer must re-unwind after preserving worker panic"
    );
    assert_eq!(
        raw_calls.load(Ordering::Acquire),
        4,
        "1 prior returned attempt + 3 finalizer attempts = 4 total (budget conserved across unwind)"
    );
    let evidence = observation
        .terminal_cleanup_evidence
        .expect("terminal cleanup evidence");
    assert_eq!(
        evidence.send_attempts.len(),
        4,
        "prior returned send evidence must survive unwind into finalizer"
    );
    assert_eq!(observation.release_obligation_mask, 1);
}
