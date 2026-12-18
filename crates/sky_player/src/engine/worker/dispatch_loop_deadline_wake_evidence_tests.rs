//! Contradictory `Deadline` wake evidence from the waiter.
//!
//! A deadline wake must carry the authoritative observed QPC and it must not
//! precede the target the waiter was armed for. Missing or early wake QPC is a
//! clock failure: the worker records exactly one clock failure and exits
//! without dispatching the decision that produced the wait.

use super::replan_timing::{timing_chord, timing_harness_without_focus};
use super::support::QpcTicks;
use crate::engine::test_support::PacketCapture;
use sky_dispatch_win32::wait::{WaitOutcome, WaitResult};

fn installed_deadline_result(
    target_qpc: QpcTicks,
    wake_qpc: Option<QpcTicks>,
) -> crate::engine::worker::wait::TestWaiterResultGuard {
    crate::engine::worker::wait::install_waiter_result_for_test(
        target_qpc,
        WaitResult {
            outcome: WaitOutcome::Deadline,
            wake_qpc,
            spin_ticks: sky_dispatch_core::time::DurationTicks::ZERO,
            timer_return_qpc: wake_qpc,
            timer_arm_target_qpc: Some(target_qpc),
            timer_arm_qpc: None,
            timer_arm_generation: None,
            timer_return_generation: None,
        },
    )
}

fn future_deadline(harness: &super::support::ProductionDispatchTestHarness) -> QpcTicks {
    let now = harness.qpc_now_for_test().expect("QPC before wait");
    now.checked_add_duration(
        harness
            .qpc_duration_from_us_for_test(50_000)
            .expect("future deadline offset"),
    )
    .expect("future deadline")
}

fn assert_clock_failure_exit(
    harness: &mut super::support::ProductionDispatchTestHarness,
    packets: &PacketCapture,
    boundary: super::super::WaitBoundary,
) {
    assert!(
        matches!(boundary, super::super::WaitBoundary::Exit),
        "contradictory Deadline evidence must exit the wait boundary"
    );
    assert_eq!(
        harness.local_metrics.wait_clock_failures, 1,
        "the contradictory wake is recorded as exactly one clock failure"
    );
    assert_eq!(harness.local_metrics.wait_backend_failures, 0);
    assert_eq!(
        harness.runtime.terminal_error.as_deref(),
        Some("QPC failed during real-time wait")
    );
    assert_eq!(
        harness.local_metrics.wait_interrupted_count, 0,
        "a contradictory deadline is not an interrupt"
    );
    assert_eq!(
        harness.local_metrics.precision_packet_attempts, 0,
        "the exited decision never reached packet preparation"
    );
    assert!(
        packets.lock().expect("sender capture").is_empty(),
        "the exited decision never reached the sender"
    );
}

fn run_contradictory_deadline_case(wake_offset_ticks: Option<i64>) {
    let chords = [timing_chord(6720, 0)];
    let (mut harness, packets, _) = timing_harness_without_focus(&chords, &[0]);
    let target_qpc = future_deadline(&harness);
    let wake_qpc = match wake_offset_ticks {
        None => None,
        Some(offset) if offset < 0 => Some(QpcTicks::from_raw(
            target_qpc.as_u64() - offset.unsigned_abs(),
        )),
        Some(offset) => Some(QpcTicks::from_raw(target_qpc.as_u64() + offset as u64)),
    };
    let _waiter_override = installed_deadline_result(target_qpc, wake_qpc);

    let boundary = super::super::wait_for_next_boundary(super::super::WaitBoundaryInput {
        deadline: super::super::WaitDeadline {
            physical_target_qpc: target_qpc,
            spin_threshold_ticks: harness.timing.effective_spin_threshold_ticks,
            qpc_clock: harness.resources.clock,
        },
        signals: super::super::WaitSignals {
            waiter: &harness.resources.waiter,
            interrupt: &harness.interrupt,
        },
        mutable: super::super::WaitMutable {
            local_metrics: &mut harness.local_metrics,
            terminal_error: &mut harness.runtime.terminal_error,
        },
    });

    assert_clock_failure_exit(&mut harness, &packets, boundary);
}

#[test]
fn deadline_without_an_observed_wake_qpc_exits_as_a_clock_failure() {
    run_contradictory_deadline_case(None);
}

#[test]
fn deadline_wake_before_the_armed_target_exits_as_a_clock_failure() {
    run_contradictory_deadline_case(Some(-1));
}

#[test]
fn deadline_wake_at_the_armed_target_is_authoritative_due_evidence() {
    let chords = [timing_chord(6721, 0)];
    let (mut harness, _packets, _) = timing_harness_without_focus(&chords, &[0]);
    let target_qpc = future_deadline(&harness);
    let _waiter_override = installed_deadline_result(target_qpc, Some(target_qpc));

    let boundary = super::super::wait_for_next_boundary(super::super::WaitBoundaryInput {
        deadline: super::super::WaitDeadline {
            physical_target_qpc: target_qpc,
            spin_threshold_ticks: harness.timing.effective_spin_threshold_ticks,
            qpc_clock: harness.resources.clock,
        },
        signals: super::super::WaitSignals {
            waiter: &harness.resources.waiter,
            interrupt: &harness.interrupt,
        },
        mutable: super::super::WaitMutable {
            local_metrics: &mut harness.local_metrics,
            terminal_error: &mut harness.runtime.terminal_error,
        },
    });

    match boundary {
        super::super::WaitBoundary::Due {
            target_qpc: due_target,
            dispatch_qpc,
            ..
        } => {
            assert_eq!(due_target, target_qpc);
            assert_eq!(
                dispatch_qpc, target_qpc,
                "an on-time deadline wake keeps the observed QPC"
            );
        }
        _ => panic!("an on-time deadline wake must stay a Due boundary"),
    }
    assert_eq!(harness.local_metrics.wait_clock_failures, 0);
    assert!(harness.runtime.terminal_error.is_none());
}
