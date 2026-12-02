use super::*;
use crate::event::OwnedEvent;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ScriptedWaitAction {
    /// Advance the virtual monotonic clock by `advance_ms` (or the requested
    /// timeout if `None`) and return `Ok(signalled)`.
    Wake {
        advance_ms: Option<u64>,
        signalled: bool,
    },
    /// Advance the virtual monotonic clock by `advance_ms` and return
    /// `Err(win32_error)` to simulate a WaitForSingleObject failure.
    Error { advance_ms: u64, win32_error: u32 },
}

struct WaitHookEffect {
    call_index: usize,
    target: Arc<AtomicBool>,
    value: bool,
}

struct DeterministicBackoffState {
    now_ns: u64,
    clock_fault_after_reads: Option<usize>,
    clock_reads: usize,
    scripted_waits: VecDeque<ScriptedWaitAction>,
    wait_calls_ms: Vec<u64>,
    fallback_sleeps_ms: Vec<u64>,
    wait_effects: Vec<WaitHookEffect>,
}

pub(super) struct DeterministicBackoff {
    state: Mutex<DeterministicBackoffState>,
}

impl DeterministicBackoff {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(DeterministicBackoffState {
                now_ns: 0,
                clock_fault_after_reads: None,
                clock_reads: 0,
                scripted_waits: VecDeque::new(),
                wait_calls_ms: Vec::new(),
                fallback_sleeps_ms: Vec::new(),
                wait_effects: Vec::new(),
            }),
        })
    }

    pub(super) fn push_action(&self, action: ScriptedWaitAction) {
        self.state.lock().unwrap().scripted_waits.push_back(action);
    }

    pub(super) fn set_clock_fault_after_reads(&self, reads: usize) {
        self.state.lock().unwrap().clock_fault_after_reads = Some(reads);
    }

    pub(super) fn set_bool_on_wait(&self, call_index: usize, target: Arc<AtomicBool>, value: bool) {
        self.state
            .lock()
            .unwrap()
            .wait_effects
            .push(WaitHookEffect {
                call_index,
                target,
                value,
            });
    }

    pub(super) fn now_ms(&self) -> u64 {
        self.state.lock().unwrap().now_ns / 1_000_000
    }

    pub(super) fn wait_calls_ms(&self) -> Vec<u64> {
        self.state.lock().unwrap().wait_calls_ms.clone()
    }

    pub(super) fn fallback_sleeps_ms(&self) -> Vec<u64> {
        self.state.lock().unwrap().fallback_sleeps_ms.clone()
    }
}

impl CleanupBackoffSeam for DeterministicBackoff {
    fn monotonic_now_ns(&self) -> Option<u64> {
        let mut guard = self.state.lock().unwrap();
        let read_idx = guard.clock_reads;
        guard.clock_reads += 1;
        if let Some(limit) = guard.clock_fault_after_reads
            && read_idx >= limit
        {
            return None;
        }
        Some(guard.now_ns)
    }

    fn wait_timeout(&self, timeout: Duration) -> Result<bool, u32> {
        let mut guard = self.state.lock().unwrap();
        let call_index = guard.wait_calls_ms.len();
        guard.wait_calls_ms.push(timeout.as_millis() as u64);
        let action = guard
            .scripted_waits
            .pop_front()
            .unwrap_or(ScriptedWaitAction::Wake {
                advance_ms: None,
                signalled: false,
            });
        let result = match action {
            ScriptedWaitAction::Wake {
                advance_ms,
                signalled,
            } => {
                let delta_ns = match advance_ms {
                    Some(ms) => ms.saturating_mul(1_000_000),
                    None => timeout.as_nanos() as u64,
                };
                guard.now_ns = guard.now_ns.saturating_add(delta_ns);
                Ok(signalled)
            }
            ScriptedWaitAction::Error {
                advance_ms,
                win32_error,
            } => {
                guard.now_ns = guard
                    .now_ns
                    .saturating_add(advance_ms.saturating_mul(1_000_000));
                Err(win32_error)
            }
        };
        for effect in &guard.wait_effects {
            if effect.call_index == call_index {
                effect.target.store(effect.value, Ordering::Release);
            }
        }
        result
    }

    fn fallback_sleep(&self, duration: Duration) {
        let mut guard = self.state.lock().unwrap();
        guard.fallback_sleeps_ms.push(duration.as_millis() as u64);
        guard.now_ns = guard.now_ns.saturating_add(duration.as_nanos() as u64);
    }
}

pub(super) fn test_interrupt() -> OwnedEvent {
    OwnedEvent::new_auto_reset().expect("test cleanup interrupt event")
}

fn zero_progress_send(requested: u8, win32_error: u32) -> PlatformSendResult {
    PlatformSendResult {
        requested,
        inserted: 0,
        started_ticks: QpcTicks::ZERO,
        completed_ticks: Some(QpcTicks::ZERO),
        win32_error,
        timing_error: None,
    }
}

fn full_send(requested: u8) -> PlatformSendResult {
    PlatformSendResult {
        requested,
        inserted: requested,
        started_ticks: QpcTicks::ZERO,
        completed_ticks: Some(QpcTicks::ZERO),
        win32_error: 0,
        timing_error: None,
    }
}

fn make_owned_backend(target: isize, active_mask: u16) -> TrackedKeyState {
    let mut backend = TrackedKeyState::new();
    backend.active_mask = active_mask;
    if active_mask != 0 {
        backend.set_release_owner_proof_for_test(
            active_mask,
            ReleaseOwnerProof::new(target, 1, None, None).expect("test owner proof"),
        );
    }
    backend
}

// W1-01: Empty journal returns immediately with zero waits and zero control/send/probe calls.
#[test]
fn zero_obligation_returns_immediately_without_waiting_or_sampling() {
    const TARGET: isize = 500;
    let backoff = DeterministicBackoff::new();
    let mut backend = TrackedKeyState::new();
    backend.set_cleanup_backoff_seam(backoff.clone());
    let control_calls = Arc::new(AtomicUsize::new(0));
    let control_calls_ref = Arc::clone(&control_calls);

    let outcome = backend.release_tracked_with_attempt_admission_and_drain_control(
        TARGET,
        &test_interrupt(),
        |_, _| panic!("admission must not run for empty journal"),
        || {
            control_calls_ref.fetch_add(1, Ordering::AcqRel);
            Ok(CleanupDrainDecision::default())
        },
    );

    assert!(outcome.release_outcome.released_successfully);
    assert_eq!(outcome.release_outcome.attempts, 0);
    assert_eq!(outcome.probe_verdict, TerminalProbeVerdict::NotRequired);
    assert!(outcome.wait_error.is_none());
    assert_eq!(control_calls.load(Ordering::Acquire), 0);
    assert!(backoff.wait_calls_ms().is_empty());
    assert!(backoff.fallback_sleeps_ms().is_empty());
    assert_eq!(backoff.now_ms(), 0);
}

// W1-02: All four rounds without signal respect exact 0, 15, 65, 165 ms attempt timestamps.
#[test]
fn all_four_rounds_without_signal_respect_0_15_65_165_ms_deadlines() {
    const TARGET: isize = 501;
    let backoff = DeterministicBackoff::new();
    let attempt_times = Arc::new(Mutex::new(Vec::new()));
    let attempt_times_ref = Arc::clone(&attempt_times);
    let backoff_for_emitter = Arc::clone(&backoff);

    let mut backend = make_owned_backend(TARGET, 0x0001);
    backend.set_cleanup_backoff_seam(backoff.clone());
    backend.set_emitter(move |codes, key_up| {
        assert!(key_up);
        attempt_times_ref
            .lock()
            .unwrap()
            .push(backoff_for_emitter.now_ms());
        zero_progress_send(codes.len() as u8, 5)
    });

    let outcome = backend.release_tracked_with_attempt_admission_and_drain_control(
        TARGET,
        &test_interrupt(),
        |_, _| Ok(()),
        || Ok(CleanupDrainDecision::default()),
    );

    assert!(!outcome.release_outcome.released_successfully);
    assert_eq!(outcome.release_outcome.attempts, 4);
    assert_eq!(outcome.send_attempts.len(), 4);
    assert_eq!(backoff.wait_calls_ms(), vec![15, 50, 100]);
    assert!(backoff.fallback_sleeps_ms().is_empty());
    assert_eq!(*attempt_times.lock().unwrap(), vec![0, 15, 65, 165]);
    assert!(outcome.wait_error.is_none());
}

// W1-03 + W1-04: Signal at 1 ms into each delay revalidates early without early retry or deadline reset.
#[test]
fn signal_at_1ms_into_each_delay_revalidates_early_without_early_retry() {
    const TARGET: isize = 502;
    let backoff = DeterministicBackoff::new();
    // Round 1 (15ms): wake at +1ms, then timeout for remaining 14ms.
    backoff.push_action(ScriptedWaitAction::Wake {
        advance_ms: Some(1),
        signalled: true,
    });
    backoff.push_action(ScriptedWaitAction::Wake {
        advance_ms: None,
        signalled: false,
    });
    // Round 2 (50ms): wake at +1ms, then timeout for remaining 49ms.
    backoff.push_action(ScriptedWaitAction::Wake {
        advance_ms: Some(1),
        signalled: true,
    });
    backoff.push_action(ScriptedWaitAction::Wake {
        advance_ms: None,
        signalled: false,
    });
    // Round 3 (100ms): wake at +1ms, then timeout for remaining 99ms.
    backoff.push_action(ScriptedWaitAction::Wake {
        advance_ms: Some(1),
        signalled: true,
    });
    backoff.push_action(ScriptedWaitAction::Wake {
        advance_ms: None,
        signalled: false,
    });

    let attempt_times = Arc::new(Mutex::new(Vec::new()));
    let attempt_times_ref = Arc::clone(&attempt_times);
    let control_times = Arc::new(Mutex::new(Vec::new()));
    let control_times_ref = Arc::clone(&control_times);
    let backoff_for_emitter = Arc::clone(&backoff);
    let backoff_for_control = Arc::clone(&backoff);

    let mut backend = make_owned_backend(TARGET, 0x0001);
    backend.set_cleanup_backoff_seam(backoff.clone());
    backend.set_emitter(move |codes, _| {
        attempt_times_ref
            .lock()
            .unwrap()
            .push(backoff_for_emitter.now_ms());
        zero_progress_send(codes.len() as u8, 5)
    });

    let outcome = backend.release_tracked_with_attempt_admission_and_drain_control(
        TARGET,
        &test_interrupt(),
        |_, _| Ok(()),
        || {
            control_times_ref
                .lock()
                .unwrap()
                .push(backoff_for_control.now_ms());
            Ok(CleanupDrainDecision::default())
        },
    );

    assert_eq!(outcome.release_outcome.attempts, 4);
    assert_eq!(backoff.wait_calls_ms(), vec![15, 14, 50, 49, 100, 99]);
    assert_eq!(*attempt_times.lock().unwrap(), vec![0, 15, 65, 165]);
    let sampled = control_times.lock().unwrap();
    assert!(sampled.contains(&1), "revalidated at 1 ms into 15 ms delay");
    assert!(
        sampled.contains(&16),
        "revalidated at 1 ms into 50 ms delay"
    );
    assert!(
        sampled.contains(&66),
        "revalidated at 1 ms into 100 ms delay"
    );
}

// W1-03 + W1-04: Presignal (0 ms), repeated/coalesced signals, and signal flood keep fixed deadline.
#[test]
fn presignal_and_nonmaterial_signal_flood_keep_fixed_deadline_and_exact_round_count() {
    const TARGET: isize = 503;
    let backoff = DeterministicBackoff::new();
    // Round 1 (15ms): immediate presignal (0ms), then 14x 1ms signal flood, then 1ms timeout at deadline.
    backoff.push_action(ScriptedWaitAction::Wake {
        advance_ms: Some(0),
        signalled: true,
    });
    for _ in 0..14 {
        backoff.push_action(ScriptedWaitAction::Wake {
            advance_ms: Some(1),
            signalled: true,
        });
    }
    backoff.push_action(ScriptedWaitAction::Wake {
        advance_ms: Some(1),
        signalled: true,
    });

    let attempt_times = Arc::new(Mutex::new(Vec::new()));
    let attempt_times_ref = Arc::clone(&attempt_times);
    let backoff_for_emitter = Arc::clone(&backoff);

    let mut backend = make_owned_backend(TARGET, 0x0001);
    backend.set_cleanup_backoff_seam(backoff.clone());
    backend.set_emitter(move |codes, _| {
        let now = backoff_for_emitter.now_ms();
        let mut times = attempt_times_ref.lock().unwrap();
        times.push(now);
        if times.len() == 2 {
            full_send(codes.len() as u8)
        } else {
            zero_progress_send(codes.len() as u8, 5)
        }
    });
    backend.set_probe(|_, _| InstrumentPhysicalState::AllUp);

    let outcome = backend.release_tracked_with_attempt_admission_and_drain_control(
        TARGET,
        &test_interrupt(),
        |_, _| Ok(()),
        || Ok(CleanupDrainDecision::default()),
    );

    assert!(outcome.release_outcome.released_successfully);
    assert_eq!(outcome.release_outcome.attempts, 2);
    assert_eq!(*attempt_times.lock().unwrap(), vec![0, 15]);
    assert_eq!(
        backoff.wait_calls_ms(),
        vec![15, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1]
    );
}

// W1-05 + W1-09: Terminal request during backoff is sticky, upgrades drain without early retry,
// preserves cumulative budget across in-loop drain and finalizer, and enforces <=4 total / <=1 background.
#[test]
fn terminal_upgrade_during_backoff_is_sticky_and_preserves_cumulative_budget() {
    const TARGET: isize = 504;
    let backoff = DeterministicBackoff::new();
    // Round 1 (15ms): signal at +2ms upgrades to terminal, then remaining 13ms finishes at 15ms.
    backoff.push_action(ScriptedWaitAction::Wake {
        advance_ms: Some(2),
        signalled: true,
    });
    backoff.push_action(ScriptedWaitAction::Wake {
        advance_ms: None,
        signalled: false,
    });

    let stop_flag = Arc::new(AtomicBool::new(false));
    backoff.set_bool_on_wait(0, Arc::clone(&stop_flag), true);

    let resumable_calls = Arc::new(AtomicUsize::new(0));
    let terminal_calls = Arc::new(AtomicUsize::new(0));
    let attempt_times = Arc::new(Mutex::new(Vec::new()));
    let resumable_ref = Arc::clone(&resumable_calls);
    let terminal_ref = Arc::clone(&terminal_calls);
    let attempt_times_ref = Arc::clone(&attempt_times);
    let backoff_for_resumable = Arc::clone(&backoff);
    let backoff_for_terminal = Arc::clone(&backoff);

    let mut backend = make_owned_backend(TARGET, 0x0001);
    backend.set_cleanup_backoff_seam(backoff.clone());
    backend.set_emitter(move |codes, _| {
        resumable_ref.fetch_add(1, Ordering::AcqRel);
        attempt_times_ref
            .lock()
            .unwrap()
            .push(backoff_for_resumable.now_ms());
        zero_progress_send(codes.len() as u8, 5)
    });
    let attempt_times_ref2 = Arc::clone(&attempt_times);
    backend.set_terminal_up_emitter_for_test(move |packet| {
        terminal_ref.fetch_add(1, Ordering::AcqRel);
        attempt_times_ref2
            .lock()
            .unwrap()
            .push(backoff_for_terminal.now_ms());
        super::super::outcome::TerminalUpTransportResult {
            requested: packet.event_count(),
            inserted: 0,
            started_ticks: Some(QpcTicks::ZERO),
            completed_ticks: Some(QpcTicks::ZERO),
            win32_error: 5,
            timing_error: None,
        }
    });

    // Even if a synthetic drain_control flips terminal_requested back to false
    // after the first terminal observation, sticky terminal mode stays active.
    let terminal_seen_once = Arc::new(AtomicBool::new(false));
    let interrupt = test_interrupt();
    let outcome = backend.release_tracked_with_attempt_admission_and_drain_control(
        TARGET,
        &interrupt,
        |_, _| Ok(()),
        || {
            let requested = stop_flag.load(Ordering::Acquire)
                && !terminal_seen_once.swap(true, Ordering::AcqRel);
            Ok(CleanupDrainDecision {
                terminal_requested: requested,
                origin_foreground: true,
            })
        },
    );

    assert_eq!(resumable_calls.load(Ordering::Acquire), 1);
    assert_eq!(terminal_calls.load(Ordering::Acquire), 3);
    assert_eq!(outcome.release_outcome.attempts, 4);
    assert_eq!(backend.terminal_raw_up_invocations, 4);
    assert_eq!(backoff.wait_calls_ms(), vec![15, 13, 50, 100]);
    assert_eq!(*attempt_times.lock().unwrap(), vec![0, 15, 65, 165]);

    // Subsequent finalizer sees exhausted 4-call worker lifetime budget and sends 0 additional raw Ups.
    let finalizer = backend
        .release_terminal_tracked_scope_with_attempt_admission_and_drain_control(
            TARGET,
            &interrupt,
            |_, _| Ok(()),
            || {
                Ok(CleanupDrainDecision {
                    terminal_requested: true,
                    origin_foreground: true,
                })
            },
        );
    assert_eq!(finalizer.release_outcome.attempts, 0);
    assert_eq!(terminal_calls.load(Ordering::Acquire), 3);
    assert_eq!(finalizer.send_attempts.len(), 4);
}

// W1-06: Focus loss during backoff exits immediately with typed FocusWithheld and exact residual.
#[test]
fn focus_loss_during_backoff_exits_early_with_typed_focus_withheld() {
    const TARGET: isize = 505;
    let backoff = DeterministicBackoff::new();
    backoff.push_action(ScriptedWaitAction::Wake {
        advance_ms: Some(1),
        signalled: true,
    });

    let foreground = Arc::new(AtomicBool::new(true));
    backoff.set_bool_on_wait(0, Arc::clone(&foreground), false);

    let sends = Arc::new(AtomicUsize::new(0));
    let sends_ref = Arc::clone(&sends);
    let mut backend = make_owned_backend(TARGET, 0x0003);
    backend.set_cleanup_backoff_seam(backoff.clone());
    backend.set_emitter(move |codes, _| {
        sends_ref.fetch_add(1, Ordering::AcqRel);
        zero_progress_send(codes.len() as u8, 5)
    });

    let outcome = backend.release_tracked_with_attempt_admission_and_drain_control(
        TARGET,
        &test_interrupt(),
        |_, _| Ok(()),
        || {
            Ok(CleanupDrainDecision {
                terminal_requested: false,
                origin_foreground: foreground.load(Ordering::Acquire),
            })
        },
    );

    assert_eq!(sends.load(Ordering::Acquire), 1);
    assert_eq!(
        backoff.now_ms(),
        1,
        "exited immediately at 1 ms without waiting 14 ms"
    );
    assert_eq!(backoff.wait_calls_ms(), vec![15]);
    assert_eq!(outcome.needs_up_mask, 0x0003);
    assert_eq!(outcome.needs_probe_mask, 0);
    assert_eq!(
        outcome.focus_withheld,
        Some(CleanupFocusWithheld {
            stage: CleanupFocusWithheldStage::BeforeUp,
            foreground_restored_before_loss: true,
            probe_observation: None,
        })
    );
    assert!(outcome.wait_error.is_none());
}

// W1-07: Owner/target drift during backoff exits early without unauthorized send and preserves fault.
#[test]
fn owner_drift_during_backoff_exits_early_without_unauthorized_send() {
    const TARGET: isize = 506;
    let backoff = DeterministicBackoff::new();
    backoff.push_action(ScriptedWaitAction::Wake {
        advance_ms: Some(2),
        signalled: true,
    });

    let drifted = Arc::new(AtomicBool::new(false));
    backoff.set_bool_on_wait(0, Arc::clone(&drifted), true);

    let sends = Arc::new(AtomicUsize::new(0));
    let sends_ref = Arc::clone(&sends);
    let mut backend = make_owned_backend(TARGET, 0x0001);
    backend.set_cleanup_backoff_seam(backoff.clone());
    backend.set_emitter(move |codes, _| {
        sends_ref.fetch_add(1, Ordering::AcqRel);
        zero_progress_send(codes.len() as u8, 5)
    });

    let outcome = backend.release_tracked_with_attempt_admission_and_drain_control(
        TARGET,
        &test_interrupt(),
        |_, _| Ok(()),
        || {
            if drifted.load(Ordering::Acquire) {
                Err("owner process identity continuity broken".into())
            } else {
                Ok(CleanupDrainDecision::default())
            }
        },
    );

    assert_eq!(sends.load(Ordering::Acquire), 1);
    assert_eq!(backoff.now_ms(), 2);
    assert!(outcome.focus_withheld.is_none());
    assert_eq!(
        outcome.withheld_reason.as_deref(),
        Some("owner process identity continuity broken")
    );
    assert_eq!(backend.release_obligation_mask(), 0x0001);
}

// W1-08: Probe-only Held/Inconclusive retries wait and re-probe without ever resending Up.
#[test]
fn probe_only_held_and_inconclusive_backoff_never_resends_up() {
    const TARGET: isize = 507;
    let backoff = DeterministicBackoff::new();
    // Signal at +3ms during the first 15ms probe backoff must not cause an early probe.
    backoff.push_action(ScriptedWaitAction::Wake {
        advance_ms: Some(3),
        signalled: true,
    });
    backoff.push_action(ScriptedWaitAction::Wake {
        advance_ms: None,
        signalled: false,
    });

    let sends = Arc::new(AtomicUsize::new(0));
    let sends_ref = Arc::clone(&sends);
    let probe_times = Arc::new(Mutex::new(Vec::new()));
    let probe_times_ref = Arc::clone(&probe_times);
    let backoff_for_probe = Arc::clone(&backoff);

    let mut backend = make_owned_backend(TARGET, 0x0001);
    backend.set_cleanup_backoff_seam(backoff.clone());
    backend.set_emitter(move |codes, _| {
        sends_ref.fetch_add(1, Ordering::AcqRel);
        full_send(codes.len() as u8)
    });
    backend.set_probe(move |_, _| {
        let mut times = probe_times_ref.lock().unwrap();
        times.push(backoff_for_probe.now_ms());
        if times.len() <= 2 {
            InstrumentPhysicalState::Held(smallvec::smallvec![0x15])
        } else {
            InstrumentPhysicalState::Inconclusive
        }
    });

    let outcome = backend.release_tracked_with_attempt_admission_and_drain_control(
        TARGET,
        &test_interrupt(),
        |_, _| Ok(()),
        || Ok(CleanupDrainDecision::default()),
    );

    assert!(!outcome.release_outcome.released_successfully);
    assert_eq!(
        sends.load(Ordering::Acquire),
        1,
        "probe-only rounds never resend Up"
    );
    assert_eq!(*probe_times.lock().unwrap(), vec![0, 15, 65, 165]);
    assert_eq!(backoff.wait_calls_ms(), vec![15, 12, 50, 100]);
    assert_eq!(outcome.needs_up_mask, 0);
    assert_eq!(outcome.needs_probe_mask, 0x0001);
    assert_eq!(
        outcome.probe_verdict,
        TerminalProbeVerdict::Inconclusive(0x0001)
    );
}

// W1-10: Event wait failure uses ONE bounded remaining-delay fallback, allows bounded safety Up
// to reconcile, and NEVER erases the wait failure even on clean release.
#[test]
fn event_wait_failure_uses_single_bounded_fallback_and_preserves_error_on_clean_release() {
    const TARGET: isize = 508;
    let backoff = DeterministicBackoff::new();
    // Round 1 (15ms): event wait fails at +2ms with Win32 error 6 (ERROR_INVALID_HANDLE).
    backoff.push_action(ScriptedWaitAction::Error {
        advance_ms: 2,
        win32_error: 6,
    });

    let attempt_times = Arc::new(Mutex::new(Vec::new()));
    let attempt_times_ref = Arc::clone(&attempt_times);
    let backoff_for_emitter = Arc::clone(&backoff);

    let mut backend = make_owned_backend(TARGET, 0x0001);
    backend.set_cleanup_backoff_seam(backoff.clone());
    backend.set_emitter(move |codes, _| {
        let mut times = attempt_times_ref.lock().unwrap();
        times.push(backoff_for_emitter.now_ms());
        if times.len() == 1 {
            zero_progress_send(codes.len() as u8, 5)
        } else {
            full_send(codes.len() as u8)
        }
    });
    backend.set_probe(|_, _| InstrumentPhysicalState::AllUp);

    let outcome = backend.release_tracked_with_attempt_admission_and_drain_control(
        TARGET,
        &test_interrupt(),
        |_, _| Ok(()),
        || Ok(CleanupDrainDecision::default()),
    );

    assert!(
        outcome.release_outcome.released_successfully,
        "bounded safety Up still reconciles when authority permits"
    );
    assert_eq!(backend.release_obligation_mask(), 0);
    assert_eq!(backoff.wait_calls_ms(), vec![15]);
    assert_eq!(backoff.fallback_sleeps_ms(), vec![13]);
    assert_eq!(*attempt_times.lock().unwrap(), vec![0, 15]);
    assert_eq!(
        outcome.wait_error.as_deref(),
        Some("cleanup interrupt wait failed (Win32 error 6)"),
        "clean release must never erase the lifecycle wait failure"
    );
    assert_eq!(
        backend.terminal_raw_up_invocations, 2,
        "wait-failure promotion accounts prior and fallback calls against terminal budget"
    );
}

// W1-10: Wait failure refuses FocusWithheld and does NOT grant automatic background Up authority.
#[test]
fn wait_failure_refuses_focus_withheld_and_does_not_grant_background_authority() {
    const TARGET: isize = 509;
    let backoff = DeterministicBackoff::new();
    backoff.push_action(ScriptedWaitAction::Error {
        advance_ms: 1,
        win32_error: 6,
    });

    let foreground = Arc::new(AtomicBool::new(true));
    backoff.set_bool_on_wait(0, Arc::clone(&foreground), false);

    let sends = Arc::new(AtomicUsize::new(0));
    let sends_ref = Arc::clone(&sends);
    let mut backend = make_owned_backend(TARGET, 0x0001);
    backend.set_cleanup_backoff_seam(backoff.clone());
    backend.set_emitter(move |codes, _| {
        sends_ref.fetch_add(1, Ordering::AcqRel);
        zero_progress_send(codes.len() as u8, 5)
    });

    let outcome = backend.release_tracked_with_attempt_admission_and_drain_control(
        TARGET,
        &test_interrupt(),
        |_, _| Ok(()),
        || {
            Ok(CleanupDrainDecision {
                terminal_requested: false,
                origin_foreground: foreground.load(Ordering::Acquire),
            })
        },
    );

    assert_eq!(
        sends.load(Ordering::Acquire),
        1,
        "no automatic background Up"
    );
    assert!(
        outcome.focus_withheld.is_none(),
        "wait failure must refuse resumable FocusWithheld"
    );
    assert_eq!(
        outcome.wait_error.as_deref(),
        Some("cleanup interrupt wait failed (Win32 error 6)")
    );
    assert_eq!(outcome.needs_up_mask, 0x0001);
    assert!(
        backoff.fallback_sleeps_ms().is_empty(),
        "D12: must exit immediately without fallback sleep when focus is revoked at error"
    );
    assert_eq!(backoff.now_ms(), 1);
}

// W1-10: Monotonic clock failure falls back conservatively once per round and preserves fault.
#[test]
fn monotonic_clock_failure_uses_bounded_fallback_and_preserves_fault() {
    const TARGET: isize = 510;
    let backoff = DeterministicBackoff::new();
    backoff.set_clock_fault_after_reads(0);

    let sends = Arc::new(AtomicUsize::new(0));
    let sends_ref = Arc::clone(&sends);
    let mut backend = make_owned_backend(TARGET, 0x0001);
    backend.set_cleanup_backoff_seam(backoff.clone());
    backend.set_emitter(move |codes, _| {
        let idx = sends_ref.fetch_add(1, Ordering::AcqRel);
        if idx == 0 {
            zero_progress_send(codes.len() as u8, 5)
        } else {
            full_send(codes.len() as u8)
        }
    });
    backend.set_probe(|_, _| InstrumentPhysicalState::AllUp);

    let outcome = backend.release_tracked_with_attempt_admission_and_drain_control(
        TARGET,
        &test_interrupt(),
        |_, _| Ok(()),
        || Ok(CleanupDrainDecision::default()),
    );

    assert!(outcome.release_outcome.released_successfully);
    assert!(backoff.wait_calls_ms().is_empty());
    assert_eq!(backoff.fallback_sleeps_ms(), vec![15]);
    assert_eq!(
        outcome.wait_error.as_deref(),
        Some("cleanup backoff monotonic deadline unavailable")
    );
}

// W1-03 + W1-06 (real Windows OwnedEvent, no-send seam): Real OS event wake exits
// focus-lost backoff early without sending physical input.
#[test]
fn windows_real_event_wakes_cleanup_backoff_for_focus_loss_without_physical_send() {
    const TARGET: isize = 511;
    let interrupt = Arc::new(test_interrupt());
    let foreground = Arc::new(AtomicBool::new(true));
    let attempt_count = Arc::new(AtomicUsize::new(0));
    let attempt_count_for_emitter = Arc::clone(&attempt_count);
    let interrupt_for_thread = Arc::clone(&interrupt);
    let foreground_for_thread = Arc::clone(&foreground);
    let first_attempt_entered = Arc::new(OwnedEvent::new_auto_reset().expect("sync event"));
    let first_attempt_entered_for_emitter = Arc::clone(&first_attempt_entered);

    let mut backend = make_owned_backend(TARGET, 0x0001);
    backend.set_emitter(move |codes, _| {
        let idx = attempt_count_for_emitter.fetch_add(1, Ordering::AcqRel);
        if idx == 1 {
            // Trigger focus loss during the 50 ms second backoff round.
            first_attempt_entered_for_emitter.signal();
        }
        zero_progress_send(codes.len() as u8, 5)
    });

    let signaller = std::thread::spawn(move || {
        assert_eq!(
            first_attempt_entered.wait_timeout(Duration::from_secs(5)),
            Ok(true)
        );
        foreground_for_thread.store(false, Ordering::Release);
        assert!(interrupt_for_thread.signal());
    });

    let started = Instant::now();
    let outcome = backend.release_tracked_with_attempt_admission_and_drain_control(
        TARGET,
        &interrupt,
        |_, _| Ok(()),
        || {
            Ok(CleanupDrainDecision {
                terminal_requested: false,
                origin_foreground: foreground.load(Ordering::Acquire),
            })
        },
    );
    let elapsed = started.elapsed();
    signaller.join().expect("signaller thread joined");

    assert_eq!(attempt_count.load(Ordering::Acquire), 2);
    assert_eq!(
        outcome.focus_withheld,
        Some(CleanupFocusWithheld {
            stage: CleanupFocusWithheldStage::BeforeUp,
            foreground_restored_before_loss: true,
            probe_observation: None,
        })
    );
    assert!(outcome.wait_error.is_none());
    // Must not have slept through the remaining 50ms + 100ms rounds (no hard
    // quiet-CI wall-clock assertion, only a generous upper watchdog).
    assert!(
        elapsed < Duration::from_secs(2),
        "real event wake unexpectedly stalled: {elapsed:?}"
    );
}

// W1-03 (real Windows OwnedEvent, no-send seam): Pre-signalled event does not trigger
// an early retry before the 15 ms monotonic deadline.
#[test]
fn windows_real_event_presignal_does_not_authorize_early_retry() {
    const TARGET: isize = 512;
    let interrupt = test_interrupt();
    // Pre-signal before cleanup begins.
    assert!(interrupt.signal());

    let attempt_instants = Arc::new(Mutex::new(Vec::new()));
    let attempt_instants_ref = Arc::clone(&attempt_instants);
    let mut backend = make_owned_backend(TARGET, 0x0001);
    backend.set_emitter(move |codes, _| {
        let mut instants = attempt_instants_ref.lock().unwrap();
        instants.push(Instant::now());
        if instants.len() == 1 {
            zero_progress_send(codes.len() as u8, 5)
        } else {
            full_send(codes.len() as u8)
        }
    });
    backend.set_probe(|_, _| InstrumentPhysicalState::AllUp);

    let outcome = backend.release_tracked_with_attempt_admission_and_drain_control(
        TARGET,
        &interrupt,
        |_, _| Ok(()),
        || Ok(CleanupDrainDecision::default()),
    );

    assert!(outcome.release_outcome.released_successfully);
    let instants = attempt_instants.lock().unwrap();
    assert_eq!(instants.len(), 2);
    assert!(
        instants[1].saturating_duration_since(instants[0]) >= Duration::from_millis(14),
        "presignal must not authorize retry before 15 ms backoff deadline (elapsed={:?})",
        instants[1].saturating_duration_since(instants[0])
    );
}

// F1 / D11: A transient non-focus probe authority failure (both BeforeProbe and AfterProbe)
// followed by a healthy foreground-qualified AllUp probe reconciles the journal without
// resending Up, and MUST preserve the exact non-focus authority error in withheld_reason.
#[test]
fn transient_non_focus_probe_error_before_and_after_probe_survives_later_all_up() {
    for fail_after_probe in [false, true] {
        const TARGET: isize = 513;
        let backoff = DeterministicBackoff::new();
        let sends = Arc::new(AtomicUsize::new(0));
        let sends_ref = Arc::clone(&sends);
        let probes = Arc::new(AtomicUsize::new(0));
        let probes_ref = Arc::clone(&probes);

        let mut backend = make_owned_backend(TARGET, 0x0001);
        backend.set_cleanup_backoff_seam(backoff.clone());
        backend.set_emitter(move |codes, _| {
            sends_ref.fetch_add(1, Ordering::AcqRel);
            full_send(codes.len() as u8)
        });
        backend.set_probe(move |_, _| {
            probes_ref.fetch_add(1, Ordering::AcqRel);
            InstrumentPhysicalState::AllUp
        });

        let expected_error = if fail_after_probe {
            "transient owner query failed after probe"
        } else {
            "transient owner query failed before probe"
        };
        let fail_sample = if fail_after_probe { 3 } else { 2 };
        let mut drain_sample = 0usize;
        let outcome = backend.release_tracked_with_attempt_admission_and_drain_control(
            TARGET,
            &test_interrupt(),
            |_, _| Ok(()),
            || {
                let current = drain_sample;
                drain_sample += 1;
                if current == fail_sample {
                    Err(expected_error.into())
                } else {
                    Ok(CleanupDrainDecision::default())
                }
            },
        );

        assert!(
            outcome.release_outcome.released_successfully,
            "later qualified AllUp reconciles the tracked release (fail_after_probe={fail_after_probe})"
        );
        assert_eq!(backend.release_obligation_mask(), 0);
        assert_eq!(outcome.needs_up_mask, 0);
        assert_eq!(outcome.needs_probe_mask, 0);
        assert_eq!(outcome.probe_verdict, TerminalProbeVerdict::AllUp);
        assert_eq!(
            sends.load(Ordering::Acquire),
            1,
            "probe-only retry must never resend Up"
        );
        assert_eq!(
            probes.load(Ordering::Acquire),
            if fail_after_probe { 2 } else { 1 }
        );
        assert_eq!(
            outcome.withheld_reason.as_deref(),
            Some(expected_error),
            "D11: later qualified AllUp must NOT erase prior non-focus authority error"
        );
        assert!(outcome.focus_withheld.is_none());
    }
}

// F3 / D12: Eligible fallback sleeps remaining delay once, later rounds retain configured delays
// and preserve first wait error even across terminal upgrade.
#[test]
fn wait_failure_later_round_and_terminal_upgrade_preserve_first_fault_and_configured_delays() {
    const TARGET: isize = 514;
    let backoff = DeterministicBackoff::new();
    // Round 1 (15ms): event wait fails at +2ms.
    backoff.push_action(ScriptedWaitAction::Error {
        advance_ms: 2,
        win32_error: 6,
    });

    let terminal = Arc::new(AtomicBool::new(false));
    backoff.set_bool_on_wait(0, Arc::clone(&terminal), true);

    let attempt_times = Arc::new(Mutex::new(Vec::new()));
    let attempt_times_ref = Arc::clone(&attempt_times);
    let backoff_for_resumable = Arc::clone(&backoff);
    let backoff_for_terminal = Arc::clone(&backoff);

    let mut backend = make_owned_backend(TARGET, 0x0001);
    backend.set_cleanup_backoff_seam(backoff.clone());
    backend.set_emitter(move |codes, _| {
        attempt_times_ref
            .lock()
            .unwrap()
            .push(backoff_for_resumable.now_ms());
        zero_progress_send(codes.len() as u8, 5)
    });
    let attempt_times_ref2 = Arc::clone(&attempt_times);
    backend.set_terminal_up_emitter_for_test(move |packet| {
        let mut times = attempt_times_ref2.lock().unwrap();
        times.push(backoff_for_terminal.now_ms());
        let inserted = if times.len() >= 3 {
            packet.event_count()
        } else {
            0
        };
        super::super::outcome::TerminalUpTransportResult {
            requested: packet.event_count(),
            inserted,
            started_ticks: Some(QpcTicks::ZERO),
            completed_ticks: Some(QpcTicks::ZERO),
            win32_error: if inserted == 0 { 5 } else { 0 },
            timing_error: None,
        }
    });
    backend.set_probe(|_, _| InstrumentPhysicalState::AllUp);

    let outcome = backend.release_tracked_with_attempt_admission_and_drain_control(
        TARGET,
        &test_interrupt(),
        |_, _| Ok(()),
        || {
            Ok(CleanupDrainDecision {
                terminal_requested: terminal.load(Ordering::Acquire),
                origin_foreground: true,
            })
        },
    );

    assert!(outcome.release_outcome.released_successfully);
    assert_eq!(backoff.wait_calls_ms(), vec![15]);
    assert_eq!(backoff.fallback_sleeps_ms(), vec![13, 50]);
    assert_eq!(*attempt_times.lock().unwrap(), vec![0, 15, 65]);
    assert_eq!(
        outcome.wait_error.as_deref(),
        Some("cleanup interrupt wait failed (Win32 error 6)")
    );
    assert_eq!(backend.terminal_raw_up_invocations, 3);
}

// F4 (W1-10 unwind): Unwind at backoff or probe boundary preserves known prior send evidence,
// consumed retry budgets, and exact residual for subsequent terminal finalization.
#[test]
fn unwind_at_backoff_and_probe_preserves_prior_send_evidence_and_budget() {
    struct PanicOnWaitSeam;
    impl CleanupBackoffSeam for PanicOnWaitSeam {
        fn monotonic_now_ns(&self) -> Option<u64> {
            Some(0)
        }
        fn wait_timeout(&self, _timeout: Duration) -> Result<bool, u32> {
            panic!("injected backoff unwind")
        }
        fn fallback_sleep(&self, _duration: Duration) {}
    }

    // Subcase A: Unwind during Attempt 1 backoff after Attempt 0 returned ZeroProgress.
    {
        const TARGET: isize = 515;
        let sends = Arc::new(AtomicUsize::new(0));
        let sends_ref = Arc::clone(&sends);
        let mut backend = make_owned_backend(TARGET, 0x0001);
        backend.set_cleanup_backoff_seam(Arc::new(PanicOnWaitSeam));
        backend.set_emitter(move |codes, _| {
            sends_ref.fetch_add(1, Ordering::AcqRel);
            zero_progress_send(codes.len() as u8, 5)
        });
        let interrupt = test_interrupt();
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            backend.release_tracked_with_attempt_admission_and_drain_control(
                TARGET,
                &interrupt,
                |_, _| Ok(()),
                || Ok(CleanupDrainDecision::default()),
            )
        }));
        assert!(caught.is_err(), "injected backoff panic must unwind");
        assert_eq!(backend.terminal_raw_up_invocations, 1);
        assert_eq!(backend.cumulative_terminal_send_attempts.len(), 1);
        assert_eq!(backend.cumulative_terminal_send_attempts[0].raw_calls, 1);
        assert_eq!(backend.release_obligation_mask(), 0x0001);

        // Subsequent terminal finalization sees 1 consumed raw call and sends at most 3 more.
        let backoff2 = DeterministicBackoff::new();
        backend.set_cleanup_backoff_seam(backoff2);
        let finalizer = backend
            .release_terminal_tracked_scope_with_attempt_admission_and_drain_control(
                TARGET,
                &interrupt,
                |_, _| Ok(()),
                || {
                    Ok(CleanupDrainDecision {
                        terminal_requested: true,
                        origin_foreground: true,
                    })
                },
            );
        assert_eq!(finalizer.release_outcome.attempts, 3);
        assert_eq!(sends.load(Ordering::Acquire), 4);
        assert_eq!(finalizer.send_attempts.len(), 4);
        assert_eq!(backend.terminal_raw_up_invocations, 4);
    }

    // Subcase B: Unwind during probe after Attempt 0 completed Up transport.
    {
        const TARGET: isize = 516;
        let sends = Arc::new(AtomicUsize::new(0));
        let sends_ref = Arc::clone(&sends);
        let mut backend = make_owned_backend(TARGET, 0x0001);
        backend.set_emitter(move |codes, _| {
            sends_ref.fetch_add(1, Ordering::AcqRel);
            full_send(codes.len() as u8)
        });
        backend.set_probe(|_, _| panic!("injected probe unwind"));
        let interrupt = test_interrupt();
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            backend.release_tracked_with_attempt_admission_and_drain_control(
                TARGET,
                &interrupt,
                |_, _| Ok(()),
                || Ok(CleanupDrainDecision::default()),
            )
        }));
        assert!(caught.is_err(), "injected probe panic must unwind");
        assert_eq!(backend.needs_up_mask(), 0);
        assert_eq!(backend.needs_probe_mask, 0x0001);
        assert_eq!(backend.terminal_raw_up_invocations, 1);
        assert_eq!(backend.cumulative_terminal_send_attempts.len(), 1);

        // Subsequent terminal finalizer probes without resending Up and retains prior send evidence.
        backend.set_probe(|_, _| InstrumentPhysicalState::AllUp);
        let finalizer = backend
            .release_terminal_tracked_scope_with_attempt_admission_and_drain_control(
                TARGET,
                &interrupt,
                |_, _| Ok(()),
                || {
                    Ok(CleanupDrainDecision {
                        terminal_requested: true,
                        origin_foreground: true,
                    })
                },
            );
        assert!(finalizer.release_outcome.released_successfully);
        assert_eq!(
            sends.load(Ordering::Acquire),
            1,
            "no Up resend on probe-only residual"
        );
        assert_eq!(finalizer.send_attempts.len(), 1);
    }
}

/// Nonphysical event-wait versus standalone sleep-proxy measurement. It does
/// not execute a pre-WP1 reducer or binary and is not source-paired evidence.
/// Uses mock no-send transport only; never emits physical `SendInput`. Run via:
/// `cargo test --locked -p sky_dispatch_win32 --lib measure_no_send_cleanup_signal_to_revalidation_100_pairs -- --ignored --nocapture --test-threads=1`
#[test]
#[ignore = "on-demand nonphysical Windows event responsiveness measurement"]
fn measure_no_send_cleanup_signal_to_revalidation_100_pairs() {
    use crate::clock::QpcClock;
    use std::sync::atomic::AtomicU64;

    #[derive(Debug)]
    struct Round2ArmObserver {
        armed_tx: Mutex<Option<std::sync::mpsc::Sender<()>>>,
        after_results: Mutex<Vec<(usize, Result<bool, u32>)>>,
    }

    impl CleanupBackoffObserver for Round2ArmObserver {
        fn before_wait(&self, attempt_idx: usize, _remaining: Duration) {
            if attempt_idx == 2
                && let Some(tx) = self.armed_tx.lock().unwrap().take()
            {
                let _ = tx.send(());
            }
        }

        fn after_wait(&self, attempt_idx: usize, result: Result<bool, u32>, _gen: u64) {
            self.after_results
                .lock()
                .unwrap()
                .push((attempt_idx, result));
        }
    }

    const PAIRS: usize = 100;
    const TARGET: isize = 599;
    let qpc = QpcClock::initialize().expect("QPC clock");
    let mut candidate_us = Vec::with_capacity(PAIRS);
    let mut sleep_proxy_us = Vec::with_capacity(PAIRS);
    let mut raw_rows = Vec::with_capacity(PAIRS * 2);

    let run_candidate = |pair_idx: usize, order: &str| -> (u64, u64) {
        let interrupt = Arc::new(test_interrupt());
        let foreground = Arc::new(AtomicBool::new(true));
        let signal_ticks = Arc::new(AtomicU64::new(0));
        let revalidate_ticks = Arc::new(AtomicU64::new(0));
        let (armed_tx, armed_rx) = std::sync::mpsc::channel();
        let observer = Arc::new(Round2ArmObserver {
            armed_tx: Mutex::new(Some(armed_tx)),
            after_results: Mutex::new(Vec::new()),
        });

        let mut backend = make_owned_backend(TARGET, 0x0001);
        backend.set_cleanup_backoff_observer(observer.clone());
        backend.set_emitter(|codes, _| zero_progress_send(codes.len() as u8, 5));

        let interrupt_bg = Arc::clone(&interrupt);
        let fg_bg = Arc::clone(&foreground);
        let sig_bg = Arc::clone(&signal_ticks);
        let signaller = std::thread::spawn(move || {
            armed_rx
                .recv_timeout(Duration::from_secs(5))
                .expect("round 2 wait armed");
            // Signal ~5 ms into the 50 ms backoff so >= 30 ms remains.
            std::thread::sleep(Duration::from_millis(5));
            let t_sig = qpc.now().expect("signal qpc").as_u64();
            sig_bg.store(t_sig, Ordering::Release);
            fg_bg.store(false, Ordering::Release);
            assert!(interrupt_bg.signal());
        });

        let outcome = backend.release_tracked_with_attempt_admission_and_drain_control(
            TARGET,
            &interrupt,
            |_, _| Ok(()),
            || {
                let fg = foreground.load(Ordering::Acquire);
                if !fg && revalidate_ticks.load(Ordering::Acquire) == 0 {
                    revalidate_ticks.store(
                        qpc.now().expect("revalidate qpc").as_u64(),
                        Ordering::Release,
                    );
                }
                Ok(CleanupDrainDecision {
                    terminal_requested: false,
                    origin_foreground: fg,
                })
            },
        );
        signaller.join().expect("signaller joined");
        assert!(outcome.focus_withheld.is_some());
        let results = observer.after_results.lock().unwrap();
        assert!(
            results
                .iter()
                .any(|&(idx, res)| idx == 2 && res == Ok(true)),
            "pair {pair_idx} ({order}): round 2 must consume real OwnedEvent signal"
        );
        let t_sig = signal_ticks.load(Ordering::Acquire);
        let t_rev = revalidate_ticks.load(Ordering::Acquire);
        assert!(t_sig > 0 && t_rev >= t_sig);
        let delta_ticks = t_rev - t_sig;
        let latency_us = qpc
            .duration_to_us(sky_dispatch_core::time::DurationTicks::from_raw(
                delta_ticks,
            ))
            .expect("qpc duration");
        (delta_ticks, latency_us)
    };

    let run_sleep_proxy = || -> (u64, u64) {
        let (armed_tx, armed_rx) = std::sync::mpsc::channel();
        let signal_ticks = Arc::new(AtomicU64::new(0));
        let sig_bg = Arc::clone(&signal_ticks);
        let signaller = std::thread::spawn(move || {
            armed_rx
                .recv_timeout(Duration::from_secs(5))
                .expect("sleep armed");
            std::thread::sleep(Duration::from_millis(5));
            sig_bg.store(qpc.now().expect("signal qpc").as_u64(), Ordering::Release);
        });
        armed_tx.send(()).expect("arm sleep");
        // Standalone sleep proxy; this does not execute the pre-WP1 reducer.
        std::thread::sleep(Duration::from_millis(50));
        let t_rev = qpc.now().expect("revalidate qpc").as_u64();
        signaller.join().expect("signaller joined");
        let t_sig = signal_ticks.load(Ordering::Acquire);
        assert!(t_sig > 0 && t_rev >= t_sig);
        let delta_ticks = t_rev - t_sig;
        let latency_us = qpc
            .duration_to_us(sky_dispatch_core::time::DurationTicks::from_raw(
                delta_ticks,
            ))
            .expect("qpc duration");
        (delta_ticks, latency_us)
    };

    for pair in 0..PAIRS {
        if pair % 2 == 0 {
            let (ct, cu) = run_candidate(pair, "AB");
            let (bt, bu) = run_sleep_proxy();
            candidate_us.push(cu);
            sleep_proxy_us.push(bu);
            raw_rows.push(format!("{pair},AB,candidate,{ct},{cu}"));
            raw_rows.push(format!("{pair},AB,sleep_proxy,{bt},{bu}"));
        } else {
            let (bt, bu) = run_sleep_proxy();
            let (ct, cu) = run_candidate(pair, "BA");
            candidate_us.push(cu);
            sleep_proxy_us.push(bu);
            raw_rows.push(format!("{pair},BA,sleep_proxy,{bt},{bu}"));
            raw_rows.push(format!("{pair},BA,candidate,{ct},{cu}"));
        }
    }

    let stats = |values: &mut Vec<u64>| -> (u64, u64, u64, u64) {
        values.sort_unstable();
        let pct = |p: usize| -> u64 {
            let idx = (values.len() * p).div_ceil(100).saturating_sub(1);
            values[idx.min(values.len() - 1)]
        };
        (pct(50), pct(95), pct(99), *values.last().unwrap())
    };
    let (cp50, cp95, cp99, cmax) = stats(&mut candidate_us);
    let (bp50, bp95, bp99, bmax) = stats(&mut sleep_proxy_us);

    if let Ok(trace_path) = std::env::var("WP3_NO_SEND_TRACE_PATH") {
        let mut csv = String::from("pair,order,arm,delta_qpc_ticks,latency_us\n");
        for row in &raw_rows {
            csv.push_str(row);
            csv.push('\n');
        }
        std::fs::write(&trace_path, csv).expect("write no-send trace csv");
    }

    println!(
        "NO_SEND_EVENT_WAIT_VS_SLEEP_PROXY pairs={PAIRS} qpc_hz={} event_wait_us(p50={cp50},p95={cp95},p99={cp99},max={cmax}) sleep_proxy_us(p50={bp50},p95={bp95},p99={bp99},max={bmax})",
        qpc.frequency_hz().get()
    );
}
