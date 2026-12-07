use super::support::*;
use super::*;

struct StartupCheckpointReleaseGuard(Arc<StartupOrderingHook>);

impl Drop for StartupCheckpointReleaseGuard {
    fn drop(&mut self) {
        self.0.release_startup_checkpoint();
    }
}

#[cfg(feature = "real-input-acceptance")]
#[test]
fn native_acceptance_start_evidence_tracks_worker_armed_publication() {
    let hook = Arc::new(StartupOrderingHook::default());
    hook.arm_startup_checkpoint(StartupCheckpoint::ArmedPublished, 1);
    let mut options = test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    );
    options.startup_ordering_hook = Some(Arc::clone(&hook));
    let session = NativeDispatchSession::new(options).expect("acceptance observation session");

    assert_eq!(
        session
            .native_acceptance_lifecycle_evidence()
            .playback_armed_qpc_ticks,
        None,
        "pre-arm caller time is not a playback admission timestamp"
    );
    session.arm(0).expect("session arm request");
    assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(5)));
    let armed_ticks = session
        .native_acceptance_lifecycle_evidence()
        .playback_armed_qpc_ticks
        .expect("worker QPC recorded after successful Armed publication");
    assert!(armed_ticks > 0);

    session.quit().expect("quit at Armed barrier");
    hook.release_startup_checkpoint();
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    let terminal_evidence = session.native_acceptance_lifecycle_evidence();
    assert_eq!(
        terminal_evidence.playback_armed_qpc_ticks,
        Some(armed_ticks)
    );
    assert_eq!(terminal_evidence.raw_up_syscall_count, Some(0));
}

#[cfg(feature = "test-support")]
#[test]
fn playback_cpu_baselines_precede_epoch_qpc_without_rebasing_observer_metrics() {
    let hook = Arc::new(StartupOrderingHook::default());
    hook.arm_startup_checkpoint(StartupCheckpoint::ArmedPublished, 1);
    let send_calls = Arc::new(AtomicU64::new(0));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    let mut options = test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.startup_ordering_hook = Some(Arc::clone(&hook));
    let session = NativeDispatchSession::new(options).expect("CPU ordering session");

    session.arm(0).expect("worker arm");
    assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(5)));
    let trace = hook.cpu_baseline_trace_for_test();
    let (startup_order, startup_thread, startup_process) = trace.startup.expect("startup pair");
    let (observer_order, observer_thread, observer_process) =
        trace.observer.expect("observer startup pair");
    let (playback_order, _, _) = trace.playback.expect("playback pair");
    let epoch_qpc_order = trace
        .epoch_qpc_sample_completed
        .expect("selected playback epoch QPC sample");

    assert!(startup_order < observer_order);
    assert!(observer_order < playback_order);
    assert!(playback_order < epoch_qpc_order);
    assert_eq!(
        (observer_thread, observer_process),
        (startup_thread, startup_process),
        "observer metrics retain their pre-Ready CPU attribution pair"
    );
    assert_eq!(send_calls.load(Ordering::Acquire), 0);

    session.quit().expect("quit before dispatch");
    hook.release_startup_checkpoint();
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    assert_eq!(send_calls.load(Ordering::Acquire), 0);
}

#[cfg(feature = "test-support")]
#[test]
fn worker_final_gate_rechecks_retained_process_identity_before_down() {
    struct ForegroundOverrideReset;

    impl Drop for ForegroundOverrideReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
        }
    }

    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundOverrideReset;
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(123));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(77)));

    for (identity_status, expected_status, expected_attempts) in [
        (
            sky_dispatch_win32::focus::WindowIdentityContinuity::Continuous,
            EnginePollStatus::Finished,
            2,
        ),
        (
            sky_dispatch_win32::focus::WindowIdentityContinuity::ProcessTerminated,
            EnginePollStatus::Error,
            0,
        ),
    ] {
        let schedule = sky_dispatch_core::plan::build_onset_plan(
            &[OnsetChordInput {
                source_action_index: 10,
                scheduled_us: 0,
                scan_codes: smallvec::smallvec![0x15],
            }],
            &[0x15],
            40_000,
        )
        .expect("valid identity-gated schedule");
        let send_call_count = Arc::new(AtomicU64::new(0));
        let mut fault_script = FaultInjectionScript::none();
        fault_script.send_call_count = Some(Arc::clone(&send_call_count));
        let mut options = test_session_options(
            schedule,
            1,
            BackendConfig::Mock {
                latency_base_us: 0,
                latency_per_key_us: 0,
                fault_script,
            },
        );
        options.focus.require_focus = true;
        let session = NativeDispatchSession::new(options).expect("test session admission");
        session.bind_initial_target_for_test(123);
        session
            .bind_window_identity_authority_for_test(
                sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(123, 77),
                77,
            )
            .expect("bind target owner proof");
        session.arm(0).expect("session arm");
        assert!(session.set_window_process_identity_status_for_test(identity_status));
        assert!(
            session
                .join(Duration::from_secs(5))
                .expect("bounded worker join")
        );
        let snapshot = session.snapshot();
        assert_eq!(snapshot.status, expected_status.as_str());
        assert_eq!(snapshot.precision_packet_attempts, expected_attempts);
        assert_eq!(send_call_count.load(Ordering::Acquire), expected_attempts);
        if identity_status == sky_dispatch_win32::focus::WindowIdentityContinuity::ProcessTerminated
        {
            assert!(
                snapshot
                    .terminal_error
                    .as_deref()
                    .is_some_and(|error| error.contains("prepared_down_owner_process_terminated"))
            );
        } else {
            assert!(snapshot.terminal_error.is_none());
        }
    }
}

#[cfg(feature = "test-support")]
#[test]
fn dropped_session_owner_leaves_watchdog_to_release_then_drops_target_binding() {
    let schedule = sky_dispatch_core::plan::build_onset_plan(
        &[OnsetChordInput {
            source_action_index: 20,
            scheduled_us: 0,
            scan_codes: smallvec::smallvec![0x15],
        }],
        &[0x15],
        5_000_000,
    )
    .expect("valid owner-unwind schedule");
    let send_call_count = Arc::new(AtomicU64::new(0));
    let captures = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_call_count));
    fault_script.send_input_capture = Some(Arc::clone(&captures));
    let mut options = test_session_options(
        schedule,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.wait.supervisor_lease_timeout_us = 300_000;
    let session = NativeDispatchSession::new(options).expect("test session admission");
    session.bind_initial_target_for_test(123);
    session
        .bind_window_identity_authority_for_test(
            sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(123, 77),
            77,
        )
        .expect("bind process authority into session target");
    let weak_authority = session
        .window_identity_authority_weak_for_test()
        .expect("session target owns process authority");
    session.arm(0).expect("session arm");

    let first_down_deadline = Instant::now() + Duration::from_secs(2);
    while send_call_count.load(Ordering::Acquire) == 0 && Instant::now() < first_down_deadline {
        session
            .publish_supervisor_progress()
            .expect("owner keeps lease current before disappearance");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(
        send_call_count.load(Ordering::Acquire),
        1,
        "first Down sent once"
    );

    drop(session);
    assert!(
        weak_authority.upgrade().is_some(),
        "worker/watchdog shared state retains the target binding after owner drop"
    );
    let terminal_cleanup_deadline = Instant::now() + Duration::from_secs(3);
    while (send_call_count.load(Ordering::Acquire) < 2 || weak_authority.upgrade().is_some())
        && Instant::now() < terminal_cleanup_deadline
    {
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(
        send_call_count.load(Ordering::Acquire),
        2,
        "watchdog wake causes one tracked release attempt after owner disappearance"
    );
    assert!(
        weak_authority.upgrade().is_none(),
        "the retained process object is released after worker and watchdog exit"
    );
    let captures = captures.lock().expect("owner-unwind sender capture");
    assert!(matches!(
        captures.as_slice(),
        [
            MockSendInputCapture::Packet {
                packet: PhysicalPacket {
                    down_mask: 1,
                    up_mask: 0
                },
                ..
            },
            MockSendInputCapture::SingleEmitter { key_up: true, .. }
        ]
    ));
}

#[cfg(feature = "test-support")]
#[test]
fn musical_up_only_rechecks_process_identity_and_cleanup_remains_fail_closed() {
    struct ForegroundOverrideReset;

    impl Drop for ForegroundOverrideReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
        }
    }

    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundOverrideReset;
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(123));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(77)));
    let schedule = sky_dispatch_core::plan::build_onset_plan(
        &[OnsetChordInput {
            source_action_index: 30,
            scheduled_us: 0,
            scan_codes: smallvec::smallvec![0x15],
        }],
        &[0x15],
        40_000,
    )
    .expect("valid Up-only proof schedule");
    let send_call_count = Arc::new(AtomicU64::new(0));
    let hook = Arc::new(StartupOrderingHook::default());
    hook.arm_startup_checkpoint(StartupCheckpoint::FirstDownCommitted, 1);
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_call_count));
    let mut options = test_session_options(
        schedule,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.focus.require_focus = true;
    options.startup_ordering_hook = Some(Arc::clone(&hook));
    let session = NativeDispatchSession::new(options).expect("test session admission");
    session.bind_initial_target_for_test(123);
    session
        .bind_window_identity_authority_for_test(
            sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(123, 77),
            77,
        )
        .expect("bind target owner proof");
    session.arm(0).expect("session arm");
    assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(2)));
    assert_eq!(send_call_count.load(Ordering::Acquire), 1);

    assert!(session.set_window_process_identity_status_for_test(
        sky_dispatch_win32::focus::WindowIdentityContinuity::ProcessTerminated,
    ));
    hook.release_startup_checkpoint();
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));

    let snapshot = session.snapshot();
    assert_eq!(snapshot.status, EnginePollStatus::Error.as_str());
    assert_eq!(snapshot.precision_packet_attempts, 1);
    assert_eq!(
        send_call_count.load(Ordering::Acquire),
        1,
        "unexpected Up or cleanup syscall after process identity loss: {snapshot:?}"
    );
    assert_eq!(snapshot.final_release_obligation_mask, 1);
    assert!(
        snapshot
            .terminal_error
            .as_deref()
            .is_some_and(|error| error.contains("prepared_down_owner_process_terminated"))
    );
}

#[cfg(feature = "test-support")]
#[test]
fn terminal_tracked_cleanup_uses_owner_proof_without_foreground_requirement() {
    struct ForegroundOverrideReset;

    impl Drop for ForegroundOverrideReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
        }
    }

    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundOverrideReset;
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(123));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(77)));
    let schedule = sky_dispatch_core::plan::build_onset_plan(
        &[OnsetChordInput {
            source_action_index: 40,
            scheduled_us: 0,
            scan_codes: smallvec::smallvec![0x15],
        }],
        &[0x15],
        5_000_000,
    )
    .expect("valid terminal cleanup schedule");
    let send_call_count = Arc::new(AtomicU64::new(0));
    let hook = Arc::new(StartupOrderingHook::default());
    hook.arm_startup_checkpoint(StartupCheckpoint::FirstDownCommitted, 1);
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_call_count));
    let mut options = test_session_options(
        schedule,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.focus.require_focus = true;
    options.startup_ordering_hook = Some(Arc::clone(&hook));
    let session = NativeDispatchSession::new(options).expect("test session admission");
    session.bind_initial_target_for_test(123);
    session
        .bind_window_identity_authority_for_test(
            sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(123, 77),
            77,
        )
        .expect("bind target owner proof");
    session.arm(0).expect("session arm");
    assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(2)));
    assert_eq!(send_call_count.load(Ordering::Acquire), 1);

    sky_dispatch_win32::focus::set_foreground_window_for_test(None);
    session.skip().expect("request skip while focus is absent");
    hook.release_startup_checkpoint();
    assert!(
        session
            .join(Duration::from_secs(5))
            .expect("bounded worker join")
    );

    let snapshot = session.snapshot();
    assert_eq!(snapshot.status, EnginePollStatus::Error.as_str());
    assert_eq!(send_call_count.load(Ordering::Acquire), 2);
    assert_eq!(snapshot.final_release_obligation_mask, 1);
}

#[cfg(feature = "test-support")]
fn ownership_review_schedule(hold_us: u64) -> sky_dispatch_core::model::OnsetPlan {
    sky_dispatch_core::plan::build_onset_plan(
        &[OnsetChordInput {
            source_action_index: 700,
            scheduled_us: 0,
            scan_codes: smallvec::smallvec![0x15],
        }],
        &[0x15],
        hold_us,
    )
    .expect("valid ownership review schedule")
}

#[cfg(feature = "test-support")]
fn bind_synthetic_owner(session: &NativeDispatchSession, hwnd: isize, pid: u32) {
    session.bind_initial_target_for_test(hwnd);
    session
        .bind_window_identity_authority_for_test(
            sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(hwnd, pid),
            pid,
        )
        .expect("bind synthetic process authority");
}

#[cfg(feature = "test-support")]
#[test]
fn worker_pause_drain_stop_upgrade_preserves_budget_origin_and_residual() {
    use std::sync::mpsc;

    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }

    #[derive(Clone, Copy)]
    enum FirstUp {
        Fail,
        Full,
    }

    #[derive(Clone, Copy)]
    enum Probe {
        Normal,
        Held,
        Inconclusive,
    }

    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;

    // These cases exercise the real NativeDispatchSession worker. The sender
    // gate stops the first Pause Up at the syscall boundary; the test then
    // publishes Stop (and, in one case, origin drift) before allowing the
    // worker to continue its same cleanup invocation.
    for (case, first_up, foreground_drift, probe, total_up, finalizer_up) in [
        ("stop_foreground", FirstUp::Fail, false, Probe::Normal, 4, 0),
        (
            "stop_origin_drift",
            FirstUp::Fail,
            true,
            Probe::Normal,
            2,
            0,
        ),
        ("stop_probe_held", FirstUp::Full, false, Probe::Held, 1, 0),
        (
            "stop_probe_inconclusive",
            FirstUp::Full,
            false,
            Probe::Inconclusive,
            1,
            0,
        ),
    ] {
        const TARGET: isize = 123;
        const OWNER_PID: u32 = 77;
        sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET));
        sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(OWNER_PID)));

        let (entered_sender, entered_receiver) = mpsc::channel();
        let (release_sender, release_receiver) = mpsc::channel();
        let capture = Arc::new(std::sync::Mutex::new(Vec::new()));
        let send_call_count = Arc::new(AtomicU64::new(0));
        let force_held_probe = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let force_inconclusive_probe = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let mut fault_script = FaultInjectionScript::none();
        fault_script.entries = match first_up {
            FirstUp::Fail => (1..=16)
                .map(|call| {
                    (
                        call,
                        InjectedSendOutcome::Zero {
                            latency_ticks: 0,
                            win32_error: 5,
                        },
                    )
                })
                .collect(),
            FirstUp::Full => vec![(1, InjectedSendOutcome::Full { latency_ticks: 0 })],
        };
        fault_script.first_release_send_entered = Some(Arc::new(entered_sender));
        fault_script.release_first_release_send =
            Some(Arc::new(std::sync::Mutex::new(release_receiver)));
        fault_script.send_call_count = Some(Arc::clone(&send_call_count));
        fault_script.send_input_capture = Some(Arc::clone(&capture));
        match probe {
            Probe::Normal => {}
            Probe::Held => {
                fault_script.force_held_probe = Some(Arc::clone(&force_held_probe));
            }
            Probe::Inconclusive => {
                fault_script.force_inconclusive_probe = Some(Arc::clone(&force_inconclusive_probe));
            }
        }

        let hook = Arc::new(StartupOrderingHook::default());
        hook.arm_startup_checkpoint(StartupCheckpoint::FirstDownCommitted, 1);
        let mut options = test_session_options(
            ownership_review_schedule(5_000_000),
            1,
            BackendConfig::Mock {
                latency_base_us: 0,
                latency_per_key_us: 0,
                fault_script,
            },
        );
        options.profile = DispatchProfile::MockTest;
        options.focus.require_focus = true;
        options.startup_ordering_hook = Some(Arc::clone(&hook));
        let session = NativeDispatchSession::new_with_bound_window_identity_for_test(
            options,
            sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(
                TARGET, OWNER_PID,
            ),
        )
        .expect("bound mock worker session admission");

        session.arm(0).expect("worker arm");
        assert!(
            hook.wait_for_startup_checkpoint(Duration::from_secs(3)),
            "{case}"
        );
        assert_eq!(
            send_call_count.load(Ordering::Acquire),
            1,
            "{case}: one Down"
        );
        session.pause().expect("request Pause");
        hook.release_startup_checkpoint();
        entered_receiver
            .recv_timeout(Duration::from_secs(3))
            .unwrap_or_else(|error| panic!("{case}: Pause Up did not reach the gate: {error}"));

        session.quit().expect("publish Stop inside Pause Drain");
        if foreground_drift {
            sky_dispatch_win32::focus::set_foreground_window_for_test(Some(456));
            sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(88)));
        }
        release_sender
            .send(())
            .unwrap_or_else(|error| panic!("{case}: release Pause Up gate: {error}"));
        assert!(
            session
                .join(Duration::from_secs(5))
                .expect("bounded worker join"),
            "{case}: terminal cleanup must finish"
        );

        let snapshot = session.snapshot();
        let terminal = session.terminal_result().expect("typed terminal result");
        let captures = capture.lock().expect("worker send capture");
        let down_packets = captures
            .iter()
            .filter(|capture| {
                matches!(capture, MockSendInputCapture::Packet { packet, .. } if packet.down_mask != 0)
            })
            .count();
        let down_packet_is_one_full_attempt = captures.iter().any(|capture| {
            matches!(
                capture,
                MockSendInputCapture::Packet {
                    packet,
                    status: sky_dispatch_win32::input::SendTransactionStatus::Complete,
                    confirmed_mask: 1,
                    attempts: 1,
                    ..
                } if packet.down_mask == 1 && packet.up_mask == 0
            )
        });
        let up_calls = captures
            .iter()
            .filter(|capture| {
                matches!(
                    capture,
                    MockSendInputCapture::SingleEmitter { key_up: true, .. }
                )
            })
            .count();
        let calls_outside_journal = captures.iter().filter(|capture| match capture {
            MockSendInputCapture::Packet { packet, .. } => {
                packet.up_mask & !terminal.residual.outstanding_mask != 0
            }
            MockSendInputCapture::SingleEmitter {
                scan_codes,
                key_up: true,
            } => scan_codes.as_slice() != [0x15],
            MockSendInputCapture::SingleEmitter { .. } => false,
        });
        assert_eq!(down_packets, 1, "{case}: attempted onset was not replayed");
        assert!(down_packet_is_one_full_attempt, "{case}: Down evidence");
        assert_eq!(up_calls, total_up, "{case}: total physical Up calls");
        let pause_drain_up = total_up - finalizer_up;
        assert!(
            pause_drain_up <= 4,
            "{case}: Pause drain keeps its four-call budget"
        );
        assert_eq!(
            send_call_count.load(Ordering::Acquire),
            1 + total_up as u64,
            "{case}: every call is accounted as one Down or one Up"
        );
        assert_eq!(
            calls_outside_journal.count(),
            0,
            "{case}: Up outside journal"
        );
        assert_eq!(snapshot.release_attempts_total, total_up as u64, "{case}");
        assert_eq!(
            snapshot.final_release_obligation_mask, 1,
            "{case}: residual retained"
        );
        assert_eq!(
            snapshot
                .release_outcome
                .as_ref()
                .map(|outcome| outcome.attempts),
            Some(finalizer_up as u8),
            "{case}: finalizer's own bounded drain evidence"
        );
        assert_eq!(terminal.residual.outstanding_mask, 1, "{case}");
        assert_eq!(
            terminal.residual.needs_up_mask,
            u16::from(matches!(first_up, FirstUp::Fail)),
            "{case}"
        );
        assert_eq!(
            terminal.residual.needs_probe_mask,
            u16::from(matches!(first_up, FirstUp::Full)),
            "{case}"
        );
        let terminal_error = terminal
            .terminal_error
            .as_deref()
            .expect("uncertain Pause cleanup is retained as terminal evidence");
        assert!(
            terminal_error.contains("evidence=TerminalReleaseEvidence"),
            "{case}: {terminal_error}"
        );
        assert!(
            terminal_error.contains("started_ticks: Some("),
            "{case}: {terminal_error}"
        );
        assert!(
            terminal_error.contains("completed_ticks: Some("),
            "{case}: {terminal_error}"
        );
        assert!(
            terminal_error.contains("qpc_error: None"),
            "{case}: {terminal_error}"
        );
        assert_eq!(
            terminal_error
                .matches("TerminalSendAttemptEvidence { raw_calls: 1")
                .count(),
            pause_drain_up,
            "{case}: upgraded Pause evidence retains every raw Up attempt"
        );
        match probe {
            Probe::Normal => {
                assert!(
                    terminal_error.contains("inserted_events: 0"),
                    "{case}: {terminal_error}"
                );
                assert!(
                    terminal_error.contains("win32_error: Some(5)"),
                    "{case}: {terminal_error}"
                );
            }
            Probe::Held => assert!(
                terminal_error.contains("Held(1)"),
                "{case}: {terminal_error}"
            ),
            Probe::Inconclusive => assert!(
                terminal_error.contains("Inconclusive(1)"),
                "{case}: {terminal_error}"
            ),
        }
        let owner = terminal
            .residual
            .owner
            .as_ref()
            .expect("residual owner proof");
        assert_eq!(owner.target_hwnd(), TARGET, "{case}");
        assert_eq!(owner.owner_pid(), Some(OWNER_PID), "{case}");
        assert_eq!(owner.target_generation(), 1, "{case}");
        assert!(
            terminal
                .residual
                .profile
                .iter()
                .any(|key| key.scan_code == 0x15 && !key.extended),
            "{case}: recovery profile is retained"
        );
    }
}

#[cfg(feature = "test-support")]
#[test]
fn current_owner_poll_failure_still_fails_closed_before_first_down() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }

    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;
    let (session, hook, send_calls) = checkpointed_session(
        ownership_review_schedule(100_000),
        StartupCheckpoint::FirstDownAdmission,
        1,
        true,
    );
    bind_synthetic_owner(&session, 123, 77);
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(123));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(77)));
    session.arm(0).expect("session arm");
    assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(2)));

    assert!(session.set_window_process_identity_status_for_test(
        sky_dispatch_win32::focus::WindowIdentityContinuity::QueryUnavailable,
    ));
    assert_eq!(
        session.poll_window_identity_authority_result(),
        crate::engine::OwnerIdentityPollResult::CurrentInvalid
    );
    hook.release_startup_checkpoint();
    assert!(
        session
            .join(Duration::from_millis(750))
            .expect("bounded worker join")
    );

    let snapshot = session.snapshot();
    assert_eq!(snapshot.status, EnginePollStatus::Error.as_str());
    assert_eq!(snapshot.precision_packet_attempts, 0);
    assert_eq!(send_calls.load(Ordering::Acquire), 0);
    assert_eq!(snapshot.final_release_obligation_mask, 0);
    assert!(snapshot.terminal_error.is_some());
}

#[cfg(feature = "test-support")]
#[test]
fn target_replacement_during_long_physical_wait_autonomously_stops_held_origin() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }

    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;
    let (session, hook, send_calls) = checkpointed_session(
        ownership_review_schedule(5_000_000),
        StartupCheckpoint::DispatchWait,
        2,
        true,
    );
    bind_synthetic_owner(&session, 123, 77);
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(123));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(77)));
    session.arm(0).expect("session arm");
    assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(2)));
    assert_eq!(send_calls.load(Ordering::Acquire), 1);

    session.bind_initial_target_for_test(456);
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(456));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(88)));
    let replacement_binding = session.bind_window_identity_authority_for_test(
        sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(456, 88),
        88,
    );
    assert!(
        replacement_binding.is_err(),
        "a live session cannot bind a new owner"
    );
    hook.release_startup_checkpoint();
    assert!(
        session
            .join(Duration::from_millis(750))
            .expect("bounded worker join")
    );

    let snapshot = session.snapshot();
    assert_eq!(snapshot.status, EnginePollStatus::Error.as_str());
    assert_eq!(snapshot.precision_packet_attempts, 1);
    assert_eq!(send_calls.load(Ordering::Acquire), 1);
    assert_eq!(snapshot.final_release_obligation_mask, 1);
    assert_eq!(snapshot.release_attempts_total, 0);
    assert!(snapshot.terminal_error.is_some());
    assert!(
        hook.interrupted_wait_count() > 0,
        "the native worker's long wait woke on invalidation"
    );
}

#[cfg(feature = "test-support")]
#[test]
fn owner_identity_loss_during_long_wait_wakes_worker_and_preserves_release_obligation() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }

    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;
    let (session, hook, send_calls) = checkpointed_session(
        ownership_review_schedule(5_000_000),
        StartupCheckpoint::DispatchWait,
        2,
        true,
    );
    bind_synthetic_owner(&session, 123, 77);
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(123));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(77)));
    session.arm(0).expect("session arm");
    assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(2)));
    assert_eq!(send_calls.load(Ordering::Acquire), 1);

    assert!(session.set_window_process_identity_status_for_test(
        sky_dispatch_win32::focus::WindowIdentityContinuity::ProcessTerminated,
    ));
    assert_eq!(
        session.poll_window_identity_authority_result(),
        crate::engine::OwnerIdentityPollResult::CurrentInvalid
    );
    hook.release_startup_checkpoint();
    assert!(
        session
            .join(Duration::from_millis(750))
            .expect("bounded worker join")
    );

    let snapshot = session.snapshot();
    assert_eq!(snapshot.status, EnginePollStatus::Error.as_str());
    assert_eq!(snapshot.precision_packet_attempts, 1);
    assert_eq!(
        send_calls.load(Ordering::Acquire),
        1,
        "no musical or cleanup Up after owner loss"
    );
    assert_eq!(snapshot.final_release_obligation_mask, 1);
    assert_eq!(snapshot.release_attempts_total, 0);
    assert!(snapshot.terminal_error.is_some());
    assert!(
        hook.interrupted_wait_count() > 0,
        "the process poll wakes the physical wait"
    );
}

#[cfg(feature = "test-support")]
#[test]
fn same_hwnd_owner_aba_is_terminal_and_never_sends_origin_up_to_replacement() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }

    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;
    let (session, hook, send_calls) = checkpointed_session(
        ownership_review_schedule(5_000_000),
        StartupCheckpoint::FirstDownCommitted,
        1,
        true,
    );
    bind_synthetic_owner(&session, 123, 77);
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(123));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(77)));
    session.arm(0).expect("session arm");
    assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(2)));
    assert_eq!(send_calls.load(Ordering::Acquire), 1);

    // Windows may reuse the numeric HWND for a different process. The old
    // retained identity reports drift while foreground reports the new PID.
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(88)));
    assert!(session.set_window_process_identity_status_for_test(
        sky_dispatch_win32::focus::WindowIdentityContinuity::OwnerMismatch,
    ));
    assert_eq!(
        session.poll_window_identity_authority_result(),
        crate::engine::OwnerIdentityPollResult::CurrentInvalid
    );
    hook.release_startup_checkpoint();
    assert!(
        session
            .join(Duration::from_millis(750))
            .expect("bounded worker join")
    );

    let snapshot = session.snapshot();
    assert_eq!(snapshot.status, EnginePollStatus::Error.as_str());
    assert_eq!(snapshot.precision_packet_attempts, 1);
    assert_eq!(
        send_calls.load(Ordering::Acquire),
        1,
        "replacement owner never receives Up"
    );
    assert_eq!(snapshot.final_release_obligation_mask, 1);
    assert_eq!(snapshot.release_attempts_total, 0);
    assert!(snapshot.terminal_error.is_some());
}

#[cfg(feature = "test-support")]
#[test]
fn target_invalidated_before_scheduler_evaluation_finishes_without_input() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }

    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(123));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(77)));
    let (session, hook, send_calls) = checkpointed_session(
        ownership_review_schedule(100_000),
        StartupCheckpoint::ArmedPublished,
        1,
        true,
    );
    bind_synthetic_owner(&session, 123, 77);
    session.arm(0).expect("session arm");
    if !hook.wait_for_startup_checkpoint(Duration::from_secs(2)) {
        let snapshot = session.snapshot();
        panic!(
            "ArmedPublished checkpoint not reached: status={} trigger={:?} terminal_error={:?}",
            snapshot.status, snapshot.terminal_trigger_reason, snapshot.terminal_error
        );
    }

    session.bind_initial_target_for_test(456);
    hook.release_startup_checkpoint();
    assert!(
        session
            .join(Duration::from_millis(750))
            .expect("bounded worker join")
    );

    let snapshot = session.snapshot();
    assert_eq!(snapshot.status, EnginePollStatus::Error.as_str());
    assert_eq!(snapshot.precision_packet_attempts, 0);
    assert_eq!(send_calls.load(Ordering::Acquire), 0);
    assert_eq!(snapshot.final_release_obligation_mask, 0);
    assert!(snapshot.terminal_error.is_some());
}

#[cfg(feature = "test-support")]
#[test]
fn stop_skip_panic_and_suspend_interrupt_long_wait_before_input() {
    let cases = [
        ("stop", EnginePollStatus::Quit),
        ("skip", EnginePollStatus::Skipped),
        ("panic", EnginePollStatus::Error),
        ("suspend", EnginePollStatus::SystemSuspended),
    ];
    let long_wait_schedule = sky_dispatch_core::plan::build_onset_plan(
        &[OnsetChordInput {
            source_action_index: 710,
            scheduled_us: 1_000_000,
            scan_codes: smallvec::smallvec![0x15],
        }],
        &[0x15],
        1_000_000,
    )
    .expect("valid long-wait control schedule");

    for (control, expected_status) in cases {
        let (session, hook, send_calls) = checkpointed_session(
            long_wait_schedule.clone(),
            StartupCheckpoint::DispatchWait,
            1,
            false,
        );
        session.arm(0).expect("session arm");
        assert!(
            hook.wait_for_startup_checkpoint(Duration::from_secs(2)),
            "{control}"
        );
        assert_eq!(send_calls.load(Ordering::Acquire), 0);

        match control {
            "stop" => session.quit().expect("stop request"),
            "skip" => session.skip().expect("skip request"),
            "panic" => session.panic_release().expect("panic release request"),
            "suspend" => assert!(session.notify_system_power(true)),
            _ => unreachable!(),
        }
        hook.release_startup_checkpoint();
        assert!(
            session
                .join(Duration::from_millis(750))
                .expect("bounded worker join")
        );

        let snapshot = session.snapshot();
        assert_eq!(snapshot.status, expected_status.as_str(), "{control}");
        assert_eq!(snapshot.precision_packet_attempts, 0, "{control}");
        assert_eq!(send_calls.load(Ordering::Acquire), 0, "{control}");
        assert_eq!(snapshot.final_release_obligation_mask, 0, "{control}");
        assert!(
            hook.interrupted_wait_count() > 0,
            "{control} wakes the real wait"
        );
    }
}

#[cfg(all(feature = "test-support", windows))]
#[test]
fn production_require_focus_arm_rejects_missing_failed_wrong_or_late_owner_proof() {
    fn production_session() -> NativeDispatchSession {
        let schedule = sky_dispatch_core::plan::build_onset_plan(&[], &[0x15], 20_000)
            .expect("empty production admission schedule");
        let mut options = test_session_options(schedule, 1, BackendConfig::Production);
        options.focus.require_focus = true;
        NativeDispatchSession::new(options).expect("production focus session admission")
    }

    let missing_target = production_session();
    assert!(missing_target.arm(0).is_err());
    assert_eq!(
        missing_target.spawn_handles_present_for_test(),
        (false, false)
    );

    let missing_owner = production_session();
    missing_owner.bind_initial_target_for_test(123);
    assert!(missing_owner.arm(0).is_err());
    assert_eq!(
        missing_owner.spawn_handles_present_for_test(),
        (false, false)
    );
    assert!(
        missing_owner
            .bind_window_identity_authority_for_test(
                sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(123, 77),
                77,
            )
            .is_err(),
        "proof arriving after rejected Arm cannot reopen admission"
    );
    assert_eq!(
        missing_owner.spawn_handles_present_for_test(),
        (false, false)
    );

    let wrong_owner = production_session();
    wrong_owner.bind_initial_target_for_test(123);
    assert!(
        wrong_owner
            .bind_window_identity_authority_for_test(
                sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(123, 88),
                77,
            )
            .is_err()
    );
    assert!(wrong_owner.arm(0).is_err());
    assert_eq!(wrong_owner.spawn_handles_present_for_test(), (false, false));

    let failed_owner = production_session();
    failed_owner.bind_initial_target_for_test(123);
    failed_owner
        .bind_window_identity_authority_for_test(
            sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(123, 77),
            77,
        )
        .expect("bind exact test authority");
    assert!(failed_owner.set_window_process_identity_status_for_test(
        sky_dispatch_win32::focus::WindowIdentityContinuity::ProcessTerminated,
    ));
    assert!(failed_owner.arm(0).is_err());
    assert_eq!(
        failed_owner.spawn_handles_present_for_test(),
        (false, false)
    );
}

#[cfg(all(feature = "test-support", windows))]
#[test]
fn production_require_focus_arm_accepts_exact_continuous_bound_owner() {
    let schedule = sky_dispatch_core::plan::build_onset_plan(&[], &[0x15], 20_000)
        .expect("empty production admission schedule");
    let mut options = test_session_options(schedule, 1, BackendConfig::Production);
    options.focus.require_focus = true;
    let session = NativeDispatchSession::new(options).expect("production focus session admission");
    session.bind_initial_target_for_test(123);
    session
        .bind_window_identity_authority_for_test(
            sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(123, 77),
            77,
        )
        .expect("bind exact continuous test identity");

    session
        .arm(0)
        .expect("bound target passes production Arm admission");
    assert!(session.spawn_handles_present_for_test().0);
    assert!(
        session
            .join(Duration::from_secs(5))
            .expect("bounded worker join")
    );
    let snapshot = session.snapshot();
    assert_eq!(snapshot.status, EnginePollStatus::Finished.as_str());
    assert_eq!(snapshot.precision_packet_attempts, 0);
    assert_eq!(snapshot.final_release_obligation_mask, 0);
}

#[cfg(feature = "test-support")]
#[test]
fn zero_release_obligation_needs_no_owner_or_safety_syscall() {
    let schedule = sky_dispatch_core::plan::build_onset_plan(&[], &[0x15], 20_000)
        .expect("empty schedule is valid");
    let send_calls = Arc::new(AtomicU64::new(0));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    let options = test_session_options(
        schedule,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    let session = NativeDispatchSession::new(options).expect("empty session admission");
    session.arm(0).expect("empty session arm");
    assert!(
        session
            .join(Duration::from_secs(5))
            .expect("bounded worker join")
    );

    let snapshot = session.snapshot();
    assert_eq!(snapshot.status, EnginePollStatus::Finished.as_str());
    assert_eq!(send_calls.load(Ordering::Acquire), 0);
    assert_eq!(snapshot.final_release_obligation_mask, 0);
    assert_eq!(snapshot.release_attempts_total, 0);
}

#[test]
fn production_worker_focus_return_cleanup_waits_for_explicit_resume_with_mock_sender() {
    struct ForegroundOverrideReset;

    impl Drop for ForegroundOverrideReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
        }
    }

    let schedule = sky_dispatch_core::plan::build_onset_plan(
        &[
            OnsetChordInput {
                source_action_index: 0,
                scheduled_us: 0,
                scan_codes: smallvec::smallvec![0x15],
            },
            OnsetChordInput {
                source_action_index: 1,
                scheduled_us: 10_000,
                scan_codes: smallvec::smallvec![0x16],
            },
        ],
        &[0x15, 0x16],
        300_000,
    )
    .expect("valid focus-return schedule");
    let force_inconclusive_probe = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let send_call_count = Arc::new(AtomicU64::new(0));
    let captures = Arc::new(std::sync::Mutex::new(Vec::new()));
    let startup_hook = Arc::new(StartupOrderingHook::default());
    startup_hook.arm_startup_checkpoint(StartupCheckpoint::FirstDownCommitted, 1);
    let mut fault_script = FaultInjectionScript::none();
    fault_script.force_inconclusive_probe = Some(Arc::clone(&force_inconclusive_probe));
    fault_script.send_call_count = Some(Arc::clone(&send_call_count));
    fault_script.send_input_capture = Some(Arc::clone(&captures));
    let mut options = test_session_options(
        schedule,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.focus.require_focus = true;
    options.startup_ordering_hook = Some(Arc::clone(&startup_hook));
    let _foreground_override_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_override_reset = ForegroundOverrideReset;
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(123));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(1)));
    let session = NativeDispatchSession::new(options).expect("test session admission");
    let _checkpoint_release = StartupCheckpointReleaseGuard(Arc::clone(&startup_hook));
    session.bind_initial_target_for_test(123);
    session
        .bind_window_identity_authority_for_test(
            sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(123, 1),
            1,
        )
        .expect("bind mock focus owner");
    session.arm(0).expect("session arm");
    assert!(
        startup_hook.wait_for_startup_checkpoint(Duration::from_secs(2)),
        "first Down did not commit: {:?}",
        session.snapshot()
    );
    assert_eq!(send_call_count.load(Ordering::Acquire), 1);

    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(456));
    force_inconclusive_probe.store(true, Ordering::Release);
    session.set_focus_hint(false);
    startup_hook.release_startup_checkpoint();
    let focus_loss_deadline = Instant::now() + Duration::from_secs(1);
    let mut snapshot = session.snapshot_lite();
    while !snapshot.is_paused && !snapshot.is_finished && Instant::now() < focus_loss_deadline {
        session
            .publish_supervisor_progress()
            .expect("heartbeat while focus is lost");
        std::thread::sleep(Duration::from_millis(1));
        snapshot = session.snapshot_lite();
    }
    assert!(
        snapshot.is_paused,
        "focus loss did not enter pause: {snapshot:?}"
    );
    assert!(!snapshot.has_terminal_error);
    assert_eq!(send_call_count.load(Ordering::Acquire), 1);

    let pause_token = session
        .pause_with_timing_token()
        .expect("manual pause request while focus is lost");
    let pause_deadline = Instant::now() + Duration::from_secs(1);
    let mut pause_observed = false;
    while !pause_observed && Instant::now() < pause_deadline {
        pause_observed = session
            .pause_timing_result(pause_token)
            .expect("manual pause timing")
            .is_some();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(
        pause_observed,
        "manual pause was not observed while focus was lost"
    );
    assert_eq!(
        send_call_count.load(Ordering::Acquire),
        1,
        "focus loss must not send a musical Up or start cleanup in the background"
    );

    force_inconclusive_probe.store(false, Ordering::Release);
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(123));
    session.set_focus_hint(true);

    assert!(
        session.snapshot_lite().is_paused,
        "focus return does not resume a latched pause"
    );
    let restore_deadline = Instant::now() + Duration::from_secs(2);
    while send_call_count.load(Ordering::Acquire) < 2
        && !snapshot.is_finished
        && Instant::now() < restore_deadline
    {
        session
            .publish_supervisor_progress()
            .expect("heartbeat while paused input cleanup is verified");
        std::thread::sleep(Duration::from_millis(1));
        snapshot = session.snapshot_lite();
    }
    assert!(
        session.snapshot_lite().is_paused,
        "manual pause still holds playback after verified focus cleanup"
    );
    assert_eq!(send_call_count.load(Ordering::SeqCst), 2);
    assert_eq!(
        captures
            .lock()
            .expect("mock input capture")
            .as_slice()
            .len(),
        2,
        "the worker captured Down A and the verified focus cleanup Up before resume"
    );

    session
        .resume()
        .expect("manual resume after focus restoration");
    let down_deadline = Instant::now() + Duration::from_secs(2);
    while startup_hook.down_sender_attempt_count() < 2 && Instant::now() < down_deadline {
        session
            .publish_supervisor_progress()
            .expect("heartbeat while waiting for post-cleanup Down");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(startup_hook.down_sender_attempt_count(), 2);
    assert!(startup_hook.last_down_sender_start_qpc_ticks() > 0);
    assert_eq!(send_call_count.load(Ordering::Acquire), 3);

    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(456));
    session.set_focus_hint(false);
    session.quit().expect("quit restored session");
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    let snapshot = session.snapshot();
    assert_eq!(snapshot.status, EnginePollStatus::Error.as_str());
    assert_eq!(snapshot.precision_packet_attempts, 2);
    assert_eq!(snapshot.active_count, 0);
    assert_eq!(snapshot.possibly_active_count, 0);
    assert_eq!(snapshot.sendinput_partial_events, 0);
    assert_eq!(snapshot.generation_accounting.active, 0);
    assert_eq!(snapshot.final_release_obligation_mask, 2);
    assert!(snapshot.generation_accounting.cancelled >= 1);
    let captures = captures.lock().expect("final mock input captures");
    assert!(matches!(
        captures.last(),
        Some(MockSendInputCapture::SingleEmitter { key_up: true, .. })
    ));
    assert_eq!(send_call_count.load(Ordering::SeqCst), 4);
}

#[test]
fn armed_preroll_focus_return_stays_paused_until_explicit_resume() {
    struct ForegroundOverrideReset;
    impl Drop for ForegroundOverrideReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }

    const TARGET_HWND: isize = 123;
    const TARGET_PID: u32 = 77;
    let startup_hook = Arc::new(StartupOrderingHook::default());
    startup_hook.arm_startup_checkpoint(StartupCheckpoint::InitialWait, 1);
    let send_calls = Arc::new(AtomicU64::new(0));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    let mut options = test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.focus.require_focus = true;
    options.startup_ordering_hook = Some(Arc::clone(&startup_hook));

    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundOverrideReset;
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));
    let session = NativeDispatchSession::new(options).expect("pre-roll focus session");
    let _checkpoint_release = StartupCheckpointReleaseGuard(Arc::clone(&startup_hook));
    session.bind_initial_target_for_test(TARGET_HWND);
    session
        .bind_window_identity_authority_for_test(
            sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(
                TARGET_HWND,
                TARGET_PID,
            ),
            TARGET_PID,
        )
        .expect("bind mock focus owner");
    session.set_focus_hint(true);
    session.arm(1_000_000).expect("arm future pre-roll epoch");
    assert!(startup_hook.wait_for_startup_checkpoint(Duration::from_secs(3)));
    assert_eq!(session.poll_state().status, EnginePollStatus::Preroll);
    assert_eq!(send_calls.load(Ordering::Acquire), 0);

    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(456));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(88)));
    session.set_focus_hint(false);
    startup_hook.release_startup_checkpoint();
    let pause_deadline = Instant::now() + Duration::from_secs(3);
    let paused = loop {
        let snapshot = session.snapshot();
        if snapshot.is_paused {
            break snapshot;
        }
        assert!(
            Instant::now() < pause_deadline,
            "focus loss did not pause pre-roll: {snapshot:?}"
        );
        std::thread::yield_now();
    };
    assert_eq!(paused.status, EnginePollStatus::Paused.as_str());
    assert!(paused.pre_roll_remaining_us > 0);
    assert_eq!(send_calls.load(Ordering::Acquire), 0);

    // Positively restore focus but withhold Resume. Stop at the worker's next
    // stable paused wait to prove focus return alone cannot release the clock.
    startup_hook.arm_startup_checkpoint(StartupCheckpoint::PauseCleanupAdmission, 1);
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));
    session.set_focus_hint(true);
    assert!(startup_hook.wait_for_startup_checkpoint(Duration::from_secs(3)));
    startup_hook.arm_startup_checkpoint(StartupCheckpoint::PauseWait, 1);
    startup_hook.release_startup_checkpoint();
    assert!(startup_hook.wait_for_startup_checkpoint(Duration::from_secs(3)));
    assert!(session.snapshot().is_paused);
    assert!(session.snapshot().pre_roll_remaining_us > 0);
    assert_eq!(send_calls.load(Ordering::Acquire), 0);

    let pause_generation = session.pause_control_projection().0;
    startup_hook.arm_startup_checkpoint(StartupCheckpoint::FirstDownCommitted, 1);
    session
        .resume_for_generation(pause_generation)
        .expect("explicit foreground Resume for current pause");
    startup_hook.release_startup_checkpoint();
    let preroll_deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let snapshot = session.snapshot();
        if !snapshot.is_paused && snapshot.status == EnginePollStatus::Preroll.as_str() {
            assert!(snapshot.pre_roll_remaining_us > 0);
            break;
        }
        assert!(
            Instant::now() < preroll_deadline,
            "Resume did not restore pre-roll: {snapshot:?}"
        );
        std::thread::yield_now();
    }
    assert_eq!(send_calls.load(Ordering::Acquire), 0);

    // A second focus loss during the restored pre-roll accepts an explicit
    // background Resume, but commits it only after the target returns.
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(456));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(88)));
    session.set_focus_hint(false);
    let second_pause_deadline = Instant::now() + Duration::from_secs(3);
    let second_paused = loop {
        let snapshot = session.snapshot();
        if snapshot.is_paused {
            break snapshot;
        }
        assert!(
            Instant::now() < second_pause_deadline,
            "second focus loss did not pause the retained pre-roll: {snapshot:?}"
        );
        std::thread::yield_now();
    };
    assert_eq!(second_paused.status, EnginePollStatus::Paused.as_str());
    assert!(second_paused.pre_roll_remaining_us > 0);
    assert_eq!(send_calls.load(Ordering::Acquire), 0);
    let background_pause_generation = session.pause_control_projection().0;
    session
        .resume_for_generation(background_pause_generation)
        .expect("explicit background Resume during pre-roll");
    assert_eq!(
        session.pause_control_projection(),
        (background_pause_generation, true),
        "background Resume is pending for the exact paused generation"
    );
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));
    session.set_focus_hint(true);

    assert!(startup_hook.wait_for_startup_checkpoint(Duration::from_secs(3)));
    assert_eq!(
        send_calls.load(Ordering::Acquire),
        1,
        "one authored Down after the retained epoch"
    );
    startup_hook.release_startup_checkpoint();
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    let final_snapshot = session.snapshot();
    assert_eq!(final_snapshot.status, EnginePollStatus::Finished.as_str());
    assert_eq!(final_snapshot.terminal_error, None);
    assert_eq!(
        send_calls.load(Ordering::Acquire),
        2,
        "no onset replay; one Down/Up pair"
    );
    assert_eq!(startup_hook.down_sender_attempt_count(), 1);
}

#[test]
fn stop_and_system_suspend_remain_terminal_during_acknowledged_preroll_pause() {
    for system_suspend in [false, true] {
        let startup_hook = Arc::new(StartupOrderingHook::default());
        startup_hook.arm_startup_checkpoint(StartupCheckpoint::InitialWait, 1);
        let send_calls = Arc::new(AtomicU64::new(0));
        let mut fault_script = FaultInjectionScript::none();
        fault_script.send_call_count = Some(Arc::clone(&send_calls));
        let mut options = test_session_options(
            startup_boundary_schedule(),
            1,
            BackendConfig::Mock {
                latency_base_us: 0,
                latency_per_key_us: 0,
                fault_script,
            },
        );
        options.startup_ordering_hook = Some(Arc::clone(&startup_hook));
        let session = NativeDispatchSession::new(options).expect("pre-roll terminal session");
        let _checkpoint_release = StartupCheckpointReleaseGuard(Arc::clone(&startup_hook));
        session.bind_initial_target_for_test(123);
        session.arm(1_000_000).expect("arm future pre-roll epoch");
        assert!(startup_hook.wait_for_startup_checkpoint(Duration::from_secs(3)));
        assert_eq!(session.poll_state().status, EnginePollStatus::Preroll);

        let pause_token = session
            .pause_with_timing_token()
            .expect("pause before terminal control");
        startup_hook.release_startup_checkpoint();
        let pause_deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if session
                .pause_timing_result(pause_token)
                .expect("pause acknowledgment result")
                .is_some()
            {
                break;
            }
            assert!(
                Instant::now() < pause_deadline,
                "pre-roll Pause was not acknowledged before terminal control"
            );
            std::thread::yield_now();
        }
        let paused = session.snapshot();
        assert_eq!(paused.status, EnginePollStatus::Paused.as_str());
        assert!(paused.pre_roll_remaining_us > 0);
        assert_eq!(send_calls.load(Ordering::Acquire), 0);

        if system_suspend {
            assert!(session.notify_system_power(true));
        } else {
            session.quit().expect("Stop during paused pre-roll");
        }
        assert!(
            session
                .join(Duration::from_secs(5))
                .expect("terminal worker join")
        );
        let terminal = session.snapshot();
        assert_eq!(
            session.terminal_outcome(),
            Some(if system_suspend {
                "system_suspend"
            } else {
                "quit"
            })
        );
        assert_eq!(terminal.final_release_obligation_mask, 0);
        assert_eq!(terminal.active_count, 0);
        assert_eq!(terminal.possibly_active_count, 0);
        assert_eq!(
            send_calls.load(Ordering::Acquire),
            0,
            "pre-roll terminal path sends no input"
        );
    }
}

#[test]
fn production_worker_supersedes_resume_when_focus_is_lost_before_first_cleanup_up() {
    struct ForegroundOverrideReset;
    impl Drop for ForegroundOverrideReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }

    const TARGET_HWND: isize = 123;
    const TARGET_PID: u32 = 77;
    let schedule = sky_dispatch_core::plan::build_onset_plan(
        &[OnsetChordInput {
            source_action_index: 0,
            scheduled_us: 0,
            scan_codes: smallvec::smallvec![0x15],
        }],
        &[0x15],
        100_000,
    )
    .expect("single onset cleanup schedule");
    let startup_hook = Arc::new(StartupOrderingHook::default());
    startup_hook.arm_startup_checkpoint(StartupCheckpoint::FirstDownCommitted, 1);
    let send_calls = Arc::new(AtomicU64::new(0));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    let mut options = test_session_options(
        schedule,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.focus.require_focus = true;
    options.startup_ordering_hook = Some(Arc::clone(&startup_hook));

    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundOverrideReset;
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));
    let session = NativeDispatchSession::new(options).expect("focus cleanup worker");
    let _checkpoint_release = StartupCheckpointReleaseGuard(Arc::clone(&startup_hook));
    session.bind_initial_target_for_test(TARGET_HWND);
    session
        .bind_window_identity_authority_for_test(
            sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(
                TARGET_HWND,
                TARGET_PID,
            ),
            TARGET_PID,
        )
        .expect("bind target owner authority");
    session.set_focus_hint(true);
    session.arm(0).expect("arm production worker");
    assert!(startup_hook.wait_for_startup_checkpoint(Duration::from_secs(3)));

    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(456));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(88)));
    session.set_focus_hint(false);
    startup_hook.release_startup_checkpoint();
    let pause_deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if session.snapshot_lite().is_paused {
            break;
        }
        assert!(
            Instant::now() < pause_deadline,
            "focus pause was not acknowledged"
        );
        std::thread::yield_now();
    }
    let first_pause_generation = session.pause_control_projection().0;
    session
        .resume_for_generation(first_pause_generation)
        .expect("explicit background Resume awaiting focus return");
    assert_eq!(
        session.pause_control_projection(),
        (first_pause_generation, true),
        "background Resume remains pending on its observed pause generation"
    );

    startup_hook.arm_startup_checkpoint(StartupCheckpoint::PauseCleanupAdmission, 1);
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));
    session.set_focus_hint(true);
    assert!(
        startup_hook.wait_for_startup_checkpoint(Duration::from_secs(3)),
        "neither paused nor Resume cleanup reached admission: {:?}",
        session.snapshot_lite()
    );
    assert_eq!(
        send_calls.load(Ordering::Acquire),
        1,
        "no Up before the cleanup admission boundary"
    );

    // The worker already positively checked the exact target before reaching
    // this checkpoint. A loss at the cleanup's first fresh authority sample
    // is a new edge and must supersede that generation's pending Resume.
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(456));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(88)));
    session.set_focus_hint(false);
    startup_hook.release_startup_checkpoint();
    let withheld_deadline = Instant::now() + Duration::from_secs(3);
    while startup_hook.cleanup_focus_withheld_count() == 0 {
        let snapshot = session.snapshot_lite();
        assert!(
            Instant::now() < withheld_deadline,
            "pre-Up focus loss became terminal: {snapshot:?}"
        );
        assert!(!snapshot.has_terminal_error);
        std::thread::yield_now();
    }
    assert_eq!(startup_hook.cleanup_focus_withheld_count(), 1);
    assert_eq!(
        session.resume_disposition(first_pause_generation),
        crate::engine::ResumeDisposition::Superseded
    );
    assert!(session.snapshot_lite().is_paused);
    assert!(!session.snapshot_lite().has_terminal_error);
    assert_eq!(
        send_calls.load(Ordering::Acquire),
        1,
        "NotForeground before Up invokes no sender"
    );
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));
    session.set_focus_hint(true);
    let cleanup_deadline = Instant::now() + Duration::from_secs(3);
    while send_calls.load(Ordering::Acquire) < 2 {
        assert!(
            Instant::now() < cleanup_deadline,
            "focus return did not retry the retained Up"
        );
        std::thread::yield_now();
    }
    assert!(
        session.snapshot_lite().is_paused,
        "focus return cannot auto-resume the superseded intent"
    );
    assert_eq!(
        send_calls.load(Ordering::Acquire),
        2,
        "one Up resolves the original journal obligation"
    );
    assert_eq!(
        startup_hook.down_sender_attempt_count(),
        1,
        "no committed onset is replayed"
    );

    let fresh_pause_generation = session.pause_control_projection().0;
    session
        .resume_for_generation(fresh_pause_generation)
        .expect("fresh explicit Resume after verified cleanup");
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    let snapshot = session.snapshot();
    assert_eq!(snapshot.status, EnginePollStatus::Finished.as_str());
    assert_eq!(snapshot.terminal_error, None);
    assert_eq!(startup_hook.down_sender_attempt_count(), 1);
    assert_eq!(send_calls.load(Ordering::Acquire), 2);
}

#[test]
fn production_worker_defers_focus_loss_after_up_until_probe_is_reauthorized() {
    struct ForegroundOverrideReset;

    impl Drop for ForegroundOverrideReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }

    const TARGET_HWND: isize = 123;
    const TARGET_PID: u32 = 77;
    let chords = [OnsetChordInput {
        source_action_index: 0,
        scheduled_us: 0,
        scan_codes: smallvec::smallvec![0x15],
    }];
    let schedule = sky_dispatch_core::plan::build_onset_plan(&chords, &[0x15], 100_000)
        .expect("single onset cleanup schedule");
    let startup_hook = Arc::new(StartupOrderingHook::default());
    startup_hook.arm_startup_checkpoint(StartupCheckpoint::FirstDownCommitted, 1);
    let send_calls = Arc::new(AtomicU64::new(0));
    let cleanup_probe_calls = Arc::new(AtomicU64::new(0));
    let (probe_entered_tx, probe_entered_rx) = std::sync::mpsc::channel();
    let (release_probe_tx, release_probe_rx) = std::sync::mpsc::channel();
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    fault_script.cleanup_probe_call_count = Some(Arc::clone(&cleanup_probe_calls));
    fault_script.first_cleanup_probe_entered = Some(Arc::new(probe_entered_tx));
    fault_script.release_first_cleanup_probe =
        Some(Arc::new(std::sync::Mutex::new(release_probe_rx)));
    let mut options = test_session_options(
        schedule,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.focus.require_focus = true;
    options.startup_ordering_hook = Some(Arc::clone(&startup_hook));

    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundOverrideReset;
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));
    let session = NativeDispatchSession::new(options).expect("focus cleanup worker");
    let _checkpoint_release = StartupCheckpointReleaseGuard(Arc::clone(&startup_hook));
    session.bind_initial_target_for_test(TARGET_HWND);
    session
        .bind_window_identity_authority_for_test(
            sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(
                TARGET_HWND,
                TARGET_PID,
            ),
            TARGET_PID,
        )
        .expect("bind target owner authority");
    session.set_focus_hint(true);
    session.arm(0).expect("arm production worker");
    assert!(startup_hook.wait_for_startup_checkpoint(Duration::from_secs(3)));
    assert_eq!(send_calls.load(Ordering::Acquire), 1);

    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(456));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(88)));
    session.set_focus_hint(false);
    startup_hook.release_startup_checkpoint();
    let pause_deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let snapshot = session.snapshot_lite();
        if snapshot.is_paused {
            assert_eq!(snapshot.status, EnginePollStatus::Paused.as_str());
            break;
        }
        assert!(
            Instant::now() < pause_deadline,
            "focus pause was not acknowledged: {snapshot:?}"
        );
        std::thread::yield_now();
    }
    let first_pause_generation = session.pause_control_projection().0;
    session
        .resume()
        .expect("explicit Resume may wait for the first foreground return");
    assert_eq!(
        session.pause_control_projection(),
        (first_pause_generation, true),
        "background Resume remains generation-bound and pending"
    );

    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));
    session.set_focus_hint(true);
    probe_entered_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("worker reached the cleanup probe after its verified Up");
    assert_eq!(
        send_calls.load(Ordering::Acquire),
        2,
        "Down and one safety Up"
    );

    // The probe is held after transport confirmation but before the worker's
    // post-probe foreground authority check. Loss here must retain probe-only
    // journal state and remain an acknowledged pause.
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(456));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(88)));
    session.set_focus_hint(false);
    release_probe_tx
        .send(())
        .expect("release deterministic cleanup probe gate");
    let loss_deadline = Instant::now() + Duration::from_secs(3);
    while startup_hook.cleanup_focus_withheld_count() == 0 {
        let snapshot = session.snapshot_lite();
        assert!(
            Instant::now() < loss_deadline,
            "cleanup focus loss became terminal: {snapshot:?}"
        );
        assert!(!snapshot.has_terminal_error);
        std::thread::yield_now();
    }
    assert_eq!(startup_hook.cleanup_focus_withheld_count(), 1);
    assert_eq!(
        session.snapshot_lite().status,
        EnginePollStatus::Paused.as_str()
    );
    assert_eq!(
        session.resume_disposition(first_pause_generation),
        crate::engine::ResumeDisposition::Superseded,
        "fresh foreground followed by cleanup focus loss supersedes the affected Resume"
    );
    assert!(!session.snapshot_lite().has_terminal_error);
    assert_eq!(send_calls.load(Ordering::Acquire), 2);

    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));
    session.set_focus_hint(true);
    let recheck_deadline = Instant::now() + Duration::from_secs(3);
    while cleanup_probe_calls.load(Ordering::Acquire) < 2 {
        assert!(
            Instant::now() < recheck_deadline,
            "probe-only obligation was not rechecked"
        );
        std::thread::yield_now();
    }
    assert_eq!(
        send_calls.load(Ordering::Acquire),
        2,
        "probe-only recovery must not repeat Up"
    );
    assert!(
        session.snapshot_lite().is_paused,
        "focus return cannot auto-resume"
    );
    let fresh_pause_generation = session.pause_control_projection().0;
    assert!(fresh_pause_generation > first_pause_generation);
    assert!(!session.pause_control_projection().1);
    assert_eq!(
        startup_hook.down_sender_attempt_count(),
        1,
        "the committed onset is not replayed"
    );

    session
        .resume_for_generation(fresh_pause_generation)
        .expect("fresh explicit Resume after cleanup verification");
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    let final_snapshot = session.snapshot();
    assert_eq!(final_snapshot.status, EnginePollStatus::Finished.as_str());
    assert_eq!(final_snapshot.terminal_error, None);
    assert_eq!(startup_hook.down_sender_attempt_count(), 1);
    assert_eq!(send_calls.load(Ordering::Acquire), 2);
}

#[test]
fn production_worker_keeps_probe_authority_failure_terminal_after_later_focus_loss() {
    struct ForegroundOverrideReset;

    impl Drop for ForegroundOverrideReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
            sky_dispatch_win32::focus::set_window_live_for_test(None);
        }
    }

    const TARGET_HWND: isize = 123;
    const TARGET_PID: u32 = 77;
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundOverrideReset;

    for authority_failure_after_probe in [false, true] {
        let schedule = sky_dispatch_core::plan::build_onset_plan(
            &[OnsetChordInput {
                source_action_index: 0,
                scheduled_us: 0,
                scan_codes: smallvec::smallvec![0x15],
            }],
            &[0x15],
            100_000,
        )
        .expect("single onset cleanup schedule");
        let startup_hook = Arc::new(StartupOrderingHook::default());
        startup_hook.arm_startup_checkpoint(StartupCheckpoint::FirstDownCommitted, 1);
        let send_calls = Arc::new(AtomicU64::new(0));
        let cleanup_probe_calls = Arc::new(AtomicU64::new(0));
        let mut fault_script = FaultInjectionScript::none();
        fault_script.send_call_count = Some(Arc::clone(&send_calls));
        fault_script.cleanup_probe_call_count = Some(Arc::clone(&cleanup_probe_calls));
        let mut authority_results = vec![
            sky_dispatch_win32::focus::ForegroundOwnerMatch::OwnerQueryUnavailable,
            sky_dispatch_win32::focus::ForegroundOwnerMatch::NotForeground,
        ];
        // Keep terminal cleanup on the same positively observed background
        // path even if another parallel test changes the process-wide seam.
        authority_results.extend(std::iter::repeat_n(
            sky_dispatch_win32::focus::ForegroundOwnerMatch::NotForeground,
            32,
        ));
        if authority_failure_after_probe {
            fault_script.cleanup_owner_results_after_probe = Some(Box::new(authority_results));
        } else {
            fault_script.cleanup_owner_results_after_release_up = Some(Box::new(authority_results));
        }

        let mut options = test_session_options(
            schedule,
            1,
            BackendConfig::Mock {
                latency_base_us: 0,
                latency_per_key_us: 0,
                fault_script,
            },
        );
        options.focus.require_focus = true;
        options.startup_ordering_hook = Some(Arc::clone(&startup_hook));

        sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
        sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));
        let session = NativeDispatchSession::new(options).expect("probe authority worker");
        let _checkpoint_release = StartupCheckpointReleaseGuard(Arc::clone(&startup_hook));
        session.bind_initial_target_for_test(TARGET_HWND);
        session
            .bind_window_identity_authority_for_test(
                sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(
                    TARGET_HWND,
                    TARGET_PID,
                ),
                TARGET_PID,
            )
            .expect("bind cleanup origin authority");
        session.set_focus_hint(true);
        session.arm(0).expect("arm probe authority worker");
        assert!(startup_hook.wait_for_startup_checkpoint(Duration::from_secs(3)));
        assert_eq!(send_calls.load(Ordering::Acquire), 1, "one authored Down");

        sky_dispatch_win32::focus::set_foreground_window_for_test(Some(456));
        sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(88)));
        session.set_focus_hint(false);
        startup_hook.release_startup_checkpoint();
        let pause_deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if session.snapshot_lite().is_paused {
                break;
            }
            assert!(
                Instant::now() < pause_deadline,
                "focus loss did not pause before cleanup: {:?}",
                session.snapshot_lite()
            );
            std::thread::yield_now();
        }

        startup_hook.arm_startup_checkpoint(StartupCheckpoint::PauseCleanupAdmission, 1);
        sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
        sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));
        session.set_focus_hint(true);
        assert!(startup_hook.wait_for_startup_checkpoint(Duration::from_secs(3)));
        startup_hook.arm_startup_checkpoint(StartupCheckpoint::TerminalCleanup, 1);
        startup_hook.release_startup_checkpoint();
        assert!(startup_hook.wait_for_startup_checkpoint(Duration::from_secs(3)));
        assert_eq!(
            cleanup_probe_calls.load(Ordering::Acquire),
            u64::from(authority_failure_after_probe),
            "the authority failure must occur at the selected probe boundary"
        );

        // The failed resumable drain must enter terminal finalization. Keep
        // the original target absent so finalization preserves probe-only debt.
        sky_dispatch_win32::focus::set_foreground_window_for_test(Some(456));
        sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(88)));
        session.set_focus_hint(false);
        startup_hook.release_startup_checkpoint();
        assert!(session.join(Duration::from_secs(5)).expect("worker join"));

        let snapshot = session.snapshot();
        assert_eq!(snapshot.status, EnginePollStatus::Error.as_str());
        let terminal_error = snapshot
            .terminal_error
            .as_deref()
            .expect("authority failure reaches terminal finalizer");
        assert!(
            terminal_error.contains("tracked cleanup foreground owner query is unavailable"),
            "later NotForeground evidence replaced the original failure: {terminal_error}"
        );
        assert_eq!(snapshot.final_release_obligation_mask, 1);
        assert_eq!(
            snapshot
                .release_outcome
                .as_ref()
                .map(|outcome| outcome.stuck_mask),
            Some(1)
        );
        assert_eq!(
            send_calls.load(Ordering::Acquire),
            2,
            "finalization of a probe-only residual never repeats Up"
        );
        assert_eq!(startup_hook.down_sender_attempt_count(), 1);
    }
}

#[test]
fn production_worker_keeps_held_probe_terminal_when_focus_is_lost_after_probe() {
    struct ForegroundOverrideReset;
    impl Drop for ForegroundOverrideReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }

    const TARGET_HWND: isize = 123;
    const TARGET_PID: u32 = 77;
    let schedule = sky_dispatch_core::plan::build_onset_plan(
        &[OnsetChordInput {
            source_action_index: 0,
            scheduled_us: 0,
            scan_codes: smallvec::smallvec![0x15],
        }],
        &[0x15],
        100_000,
    )
    .expect("single onset cleanup schedule");
    let startup_hook = Arc::new(StartupOrderingHook::default());
    startup_hook.arm_startup_checkpoint(StartupCheckpoint::FirstDownCommitted, 1);
    let send_calls = Arc::new(AtomicU64::new(0));
    let force_held_probe = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let (probe_entered_tx, probe_entered_rx) = std::sync::mpsc::channel();
    let (release_probe_tx, release_probe_rx) = std::sync::mpsc::channel();
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    fault_script.force_held_probe = Some(Arc::clone(&force_held_probe));
    fault_script.first_cleanup_probe_entered = Some(Arc::new(probe_entered_tx));
    fault_script.release_first_cleanup_probe =
        Some(Arc::new(std::sync::Mutex::new(release_probe_rx)));
    let mut options = test_session_options(
        schedule,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.focus.require_focus = true;
    options.startup_ordering_hook = Some(Arc::clone(&startup_hook));

    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundOverrideReset;
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));
    let session = NativeDispatchSession::new(options).expect("focus cleanup worker");
    let _checkpoint_release = StartupCheckpointReleaseGuard(Arc::clone(&startup_hook));
    session.bind_initial_target_for_test(TARGET_HWND);
    session
        .bind_window_identity_authority_for_test(
            sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(
                TARGET_HWND,
                TARGET_PID,
            ),
            TARGET_PID,
        )
        .expect("bind target owner authority");
    session.set_focus_hint(true);
    session.arm(0).expect("arm production worker");
    assert!(startup_hook.wait_for_startup_checkpoint(Duration::from_secs(3)));

    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(456));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(88)));
    session.set_focus_hint(false);
    startup_hook.release_startup_checkpoint();
    let pause_deadline = Instant::now() + Duration::from_secs(3);
    while !session.snapshot_lite().is_paused {
        assert!(
            Instant::now() < pause_deadline,
            "focus pause was not acknowledged"
        );
        std::thread::yield_now();
    }

    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));
    session.set_focus_hint(true);
    probe_entered_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("worker reached held cleanup probe");
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(456));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(88)));
    session.set_focus_hint(false);
    release_probe_tx.send(()).expect("release held probe gate");

    assert!(
        session
            .join(Duration::from_secs(5))
            .expect("terminal worker join")
    );
    let snapshot = session.snapshot();
    assert_eq!(snapshot.status, EnginePollStatus::Error.as_str());
    assert!(snapshot.terminal_error.is_some());
    assert_eq!(startup_hook.cleanup_focus_withheld_count(), 0);
    assert_eq!(
        send_calls.load(Ordering::Acquire),
        2,
        "held probe does not trigger another Up"
    );
    assert_eq!(snapshot.final_release_obligation_mask, 1);
}

#[cfg(all(feature = "test-support", windows))]
#[test]
fn actual_worker_wait_path_drops_waitable_timer_after_session_exit() {
    let timer_context = sky_dispatch_win32::timer::test_support::new_counters();
    let mut options = test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    );
    options.timer_lifecycle_context = Some(Arc::clone(&timer_context));
    let session = NativeDispatchSession::new(options).expect("test session admission");

    session.arm(TEST_WALL_CLOCK_PREROLL_US).expect("worker arm");
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));

    let counts = sky_dispatch_win32::timer::test_support::snapshot(&timer_context);
    assert!(
        counts.created >= 1,
        "worker wait path must create a waitable timer"
    );
    assert_eq!(counts.created, counts.dropped);
    assert_eq!(counts.live, 0);
}

#[cfg(all(feature = "test-support", windows))]
#[test]
fn production_wait_timer_creation_failure_is_terminal_before_armed() {
    let timer_context = sky_dispatch_win32::timer::test_support::new_counters();
    sky_dispatch_win32::timer::test_support::fail_next_creation(&timer_context);
    let mut options =
        test_session_options(startup_boundary_schedule(), 1, BackendConfig::Production);
    options.profile = DispatchProfile::Production;
    options.timer_lifecycle_context = Some(Arc::clone(&timer_context));
    let session = NativeDispatchSession::new(options).expect("production boundary session");

    session.arm(100_000).expect("worker startup request");
    assert!(
        session
            .join(Duration::from_secs(5))
            .expect("timer failure join")
    );

    let snapshot = session.snapshot();
    assert_eq!(snapshot.status, EnginePollStatus::Error.as_str());
    assert_eq!(snapshot.outcome.as_deref(), Some("error"));
    assert_eq!(
        snapshot.terminal_trigger_reason.as_deref(),
        Some("startup_failure")
    );
    assert!(!snapshot.startup_ready);
    assert!(!snapshot.startup_armed);
    assert_eq!(session.epoch_qpc_for_test(), QpcTicks::ZERO);
    let counts = sky_dispatch_win32::timer::test_support::snapshot(&timer_context);
    assert_eq!(counts.created, 0);
    assert_eq!(counts.dropped, 0);
    assert_eq!(counts.live, 0);
}

#[test]
fn startup_boundary_is_unpublished_before_start() {
    let session = NativeDispatchSession::new(test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    ))
    .expect("test session admission");

    let snapshot = session.snapshot();
    assert!(!snapshot.startup_ready);
    assert_eq!(snapshot.startup_latency_us, None);
}

#[test]
fn startup_boundary_publishes_after_worker_startup() {
    let session = NativeDispatchSession::new(test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    ))
    .expect("test session admission");
    start_with_test_wall_clock_slack(&session);

    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    let snapshot = session.snapshot();
    assert!(snapshot.startup_ready);
    assert!(snapshot.startup_latency_us.is_some());
    let (requested, ready) = session.startup_ticks();
    assert!(requested <= ready);
}

#[cfg(all(feature = "test-support", windows))]
#[test]
fn first_down_committed_checkpoint_follows_successful_backend_send() {
    use super::MockSendInputCapture;

    let send_calls = Arc::new(AtomicU64::new(0));
    let captures = Arc::new(std::sync::Mutex::new(Vec::new()));
    let hook = Arc::new(StartupOrderingHook::default());
    hook.arm_startup_checkpoint(StartupCheckpoint::FirstDownCommitted, 1);
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    fault_script.send_input_capture = Some(Arc::clone(&captures));
    let mut options = test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.startup_ordering_hook = Some(Arc::clone(&hook));
    let session = NativeDispatchSession::new(options).expect("actual B worker session");

    session.arm(TEST_WALL_CLOCK_PREROLL_US).expect("worker arm");
    assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(5)));
    assert_eq!(send_calls.load(Ordering::Acquire), 1);
    assert!(matches!(
        captures.lock().expect("mock input captures").as_slice(),
        [MockSendInputCapture::Packet {
            packet: PhysicalPacket {
                down_mask: 1,
                up_mask: 0
            },
            ..
        }]
    ));

    session
        .quit()
        .expect("quit while first Down is checkpointed");
    hook.release_startup_checkpoint();
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    assert_eq!(send_calls.load(Ordering::Acquire), 2);
    let captures = captures.lock().expect("terminal mock input captures");
    assert!(matches!(
        captures.as_slice(),
        [
            MockSendInputCapture::Packet {
                packet: PhysicalPacket {
                    down_mask: 1,
                    up_mask: 0
                },
                ..
            },
            MockSendInputCapture::SingleEmitter { key_up: true, .. }
        ]
    ));
}

#[cfg(all(feature = "test-support", windows))]
#[test]
fn prepared_schedule_passes_session_admission_and_worker_arm_without_rematerializing() {
    let schedule = startup_boundary_schedule();
    let qpc = sky_dispatch_win32::clock::QpcClock::initialize().expect("QPC clock");
    let prepared = sky_dispatch_core::executor::PreparedDispatchSchedule::prepare(
        &schedule,
        qpc.frequency_hz(),
        0,
    )
    .expect("Prepare materializes the physical schedule");
    let hook = Arc::new(StartupOrderingHook::default());
    hook.arm_startup_checkpoint(StartupCheckpoint::ArmedPublished, 1);
    let send_calls = Arc::new(AtomicU64::new(0));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    let mut options = test_session_options(
        schedule,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.profile = DispatchProfile::MockTest;
    options.schedule = prepared;
    options.startup_ordering_hook = Some(Arc::clone(&hook));
    let session = NativeDispatchSession::new(options).expect("prepared session admission");

    session.arm(0).expect("worker arm request");
    assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(5)));
    assert_eq!(hook.prepared_schedule_executor_consumption_count(), 1);
    assert_eq!(send_calls.load(Ordering::Acquire), 0);

    session
        .quit()
        .expect("quit at successful Armed publication");
    hook.release_startup_checkpoint();
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    assert_eq!(session.snapshot().outcome.as_deref(), Some("quit"));
    assert_eq!(send_calls.load(Ordering::Acquire), 0);
}

#[test]
fn prepared_schedule_cancellation_completes_before_session_construction() {
    let schedule = large_startup_materialization_schedule(25_000);
    let qpc = sky_dispatch_win32::clock::QpcClock::initialize().expect("QPC clock");
    let mut checkpoints = 0;
    let result = sky_dispatch_core::executor::PreparedDispatchSchedule::prepare_with_cancellation(
        &schedule,
        qpc.frequency_hz(),
        schedule.compile_memory().caller_retained_capacity_bytes,
        || {
            checkpoints += 1;
            if checkpoints == 8 {
                Err("test cancellation during Prepare".to_string())
            } else {
                Ok(())
            }
        },
    );
    assert!(
        result
            .unwrap_err()
            .contains("test cancellation during Prepare")
    );
    assert_eq!(checkpoints, 8);
}

#[cfg(all(feature = "test-support", windows))]
#[test]
fn actual_b_worker_publishes_interrupted_wait_before_resumed_packet_dispatch() {
    use sky_dispatch_core::plan::build_onset_plan;

    let schedule = build_onset_plan(
        &[
            OnsetChordInput {
                source_action_index: 0,
                scheduled_us: 150_000,
                scan_codes: smallvec::smallvec![0x15],
            },
            OnsetChordInput {
                source_action_index: 2,
                scheduled_us: 250_000,
                scan_codes: smallvec::smallvec![0x16],
            },
        ],
        &[0x15, 0x16],
        40_000,
    )
    .expect("interrupted-wait regression schedule");
    let hook = Arc::new(StartupOrderingHook::default());
    hook.arm_startup_checkpoint(StartupCheckpoint::PhysicalWait, 2);
    let mut options = test_session_options(
        schedule,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    );
    options.profile = DispatchProfile::Production;
    options.timing_observer_for_qualification = true;
    options.telemetry.mode = TelemetryMode::Ring;
    options.telemetry.capacity = 128;
    options.startup_ordering_hook = Some(Arc::clone(&hook));
    let session = NativeDispatchSession::new(options).expect("actual B worker session");

    session.arm(0).expect("worker arm");
    assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(5)));
    let (pre_wait_sequence, pre_wait_authored_target, pre_wait_not_before) =
        hook.last_down_window_snapshot();
    assert!(
        pre_wait_sequence > 0,
        "B worker recorded a Down window before its physical wait"
    );
    assert!(pre_wait_authored_target > 0);
    assert!(pre_wait_not_before >= pre_wait_authored_target);
    session.pause().expect("interrupt physical wait with pause");
    hook.release_startup_checkpoint();
    let pause_deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let snapshot = session.snapshot_lite();
        if snapshot.is_paused {
            break;
        }
        assert!(
            !snapshot.is_finished,
            "interrupted physical wait lost the worker: {snapshot:?}; terminal_error={:?}",
            session.snapshot().terminal_error
        );
        assert!(
            Instant::now() < pause_deadline,
            "pause acknowledgment timed out: {snapshot:?}"
        );
        session
            .publish_supervisor_progress()
            .expect("heartbeat while waiting for pause");
        std::thread::yield_now();
    }

    let interrupted = hook
        .last_interrupted_wait_evidence()
        .expect("actual B worker interrupted-wait evidence");
    assert!(
        hook.interrupted_wait_count() >= 1,
        "worker recorded at least one interrupted physical wait"
    );
    assert_eq!(
        interrupted.outcome,
        sky_dispatch_win32::wait::WaitOutcome::Interrupted
    );
    assert!(interrupted.planned_wait_ticks > 0);
    assert!(interrupted.spin_ticks <= interrupted.planned_wait_ticks);
    assert_eq!(interrupted.wake_qpc_ticks, None);
    assert_eq!(interrupted.deadline_crossing_qpc_ticks, None);
    assert_eq!(interrupted.waiter_return_qpc_ticks, None);
    assert!(interrupted.physical_target_qpc_ticks > 0);

    session.resume().expect("resume after interrupted wait");
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    let snapshot = session.snapshot();
    let (resumed_sequence, resumed_authored_target, resumed_not_before) =
        hook.last_down_window_snapshot();
    assert!(resumed_sequence > pre_wait_sequence);
    assert!(resumed_authored_target > 0);
    assert!(resumed_not_before >= resumed_authored_target);
    assert!(snapshot.wait_interrupted_count >= 1);
    assert!(snapshot.spin_observation_expected_samples >= 2);
    assert_eq!(snapshot.spin_observation_dropped_samples, 0);
    assert_eq!(snapshot.spin_observation_missing_samples, 0);
    assert_eq!(snapshot.spin_observation_pending_samples, 0);

    let telemetry: serde_json::Value =
        serde_json::from_str(&session.take_telemetry_json().expect("worker telemetry"))
            .expect("telemetry JSON");
    let down = telemetry["records"]
        .as_array()
        .expect("trace records")
        .iter()
        .find(|record| record["down_mask"].as_u64().unwrap_or_default() != 0)
        .expect("resumed physical Down trace");
    assert_ne!(down["wait_sequence"].as_u64(), Some(interrupted.sequence));
    assert_eq!(down["waiter_return_qpc_available"], false);
    assert_eq!(down["waiter_return_qpc_provenance"], "unavailable");
}

#[cfg(all(feature = "test-support", windows))]
#[test]
fn actual_b_worker_timestamp_hook_keeps_mixed_floor_held_down_targets_distinct() {
    let chords = [
        OnsetChordInput {
            source_action_index: 0,
            scheduled_us: 5_000,
            scan_codes: smallvec::smallvec![0x15],
        },
        OnsetChordInput {
            source_action_index: 1,
            scheduled_us: 6_000,
            scan_codes: smallvec::smallvec![0x16],
        },
        OnsetChordInput {
            source_action_index: 4,
            scheduled_us: 45_000,
            scan_codes: smallvec::smallvec![0x15],
        },
    ];
    let schedule = sky_dispatch_core::plan::build_onset_plan(&chords, &[0x15, 0x16], 20_000)
        .expect("mixed floor-held timestamp schedule");
    assert!(
        schedule
            .chords()
            .iter()
            .any(|chord| chord.scheduled_us == 45_000 && chord.key_mask == 0b01)
    );
    assert_eq!(schedule.hold_us(), 20_000);
    let hook = Arc::new(StartupOrderingHook::default());
    let mut options = test_session_options(
        schedule,
        2,
        BackendConfig::Mock {
            latency_base_us: 30_000,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    );
    options.wait.test_spin_threshold_us = None;
    options.wait.test_wait_policy = super::TestWaitPolicy::ProductionFixed;
    options.startup_ordering_hook = Some(Arc::clone(&hook));
    let session = NativeDispatchSession::new(options).expect("actual B worker session");

    session.arm(0).expect("worker arm");
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    assert_eq!(session.snapshot().outcome.as_deref(), Some("finished"));
    assert_eq!(hook.down_sender_attempt_count(), 3);
    let (sender_start, authored_target, packet_not_before, _) =
        hook.last_down_sender_qpc_evidence();
    let sender_start = sender_start.expect("mixed Down sender pre-call QPC");
    let authored_target = authored_target.expect("mixed Down authored QPC");
    let packet_not_before = packet_not_before.expect("mixed Down eligibility QPC");
    assert!(
        packet_not_before > authored_target,
        "floor-held mixed Down must preserve separate authored and packet eligibility QPCs"
    );
    let authored_to_pre_call = i128::from(sender_start) - i128::from(authored_target);
    let eligibility_to_pre_call = i128::from(sender_start) - i128::from(packet_not_before);
    assert_ne!(
        authored_to_pre_call, eligibility_to_pre_call,
        "floor-held mixed Down must preserve separate pre-call residuals"
    );
}

#[cfg(all(feature = "test-support", windows))]
#[test]
fn actual_b_worker_timestamp_hook_records_up_only_sender_provenance() {
    let chords = [OnsetChordInput {
        source_action_index: 0,
        scheduled_us: 5_000,
        scan_codes: smallvec::smallvec![0x15],
    }];
    let schedule = sky_dispatch_core::plan::build_onset_plan(&chords, &[0x15], 30_000)
        .expect("Up-only timestamp schedule");
    assert_eq!(schedule.chords().len(), 1);
    assert_eq!(schedule.hold_us(), 30_000);

    let hook = Arc::new(StartupOrderingHook::default());
    let mut options = test_session_options(
        schedule,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    );
    options.wait.test_spin_threshold_us = None;
    options.wait.test_wait_policy = super::TestWaitPolicy::ProductionFixed;
    options.startup_ordering_hook = Some(Arc::clone(&hook));
    let session = NativeDispatchSession::new(options).expect("actual B worker session");

    session.arm(0).expect("worker arm");
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    assert_eq!(session.snapshot().outcome.as_deref(), Some("finished"));
    assert_eq!(hook.down_sender_attempt_count(), 1);

    let (sender_start, authored_target, packet_not_before) = hook
        .up_only_sender_attempt_evidence()
        .expect("Up-only sender timing evidence");
    let sender_start = sender_start.expect("sender measured pre-call QPC");
    assert!(packet_not_before >= authored_target);
    assert!(sender_start >= packet_not_before);
}

#[test]
fn production_fixed_spin_threshold_initializes_before_ready_without_probe_and_honors_cancellation()
{
    // 1. ProductionFixed policy initializes 1000 us spin threshold before Ready without any wake probe.
    let hook = Arc::new(StartupOrderingHook::default());
    hook.arm_startup_checkpoint(StartupCheckpoint::BeforeReady, 1);
    let mut options = test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    );
    options.profile = DispatchProfile::Production;
    options.wait.test_spin_threshold_us = None;
    options.wait.test_wait_policy = super::TestWaitPolicy::ProductionFixed;
    options.startup_ordering_hook = Some(Arc::clone(&hook));
    let session = NativeDispatchSession::new(options).expect("fixed spin threshold session");
    session.arm(50_000).expect("fixed spin threshold arm");

    assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(5)));
    assert!(!session.snapshot().startup_ready);
    assert_eq!(session.epoch_qpc_for_test(), QpcTicks::ZERO);
    hook.release_startup_checkpoint();
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));

    let snapshot = session.snapshot();
    assert_eq!(snapshot.outcome.as_deref(), Some("finished"));
    assert!(snapshot.startup_ready);
    assert!(snapshot.startup_armed);
    assert_eq!(
        snapshot.wait_strategy_acquired,
        "event+high_resolution_timer"
    );
    assert_eq!(snapshot.requested_wait_policy, "production_fixed");
    assert_eq!(snapshot.effective_wait_policy, "production_fixed");
    assert_eq!(snapshot.spin_threshold_source, "production_fixed_1000us");
    assert_eq!(snapshot.effective_spin_threshold_us, 1_000);
    assert_eq!(snapshot.startup_priority_mode_acquired, "off");
    assert_eq!(snapshot.final_release_obligation_mask, 0);
    let (acquired, dropped) = hook
        .scheduling_guard_threads()
        .expect("guard lifetime is observable");
    assert_eq!(acquired, dropped);

    // 2. Accepted stop/skip before Ready cannot publish Armed or emit physical sends.
    for (skip, expected_status, expected_outcome) in [
        (false, EnginePollStatus::Quit, "quit"),
        (true, EnginePollStatus::Skipped, "skipped"),
    ] {
        let hook = Arc::new(StartupOrderingHook::default());
        hook.arm_startup_checkpoint(StartupCheckpoint::BeforeReady, 1);
        let send_calls = Arc::new(AtomicU64::new(0));
        let mut fault_script = FaultInjectionScript::none();
        fault_script.send_call_count = Some(Arc::clone(&send_calls));
        let mut options = test_session_options(
            startup_boundary_schedule(),
            1,
            BackendConfig::Mock {
                latency_base_us: 0,
                latency_per_key_us: 0,
                fault_script,
            },
        );
        options.profile = DispatchProfile::Production;
        options.wait.test_spin_threshold_us = None;
        options.wait.test_wait_policy = super::TestWaitPolicy::ProductionFixed;
        options.startup_ordering_hook = Some(Arc::clone(&hook));
        let session = NativeDispatchSession::new(options).expect("fixed cancellation session");
        session.arm(50_000).expect("fixed cancellation arm");

        assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(5)));
        assert!(!session.snapshot().startup_ready);
        assert_eq!(session.epoch_qpc_for_test(), QpcTicks::ZERO);
        if skip {
            session.skip().expect("accept skip before ready");
        } else {
            session.quit().expect("accept stop before ready");
        }
        hook.release_startup_checkpoint();
        assert!(session.join(Duration::from_secs(5)).expect("worker join"));

        let snapshot = session.snapshot();
        assert_eq!(snapshot.status, expected_status.as_str());
        assert_eq!(snapshot.outcome.as_deref(), Some(expected_outcome));
        assert!(!snapshot.startup_armed);
        assert_eq!(session.epoch_qpc_for_test(), QpcTicks::ZERO);
        assert_eq!(send_calls.load(Ordering::SeqCst), 0);
    }
}

#[test]
fn arm_epoch_is_immutable_across_worker_boot_delay() {
    let hook = Arc::new(StartupOrderingHook::default());
    hook.arm_startup_checkpoint(StartupCheckpoint::BeforeReady, 1);
    let mut options = test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    );
    options.startup_ordering_hook = Some(Arc::clone(&hook));
    let session = NativeDispatchSession::new(options).expect("test session admission");

    session.arm(100_000).expect("arm session");
    assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(2)));
    assert_eq!(session.epoch_qpc_for_test(), QpcTicks::ZERO);
    assert_eq!(session.pre_roll_us_for_test(), 0);
    assert_eq!(session.poll_state().status, EnginePollStatus::Preparing);
    assert!(!session.snapshot().startup_ready);
    hook.release_startup_checkpoint();
    let ready_deadline = Instant::now() + Duration::from_secs(2);
    while session.epoch_qpc_for_test() == QpcTicks::ZERO {
        assert!(
            Instant::now() < ready_deadline,
            "worker never published Armed"
        );
        std::thread::yield_now();
    }
    let epoch_before_boot = session.epoch_qpc_for_test();
    assert_eq!(session.pre_roll_us_for_test(), 100_000);
    assert!(session.snapshot().startup_ready);

    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    assert_eq!(session.epoch_qpc_for_test(), epoch_before_boot);
    assert_eq!(session.snapshot().terminal_error, None);
}

#[test]
fn suspend_at_epoch_prepared_barrier_prevents_armed_publication_and_down() {
    let hook = Arc::new(StartupOrderingHook::default());
    hook.arm_startup_checkpoint(StartupCheckpoint::EpochPrepared, 1);
    let send_call_count = Arc::new(AtomicU64::new(0));
    let send_input_capture = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_call_count));
    fault_script.send_input_capture = Some(Arc::clone(&send_input_capture));
    let mut options = test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.startup_ordering_hook = Some(Arc::clone(&hook));
    let session = NativeDispatchSession::new(options).expect("test session admission");

    session.arm(0).expect("arm worker");
    assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(3)));
    assert!(!session.snapshot().startup_armed);
    assert!(session.notify_system_power(true));
    // Windows may deliver Resume before the worker leaves its pre-Armed
    // checkpoint. The monotonic session decision must survive that ordering.
    assert!(session.notify_system_power(false));
    hook.release_startup_checkpoint();

    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    assert_eq!(
        session.poll_state().status,
        EnginePollStatus::SystemSuspended
    );
    assert_eq!(session.terminal_outcome(), Some("system_suspend"));
    assert!(!session.snapshot().startup_armed);
    assert_eq!(session.epoch_qpc_for_test(), QpcTicks::ZERO);
    assert_eq!(send_call_count.load(Ordering::SeqCst), 0);
    assert!(
        send_input_capture
            .lock()
            .expect("mock send capture")
            .is_empty()
    );
}

#[test]
fn slow_preparation_does_not_consume_published_preroll_or_shift_authored_onset() {
    let hook = Arc::new(StartupOrderingHook::default());
    hook.set_boot_delay_us(100_000);
    let mut options = test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    );
    options.profile = DispatchProfile::MockTest;
    options.startup_ordering_hook = Some(Arc::clone(&hook));
    let session = NativeDispatchSession::new(options).expect("test session admission");

    session.arm(50_000).expect("arm session");
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));

    let snapshot = session.snapshot();
    assert_eq!(snapshot.outcome.as_deref(), Some("finished"));
    assert_eq!(snapshot.terminal_error, None);
    assert!(snapshot.startup_ready);
    assert!(snapshot.startup_armed);
    assert!(snapshot.startup_latency_us.unwrap_or_default() > 48_000);
    let epoch = session.epoch_qpc_for_test();
    assert!(epoch > QpcTicks::ZERO);
    let (authored_target, _) = hook.last_down_window();
    assert_eq!(authored_target, epoch.as_u64());
    assert!(hook.last_down_sender_start_qpc_ticks() >= epoch.as_u64());
}

#[test]
fn accepted_quit_cannot_arm_from_preparation_ready_arming_or_epoch_staging() {
    let cases = [
        (StartupCheckpoint::StreamBuild, 1),
        (StartupCheckpoint::StreamBuild, 2),
        (StartupCheckpoint::BeforeReady, 1),
        (StartupCheckpoint::ReadyToArmed, 1),
        (StartupCheckpoint::ReadyToArmed, 2),
        (StartupCheckpoint::EpochPrepared, 1),
    ];
    for (checkpoint, occurrence) in cases {
        let (session, hook, send_calls) = checkpointed_session(
            large_startup_materialization_schedule(64),
            checkpoint,
            occurrence,
            false,
        );
        session.arm(100_000).expect("worker arm request");
        assert!(
            hook.wait_for_startup_checkpoint(Duration::from_secs(5)),
            "{checkpoint:?}"
        );
        session.quit().expect("accepted pre-arm quit");
        assert_checkpointed_terminal_stop(
            &session,
            &hook,
            &send_calls,
            EnginePollStatus::Quit,
            "quit",
        );
    }
}

#[test]
fn quit_and_skip_accepted_before_arm_remain_sticky_through_worker_startup() {
    for (skip, expected_status, expected_trigger) in [
        (false, EnginePollStatus::Quit, "quit"),
        (true, EnginePollStatus::Skipped, "skipped"),
    ] {
        let (session, _hook, send_calls) = checkpointed_session(
            startup_boundary_schedule(),
            StartupCheckpoint::ReadyToArmed,
            1,
            false,
        );
        let accepted = if skip { session.skip() } else { session.quit() };
        accepted.expect("pre-arm terminal request must be accepted");

        session
            .arm(100_000)
            .expect("cancelled session still retires");
        assert!(session.join(Duration::from_secs(5)).expect("worker join"));

        let snapshot = session.snapshot();
        assert_eq!(snapshot.status, expected_status.as_str());
        assert_eq!(snapshot.outcome.as_deref(), Some(expected_status.as_str()));
        assert_eq!(
            snapshot.terminal_trigger_reason.as_deref(),
            Some(expected_trigger)
        );
        assert!(!snapshot.startup_armed);
        assert_eq!(send_calls.load(Ordering::Acquire), 0);
    }
}

#[test]
fn skip_panic_suspend_target_owner_and_lease_stops_win_ready_to_armed() {
    let checkpoint = StartupCheckpoint::ReadyToArmed;
    let cases = [
        ("skip", EnginePollStatus::Skipped, "skipped"),
        ("panic", EnginePollStatus::Error, "panic_release_requested"),
        (
            "suspend",
            EnginePollStatus::SystemSuspended,
            "system_suspend",
        ),
        (
            "target",
            EnginePollStatus::Error,
            "target_authority_invalidated_during_preparation",
        ),
        (
            "owner",
            EnginePollStatus::Error,
            "owner_authority_invalidated_during_preparation",
        ),
        ("lease", EnginePollStatus::Error, "supervisor_lease_expired"),
    ];
    for (kind, expected_status, expected_trigger) in cases {
        let (session, hook, send_calls) =
            checkpointed_session(startup_boundary_schedule(), checkpoint, 2, false);
        if kind == "target" {
            session.bind_initial_target_for_test(123);
        }
        session.arm(100_000).expect("worker arm request");
        assert!(
            hook.wait_for_startup_checkpoint(Duration::from_secs(5)),
            "{kind}"
        );
        match kind {
            "skip" => session.skip().expect("skip request"),
            "panic" => session.panic_release().expect("panic release request"),
            "suspend" => assert!(session.notify_system_power(true)),
            "target" => session.bind_initial_target_for_test(456),
            "owner" => session.invalidate_window_identity_authority_for_test(),
            "lease" => {
                session
                    .shared_for_test()
                    .commands
                    .supervisor_expired
                    .latch_expired();
                assert!(session.publish_supervisor_progress().is_err());
            }
            _ => unreachable!(),
        }
        assert_checkpointed_terminal_stop(
            &session,
            &hook,
            &send_calls,
            expected_status,
            expected_trigger,
        );
    }
}

#[test]
fn focus_hint_invalidation_cancels_arming_before_epoch_visibility() {
    struct ForegroundOverrideReset;
    impl Drop for ForegroundOverrideReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundOverrideReset;
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(123));
    let (session, hook, send_calls) = checkpointed_session(
        startup_boundary_schedule(),
        StartupCheckpoint::ReadyToArmed,
        2,
        true,
    );
    session.bind_initial_target_for_test(123);
    session.set_focus_hint(true);
    session.arm(100_000).expect("worker arm request");
    assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(5)));
    session.set_focus_hint(false);
    assert_checkpointed_terminal_stop(
        &session,
        &hook,
        &send_calls,
        EnginePollStatus::Error,
        "focus_authority_invalidated_during_preparation",
    );
}

#[test]
fn quit_after_armed_publication_wait_and_first_down_gate_never_sends() {
    for checkpoint in [
        StartupCheckpoint::ArmedPublished,
        StartupCheckpoint::InitialWait,
        StartupCheckpoint::FirstDownAdmission,
    ] {
        let (session, hook, send_calls) =
            checkpointed_session(startup_boundary_schedule(), checkpoint, 1, false);
        session.arm(50_000).expect("worker arm request");
        assert!(
            hook.wait_for_startup_checkpoint(Duration::from_secs(5)),
            "{checkpoint:?}"
        );
        let published_epoch = session.epoch_qpc_for_test();
        assert!(published_epoch > QpcTicks::ZERO);
        assert!(session.snapshot().startup_ready);
        assert!(session.snapshot().startup_armed);
        session.quit().expect("quit after Armed publication");
        hook.release_startup_checkpoint();
        assert!(session.join(Duration::from_secs(5)).expect("post-arm join"));
        let snapshot = session.snapshot();
        assert_eq!(snapshot.status, EnginePollStatus::Quit.as_str());
        assert_eq!(snapshot.outcome.as_deref(), Some("quit"));
        assert_eq!(snapshot.terminal_trigger_reason.as_deref(), Some("quit"));
        assert_eq!(send_calls.load(Ordering::Acquire), 0, "{checkpoint:?}");
        assert_eq!(session.epoch_qpc_for_test(), published_epoch);
    }
}

#[test]
fn focus_loss_at_first_down_admission_never_sends_physical_down() {
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }

    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    let _foreground_reset = ForegroundReset;
    let (session, hook, send_calls) = checkpointed_session(
        startup_boundary_schedule(),
        StartupCheckpoint::FirstDownAdmission,
        1,
        true,
    );

    const TARGET_HWND: isize = 123;
    const OWNER_PID: u32 = 77;
    session.bind_initial_target_for_test(TARGET_HWND);
    session
        .bind_window_identity_authority_for_test(
            sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(
                TARGET_HWND,
                OWNER_PID,
            ),
            OWNER_PID,
        )
        .expect("bind synthetic foreground owner");
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(OWNER_PID)));
    session.set_focus_hint(true);
    assert_eq!(
        sky_dispatch_win32::focus::foreground_window_owner_matches(TARGET_HWND, OWNER_PID),
        sky_dispatch_win32::focus::ForegroundOwnerMatch::Match,
        "foreground and owner must be valid before the focus loss"
    );

    session.arm(50_000).expect("worker arm request");
    assert!(
        hook.wait_for_startup_checkpoint(Duration::from_secs(5)),
        "reached FirstDownAdmission"
    );

    assert_eq!(send_calls.load(Ordering::Acquire), 0);
    // The worker is stopped immediately before final admission. Keep the
    // foreground HWND/PID proof valid and inject only the focus transition;
    // the test seam avoids public Arm-cancellation bookkeeping at this point.
    session.set_focus_hint_for_final_admission_test(false);
    hook.release_startup_checkpoint();

    let focus_rejection_deadline = Instant::now() + Duration::from_secs(2);
    while hook.final_gate_focus_rejection_count_for_test() == 0
        && Instant::now() < focus_rejection_deadline
    {
        session
            .publish_supervisor_progress()
            .expect("heartbeat while final admission rejects focus");
        std::thread::yield_now();
    }
    assert_eq!(
        hook.final_gate_focus_rejection_count_for_test(),
        1,
        "final admission must report its focus rejection before teardown"
    );
    assert_eq!(send_calls.load(Ordering::Acquire), 0);
    assert_eq!(
        sky_dispatch_win32::focus::foreground_window_owner_matches(TARGET_HWND, OWNER_PID),
        sky_dispatch_win32::focus::ForegroundOwnerMatch::Match,
        "target owner and foreground remain valid when the focus hint is rejected"
    );

    let focus_pause_deadline = Instant::now() + Duration::from_secs(2);
    let mut progress = session.snapshot_lite();
    while !progress.is_paused && Instant::now() < focus_pause_deadline {
        session
            .publish_supervisor_progress()
            .expect("heartbeat while final admission rejects focus");
        std::thread::yield_now();
        progress = session.snapshot_lite();
    }
    assert!(progress.is_paused, "focus rejection must enter focus pause");
    assert!(!progress.has_terminal_error);
    assert_eq!(
        send_calls.load(Ordering::Acquire),
        0,
        "focus-required final admission must make zero musical sender attempts"
    );

    session
        .quit()
        .expect("quit after focus rejection was observed");
    assert!(
        session
            .join(Duration::from_secs(5))
            .expect("join after focus loss")
    );
    let terminal = session.snapshot();
    assert_eq!(terminal.status, EnginePollStatus::Quit.as_str());
    assert_eq!(terminal.terminal_trigger_reason.as_deref(), Some("quit"));
    assert!(terminal.terminal_error.is_none());
    assert_eq!(terminal.precision_packet_attempts, 0);
    assert_eq!(terminal.final_gate_focus_losses, 1);
    assert_eq!(hook.final_gate_focus_rejection_count_for_test(), 1);
    assert_eq!(terminal.final_gate_target_changes, 0);
    assert_eq!(terminal.final_gate_control_rejections, 0);
    assert_eq!(terminal.final_gate_lease_expirations, 0);
    assert_eq!(terminal.final_release_obligation_mask, 0);
    assert_eq!(terminal.release_attempts_total, 0);
    assert_eq!(send_calls.load(Ordering::Acquire), 0);
}

#[test]
fn startup_panic_is_contained_before_armed_and_produces_error_not_finished() {
    let hook = Arc::new(StartupOrderingHook::default());
    hook.panic_at_startup_checkpoint(StartupCheckpoint::BeforeReady);
    let send_calls = Arc::new(AtomicU64::new(0));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    let mut options = test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.startup_ordering_hook = Some(hook);
    let session = NativeDispatchSession::new(options).expect("panic test session admission");
    session.arm(100_000).expect("panic test arm request");
    assert!(
        session
            .join(Duration::from_secs(5))
            .expect("panic worker join")
    );

    let snapshot = session.snapshot();
    assert_eq!(snapshot.status, EnginePollStatus::Panicked.as_str());
    assert_eq!(snapshot.outcome.as_deref(), Some("error"));
    assert_eq!(
        snapshot.terminal_trigger_reason.as_deref(),
        Some("worker_panic")
    );
    assert!(!snapshot.startup_ready);
    assert!(!snapshot.startup_armed);
    assert_eq!(session.epoch_qpc_for_test(), QpcTicks::ZERO);
    assert_eq!(send_calls.load(Ordering::Acquire), 0);
}

#[test]
fn worker_and_watchdog_spawn_failures_publish_error_not_finished() {
    for fail_watchdog in [false, true] {
        let hook = Arc::new(StartupOrderingHook::default());
        if fail_watchdog {
            hook.fail_next_watchdog_spawn();
        } else {
            hook.fail_next_worker_spawn();
        }
        let send_calls = Arc::new(AtomicU64::new(0));
        let mut fault_script = FaultInjectionScript::none();
        fault_script.send_call_count = Some(Arc::clone(&send_calls));
        let mut options = test_session_options(
            startup_boundary_schedule(),
            1,
            BackendConfig::Mock {
                latency_base_us: 0,
                latency_per_key_us: 0,
                fault_script,
            },
        );
        options.startup_ordering_hook = Some(Arc::clone(&hook));
        if fail_watchdog {
            options.wait.supervisor_lease_timeout_us = 100_000;
        }
        let session = NativeDispatchSession::new(options).expect("spawn-failure session");
        assert!(session.arm(50_000).is_err());
        assert!(
            session
                .join(Duration::from_secs(2))
                .expect("spawn-failure join")
        );
        let snapshot = session.snapshot();
        assert_eq!(snapshot.status, EnginePollStatus::Error.as_str());
        assert_eq!(snapshot.outcome.as_deref(), Some("error"));
        assert_eq!(
            snapshot.terminal_trigger_reason.as_deref(),
            Some(if fail_watchdog {
                "startup_watchdog_spawn_failure"
            } else {
                "startup_worker_spawn_failure"
            })
        );
        assert!(!snapshot.startup_ready);
        assert_eq!(send_calls.load(Ordering::Acquire), 0);
        assert_eq!(session.spawn_handles_present_for_test(), (false, false));
    }
}

#[test]
fn observer_creation_failure_runs_admission_cleanup_without_ready_or_input() {
    let hook = Arc::new(StartupOrderingHook::default());
    hook.fail_next_observer_spawn();
    let send_calls = Arc::new(AtomicU64::new(0));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    let mut options = test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.profile = DispatchProfile::MockTest;
    options.startup_ordering_hook = Some(hook);
    let session = NativeDispatchSession::new(options).expect("observer failure session");
    session.arm(50_000).expect("worker arm request");
    assert!(
        session
            .join(Duration::from_secs(5))
            .expect("observer failure join")
    );

    let snapshot = session.snapshot();
    assert_eq!(snapshot.status, EnginePollStatus::Error.as_str());
    assert_eq!(snapshot.outcome.as_deref(), Some("error"));
    assert_eq!(
        snapshot.terminal_trigger_reason.as_deref(),
        Some("startup_failure")
    );
    assert!(!snapshot.startup_ready);
    assert_eq!(session.epoch_qpc_for_test(), QpcTicks::ZERO);
    assert_eq!(send_calls.load(Ordering::Acquire), 0);
}

#[test]
fn startup_epoch_qpc_conversion_failure_stays_unarmed_and_preserves_cleanup() {
    let hook = Arc::new(StartupOrderingHook::default());
    hook.fail_next_startup_epoch_conversion();
    let send_calls = Arc::new(AtomicU64::new(0));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    let mut options = test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.startup_ordering_hook = Some(hook);
    let session = NativeDispatchSession::new(options).expect("QPC conversion session");
    session.arm(100_000).expect("worker startup request");
    assert!(
        session
            .join(Duration::from_secs(5))
            .expect("conversion failure join")
    );

    let snapshot = session.snapshot();
    assert_eq!(snapshot.status, EnginePollStatus::Error.as_str());
    assert_eq!(snapshot.outcome.as_deref(), Some("error"));
    assert_eq!(
        snapshot.terminal_trigger_reason.as_deref(),
        Some("startup_failure")
    );
    assert!(snapshot.startup_ready);
    assert!(!snapshot.startup_armed);
    assert_eq!(session.epoch_qpc_for_test(), QpcTicks::ZERO);
    assert_eq!(send_calls.load(Ordering::Acquire), 0);
    let release = snapshot.release_outcome.expect("admission cleanup outcome");
    assert!(release.released_successfully);
    assert_eq!(snapshot.release_attempts_total, u64::from(release.attempts));
}

#[test]
fn unrepresentable_preroll_qpc_conversion_is_rejected_before_worker_start() {
    let session = NativeDispatchSession::new(test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    ))
    .expect("QPC conversion session admission");
    let error = session
        .arm(u64::MAX)
        .expect_err("unrepresentable QPC duration");
    assert!(error.contains("pre-roll conversion failed"));
    assert_eq!(session.epoch_qpc_for_test(), QpcTicks::ZERO);
    assert_eq!(session.snapshot().status, EnginePollStatus::Ready.as_str());
    assert_eq!(session.terminal_outcome(), None);
}

#[test]
fn focus_loss_during_post_wait_hook_never_sends_physical_down() {
    let hook = Arc::new(StartupOrderingHook::default());
    hook.arm_startup_checkpoint(StartupCheckpoint::FirstDownAdmission, 1);
    let send_calls = Arc::new(AtomicU64::new(0));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_calls));

    let mut options = test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.profile = DispatchProfile::MockTest;
    options.focus.require_focus = true;
    options.startup_ordering_hook = Some(Arc::clone(&hook));
    let session = Arc::new(NativeDispatchSession::new(options).expect("session created"));
    let session_for_hook = Arc::clone(&session);

    let _foreground_override_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    session.bind_initial_target_for_test(123);
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(123));
    session.set_focus_hint(true);
    session.arm(0).expect("session arm");

    assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(1)));
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(456));
    session_for_hook.set_focus_hint(false);
    hook.release_startup_checkpoint();

    let _ = session.quit();
    let _ = session.join(Duration::from_millis(500));
    sky_dispatch_win32::focus::set_foreground_window_for_test(None);
    assert_eq!(
        send_calls.load(Ordering::Acquire),
        0,
        "physical send must NEVER be called when focus is lost during the post-wait hook"
    );
}

#[test]
fn test_fixed_spin_override_preserves_production_waiter_and_controls() {
    for threshold_us in [0_u64, 250, 500, 1_000] {
        let mut options = test_session_options(
            startup_boundary_schedule(),
            1,
            BackendConfig::Mock {
                latency_base_us: 0,
                latency_per_key_us: 0,
                fault_script: FaultInjectionScript::none(),
            },
        );
        options.profile = DispatchProfile::Production;
        options.wait.test_wait_policy = crate::engine::TestWaitPolicy::ProductionFixed;
        options.wait.test_spin_threshold_us = Some(threshold_us);
        let session = NativeDispatchSession::new(options).expect("fixed override admission");
        session.arm(50_000).expect("arm fixed override");
        assert!(
            session
                .join(Duration::from_secs(5))
                .expect("join fixed override"),
            "fixed override threshold={threshold_us} must finish"
        );
        let snap = session.snapshot();
        assert_eq!(snap.status, EnginePollStatus::Finished.as_str());
        assert_eq!(snap.wait_strategy_acquired, "event+high_resolution_timer");
        assert_eq!(snap.spin_threshold_source, "test_fixed_override");
        assert_eq!(snap.effective_spin_threshold_us, threshold_us);
        assert_eq!(snap.final_release_obligation_mask, 0);
    }

    // Pre-arm quit still aborts cleanly with zero physical send under fixed 1000 us policy.
    let send_calls = Arc::new(AtomicU64::new(0));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    let mut quit_opts = test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    quit_opts.profile = DispatchProfile::Production;
    quit_opts.wait.test_wait_policy = crate::engine::TestWaitPolicy::ProductionFixed;
    quit_opts.wait.test_spin_threshold_us = None;
    let quit_session = NativeDispatchSession::new(quit_opts).expect("quit admission");
    quit_session.quit().expect("quit before arm");
    let _ = quit_session.arm(50_000);
    assert!(
        quit_session
            .join(Duration::from_secs(5))
            .expect("join quit")
    );
    let quit_snap = quit_session.snapshot();
    assert_eq!(quit_snap.status, EnginePollStatus::Quit.as_str());
    assert_eq!(send_calls.load(Ordering::Acquire), 0);
}

type ObservedBackoffWait = (usize, Result<bool, u32>, u64);

#[derive(Debug)]
struct BackoffWaitGateObserver {
    target_attempt_idx: usize,
    armed: std::sync::atomic::AtomicBool,
    armed_tx: std::sync::Mutex<Option<std::sync::mpsc::Sender<()>>>,
    release_rx: std::sync::Mutex<Option<std::sync::mpsc::Receiver<()>>>,
    observed: std::sync::Mutex<Vec<ObservedBackoffWait>>,
}

impl BackoffWaitGateObserver {
    fn new(
        target_attempt_idx: usize,
    ) -> (
        Arc<Self>,
        std::sync::mpsc::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (armed_tx, armed_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        (
            Arc::new(Self {
                target_attempt_idx,
                armed: std::sync::atomic::AtomicBool::new(false),
                armed_tx: std::sync::Mutex::new(Some(armed_tx)),
                release_rx: std::sync::Mutex::new(Some(release_rx)),
                observed: std::sync::Mutex::new(Vec::new()),
            }),
            armed_rx,
            release_tx,
        )
    }

    fn observed(&self) -> Vec<ObservedBackoffWait> {
        self.observed.lock().expect("observed waits").clone()
    }
}

impl sky_dispatch_win32::input::CleanupBackoffObserver for BackoffWaitGateObserver {
    fn before_wait(&self, attempt_idx: usize, _remaining: Duration) {
        if attempt_idx == self.target_attempt_idx && !self.armed.swap(true, Ordering::AcqRel) {
            if let Some(tx) = self.armed_tx.lock().expect("armed tx").take() {
                tx.send(())
                    .expect("wait-gate controller must receive the armed checkpoint");
            }
            if let Some(rx) = self.release_rx.lock().expect("release rx").take() {
                rx.recv_timeout(Duration::from_secs(5))
                    .expect("wait-gate controller must release the worker before watchdog expiry");
            }
        }
    }

    fn after_wait(
        &self,
        attempt_idx: usize,
        result: Result<bool, u32>,
        signal_generation_after: u64,
    ) {
        self.observed.lock().expect("observed waits").push((
            attempt_idx,
            result,
            signal_generation_after,
        ));
    }
}

fn two_chord_backoff_schedule() -> sky_dispatch_core::model::OnsetPlan {
    sky_dispatch_core::plan::build_onset_plan(
        &[
            OnsetChordInput {
                source_action_index: 0,
                scheduled_us: 0,
                scan_codes: smallvec::smallvec![0x15],
            },
            OnsetChordInput {
                source_action_index: 1,
                scheduled_us: 150_000,
                scan_codes: smallvec::smallvec![0x16],
            },
        ],
        &[0x15, 0x16],
        100_000,
    )
    .expect("valid two-chord schedule")
}

#[test]
fn worker_cleanup_backoff_consuming_event_preserves_resume_without_extra_down() {
    use crate::engine::{InjectedSendOutcome, MockSendInputCapture};
    use std::sync::Mutex;

    const TARGET_HWND: isize = 7711;
    const TARGET_PID: u32 = 4201;
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }
    let _reset = ForegroundReset;
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));

    let (observer, wait_armed_rx, release_wait_tx) = BackoffWaitGateObserver::new(1);
    let capture: Arc<Mutex<Vec<MockSendInputCapture>>> = Arc::new(Mutex::new(Vec::new()));
    let mut fault_script = FaultInjectionScript::none();
    // Call 0 = chord 0 Down; Call 1 = cleanup Up #1 (Zero -> enters 15 ms backoff);
    // Call 2 = cleanup Up #2 (Full).
    fault_script.entries.push((
        1,
        InjectedSendOutcome::Zero {
            latency_ticks: 0,
            win32_error: 5,
        },
    ));
    fault_script.cleanup_backoff_observer = Some(observer.clone());
    fault_script.send_input_capture = Some(Arc::clone(&capture));

    let startup_hook = Arc::new(StartupOrderingHook::default());
    startup_hook.arm_startup_checkpoint(StartupCheckpoint::FirstDownCommitted, 1);
    let mut options = test_session_options(
        two_chord_backoff_schedule(),
        2,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.focus.require_focus = true;
    options.startup_ordering_hook = Some(Arc::clone(&startup_hook));

    let session = NativeDispatchSession::new(options).expect("session admission");
    let _checkpoint_release = StartupCheckpointReleaseGuard(Arc::clone(&startup_hook));
    session.bind_initial_target_for_test(TARGET_HWND);
    session
        .bind_window_identity_authority_for_test(
            sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(
                TARGET_HWND,
                TARGET_PID,
            ),
            TARGET_PID,
        )
        .expect("bind mock focus owner");
    session.set_focus_hint(true);
    session.arm(0).expect("arm session");
    assert!(
        startup_hook.wait_for_startup_checkpoint(Duration::from_secs(5)),
        "chord 0 Down must commit before pause"
    );

    // Drop focus while chord 0 is held so Pause is acknowledged with pending cleanup.
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(9999));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(9999)));
    session.set_focus_hint(false);
    startup_hook.release_startup_checkpoint();
    let pause_deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if session.snapshot().is_paused {
            break;
        }
        assert!(
            Instant::now() < pause_deadline,
            "focus loss must pause worker"
        );
        std::thread::yield_now();
    }
    let pause_gen = session.pause_control_projection().0;

    // Restore focus so worker enters cleanup Up #1 -> 15 ms OwnedEvent backoff and
    // holds deterministically at before_wait(attempt_idx = 1).
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));
    session.set_focus_hint(true);
    wait_armed_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("worker reached cleanup retry backoff wait arm");

    // Publish Resume while worker is held at the backoff wait boundary, then release
    // into the real OwnedEvent::wait_timeout so cleanup deterministically consumes it.
    session
        .resume_for_generation(pause_gen)
        .expect("Resume for current pause generation");
    release_wait_tx
        .send(())
        .expect("release worker into OwnedEvent::wait_timeout");

    assert!(
        session
            .join(Duration::from_secs(5))
            .expect("worker must complete after Resume"),
        "worker must not stall after cleanup consumed the Resume interrupt"
    );
    let observed = observer.observed();
    assert!(
        observed
            .iter()
            .any(|&(attempt_idx, result, _)| attempt_idx == 1 && result == Ok(true)),
        "real OwnedEvent::wait_timeout in retry round 1 must prove signal consumption Ok(true): {observed:?}"
    );
    let snap = session.snapshot();
    assert_eq!(snap.status, EnginePollStatus::Finished.as_str());
    assert_eq!(snap.final_release_obligation_mask, 0);

    let events = capture.lock().expect("send capture");
    let down_masks: Vec<u16> = events
        .iter()
        .filter_map(|entry| match entry {
            MockSendInputCapture::Packet { packet, .. } if packet.down_mask != 0 => {
                Some(packet.down_mask)
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        down_masks,
        vec![0x0001, 0x0002],
        "each authored chord Down is emitted exactly once with no duplicate Down"
    );
}

#[test]
fn worker_cleanup_backoff_pending_resume_then_focus_loss_and_clean_pause_idle_wait() {
    use crate::engine::MockSendInputCapture;
    use std::sync::Mutex;

    // Part 1: Latched valid Resume is invalidated/blocked when a new focus-loss edge
    // arrives while the worker is inside probe-only cleanup retry backoff (real OwnedEvent).
    {
        const TARGET_HWND: isize = 7712;
        const TARGET_PID: u32 = 4202;
        let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
        struct ForegroundReset;
        impl Drop for ForegroundReset {
            fn drop(&mut self) {
                sky_dispatch_win32::focus::set_foreground_window_for_test(None);
                sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
            }
        }
        let _reset = ForegroundReset;
        sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
        sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));

        let (observer, wait_armed_rx, release_wait_tx) = BackoffWaitGateObserver::new(1);
        let capture: Arc<Mutex<Vec<MockSendInputCapture>>> = Arc::new(Mutex::new(Vec::new()));
        let force_inconclusive = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let mut fault_script = FaultInjectionScript::none();
        fault_script.force_inconclusive_probe = Some(Arc::clone(&force_inconclusive));
        fault_script.cleanup_backoff_observer = Some(observer.clone());
        fault_script.send_input_capture = Some(Arc::clone(&capture));

        let startup_hook = Arc::new(StartupOrderingHook::default());
        startup_hook.arm_startup_checkpoint(StartupCheckpoint::FirstDownCommitted, 1);
        let mut options = test_session_options(
            two_chord_backoff_schedule(),
            2,
            BackendConfig::Mock {
                latency_base_us: 0,
                latency_per_key_us: 0,
                fault_script,
            },
        );
        options.focus.require_focus = true;
        options.startup_ordering_hook = Some(Arc::clone(&startup_hook));

        let session = NativeDispatchSession::new(options).expect("session admission");
        let _checkpoint_release = StartupCheckpointReleaseGuard(Arc::clone(&startup_hook));
        session.bind_initial_target_for_test(TARGET_HWND);
        session
            .bind_window_identity_authority_for_test(
                sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(
                    TARGET_HWND,
                    TARGET_PID,
                ),
                TARGET_PID,
            )
            .expect("bind mock focus owner");
        session.set_focus_hint(true);
        session.arm(0).expect("arm session");
        assert!(startup_hook.wait_for_startup_checkpoint(Duration::from_secs(5)));

        // Focus loss acknowledges pause with pending obligation.
        sky_dispatch_win32::focus::set_foreground_window_for_test(Some(9998));
        sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(9998)));
        session.set_focus_hint(false);
        startup_hook.release_startup_checkpoint();
        let pause_deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if session.snapshot().is_paused {
                break;
            }
            assert!(
                Instant::now() < pause_deadline,
                "initial focus loss must pause worker"
            );
            std::thread::yield_now();
        }
        let gen_before = session.pause_control_projection().0;

        // Latch a valid Resume BEFORE focus returns, then return focus so worker enters
        // probe-only retry backoff (Up #1 succeeds -> probe #1 Inconclusive -> before_wait(1)).
        session
            .resume_for_generation(gen_before)
            .expect("valid background Resume latched");
        assert_eq!(session.pause_control_projection(), (gen_before, true));
        sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
        sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));
        session.set_focus_hint(true);
        wait_armed_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("worker reached probe-only cleanup retry backoff");

        // Trigger a newer focus-loss edge while held at before_wait(1). The newer
        // generation invalidates the old Resume before cleanup consumes the coalesced
        // interrupt through the real OwnedEvent::wait_timeout.
        sky_dispatch_win32::focus::set_foreground_window_for_test(Some(9999));
        sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(9999)));
        session.set_focus_hint(false);
        let changed_generation_deadline = Instant::now() + Duration::from_secs(5);
        let gen_after_loss = loop {
            let (generation, pending) = session.pause_control_projection();
            if generation > gen_before {
                assert!(
                    !pending,
                    "new focus generation must clear stale Resume intent"
                );
                break generation;
            }
            assert!(
                Instant::now() < changed_generation_deadline,
                "focus-loss edge must advance the pause generation while cleanup is gated"
            );
            std::thread::yield_now();
        };
        assert_eq!(
            session.resume_disposition(gen_before),
            crate::engine::ResumeDisposition::Superseded,
            "focus-loss generation must supersede the old Resume"
        );
        release_wait_tx
            .send(())
            .expect("release worker into OwnedEvent::wait_timeout");

        let wait_observation_deadline = Instant::now() + Duration::from_secs(5);
        let observed = loop {
            let observed = observer.observed();
            if observed
                .iter()
                .any(|&(attempt_idx, result, _)| attempt_idx == 1 && result == Ok(true))
            {
                break observed;
            }
            assert!(
                Instant::now() < wait_observation_deadline,
                "real OwnedEvent wait must visibly report the coalesced focus-loss interrupt; observed={observed:?}"
            );
            std::thread::yield_now();
        };
        assert!(
            observed
                .iter()
                .any(|&(attempt_idx, result, _)| attempt_idx == 1 && result == Ok(true)),
            "probe-only retry round 1 must consume the coalesced focus-loss interrupt: {observed:?}"
        );
        let cleanup_failure_deadline = Instant::now() + Duration::from_secs(5);
        let terminal_error = loop {
            if let Some(error) = session.snapshot().terminal_error {
                break error;
            }
            assert!(
                Instant::now() < cleanup_failure_deadline,
                "focus-loss cleanup must publish its terminal fail-closed result"
            );
            std::thread::yield_now();
        };
        assert!(
            terminal_error.contains("tracked safety cleanup admission withheld: tracked cleanup origin is not foreground")
                && terminal_error.contains("probe=Inconclusive(1)"),
            "Inconclusive probe evidence does not satisfy the current resumable-focus predicate; preserve the precise failure: {terminal_error}"
        );
        assert_eq!(
            session.pause_control_projection(),
            (gen_after_loss, false),
            "terminal cleanup must preserve the newer focus generation with no stale Resume intent"
        );

        // Focus return alone cannot consume the invalidated intent or emit another
        // Down after the fail-closed terminal result.
        sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
        sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));
        session.set_focus_hint(true);
        std::thread::sleep(Duration::from_millis(25));
        let new_downs_before_resume = capture.lock().expect("send capture").iter().filter(|entry| {
            matches!(entry, MockSendInputCapture::Packet { packet, .. } if packet.down_mask != 0)
        }).count();
        assert_eq!(
            new_downs_before_resume, 1,
            "focus return without fresh Resume must not emit Down"
        );
        assert!(
            session
                .join(Duration::from_secs(5))
                .expect("terminal cleanup must join")
        );
        let events = capture.lock().expect("send capture");
        let down_masks: Vec<u16> = events
            .iter()
            .filter_map(|entry| match entry {
                MockSendInputCapture::Packet { packet, .. } if packet.down_mask != 0 => {
                    Some(packet.down_mask)
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            down_masks,
            vec![0x0001],
            "stale Resume and focus return must never emit chord 1 Down after terminal cleanup failure"
        );
    }

    // Part 2: After clean focus-return reconciliation, worker enters indefinite PauseWait,
    // observes a bounded 60 ms idle interval with zero periodic timer wakes, then exits on Stop.
    {
        const TARGET_HWND: isize = 7714;
        const TARGET_PID: u32 = 4204;
        let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
        struct ForegroundReset;
        impl Drop for ForegroundReset {
            fn drop(&mut self) {
                sky_dispatch_win32::focus::set_foreground_window_for_test(None);
                sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
            }
        }
        let _reset = ForegroundReset;
        sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
        sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));

        let capture: Arc<Mutex<Vec<MockSendInputCapture>>> = Arc::new(Mutex::new(Vec::new()));
        let mut fault_script = FaultInjectionScript::none();
        fault_script.send_input_capture = Some(Arc::clone(&capture));

        let startup_hook = Arc::new(StartupOrderingHook::default());
        startup_hook.arm_startup_checkpoint(StartupCheckpoint::FirstDownCommitted, 1);
        let mut options = test_session_options(
            two_chord_backoff_schedule(),
            2,
            BackendConfig::Mock {
                latency_base_us: 0,
                latency_per_key_us: 0,
                fault_script,
            },
        );
        options.focus.require_focus = true;
        options.startup_ordering_hook = Some(Arc::clone(&startup_hook));

        let session = NativeDispatchSession::new(options).expect("session admission");
        let _checkpoint_release = StartupCheckpointReleaseGuard(Arc::clone(&startup_hook));
        session.bind_initial_target_for_test(TARGET_HWND);
        session
            .bind_window_identity_authority_for_test(
                sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(
                    TARGET_HWND,
                    TARGET_PID,
                ),
                TARGET_PID,
            )
            .expect("bind mock focus owner");
        session.set_focus_hint(true);
        session.arm(0).expect("arm session");
        assert!(startup_hook.wait_for_startup_checkpoint(Duration::from_secs(5)));

        sky_dispatch_win32::focus::set_foreground_window_for_test(Some(9998));
        sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(9998)));
        session.set_focus_hint(false);
        startup_hook.release_startup_checkpoint();
        let pause_deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if session.snapshot().is_paused {
                break;
            }
            assert!(
                Instant::now() < pause_deadline,
                "focus loss must pause worker"
            );
            std::thread::yield_now();
        }

        // Return focus without Resume: cleanup reconciles and worker enters indefinite PauseWait.
        startup_hook.arm_startup_checkpoint(StartupCheckpoint::PauseWait, 1);
        sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
        sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));
        session.set_focus_hint(true);
        assert!(startup_hook.wait_for_startup_checkpoint(Duration::from_secs(5)));
        let wakes_at_pause = session.snapshot().idle_wake_count;
        startup_hook.release_startup_checkpoint();

        // Observe a bounded 60 ms idle interval while clean paused; worker must not poll.
        std::thread::sleep(Duration::from_millis(60));
        assert!(session.snapshot().is_paused);

        session.quit().expect("quit clean paused worker");
        assert!(
            session
                .join(Duration::from_secs(5))
                .expect("clean paused worker must exit promptly on quit")
        );
        let final_snap = session.snapshot();
        assert_eq!(final_snap.status, EnginePollStatus::Quit.as_str());
        assert_eq!(final_snap.final_release_obligation_mask, 0);
        assert!(
            final_snap.idle_wake_count <= wakes_at_pause.saturating_add(1),
            "clean paused worker performed zero periodic timer wakes over 60 ms idle interval"
        );
    }
}

#[test]
fn worker_cleanup_backoff_consuming_stop_exits_cleanly() {
    use crate::engine::{InjectedSendOutcome, MockSendInputCapture};
    use std::sync::Mutex;

    const TARGET_HWND: isize = 7713;
    const TARGET_PID: u32 = 4203;
    let _foreground_lock = sky_dispatch_win32::focus::lock_foreground_window_for_test();
    struct ForegroundReset;
    impl Drop for ForegroundReset {
        fn drop(&mut self) {
            sky_dispatch_win32::focus::set_foreground_window_for_test(None);
            sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
        }
    }
    let _reset = ForegroundReset;
    sky_dispatch_win32::focus::set_foreground_window_for_test(Some(TARGET_HWND));
    sky_dispatch_win32::focus::set_foreground_owner_for_test(Some(Some(TARGET_PID)));

    let (observer, wait_armed_rx, release_wait_tx) = BackoffWaitGateObserver::new(1);
    let capture: Arc<Mutex<Vec<MockSendInputCapture>>> = Arc::new(Mutex::new(Vec::new()));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.entries.push((
        1,
        InjectedSendOutcome::Zero {
            latency_ticks: 0,
            win32_error: 5,
        },
    ));
    fault_script.cleanup_backoff_observer = Some(observer.clone());
    fault_script.send_input_capture = Some(Arc::clone(&capture));

    let startup_hook = Arc::new(StartupOrderingHook::default());
    startup_hook.arm_startup_checkpoint(StartupCheckpoint::FirstDownCommitted, 1);
    let mut options = test_session_options(
        two_chord_backoff_schedule(),
        2,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.focus.require_focus = true;
    options.startup_ordering_hook = Some(Arc::clone(&startup_hook));

    let session = NativeDispatchSession::new(options).expect("session admission");
    let _checkpoint_release = StartupCheckpointReleaseGuard(Arc::clone(&startup_hook));
    session.bind_initial_target_for_test(TARGET_HWND);
    session
        .bind_window_identity_authority_for_test(
            sky_dispatch_win32::focus::WindowIdentityAuthority::synthetic_for_test(
                TARGET_HWND,
                TARGET_PID,
            ),
            TARGET_PID,
        )
        .expect("bind mock focus owner");
    session.set_focus_hint(true);
    session.arm(0).expect("arm session");
    assert!(startup_hook.wait_for_startup_checkpoint(Duration::from_secs(5)));

    session.pause().expect("pause session");
    startup_hook.release_startup_checkpoint();
    wait_armed_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("worker reached cleanup retry backoff wait arm");

    // Issue Stop (quit) while held at before_wait(1), then release into real
    // OwnedEvent::wait_timeout so cleanup deterministically consumes the Stop signal.
    session.quit().expect("quit during cleanup backoff");
    release_wait_tx
        .send(())
        .expect("release worker into OwnedEvent::wait_timeout");
    assert!(
        session
            .join(Duration::from_secs(5))
            .expect("worker must exit promptly on Stop during cleanup backoff")
    );
    let observed = observer.observed();
    assert!(
        observed
            .iter()
            .any(|&(attempt_idx, result, _)| attempt_idx == 1 && result == Ok(true)),
        "real OwnedEvent::wait_timeout in retry round 1 must prove Stop signal consumption Ok(true): {observed:?}"
    );
    let snap = session.snapshot();
    assert_eq!(snap.status, EnginePollStatus::Quit.as_str());
    assert_eq!(snap.final_release_obligation_mask, 0);

    let events = capture.lock().expect("send capture");
    let down_masks: Vec<u16> = events
        .iter()
        .filter_map(|entry| match entry {
            MockSendInputCapture::Packet { packet, .. } if packet.down_mask != 0 => {
                Some(packet.down_mask)
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        down_masks,
        vec![0x0001],
        "Stop during cleanup backoff must emit no further musical Down"
    );
}
