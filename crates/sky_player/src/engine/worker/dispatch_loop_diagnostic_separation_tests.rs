use super::support::{DispatchDecision, ProductionDispatchTestHarness, QpcTicks, test_chord};
use crate::engine::worker::DispatchOutcome;
use sky_dispatch_win32::input::PhysicalPacket;

fn due_up_with_unrepresentable_nominal_target() -> (
    ProductionDispatchTestHarness,
    sky_dispatch_core::executor::DispatchSendIntent,
    QpcTicks,
) {
    let mut harness = ProductionDispatchTestHarness::create_harness(&[test_chord(7, 0, 0x15)]);
    let hold_ticks = harness.resources.scheduler.hold_ticks().as_u64();
    let epoch = QpcTicks::from_raw(u64::MAX - hold_ticks / 2);
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("reanchor near QPC maximum");
    let down_completion = QpcTicks::from_raw(u64::MAX - hold_ticks - 10);
    harness
        .resources
        .scheduler
        .on_send_completed_at(0, 1, down_completion)
        .expect("establish active slot at high QPC");
    let due = harness
        .resources
        .scheduler
        .slot_release_not_before_qpc(0)
        .expect("active slot release floor");
    let intent = match harness
        .evaluate_live_scheduler_for_test(due, epoch)
        .expect("execution selection avoids nominal Up projection")
    {
        DispatchDecision::Send(intent) => intent,
        decision => panic!("expected due Up execution intent, got {decision:?}"),
    };
    assert_eq!(intent.up_not_before_qpc(), Some(due));
    (harness, intent, due)
}

#[test]
fn production_sends_valid_up_when_optional_nominal_attribution_overflows() {
    let (mut harness, intent, due) = due_up_with_unrepresentable_nominal_target();
    let packets = harness.configure_mock_packet_sender_for_test(&[0]);
    let candidate = harness
        .prepare_candidate_from_intent_for_test(intent, false)
        .expect("Production candidate preparation does not require attribution")
        .expect("due Up candidate");
    assert!(candidate.diagnostics.is_none());
    assert_eq!(candidate.source_action_index(), None);
    harness.set_mock_sender_start_qpc_for_test(due);

    assert_eq!(
        harness.dispatch_candidate_for_test(candidate, false),
        DispatchOutcome::Dispatched
    );

    let packets = packets.lock().expect("mock packet capture");
    assert_eq!(packets.len(), 1);
    assert_eq!(packets[0].0, PhysicalPacket::new(1, 0));
    assert_eq!(packets[0].1.attempts, 1);
    drop(packets);
    assert_eq!(harness.resources.scheduler.active_mask(), 0);
    assert_eq!(harness.resources.backend.active_mask, 0);
    assert_eq!(harness.resources.backend.in_flight_mask, 0);
    assert_eq!(harness.local_metrics.precision_packet_attempts, 1);
    assert_eq!(harness.local_metrics.authored_lateness_samples, 0);
    assert!(harness.local_metrics.timing_arithmetic_anomalies > 0);
}

#[test]
fn strict_observer_rejects_unrepresentable_nominal_attribution_before_transport() {
    let (mut harness, intent, _) = due_up_with_unrepresentable_nominal_target();
    let packets = harness.configure_mock_packet_sender_for_test(&[0]);

    let error = harness
        .prepare_candidate_from_intent_for_test(intent, true)
        .expect_err("strict observer attribution remains fail-closed");
    assert!(
        error.contains("strict observer Send attribution failed"),
        "{error}"
    );
    assert!(packets.lock().expect("mock packet capture").is_empty());
}
