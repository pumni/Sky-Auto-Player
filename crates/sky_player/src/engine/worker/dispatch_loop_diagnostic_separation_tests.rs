use super::support::{
    DispatchDecision, DurationTicks, ProductionDispatchTestHarness, QpcTicks, test_chord,
};
use crate::engine::test_support::PacketCapture;
use crate::engine::worker::DispatchOutcome;
use sky_dispatch_win32::input::PhysicalPacket;

fn due_up_with_unrepresentable_nominal_target() -> (
    ProductionDispatchTestHarness,
    sky_dispatch_core::executor::DispatchSendIntent,
    QpcTicks,
    PacketCapture,
) {
    let mut harness = ProductionDispatchTestHarness::create_harness(&[test_chord(7, 0, 0x15)]);
    let packets = harness.configure_mock_packet_sender_for_test(&[0, 0]);
    let hold_ticks = harness.resources.scheduler.hold_ticks().as_u64();
    let down_completion = QpcTicks::from_raw(u64::MAX - hold_ticks - 10);

    // Establish the active generation through the production scheduler,
    // sender, and scheduler/journal commit path.
    harness
        .reanchor_playback_clock_for_test(QpcTicks::ZERO)
        .expect("initial epoch");
    let down_intent = match harness
        .evaluate_live_scheduler_for_test(QpcTicks::ZERO, QpcTicks::ZERO)
        .expect("select initial Down")
    {
        DispatchDecision::Send(intent) => intent,
        decision => panic!("expected initial Down, got {decision:?}"),
    };
    let down_candidate = harness
        .prepare_candidate_from_intent_for_test(down_intent, false)
        .expect("prepare initial Down")
        .expect("initial Down candidate");
    harness.set_mock_sender_start_qpc_for_test(down_completion);
    assert_eq!(
        harness.dispatch_candidate_for_test(down_candidate, false),
        DispatchOutcome::Dispatched
    );
    assert_eq!(harness.resources.scheduler.active_mask(), 1);
    assert_eq!(harness.resources.backend.active_mask, 1);
    assert_eq!(harness.release_obligation_mask_for_test(), 1);
    let after_down = harness.generation_accounting_for_test();
    assert_eq!(after_down.activated, 1);
    assert_eq!(after_down.released, 0);
    assert_eq!(after_down.active, 1);

    // Rebase the diagnostic epoch so epoch + nominal Up overflows while the
    // already committed completion-anchored Up floor remains representable.
    let epoch = QpcTicks::from_raw(u64::MAX - hold_ticks / 2);
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor near QPC maximum");
    let due = harness
        .resources
        .scheduler
        .slot_release_not_before_qpc(0)
        .expect("active slot release floor");
    assert_eq!(due, QpcTicks::from_raw(u64::MAX - 10));
    let intent = match harness
        .evaluate_live_scheduler_for_test(due, epoch)
        .expect("execution selection avoids nominal Up projection")
    {
        DispatchDecision::Send(intent) => intent,
        decision => panic!("expected due Up execution intent, got {decision:?}"),
    };
    assert_eq!(intent.up_mask(), 1);
    assert_eq!(intent.up_not_before_qpc(), Some(due));
    (harness, intent, due, packets)
}

#[test]
fn production_commits_legitimate_up_when_optional_nominal_attribution_overflows() {
    let (mut harness, intent, due, packets) = due_up_with_unrepresentable_nominal_target();
    let candidate = harness
        .prepare_candidate_from_intent_for_test(intent, false)
        .expect("Production candidate preparation does not require nominal attribution")
        .expect("due Up candidate");
    assert!(candidate.diagnostics.is_none());
    harness.set_mock_sender_start_qpc_for_test(due);

    assert_eq!(
        harness.dispatch_candidate_for_test(candidate, false),
        DispatchOutcome::Dispatched
    );

    let captured_packets = packets.lock().expect("mock packet capture");
    assert_eq!(captured_packets.len(), 2);
    assert_eq!(captured_packets[0].0, PhysicalPacket::new(0, 1));
    assert_eq!(captured_packets[1].0, PhysicalPacket::new(1, 0));
    assert_eq!(captured_packets[1].1.attempts, 1);
    assert_eq!(captured_packets[1].1.started_ticks, Some(due));
    assert_eq!(captured_packets[1].1.completed_ticks, Some(due));
    drop(captured_packets);

    assert_eq!(harness.resources.scheduler.active_mask(), 0);
    assert_eq!(harness.resources.backend.active_mask, 0);
    assert_eq!(harness.resources.backend.in_flight_mask, 0);
    assert_eq!(harness.release_obligation_mask_for_test(), 0);
    let accounting = harness.generation_accounting_for_test();
    assert_eq!(accounting.activated, 1);
    assert_eq!(accounting.released, 1);
    assert_eq!(accounting.active, 0);
    assert_eq!(harness.local_metrics.precision_packet_attempts, 2);
    assert!(harness.local_metrics.timing_arithmetic_anomalies > 0);
    let pending_forensics = harness.runtime.take_pending_production_forensics();
    assert_eq!(
        pending_forensics
            .packet
            .expect("completed Up production evidence")
            .source_action_index,
        Some(7),
        "checked source identity survives nominal timing overflow"
    );

    assert_eq!(
        harness
            .evaluate_live_scheduler_for_test(due, QpcTicks::ZERO)
            .expect("post-Up scheduler evaluation"),
        DispatchDecision::Finished,
        "a completed Up is not replayed after optional attribution loss"
    );
    assert_eq!(
        packets
            .lock()
            .expect("mock packet capture after replay check")
            .len(),
        2
    );
}

#[test]
fn strict_observer_rejects_unrepresentable_nominal_attribution_before_transport() {
    let (mut harness, intent, _, packets) = due_up_with_unrepresentable_nominal_target();

    let error = harness
        .prepare_candidate_from_intent_for_test(intent, true)
        .expect_err("strict observer attribution remains fail-closed");
    assert!(
        error.contains("strict observer Send attribution failed"),
        "{error}"
    );
    assert_eq!(packets.lock().expect("mock packet capture").len(), 1);
    assert_eq!(harness.resources.scheduler.active_mask(), 1);
    assert_eq!(harness.resources.backend.active_mask, 1);
    assert_eq!(harness.resources.backend.in_flight_mask, 0);
    assert_eq!(harness.release_obligation_mask_for_test(), 1);
}

#[test]
fn production_up_gate_rejection_retains_checked_source_action_evidence() {
    let (mut harness, intent, _, packets) = due_up_with_unrepresentable_nominal_target();
    let candidate = harness
        .prepare_candidate_from_intent_for_test(intent, false)
        .expect("prepare Production Up candidate")
        .expect("due Up candidate");
    harness.timing.lease_timeout_ticks = DurationTicks::from_raw(1);

    assert_eq!(
        harness.dispatch_candidate_for_test(candidate, false),
        DispatchOutcome::Exit
    );
    let terminal_error = harness
        .runtime
        .terminal_error
        .as_deref()
        .expect("terminal gate error");
    assert!(
        terminal_error.contains("source_action=7"),
        "{terminal_error}"
    );
    assert!(
        terminal_error.contains("supervisor_lease_expired"),
        "{terminal_error}"
    );
    assert_eq!(packets.lock().expect("mock packet capture").len(), 1);
    assert_eq!(harness.resources.scheduler.active_mask(), 1);
    assert_eq!(harness.release_obligation_mask_for_test(), 1);
}

fn stale_mixed_intent_with_live_backend() -> (
    ProductionDispatchTestHarness,
    sky_dispatch_core::executor::DispatchSendIntent,
    QpcTicks,
    PacketCapture,
) {
    let mut harness = ProductionDispatchTestHarness::create_harness(&[
        test_chord(7, 0, 0x15),
        test_chord(8, 1, 0x16),
    ]);
    let packets = harness.configure_mock_packet_sender_for_test(&[0, 0]);
    let hold_ticks = harness.resources.scheduler.hold_ticks().as_u64();
    let down_completion = QpcTicks::from_raw(u64::MAX - hold_ticks - 10);
    harness
        .reanchor_playback_clock_for_test(QpcTicks::ZERO)
        .expect("initial epoch");
    let down_intent = match harness
        .evaluate_live_scheduler_for_test(QpcTicks::ZERO, QpcTicks::ZERO)
        .expect("select initial Down")
    {
        DispatchDecision::Send(intent) => intent,
        decision => panic!("expected initial Down, got {decision:?}"),
    };
    let down_candidate = harness
        .prepare_candidate_from_intent_for_test(down_intent, false)
        .expect("prepare initial Down")
        .expect("initial Down candidate");
    harness.set_mock_sender_start_qpc_for_test(down_completion);
    assert_eq!(
        harness.dispatch_candidate_for_test(down_candidate, false),
        DispatchOutcome::Dispatched
    );

    let epoch = QpcTicks::from_raw(u64::MAX - hold_ticks / 2);
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor near QPC maximum");
    let due = harness
        .resources
        .scheduler
        .slot_release_not_before_qpc(0)
        .expect("active slot release floor");
    let intent = match harness
        .evaluate_live_scheduler_for_test(due, epoch)
        .expect("select Up plus disjoint Down")
    {
        DispatchDecision::Send(intent) => intent,
        decision => panic!("expected Mixed intent, got {decision:?}"),
    };
    assert_eq!(intent.up_mask(), 1);
    assert_eq!(intent.down_chord().map(|chord| chord.key_mask), Some(2));

    // Fault boundary: the scheduler sees an Up completion while the backend
    // journal still owns the physical release obligation. The selected Mixed
    // intent is now stale, so capture must reject it after transport or reject
    // it before transport for strict observation.
    harness
        .resources
        .scheduler
        .on_send_completed_at(1, 0, due)
        .expect("inject scheduler/backend journal mismatch");
    assert_eq!(harness.resources.scheduler.active_mask(), 0);
    assert_eq!(harness.resources.backend.active_mask, 1);
    assert_eq!(harness.release_obligation_mask_for_test(), 1);
    (harness, intent, due, packets)
}

#[test]
fn strict_observer_rejects_structural_mismatch_without_spending_journal_obligation() {
    let (mut harness, intent, _, packets) = stale_mixed_intent_with_live_backend();

    let error = harness
        .prepare_candidate_from_intent_for_test(intent, true)
        .expect_err("strict observer rejects stale Up origin before transport");
    assert!(
        error.contains("strict observer Send structure failed"),
        "{error}"
    );
    assert!(error.contains("inactive slot"), "{error}");
    assert_eq!(packets.lock().expect("mock packet capture").len(), 1);
    assert_eq!(harness.resources.backend.active_mask, 1);
    assert_eq!(harness.resources.backend.in_flight_mask, 0);
    assert_eq!(harness.release_obligation_mask_for_test(), 1);
}

#[test]
fn production_structural_mismatch_after_mixed_syscall_is_terminal_and_reconciled() {
    let (mut harness, intent, due, packets) = stale_mixed_intent_with_live_backend();
    let cleanup = harness.configure_mock_cleanup_emitter_for_test();
    let candidate = harness
        .prepare_candidate_from_intent_for_test(intent, false)
        .expect("Production candidate defers optional validation until after send")
        .expect("stale Mixed candidate");
    harness.set_mock_sender_start_qpc_for_test(due);

    assert_eq!(
        harness.dispatch_candidate_for_test(candidate, false),
        DispatchOutcome::Exit
    );

    let packets = packets.lock().expect("mock packet capture");
    assert_eq!(
        packets.len(),
        2,
        "the stale Mixed packet was attempted once"
    );
    assert_eq!(packets[1].0, PhysicalPacket::new(1, 2));
    assert_eq!(packets[1].1.attempts, 1);
    drop(packets);
    assert!(harness.runtime.musical_physical_attempt_started);
    assert!(
        harness
            .runtime
            .terminal_error
            .as_deref()
            .is_some_and(|error| error.contains("diagnostic structure error")
                && error.contains("inactive slot"))
    );
    assert_eq!(harness.resources.backend.in_flight_mask, 0);
    assert_eq!(harness.resources.backend.active_mask, 0);
    assert_eq!(harness.release_obligation_mask_for_test(), 0);
    assert!(
        !cleanup.lock().expect("mock cleanup capture").is_empty(),
        "the structural contradiction routes through tracked terminal cleanup"
    );
}

#[test]
fn mixed_nominal_up_overflow_keeps_down_authored_evidence_and_packet_counts_separate() {
    let mut harness = ProductionDispatchTestHarness::create_harness(&[
        test_chord(7, 0, 0x15),
        test_chord(8, 1, 0x16),
    ]);
    let packets = harness.configure_mock_packet_sender_for_test(&[0, 0]);
    harness
        .reanchor_playback_clock_for_test(QpcTicks::ZERO)
        .expect("initial epoch");
    let down = match harness
        .evaluate_live_scheduler_for_test(QpcTicks::ZERO, QpcTicks::ZERO)
        .expect("select first Down")
    {
        DispatchDecision::Send(intent) => intent,
        decision => panic!("expected first Down, got {decision:?}"),
    };
    let down_candidate = harness
        .prepare_candidate_from_intent_for_test(down, false)
        .expect("prepare first Down")
        .expect("first Down candidate");
    harness.set_mock_sender_start_qpc_for_test(QpcTicks::from_raw(100));
    assert_eq!(
        harness.dispatch_candidate_for_test(down_candidate, false),
        DispatchOutcome::Dispatched
    );

    let hold_ticks = harness.resources.scheduler.hold_ticks().as_u64();
    let epoch = QpcTicks::from_raw(u64::MAX - hold_ticks / 2);
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor near QPC maximum");
    let authored_down_target = epoch
        .checked_add_duration(
            harness
                .resources
                .clock
                .duration_from_us(1)
                .expect("one-microsecond Down offset"),
        )
        .expect("one-microsecond Down target");
    let intent = match harness
        .evaluate_live_scheduler_for_test(authored_down_target, epoch)
        .expect("select due Up plus authored Down")
    {
        DispatchDecision::Send(intent) => intent,
        decision => panic!("expected Mixed intent, got {decision:?}"),
    };
    assert_eq!(intent.up_mask(), 1);
    assert_eq!(intent.down_chord().map(|chord| chord.key_mask), Some(2));
    let selected_down_target = intent.down_authored_qpc().expect("authored Down target");
    assert_eq!(selected_down_target, authored_down_target);

    let packets_before = harness.local_metrics.precision_packet_attempts;
    let packet_authored_samples_before = harness.local_metrics.authored_lateness_samples;
    let per_down_lateness_before = harness.local_metrics.pre_call_lt_250us;
    let candidate = harness
        .prepare_candidate_from_intent_for_test(intent, false)
        .expect("Production Mixed candidate does not require nominal Up attribution")
        .expect("Mixed candidate");
    harness.set_mock_sender_start_qpc_for_test(authored_down_target);
    assert_eq!(
        harness.dispatch_candidate_for_test(candidate, false),
        DispatchOutcome::Exit,
        "the attempted Down cannot commit an unrepresentable completion + H floor"
    );

    let packets = packets.lock().expect("mock packet capture");
    assert_eq!(packets.len(), 2);
    assert_eq!(packets[1].0, PhysicalPacket::new(1, 2));
    assert_eq!(packets[1].1.attempts, 1);
    assert_eq!(packets[1].1.started_ticks, Some(authored_down_target));
    assert_eq!(packets[1].1.completed_ticks, Some(authored_down_target));
    drop(packets);
    assert_eq!(
        harness.local_metrics.precision_packet_attempts,
        packets_before + 1
    );
    assert_eq!(
        harness.local_metrics.authored_lateness_samples, packet_authored_samples_before,
        "missing nominal Up attribution does not fabricate a packet timing sample"
    );
    assert_eq!(
        harness.local_metrics.pre_call_lt_250us,
        per_down_lateness_before + 1,
        "the valid Down authored target still feeds the per-Down pre-call metric"
    );
    assert!(harness.local_metrics.timing_arithmetic_anomalies > 0);
    assert!(harness.runtime.musical_physical_attempt_started);
    assert_eq!(harness.resources.scheduler.active_mask(), 1);
    assert_eq!(
        harness.resources.backend.active_mask, 2,
        "the returned Mixed transaction is still pending deferred journal commit"
    );
    assert_eq!(harness.resources.backend.in_flight_mask, 3);
    assert_eq!(harness.release_obligation_mask_for_test(), 3);
}
