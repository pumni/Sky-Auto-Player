use super::*;
use crate::model::OnsetChordInput;
use crate::plan::build_onset_plan;
use crate::time::QpcTicks;

fn build_executor(
    chords: &[(u32, u64, &[u16])],
    allowed: &[u16],
    hold_us: u64,
) -> DispatchExecutor {
    let inputs: Vec<OnsetChordInput> = chords
        .iter()
        .map(|&(idx, us, scans)| OnsetChordInput {
            source_action_index: idx,
            scheduled_us: us,
            scan_codes: scans.iter().copied().collect(),
        })
        .collect();
    let plan = build_onset_plan(&inputs, allowed, hold_us).expect("valid onset plan");
    let qpc_1mhz = std::num::NonZeroU64::new(1_000_000).expect("1 MHz");
    let prepared = PreparedDispatchSchedule::prepare(&plan, qpc_1mhz, 0).expect("prepared");
    DispatchExecutor::from_prepared_schedule(prepared)
}

#[test]
fn absolute_qpc_no_early_down_and_completion_anchored_release() {
    let mut exec = build_executor(&[(0, 1_000, &[0x15])], &[0x15], 16_667);
    let epoch = QpcTicks::from_raw(5_000_000);

    // Before first onset: Wait until epoch + 1_000 (no early send, D3).
    assert_eq!(
        exec.evaluate_at(QpcTicks::from_raw(5_000_999), epoch)
            .unwrap(),
        DispatchDecision::Wait {
            deadline_qpc: QpcTicks::from_raw(5_001_000),
        }
    );

    // At onset: Down eligible.
    let decision = exec
        .evaluate_at(QpcTicks::from_raw(5_001_000), epoch)
        .unwrap();
    let DispatchDecision::Send(intent) = decision else {
        panic!("expected Down send, got {decision:?}");
    };
    assert_eq!(intent.up_mask(), 0);
    let chord = intent.down_chord().expect("Down chord");
    let timing_window = exec
        .capture_send_diagnostics(intent, epoch)
        .expect("Down diagnostics")
        .send
        .timing_window;
    assert_eq!(chord.key_mask, 1);
    assert_eq!(
        timing_window.authored_target_qpc,
        QpcTicks::from_raw(5_001_000)
    );
    assert_eq!(
        timing_window.down_not_before_qpc,
        Some(QpcTicks::from_raw(5_001_000))
    );

    // Late Down completion at epoch + 1_500 -> release floor = epoch + 1_500 + 16_667 = 5_018_167.
    exec.on_send_completed_at(0, 1, QpcTicks::from_raw(5_001_500))
        .unwrap();
    assert_eq!(exec.active_mask(), 1);
    assert_eq!(
        exec.slot_release_not_before_qpc(0),
        Some(QpcTicks::from_raw(5_018_167))
    );

    // At diagnostic nominal Up (epoch + 17_667 = 5_017_667): still Wait until 5_018_167!
    assert_eq!(
        exec.evaluate_at(QpcTicks::from_raw(5_017_667), epoch)
            .unwrap(),
        DispatchDecision::Wait {
            deadline_qpc: QpcTicks::from_raw(5_018_167),
        }
    );

    // At 5_018_167: Up is eligible and marks hold_floor_mask bit 0.
    let up_decision = exec
        .evaluate_at(QpcTicks::from_raw(5_018_167), epoch)
        .unwrap();
    let DispatchDecision::Send(intent) = up_decision else {
        panic!("expected Up send, got {up_decision:?}");
    };
    assert_eq!(intent.up_mask(), 1);
    assert!(intent.down_chord().is_none());
    let timing_window = exec
        .capture_send_diagnostics(intent, epoch)
        .expect("Up diagnostics")
        .send
        .timing_window;
    assert_eq!(
        timing_window.musical_up_not_before_qpc,
        Some(QpcTicks::from_raw(5_018_167))
    );
    assert_eq!(timing_window.hold_floor_mask, 1);

    exec.on_send_completed_at(1, 0, QpcTicks::from_raw(5_018_170))
        .unwrap();
    assert_eq!(exec.active_mask(), 0);
    assert_eq!(
        exec.evaluate_at(QpcTicks::from_raw(5_018_170), epoch)
            .unwrap(),
        DispatchDecision::Finished
    );
}

#[test]
fn blocked_same_key_repeat_waits_for_blocking_release_without_spinning() {
    let h = 16_667u64;
    let mut exec = build_executor(&[(0, 0, &[0x15]), (1, h, &[0x15])], &[0x15], h);
    let epoch = QpcTicks::from_raw(10_000);

    // First Down completes late at epoch + 2_000 -> release floor = epoch + 2_000 + h.
    exec.on_send_completed_at(0, 1, QpcTicks::from_raw(12_000))
        .unwrap();

    // At epoch + h (second chord's authored onset): slot 0 is still active until 12_000 + h.
    // Executor MUST NOT return Wait(epoch + h) (which would spin); it must return Wait(12_000 + h)!
    let at_authored = QpcTicks::from_raw(10_000 + h);
    assert_eq!(
        exec.evaluate_at(at_authored, epoch).unwrap(),
        DispatchDecision::Wait {
            deadline_qpc: QpcTicks::from_raw(12_000 + h),
        }
    );

    // At 12_000 + h: Up only (no Up+Down of same slot in one packet, D5).
    let up_only = exec
        .evaluate_at(QpcTicks::from_raw(12_000 + h), epoch)
        .unwrap();
    assert!(matches!(up_only, DispatchDecision::Send(intent)
        if intent.up_mask() == 1 && intent.down_chord().is_none()));

    // After Up commits, re-Down is immediately eligible with no G!
    exec.on_send_completed_at(1, 0, QpcTicks::from_raw(12_000 + h + 5))
        .unwrap();
    let re_down = exec
        .evaluate_at(QpcTicks::from_raw(12_000 + h + 5), epoch)
        .unwrap();
    assert!(matches!(
        re_down,
        DispatchDecision::Send(intent)
            if intent.up_mask() == 0
                && intent.down_chord().is_some_and(|chord| chord.chord_index == 1 && chord.key_mask == 1)
    ));
}

#[test]
fn disjoint_due_up_and_next_down_combine_in_one_packet() {
    let h = 16_667u64;
    let mut exec = build_executor(&[(0, 0, &[0x15]), (1, h, &[0x16])], &[0x15, 0x16], h);
    let epoch = QpcTicks::from_raw(1_000);

    // Key 0 completes on time at epoch -> release floor = epoch + h.
    exec.on_send_completed_at(0, 1, epoch).unwrap();

    // At epoch + h: Up(slot 0) and Down(slot 1) are disjoint and both due -> combined!
    let decision = exec
        .evaluate_at(QpcTicks::from_raw(1_000 + h), epoch)
        .unwrap();
    assert!(matches!(
        decision,
        DispatchDecision::Send(intent)
            if intent.up_mask() == 1
                && intent.down_chord().is_some_and(|chord| chord.chord_index == 1 && chord.key_mask == 2)
    ));
}

#[test]
fn blocked_cursor_waits_for_earliest_independent_up_and_keeps_chords_ordered() {
    let mut exec = build_executor(
        &[
            (0, 0, &[0x17]),
            (1, 100, &[0x15]),
            (2, 200, &[0x16]),
            (3, 430, &[0x15, 0x16]),
            (4, 440, &[0x18]),
        ],
        &[0x15, 0x16, 0x17, 0x18],
        100,
    );
    let epoch = QpcTicks::ZERO;

    // Slot 2 is unrelated and releases at 450. Slots 0 and 1 block the
    // current A+B chord and release later at 470 and 500.
    exec.on_send_completed_at(0, 0b0100, QpcTicks::from_raw(350))
        .expect("complete unrelated C Down");
    exec.on_send_completed_at(0, 0b0001, QpcTicks::from_raw(370))
        .expect("complete A Down");
    exec.on_send_completed_at(0, 0b0010, QpcTicks::from_raw(400))
        .expect("complete B Down");
    assert_eq!(exec.chord_cursor(), 3);
    assert_eq!(exec.active_mask(), 0b0111);

    // The blocked A+B onset (430) is in the future, but it is not a wake
    // candidate. The earliest independent Up at 450 is the next wake.
    assert_eq!(
        exec.evaluate_at(QpcTicks::from_raw(400), epoch)
            .expect("evaluate blocked future chord"),
        DispatchDecision::Wait {
            deadline_qpc: QpcTicks::from_raw(450),
        }
    );

    let DispatchDecision::Send(unrelated_up) = exec
        .evaluate_at(QpcTicks::from_raw(450), epoch)
        .expect("evaluate due unrelated Up")
    else {
        panic!("due independent Up must send while the current chord is blocked");
    };
    assert_eq!(unrelated_up.up_mask(), 0b0100);
    assert_eq!(
        unrelated_up.up_not_before_qpc(),
        Some(QpcTicks::from_raw(450))
    );
    assert_eq!(unrelated_up.down_chord(), None);
    assert_eq!(unrelated_up.down_authored_qpc(), None);
    assert_eq!(
        unrelated_up.packet_not_before_qpc(),
        QpcTicks::from_raw(450)
    );
    let unrelated_capture = exec
        .capture_send_diagnostics(unrelated_up, epoch)
        .expect("checked source identity for unrelated Up");
    assert_eq!(
        unrelated_capture
            .send
            .up_summary
            .map(|summary| summary.first_source_action_index),
        Some(0)
    );
    assert_eq!(unrelated_capture.up_slot_timings[0].slot, 2);
    exec.on_send_completed_at(0b0100, 0, QpcTicks::from_raw(451))
        .expect("commit unrelated C Up");

    // The A+B onset is now past. The later D chord is also due, but cursor
    // order prevents skipping A+B. Wake for A at 470, not B at 500.
    assert_eq!(
        exec.evaluate_at(QpcTicks::from_raw(451), epoch)
            .expect("evaluate blocked past chord"),
        DispatchDecision::Wait {
            deadline_qpc: QpcTicks::from_raw(470),
        }
    );

    let DispatchDecision::Send(a_up) = exec
        .evaluate_at(QpcTicks::from_raw(470), epoch)
        .expect("evaluate earlier blocking Up")
    else {
        panic!("earlier blocking Up must be eligible independently");
    };
    assert_eq!(a_up.up_mask(), 0b0001);
    assert_eq!(a_up.up_not_before_qpc(), Some(QpcTicks::from_raw(470)));
    assert_eq!(a_up.down_chord(), None);
    assert_eq!(a_up.down_authored_qpc(), None);
    assert_eq!(a_up.packet_not_before_qpc(), QpcTicks::from_raw(470));
    assert_eq!(
        exec.capture_send_diagnostics(a_up, epoch)
            .expect("checked source identity for A Up")
            .send
            .up_summary
            .map(|summary| summary.first_source_action_index),
        Some(1)
    );
    exec.on_send_completed_at(0b0001, 0, QpcTicks::from_raw(471))
        .expect("commit A Up");
    assert_eq!(
        exec.evaluate_at(QpcTicks::from_raw(471), epoch)
            .expect("wait for last blocking Up"),
        DispatchDecision::Wait {
            deadline_qpc: QpcTicks::from_raw(500),
        }
    );

    let DispatchDecision::Send(b_up) = exec
        .evaluate_at(QpcTicks::from_raw(500), epoch)
        .expect("evaluate final blocking Up")
    else {
        panic!("last blocking Up must be eligible");
    };
    assert_eq!(b_up.up_mask(), 0b0010);
    assert_eq!(b_up.up_not_before_qpc(), Some(QpcTicks::from_raw(500)));
    assert_eq!(b_up.down_chord(), None);
    assert_eq!(b_up.down_authored_qpc(), None);
    assert_eq!(b_up.packet_not_before_qpc(), QpcTicks::from_raw(500));
    assert_eq!(
        exec.capture_send_diagnostics(b_up, epoch)
            .expect("checked source identity for B Up")
            .send
            .up_summary
            .map(|summary| summary.first_source_action_index),
        Some(2)
    );
    exec.on_send_completed_at(0b0010, 0, QpcTicks::from_raw(501))
        .expect("commit B Up");
    assert_eq!(exec.active_mask(), 0);
    assert_eq!(exec.accounting().released, 3);
    assert_eq!(exec.chord_cursor(), 3);

    let DispatchDecision::Send(ab_down) = exec
        .evaluate_at(QpcTicks::from_raw(501), epoch)
        .expect("fresh evaluation after overlapping Ups commit")
    else {
        panic!("the current A+B chord should now be eligible");
    };
    assert_eq!(ab_down.up_mask(), 0);
    assert_eq!(ab_down.up_not_before_qpc(), None);
    assert_eq!(
        ab_down.down_chord().map(|chord| (
            chord.chord_index,
            chord.source_action_index,
            chord.key_mask
        )),
        Some((3, 3, 3))
    );
    assert_eq!(ab_down.down_authored_qpc(), Some(QpcTicks::from_raw(430)));
    assert_eq!(ab_down.packet_not_before_qpc(), QpcTicks::from_raw(430));
    exec.on_send_completed_at(0, 0b0011, QpcTicks::from_raw(502))
        .expect("commit intact A+B chord");
    assert_eq!(exec.chord_cursor(), 4);

    let DispatchDecision::Send(d_down) = exec
        .evaluate_at(QpcTicks::from_raw(502), epoch)
        .expect("evaluate following D chord")
    else {
        panic!("the later D chord should follow A+B in cursor order");
    };
    assert_eq!(d_down.up_mask(), 0);
    assert_eq!(
        d_down.down_chord().map(|chord| (
            chord.chord_index,
            chord.source_action_index,
            chord.key_mask
        )),
        Some((4, 4, 8))
    );
    exec.check_invariants().expect("scheduler invariants");
}

#[test]
fn earliest_wake_compares_idle_down_with_independent_future_up() {
    let h = 100u64;
    let epoch = QpcTicks::ZERO;
    let mut down_first = build_executor(&[(0, 0, &[0x17]), (1, 450, &[0x15])], &[0x15, 0x17], h);
    let DispatchDecision::Send(first_down) = down_first
        .evaluate_at(QpcTicks::from_raw(400), epoch)
        .expect("select first Down before completion")
    else {
        panic!("first Down should be due at QPC 400");
    };
    assert_eq!(first_down.up_mask(), 0);
    assert_eq!(
        first_down.down_chord().map(|chord| (
            chord.chord_index,
            chord.source_action_index,
            chord.key_mask
        )),
        Some((0, 0, 0b10))
    );
    assert_eq!(first_down.down_authored_qpc(), Some(QpcTicks::ZERO));
    assert_eq!(first_down.up_not_before_qpc(), None);
    down_first
        .on_send_completed_at(0, 0b10, QpcTicks::from_raw(400))
        .expect("complete first Down at QPC 400");
    assert_eq!(
        down_first.slot_release_not_before_qpc(1),
        Some(QpcTicks::from_raw(500))
    );
    assert_eq!(
        down_first
            .evaluate_at(QpcTicks::from_raw(400), epoch)
            .expect("idle Down at 450 is earlier than Up at 500"),
        DispatchDecision::Wait {
            deadline_qpc: QpcTicks::from_raw(450),
        }
    );
    let DispatchDecision::Send(down) = down_first
        .evaluate_at(QpcTicks::from_raw(450), epoch)
        .expect("send authored Down before unrelated Up")
    else {
        panic!("authored idle Down should be eligible first");
    };
    assert_eq!(down.up_mask(), 0);
    assert_eq!(down.up_not_before_qpc(), None);
    assert_eq!(
        down.down_chord().map(|chord| (
            chord.chord_index,
            chord.source_action_index,
            chord.key_mask
        )),
        Some((1, 1, 0b01))
    );
    assert_eq!(down.down_authored_qpc(), Some(QpcTicks::from_raw(450)));
    assert_eq!(down.packet_not_before_qpc(), QpcTicks::from_raw(450));

    let mut up_first = build_executor(&[(0, 0, &[0x17]), (1, 600, &[0x15])], &[0x15, 0x17], h);
    let DispatchDecision::Send(first_down) = up_first
        .evaluate_at(QpcTicks::from_raw(400), epoch)
        .expect("select first Down before completion")
    else {
        panic!("first Down should be due at QPC 400");
    };
    assert_eq!(first_down.up_mask(), 0);
    assert_eq!(
        first_down.down_chord().map(|chord| (
            chord.chord_index,
            chord.source_action_index,
            chord.key_mask
        )),
        Some((0, 0, 0b10))
    );
    assert_eq!(first_down.down_authored_qpc(), Some(QpcTicks::ZERO));
    assert_eq!(first_down.up_not_before_qpc(), None);
    up_first
        .on_send_completed_at(0, 0b10, QpcTicks::from_raw(400))
        .expect("complete first Down at QPC 400");
    assert_eq!(
        up_first.slot_release_not_before_qpc(1),
        Some(QpcTicks::from_raw(500))
    );
    assert_eq!(
        up_first
            .evaluate_at(QpcTicks::from_raw(400), epoch)
            .expect("independent Up at 500 is earlier than idle Down at 600"),
        DispatchDecision::Wait {
            deadline_qpc: QpcTicks::from_raw(500),
        }
    );
    let DispatchDecision::Send(up) = up_first
        .evaluate_at(QpcTicks::from_raw(500), epoch)
        .expect("send due Up before future Down")
    else {
        panic!("earliest independent Up should be eligible first");
    };
    assert_eq!(up.up_mask(), 0b10);
    assert_eq!(up.up_not_before_qpc(), Some(QpcTicks::from_raw(500)));
    assert_eq!(up.down_chord(), None);
    assert_eq!(up.down_authored_qpc(), None);
    assert_eq!(up.packet_not_before_qpc(), QpcTicks::from_raw(500));
}
#[test]
fn arithmetic_overflow_fails_closed_before_mutation() {
    let mut exec = build_executor(&[(0, 100, &[0x15])], &[0x15], 16_667);
    assert!(
        exec.evaluate_at(QpcTicks::from_raw(u64::MAX), QpcTicks::from_raw(u64::MAX))
            .is_err()
    );

    let err = exec
        .on_send_completed_at(0, 1, QpcTicks::from_raw(u64::MAX - 10))
        .unwrap_err();
    assert!(err.contains("overflow"));
    // State must remain unmutated on error.
    assert_eq!(exec.chord_cursor(), 0);
    assert_eq!(exec.active_mask(), 0);
    assert_eq!(exec.accounting().activated, 0);
}

#[test]
fn blocked_authored_overflow_is_checked_even_when_up_is_due() {
    let mut exec = build_executor(&[(0, 0, &[0x15]), (1, 200, &[0x15])], &[0x15], 100);
    exec.on_send_completed_at(0, 1, QpcTicks::ZERO)
        .expect("activate blocking slot");
    assert_eq!(exec.active_mask(), 1);
    assert_eq!(
        exec.slot_release_not_before_qpc(0),
        Some(QpcTicks::from_raw(100))
    );
    assert_eq!(exec.chord_cursor(), 1);
    let before = exec.accounting();

    let result = exec.evaluate_at(QpcTicks::from_raw(100), QpcTicks::from_raw(u64::MAX - 100));
    assert!(
        result.is_err(),
        "blocked authored QPC overflow must remain an error"
    );
    assert_eq!(exec.active_mask(), 1);
    assert_eq!(exec.chord_cursor(), 1);
    assert_eq!(exec.accounting(), before);
}

#[test]
fn schedule_end_qpc_overflow_is_checked_after_physical_work_finishes() {
    let mut exec = build_executor(&[(0, 0, &[0x15])], &[0x15], 100);
    exec.on_send_completed_at(0, 1, QpcTicks::ZERO)
        .expect("commit final Down");
    exec.on_send_completed_at(1, 0, QpcTicks::from_raw(100))
        .expect("commit final Up");
    assert_eq!(exec.active_mask(), 0);
    assert_eq!(exec.chord_cursor(), 1);

    assert!(
        exec.evaluate_at(
            QpcTicks::from_raw(u64::MAX),
            QpcTicks::from_raw(u64::MAX - 50),
        )
        .is_err()
    );
    assert_eq!(exec.active_mask(), 0);
    assert_eq!(exec.chord_cursor(), 1);
}
