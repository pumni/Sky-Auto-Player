use super::{
    PauseControl, ResumeDisposition, SYSTEM_POWER_PENDING_MASK, SYSTEM_POWER_RESUME_PENDING,
    SYSTEM_POWER_SUSPEND_PENDING, SharedProgressClock, SupervisorLeaseAdmission,
    SupervisorLeaseState, SystemPowerEndpoint, SystemPowerState,
};
use sky_dispatch_core::clock::{PauseReason, PlaybackClockState};
use sky_dispatch_core::time::{DurationTicks, QpcTicks};
use sky_dispatch_win32::clock::QpcClock;
use sky_dispatch_win32::event::OwnedEvent;
use std::num::NonZeroU64;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Barrier};

fn test_qpc_clock() -> QpcClock {
    QpcClock::from_frequency_hz(NonZeroU64::new(1_000_000).unwrap())
}

#[test]
fn focus_return_keeps_the_latched_pause_until_explicit_resume() {
    let pause = PauseControl::default();
    pause.observe_focus_loss().expect("focus loss generation");
    let focus_pause = pause.snapshot();
    assert!(focus_pause.focus);
    assert!(focus_pause.is_paused());
    assert!(!pause.resume_intent_matches(focus_pause));

    pause
        .request_resume(focus_pause.generation)
        .expect("explicit Resume request");
    assert!(pause.resume_intent_matches(focus_pause));
    assert_eq!(
        pause.resume_disposition(focus_pause.generation),
        ResumeDisposition::Pending
    );
    assert!(
        pause
            .try_commit_resume(focus_pause)
            .expect("resume generation")
    );
    assert!(!pause.snapshot().is_paused());
    assert_eq!(
        pause.resume_disposition(focus_pause.generation),
        ResumeDisposition::Committed
    );
}

#[test]
fn a_new_focus_edge_fences_an_older_resume_intent() {
    let pause = PauseControl::default();
    pause.observe_focus_loss().expect("first focus edge");
    let old_pause = pause.snapshot();
    pause
        .request_resume(old_pause.generation)
        .expect("explicit Resume request");

    pause.observe_focus_loss().expect("newer focus edge");
    let current_pause = pause.snapshot();
    assert!(current_pause.is_paused());
    assert!(current_pause.generation > old_pause.generation);
    assert!(!pause.resume_intent_matches(current_pause));
    assert_eq!(
        pause.resume_disposition(old_pause.generation),
        ResumeDisposition::Superseded
    );
    assert!(
        !pause
            .try_commit_resume(old_pause)
            .expect("stale commit check")
    );
    assert!(pause.snapshot().is_paused());
}

#[test]
fn delayed_worker_focus_sample_preserves_a_resume_requested_after_its_snapshot() {
    let pause = PauseControl::default();
    pause
        .request_manual_pause_for_generation(pause.snapshot().generation)
        .expect("manual pause");
    let worker_snapshot = pause.snapshot();
    pause
        .request_resume(worker_snapshot.generation)
        .expect("Resume arrives after worker sample");

    assert!(
        !pause
            .observe_focus_loss_for_snapshot(worker_snapshot)
            .expect("stale focus sample is conditional")
    );
    assert!(pause.resume_intent_matches(worker_snapshot));
    assert_eq!(pause.snapshot().generation, worker_snapshot.generation);
}

#[test]
fn repeated_background_sample_waits_but_confirmed_preflight_loss_supersedes() {
    let pause = PauseControl::default();
    pause.observe_focus_loss().expect("initial focus edge");
    let first = pause.snapshot();
    pause
        .request_resume(first.generation)
        .expect("explicit Resume request");

    assert!(
        !pause
            .observe_resume_focus_loss(first, false)
            .expect("same background observation is not a new edge")
    );
    assert!(pause.resume_intent_matches(first));
    assert_eq!(pause.snapshot().generation, first.generation);

    assert!(
        pause
            .observe_resume_focus_loss(first, true)
            .expect("foreground loss during preflight is a confirmed new edge")
    );
    let after_preflight = pause.snapshot();
    assert!(after_preflight.focus);
    assert!(after_preflight.generation > first.generation);
    assert_eq!(
        pause.resume_disposition(first.generation),
        ResumeDisposition::Superseded
    );

    pause
        .request_resume(after_preflight.generation)
        .expect("fresh Resume for new focus episode");
    assert!(
        !pause
            .observe_resume_focus_loss(after_preflight, false)
            .expect("repeated background sample preserves fresh Resume")
    );
    assert!(pause.resume_intent_matches(after_preflight));
}

#[test]
fn commit_ack_survives_a_new_focus_loss_before_active_publication() {
    let pause = PauseControl::default();
    pause.observe_focus_loss().expect("focus edge");
    let paused = pause.snapshot();
    pause
        .request_resume(paused.generation)
        .expect("explicit Resume request");
    assert!(pause.try_commit_resume(paused).expect("resume CAS"));
    pause.observe_focus_loss().expect("loss before shell poll");
    assert!(pause.snapshot().focus);
    assert_eq!(
        pause.resume_disposition(paused.generation),
        ResumeDisposition::Committed,
        "the shell can acknowledge the committed Resume even though Paused is republished"
    );
}

#[test]
fn manual_pause_revokes_a_pending_resume() {
    let pause = PauseControl::default();
    pause.observe_focus_loss().expect("focus edge");
    let first = pause.snapshot();
    pause
        .request_resume(first.generation)
        .expect("explicit Resume request");

    pause
        .request_manual_pause_for_generation(pause.snapshot().generation)
        .expect("manual pause generation");
    let latest = pause.snapshot();
    assert!(latest.manual && latest.focus);
    assert!(latest.generation > first.generation);
    assert!(!pause.resume_intent_matches(latest));
    assert_eq!(
        pause.resume_disposition(first.generation),
        ResumeDisposition::Canceled
    );
    assert!(!pause.try_commit_resume(first).expect("stale commit check"));
    assert!(
        pause.request_resume(first.generation).is_err(),
        "a delayed Resume cannot be rebound to a newer pause"
    );
}

#[test]
fn newer_resume_survives_a_delayed_old_resume_commit_after_manual_pause() {
    let pause = PauseControl::default();
    pause.observe_focus_loss().expect("focus edge");
    let old = pause.snapshot();
    pause.request_resume(old.generation).expect("old Resume");

    // This ordering used to be lost when the Pause path cleared a second
    // atomic after publishing its generation.
    pause
        .request_manual_pause_for_generation(pause.snapshot().generation)
        .expect("new manual Pause CAS");
    let latest = pause.snapshot();
    pause
        .request_resume(latest.generation)
        .expect("new Resume after manual Pause");
    assert!(!pause.try_commit_resume(old).expect("delayed old commit"));
    assert!(pause.resume_intent_matches(pause.snapshot()));
    assert_eq!(
        pause.resume_disposition(latest.generation),
        ResumeDisposition::Pending
    );
}

#[test]
fn focus_edge_racing_resume_commit_always_leaves_focus_loss_latched() {
    let pause = Arc::new(PauseControl::default());
    pause.observe_focus_loss().expect("focus edge");
    let snapshot = pause.snapshot();
    pause
        .request_resume(snapshot.generation)
        .expect("explicit Resume request");
    let barrier = Arc::new(Barrier::new(3));

    let resume_pause = Arc::clone(&pause);
    let resume_barrier = Arc::clone(&barrier);
    let resume = std::thread::spawn(move || {
        resume_barrier.wait();
        resume_pause
            .try_commit_resume(snapshot)
            .expect("resume CAS")
    });
    let focus_pause = Arc::clone(&pause);
    let focus_barrier = Arc::clone(&barrier);
    let focus_loss = std::thread::spawn(move || {
        focus_barrier.wait();
        focus_pause.observe_focus_loss().expect("racing focus edge")
    });
    barrier.wait();

    let _ = resume.join().expect("resume thread");
    focus_loss.join().expect("focus thread");
    assert!(pause.snapshot().focus);
    assert!(pause.snapshot().is_paused());
}

#[test]
fn progress_projection_advances_without_worker_publication() {
    let clock = PlaybackClockState::new(QpcTicks::from_raw(1_000));
    let shared = SharedProgressClock::default();
    shared.publish(&clock);
    let anchor = shared.load().expect("published playback anchor");
    let qpc_clock = test_qpc_clock();

    assert_eq!(
        anchor.elapsed_us(QpcTicks::from_raw(2_000), qpc_clock),
        1_000
    );
    assert_eq!(
        anchor.elapsed_us(QpcTicks::from_raw(3_000), qpc_clock),
        2_000
    );
}

#[test]
fn final_down_lease_proof_rechecks_a_cas_race_once_and_fails_closed() {
    let lease = SupervisorLeaseState::new(QpcTicks::from_raw(100));
    let now = QpcTicks::from_raw(200);
    let timeout = DurationTicks::from_raw(50);

    lease.force_down_proof_cas_failure_for_test(Some(QpcTicks::from_raw(175)), false);
    let refreshed = lease.prove_down_age(now, timeout);
    assert_eq!(refreshed.admission, SupervisorLeaseAdmission::Fresh);
    assert_eq!(refreshed.state_loads, 2);
    assert_eq!(refreshed.compare_exchanges, 1);
    assert!(!lease.is_expired());

    lease.reset(QpcTicks::from_raw(100));
    lease.force_down_proof_cas_failure_for_test(None, true);
    let expired = lease.prove_down_age(now, timeout);
    assert_eq!(expired.admission, SupervisorLeaseAdmission::Expired);
    assert_eq!(expired.state_loads, 2);
    assert_eq!(expired.compare_exchanges, 1);
    assert!(lease.is_expired());
}

#[test]
fn progress_projection_freezes_pause_and_excludes_pause_on_resume() {
    let mut clock = PlaybackClockState::new(QpcTicks::from_raw(1_000));
    let shared = SharedProgressClock::default();
    let qpc_clock = test_qpc_clock();

    clock
        .enter_pause(PauseReason::Manual, QpcTicks::from_raw(2_000))
        .unwrap();
    shared.publish(&clock);
    let paused_anchor = shared.load().expect("published pause anchor");
    assert!(paused_anchor.paused);
    assert_eq!(
        paused_anchor.elapsed_us(QpcTicks::from_raw(9_000), qpc_clock),
        1_000
    );

    clock.resume_pause(QpcTicks::from_raw(5_000)).unwrap();
    shared.publish(&clock);
    let resumed_anchor = shared.load().expect("published resume anchor");
    assert!(!resumed_anchor.paused);
    assert_eq!(
        resumed_anchor.elapsed_us(QpcTicks::from_raw(7_000), qpc_clock),
        3_000
    );
}

#[test]
fn progress_projection_clamps_before_future_epoch() {
    let clock = PlaybackClockState::new(QpcTicks::from_raw(2_000));
    let shared = SharedProgressClock::default();
    shared.publish(&clock);
    let anchor = shared.load().expect("published future anchor");

    assert_eq!(
        anchor.elapsed_us(QpcTicks::from_raw(1_000), test_qpc_clock()),
        0
    );
}

#[test]
fn terminal_progress_projection_stays_frozen() {
    let clock = PlaybackClockState::new(QpcTicks::from_raw(1_000));
    let shared = SharedProgressClock::default();
    shared.publish_terminal(&clock, QpcTicks::from_raw(3_000));
    let anchor = shared.load().expect("published terminal anchor");

    assert!(anchor.frozen);
    assert_eq!(
        anchor.elapsed_us(QpcTicks::from_raw(9_000), test_qpc_clock()),
        2_000
    );
}

#[test]
fn focus_pause_before_future_epoch_remains_clamped() {
    let mut clock = PlaybackClockState::new(QpcTicks::from_raw(1_000));
    clock
        .enter_pause(PauseReason::Focus, QpcTicks::from_raw(900))
        .unwrap();
    let shared = SharedProgressClock::default();
    shared.publish(&clock);
    let anchor = shared.load().expect("published focus anchor");

    assert_eq!(
        anchor.elapsed_us(QpcTicks::from_raw(2_000), test_qpc_clock()),
        0
    );
}

#[test]
fn power_notifications_are_idempotent_and_system_suspend_stays_terminal_after_resume() {
    let interrupt = OwnedEvent::new_auto_reset().expect("interrupt event");
    let power = SystemPowerState::default();

    assert!(power.notify(true, &interrupt));
    assert!(!power.notify(true, &interrupt));
    assert!(power.os_suspended());
    assert!(power.down_blocked());
    assert_eq!(power.take_pending(), SYSTEM_POWER_SUSPEND_PENDING);

    assert!(power.notify(false, &interrupt));
    assert!(!power.notify(false, &interrupt));
    assert!(!power.os_suspended());
    assert!(power.down_blocked());
    assert_eq!(power.take_pending(), SYSTEM_POWER_RESUME_PENDING);

    assert!(!power.complete_resume());
    assert!(power.down_blocked());
    assert!(power.system_suspend_terminal());
    let (_, _, suspends, resumes, duplicates) = power.snapshot();
    assert_eq!((suspends, resumes, duplicates), (1, 1, 2));

    assert!(power.notify(true, &interrupt));
    assert!(!power.complete_resume());
    assert!(power.down_blocked());
}

#[test]
fn pending_power_fast_path_returns_without_consume_when_clear() {
    let power = SystemPowerState::default();

    assert_eq!(power.take_pending(), 0);
    assert_eq!(power.take_pending(), 0);
}

#[test]
fn notify_cas_exhaustion_latches_system_suspend_for_the_session() {
    let interrupt = OwnedEvent::new_auto_reset().expect("interrupt event");
    let power = SystemPowerState::default();

    power.force_notify_cas_failures_for_test(true);
    assert!(!power.notify_at(true, Some(QpcTicks::from_raw(40_000)), &interrupt));
    assert!(power.os_suspended());
    assert!(power.down_blocked());
    assert_eq!(
        power.state.load(Ordering::Acquire) & SYSTEM_POWER_PENDING_MASK,
        SYSTEM_POWER_SUSPEND_PENDING
    );
    assert_eq!(
        power.suspend_boundary_qpc(),
        Some(QpcTicks::from_raw(40_000))
    );
    assert_eq!(interrupt.signal_generation(), 1);
    let (_, _, suspends, resumes, duplicates) = power.snapshot();
    assert_eq!((suspends, resumes, duplicates), (0, 0, 0));

    power.force_notify_cas_failures_for_test(false);
    assert!(power.notify_at(false, None, &interrupt));
    assert!(!power.os_suspended());
    assert!(power.down_blocked());
    assert_eq!(
        power.state.load(Ordering::Acquire) & SYSTEM_POWER_PENDING_MASK,
        SYSTEM_POWER_SUSPEND_PENDING | SYSTEM_POWER_RESUME_PENDING
    );
    assert!(!power.complete_resume());
    assert_eq!(
        power.take_pending(),
        SYSTEM_POWER_SUSPEND_PENDING | SYSTEM_POWER_RESUME_PENDING
    );
    assert!(!power.complete_resume());
    assert!(power.down_blocked());
    assert_eq!(interrupt.signal_generation(), 2);
}

#[test]
fn pending_power_source_loads_before_conditional_consume() {
    let source = include_str!("shared.rs");
    let method = source
        .split("pub(super) fn take_pending")
        .nth(1)
        .expect("pending power method")
        .split("pub(super) fn down_blocked")
        .next()
        .expect("pending power method body");
    assert!(method.find("load(Ordering::Acquire)").unwrap() < method.find("fetch_and(").unwrap());
    assert!(method.contains("return 0"));
}

#[test]
fn suspend_boundary_is_captured_before_worker_wakes_and_survives_resume_notification() {
    let endpoint = SystemPowerEndpoint::new().expect("power endpoint");
    endpoint.reset_for_new_session().expect("new power epoch");
    let suspend_qpc = QpcTicks::from_raw(10_000);
    assert!(endpoint.notify_system_power(true, Some(suspend_qpc)));
    // The worker has not run yet. A resume callback may arrive while it is
    // asleep; the original suspend boundary must remain available.
    assert!(endpoint.notify_system_power(false, None));
    assert_eq!(endpoint.state().suspend_boundary_qpc(), Some(suspend_qpc));
    assert!(endpoint.state().system_suspend_terminal());
    assert!(endpoint.state().down_blocked());
}

#[test]
fn suspend_then_resume_before_worker_observation_does_not_restore_startup_or_down_gate() {
    let endpoint = SystemPowerEndpoint::new().expect("power endpoint");
    endpoint.reset_for_new_session().expect("new power epoch");
    let suspend_qpc = QpcTicks::from_raw(2_000);
    assert!(endpoint.notify_system_power(true, Some(suspend_qpc)));
    assert!(endpoint.notify_system_power(false, None));
    let state = endpoint.state();
    assert!(state.system_suspend_terminal());
    assert!(state.down_blocked());
    assert!(!state.os_suspended());
    assert_eq!(
        state.startup_snapshot().abort_reason,
        super::StartupAbortReason::SystemSuspend
    );
    assert!(!state.complete_resume());
    assert!(state.down_blocked());
}

#[test]
fn suspend_racing_armed_publication_has_one_atomic_winner() {
    let endpoint = SystemPowerEndpoint::new().expect("power endpoint");
    endpoint.reset_for_new_session().expect("new power epoch");
    let state = endpoint.state();
    assert!(state.begin_preparing());
    assert!(state.publish_ready());
    assert!(state.begin_arming());

    let gate = Arc::new(Barrier::new(2));
    let callback_state = Arc::clone(&state);
    let callback_gate = Arc::clone(&gate);
    let interrupt = endpoint.interrupt();
    let callback = std::thread::spawn(move || {
        callback_gate.wait();
        callback_state.notify_at(true, Some(QpcTicks::from_raw(70_000)), &interrupt)
    });

    gate.wait();
    let armed_publication_won = state.publish_armed();
    assert!(callback.join().expect("suspend callback completes"));

    let snapshot = state.startup_snapshot();
    assert!(snapshot.system_suspend_terminal);
    assert!(state.down_blocked());
    if armed_publication_won {
        assert!(snapshot.armed_published);
        assert_eq!(snapshot.phase, super::StartupPhase::Armed);
    } else {
        assert!(!snapshot.armed_published);
        assert_ne!(snapshot.phase, super::StartupPhase::Armed);
    }
    assert!(
        !state.publish_armed(),
        "resume cannot reopen Armed after the session suspend latch"
    );
    assert!(state.notify_at(false, None, &endpoint.interrupt()));
    assert!(state.down_blocked());
    assert!(state.startup_snapshot().system_suspend_terminal);
}

#[test]
fn suspend_latches_before_callback_qpc_sampling_and_blocks_armed_commit() {
    let endpoint = SystemPowerEndpoint::new().expect("power endpoint");
    endpoint.reset_for_new_session().expect("new power epoch");
    let state = endpoint.state();
    assert!(state.begin_preparing());
    assert!(state.publish_ready());
    assert!(state.begin_arming());

    let sample_entered = Arc::new(Barrier::new(2));
    let release_sample = Arc::new(Barrier::new(2));
    let callback_state = Arc::clone(&state);
    let callback_interrupt = endpoint.interrupt();
    let callback_sample_entered = Arc::clone(&sample_entered);
    let callback_release_sample = Arc::clone(&release_sample);
    let callback = std::thread::spawn(move || {
        callback_state.notify_with_qpc(true, &callback_interrupt, || {
            callback_sample_entered.wait();
            callback_release_sample.wait();
            Some(QpcTicks::from_raw(80_000))
        })
    });

    sample_entered.wait();
    assert!(state.system_suspend_terminal());
    assert!(state.down_blocked());
    assert!(
        !state.publish_armed(),
        "the callback's QPC sample must not defer the suspend decision"
    );
    release_sample.wait();
    assert!(callback.join().expect("suspend callback completes"));
    assert_eq!(
        state.startup_snapshot().abort_reason,
        super::StartupAbortReason::SystemSuspend
    );
}

#[test]
fn stale_resume_callback_cannot_clear_new_session_suspend() {
    use std::sync::Arc;

    let state = Arc::new(SystemPowerState::default());
    let old_interrupt = Arc::new(OwnedEvent::new_auto_reset().expect("old session interrupt"));
    let new_interrupt = OwnedEvent::new_auto_reset().expect("new session interrupt");
    assert!(state.notify_at(true, Some(QpcTicks::from_raw(10_000)), &old_interrupt));

    state.pause_after_epoch_capture_for_test();
    let callback_state = Arc::clone(&state);
    let callback_interrupt = Arc::clone(&old_interrupt);
    let old_resume =
        std::thread::spawn(move || callback_state.notify_at(false, None, &callback_interrupt));

    // The callback captured the old epoch but has not acquired mutation
    // authority. Reset can close and drain without waiting for it; a new
    // suspend then proves that releasing the stale callback is harmless.
    while !state.test_pause(true).reached.load(Ordering::Acquire) {
        std::thread::yield_now();
    }
    state.deactivate(&old_interrupt);
    state
        .reset_for_new_session(&new_interrupt)
        .expect("open next power epoch");
    assert!(state.notify_at(true, Some(QpcTicks::from_raw(20_000)), &new_interrupt));
    let current_signal_generation = new_interrupt.signal_generation();
    state
        .test_pause(true)
        .released
        .store(true, Ordering::Release);
    assert!(!old_resume.join().expect("old resume callback is fenced"));

    let os_suspended_after_stale_resume = state.os_suspended();
    let pending = state.state.load(Ordering::Acquire) & SYSTEM_POWER_PENDING_MASK;
    let resume_completed = state.complete_resume();
    let down_blocked_after_resume = state.down_blocked();
    let (_, _, suspends, resumes, duplicates) = state.snapshot();
    assert!(
        os_suspended_after_stale_resume
            && pending == SYSTEM_POWER_SUSPEND_PENDING
            && !resume_completed
            && down_blocked_after_resume
            && (suspends, resumes, duplicates) == (1, 0, 0)
            && state.suspend_boundary_qpc() == Some(QpcTicks::from_raw(20_000))
            && new_interrupt.signal_generation() == current_signal_generation,
        "old-session resume altered new-session suspend: os_suspended={os_suspended_after_stale_resume}, pending={pending:#04x}, resume_completed={resume_completed}, down_blocked={down_blocked_after_resume}, counts={:?}",
        (suspends, resumes, duplicates)
    );
}

#[test]
fn reset_waits_for_callback_that_already_acquired_epoch_authority() {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    let state = Arc::new(SystemPowerState::default());
    let interrupt = Arc::new(OwnedEvent::new_auto_reset().expect("power interrupt"));
    state.pause_after_lease_for_test();

    let callback_state = Arc::clone(&state);
    let callback_interrupt = Arc::clone(&interrupt);
    let callback = std::thread::spawn(move || {
        callback_state.notify_at(true, Some(QpcTicks::from_raw(30_000)), &callback_interrupt)
    });
    while !state.test_pause(false).reached.load(Ordering::Acquire) {
        std::thread::yield_now();
    }

    let reset_started = Arc::new(AtomicBool::new(false));
    let reset_finished = Arc::new(AtomicBool::new(false));
    let reset_state = Arc::clone(&state);
    let reset_interrupt = Arc::clone(&interrupt);
    let started = Arc::clone(&reset_started);
    let finished = Arc::clone(&reset_finished);
    let reset = std::thread::spawn(move || {
        started.store(true, Ordering::Release);
        reset_state
            .reset_for_new_session(&reset_interrupt)
            .expect("new epoch after rundown");
        finished.store(true, Ordering::Release);
    });
    while !reset_started.load(Ordering::Acquire)
        || state.callback_epoch.load(Ordering::SeqCst) & 1 == 0
    {
        std::thread::yield_now();
    }
    assert!(!reset_finished.load(Ordering::Acquire));
    state
        .test_pause(false)
        .released
        .store(true, Ordering::Release);
    assert!(callback.join().expect("old callback completes"));
    reset.join().expect("reset completes after rundown");

    assert!(reset_finished.load(Ordering::Acquire));
    assert_eq!(state.snapshot(), (false, false, 0, 0, 0));
    assert_eq!(state.suspend_boundary_qpc(), None);
    assert!(!interrupt.try_take(), "old callback event was drained");
    assert_eq!(interrupt.signal_generation(), 1);
}

#[test]
fn stale_suspend_cannot_publish_boundary_counters_or_signal_after_reset() {
    use std::sync::Arc;

    let state = Arc::new(SystemPowerState::default());
    let old_interrupt = Arc::new(OwnedEvent::new_auto_reset().expect("old interrupt"));
    let new_interrupt = OwnedEvent::new_auto_reset().expect("new interrupt");
    state.pause_after_epoch_capture_for_test();

    let callback_state = Arc::clone(&state);
    let callback_interrupt = Arc::clone(&old_interrupt);
    let stale_suspend = std::thread::spawn(move || {
        callback_state.notify_at(true, Some(QpcTicks::from_raw(40_000)), &callback_interrupt)
    });
    while !state.test_pause(true).reached.load(Ordering::Acquire) {
        std::thread::yield_now();
    }

    state
        .reset_for_new_session(&new_interrupt)
        .expect("open new epoch while stale callback is pre-lease");
    state
        .test_pause(true)
        .released
        .store(true, Ordering::Release);
    assert!(!stale_suspend.join().expect("stale suspend is fenced"));

    assert_eq!(state.snapshot(), (false, false, 0, 0, 0));
    assert_eq!(state.suspend_boundary_qpc(), None);
    assert_eq!(new_interrupt.signal_generation(), 0);
    assert!(!new_interrupt.try_take());
}

#[test]
fn callback_epoch_exhaustion_stays_closed_without_wrapping() {
    let state = SystemPowerState::default();
    let interrupt = OwnedEvent::new_auto_reset().expect("power interrupt");
    state.callback_epoch.store(u64::MAX - 1, Ordering::SeqCst);

    let error = state
        .reset_for_new_session(&interrupt)
        .expect_err("epoch exhaustion must fail closed");
    assert!(error.contains("epoch exhausted"));
    assert_eq!(state.callback_epoch.load(Ordering::SeqCst), u64::MAX);
    assert!(!state.notify_at(true, Some(QpcTicks::from_raw(1)), &interrupt));
    assert_eq!(state.snapshot(), (false, false, 0, 0, 0));
}
