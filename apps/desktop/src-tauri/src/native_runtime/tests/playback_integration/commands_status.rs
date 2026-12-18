use super::*;

#[cfg(feature = "tauri-test")]
#[test]
fn armed_preroll_pause_projects_paused_and_accepts_explicit_resume() {
    use sky_player::engine::{
        EnginePollStatus, ResumeDisposition, StartupCheckpoint, StartupOrderingHook,
    };

    let hook = Arc::new(StartupOrderingHook::default());
    hook.arm_startup_checkpoint(StartupCheckpoint::InitialWait, 1);
    let player = terminal_projection_session(0, 5_100_000, Some(Arc::clone(&hook)));
    // Keep the resumed pre-roll observable under a loaded CI scheduler; this
    // test stops the worker as soon as it confirms the committed transition.
    player.arm(5_000_000).expect("start armed pre-roll");
    assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(5)));
    assert_eq!(player.poll_state().status, EnginePollStatus::Preroll);

    let active = Arc::new(terminal_projection_active(Arc::clone(&player)));
    *active.state.lock().expect("native playback state") = PlaybackSessionState::Starting;
    let service = NativePlaybackService::new(ActivityCoordinator::default());
    *service.active.lock().expect("active playback") = Some(active.clone());
    let events = Arc::new(Mutex::new(NativeEventHub::default()));

    let pause = service
        .command(
            "playback.pause",
            active.session_id.clone(),
            0,
            Arc::clone(&events),
        )
        .expect("Pause is admitted for armed pre-roll");
    assert!(pause.accepted);
    assert_eq!(pause.pending_command, Some(PlaybackPendingControl::Pause));
    hook.release_startup_checkpoint();

    let paused_deadline = Instant::now() + Duration::from_secs(2);
    let paused = loop {
        let poll = player.poll_state();
        if poll.status == EnginePollStatus::Paused {
            break poll;
        }
        assert!(
            Instant::now() < paused_deadline,
            "Pause was not acknowledged: {poll:?}"
        );
        thread::yield_now();
    };
    assert!(paused.pre_roll_remaining_us > 0);
    assert!(player.pause_request_is_acknowledged(pause.control.pause_generation));

    *active.state.lock().expect("native playback state") = PlaybackSessionState::Paused;
    let pause_pending = active.pending.lock().expect("pending control").unwrap();
    assert_eq!(pause_pending.command, PlaybackPendingControl::Pause);
    assert!(clear_pending_if_matches(&active.pending, pause_pending));

    let resume = service
        .command(
            "playback.resume",
            active.session_id.clone(),
            pause.control.pause_generation,
            Arc::clone(&events),
        )
        .expect("Resume is admitted for acknowledged pre-roll pause");
    assert!(resume.accepted);
    assert_eq!(resume.pending_command, Some(PlaybackPendingControl::Resume));

    let resumed_deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let poll = player.poll_state();
        if player.resume_disposition(resume.control.pause_generation)
            == ResumeDisposition::Committed
            && poll.status == EnginePollStatus::Preroll
        {
            assert!(poll.pre_roll_remaining_us > 0);
            break;
        }
        assert!(
            Instant::now() < resumed_deadline,
            "Resume did not commit: {poll:?}"
        );
        thread::yield_now();
    }

    let resume_pending = active.pending.lock().expect("pending control").unwrap();
    assert_eq!(resume_pending.command, PlaybackPendingControl::Resume);
    assert!(clear_pending_if_matches(&active.pending, resume_pending));
    player.quit().expect("stop resumed test session");
    assert!(player.join(Duration::from_secs(5)).expect("worker join"));
}

#[cfg(feature = "tauri-test")]
#[test]
fn native_startup_projection_keeps_ready_worker_starting_until_armed_publication() {
    use sky_player::engine::{EnginePollStatus, StartupCheckpoint, StartupOrderingHook};

    let hook = Arc::new(StartupOrderingHook::default());
    hook.arm_startup_checkpoint(StartupCheckpoint::ReadyToArmed, 1);
    let session = terminal_projection_session(0, 5_100_000, Some(Arc::clone(&hook)));
    session
        .arm(300_000)
        .expect("start native projection worker");
    assert!(hook.wait_for_startup_checkpoint(Duration::from_secs(15)));

    let engine = session.snapshot();
    let poll = session.poll_state();
    assert!(engine.startup_ready);
    assert!(!engine.startup_armed);
    assert_eq!(engine.status, EnginePollStatus::Preparing.as_str());
    assert_eq!(engine.elapsed_us, 0);
    assert_eq!(engine.pre_roll_remaining_us, 0);
    assert_eq!(poll.status, EnginePollStatus::Preparing);
    assert_eq!(poll.elapsed_us, 0);
    assert_eq!(poll.pre_roll_remaining_us, 0);

    let active = terminal_projection_active(Arc::clone(&session));
    *active.state.lock().expect("native playback state") = PlaybackSessionState::Starting;
    let events = Arc::new(Mutex::new(NativeEventHub::default()));
    publish_playback_state(
        &events,
        &active,
        playback_event_state(poll.status),
        None,
        None,
    )
    .expect("publish preparing playback state");
    publish_playback_snapshot(
        &events,
        &active,
        poll.elapsed_us,
        poll.pre_roll_remaining_us,
        poll.status,
    )
    .expect("publish preparing playback snapshot");
    let events = events.lock().expect("native projection events");
    let buffered = events.buffered_for_test();
    let snapshot = buffered
        .iter()
        .find_map(|event| match event {
            UiEvent::PlaybackSnapshot { payload, .. } => Some(payload),
            _ => None,
        })
        .expect("preparing playback snapshot");
    assert_eq!(snapshot.state, PlaybackEventState::Starting);
    assert_eq!(snapshot.current_us, 0);
    assert_eq!(snapshot.pre_roll_remaining_us, 0);
    assert_eq!(snapshot.focus_state, PlaybackFocusState::Waiting);
    assert_eq!(snapshot.health, PlaybackHealthState::Healthy);
    assert!(matches!(
        buffered.front(),
        Some(UiEvent::PlaybackStateChanged { payload, .. })
            if payload.state == PlaybackEventState::Starting
    ));
    drop(events);

    hook.release_startup_checkpoint();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !session.snapshot().startup_armed {
        assert!(Instant::now() < deadline, "worker did not publish Armed");
        thread::yield_now();
    }
    let armed = session.snapshot();
    assert!(armed.startup_ready);
    assert!(armed.startup_armed);
    assert_eq!(armed.status, EnginePollStatus::Preroll.as_str());
    assert!(armed.pre_roll_remaining_us > 0);
    assert!(armed.pre_roll_remaining_us > 0);

    session.quit().expect("stop armed projection worker");
    assert!(
        session
            .join(Duration::from_secs(5))
            .expect("projection worker join")
    );
}

#[test]
fn terminal_stop_returns_the_stored_terminal_state() {
    for terminal_state in [PlaybackSessionState::Finished, PlaybackSessionState::Failed] {
        let service = NativePlaybackService::new(ActivityCoordinator::default());
        *service.last_terminal.lock().expect("terminal state") = Some(PlaybackTerminalStatusDto {
            session_id: "a".repeat(32),
            prepared_id: "b".repeat(32),
            song_id: "song-a".into(),
            state: terminal_state,
            outcome: None,
            failure_code: None,
            failure_message: None,
            terminal_release_verified: None,
            release_obligation_mask: None,
        });
        let acknowledgement = service
            .command(
                "playback.stop",
                "a".repeat(32),
                0,
                Arc::new(Mutex::new(NativeEventHub::default())),
            )
            .expect("terminal stop is idempotent");
        assert_eq!(acknowledgement.state, terminal_state);
        assert!(acknowledgement.accepted);
    }
}

#[test]
fn playback_status_tracks_active_ownership_through_the_retirement_barrier() {
    let service = NativePlaybackService::new(ActivityCoordinator::default());
    let active = active_for_control(PlaybackSessionState::Playing, None);
    *service.active.lock().expect("active slot") = Some(active.clone());

    let active_status = service.status().expect("active playback status");
    assert_eq!(
        active_status.active,
        Some(PlaybackActiveStatusDto {
            session_id: active.session_id.clone(),
            seq: 0,
            prepared_id: active.prepared_id.clone(),
            song_id: active.song_id.clone(),
            title: active.title.clone(),
            state: PlaybackSessionState::Playing,
            control: active.control_projection(),
        })
    );
    assert!(active_status.last_terminal.is_none());

    *active.state.lock().expect("playback state") = PlaybackSessionState::Finished;
    release_terminal_ownership(
        &service.active,
        &service.last_terminal,
        &active,
        TerminalRetirement {
            quiescence: WorkerQuiescenceProof::NoWorkerStarted,
            release: TerminalReleaseEvidence::NotRequired,
            publication: PlaybackTerminalPublication::Finished {
                outcome: "finished".into(),
                message: "Playback finished".into(),
            },
        },
    )
    .expect("retirement barrier");
    let retired_status = service.status().expect("retired playback status");
    assert!(retired_status.active.is_none());
    assert_eq!(
        retired_status.last_terminal,
        Some(PlaybackTerminalStatusDto {
            session_id: active.session_id.clone(),
            prepared_id: active.prepared_id.clone(),
            song_id: active.song_id.clone(),
            state: PlaybackSessionState::Finished,
            outcome: Some("finished".into()),
            failure_code: None,
            failure_message: None,
            terminal_release_verified: None,
            release_obligation_mask: None,
        })
    );
}

#[test]
fn playback_status_preserves_prepared_identity_and_failure_details() {
    let service = NativePlaybackService::new(ActivityCoordinator::default());
    let active = active_for_control(PlaybackSessionState::Failed, None);
    *service.active.lock().expect("active slot") = Some(active.clone());
    let failure = PlaybackTerminalPublication::Failed {
        code: "target_not_found".into(),
        message: "Sky window was not found. Open Sky and try again.".into(),
    };

    release_terminal_ownership(
        &service.active,
        &service.last_terminal,
        &active,
        TerminalRetirement {
            quiescence: WorkerQuiescenceProof::NoWorkerStarted,
            release: TerminalReleaseEvidence::NotRequired,
            publication: failure,
        },
    )
    .expect("retirement barrier");

    let terminal = service
        .status()
        .expect("terminal status")
        .last_terminal
        .expect("retired failure");
    assert_eq!(terminal.session_id, active.session_id);
    assert_eq!(terminal.prepared_id, active.prepared_id);
    assert_eq!(terminal.failure_code.as_deref(), Some("target_not_found"));
    assert_eq!(
        terminal.failure_message.as_deref(),
        Some("Sky window was not found. Open Sky and try again.")
    );
}

#[test]
fn physical_startup_failures_have_actionable_classified_messages() {
    for (error, expected_code, expected_message) in [
        (
            "no admissible visible Sky window was found",
            "target_not_found",
            "Sky window was not found. Open Sky and make sure its window is visible, then try again.",
        ),
        (
            "target Sky process has higher integrity than Sky Auto Player; Windows UIPI can block SendInput",
            "target_integrity_mismatch",
            "Sky is running with higher Windows integrity than Sky Auto Player. Run both apps at the same permission level, then try again.",
        ),
        (
            "validated Sky window could not be focused",
            "target_focus_failed",
            "Sky's window could not be focused. Bring the Sky window to the foreground, then try again.",
        ),
        (
            "native schedule compilation failed",
            "native_worker_failed",
            "The native playback engine could not start. Try again; if it continues, restart Sky Auto Player.",
        ),
    ] {
        assert_eq!(
            physical_startup_failure(error),
            (expected_code, expected_message)
        );
    }
}

#[test]
fn skip_is_live_only_and_clears_pending_pause_or_resume() {
    use sky_player::engine::EnginePollStatus;

    let events = Arc::new(Mutex::new(NativeEventHub::default()));
    for (state, pending) in [
        (PlaybackSessionState::Starting, None),
        (
            PlaybackSessionState::Playing,
            Some(PlaybackPendingControl::Pause),
        ),
        (
            PlaybackSessionState::Paused,
            Some(PlaybackPendingControl::Resume),
        ),
    ] {
        let service = NativePlaybackService::new(ActivityCoordinator::default());
        let active = active_for_control(state, pending);
        *service.active.lock().expect("active") = Some(active.clone());
        let acknowledgement = service
            .command(
                "playback.skip",
                active.session_id.clone(),
                active.control_projection().pause_generation,
                events.clone(),
            )
            .expect("skip in live state");
        assert!(acknowledgement.accepted);
        assert_eq!(acknowledgement.pending_command, None);
        assert_eq!(
            active.dry_run_terminal_status(),
            Some(EnginePollStatus::Skipped)
        );
    }

    let service = NativePlaybackService::new(ActivityCoordinator::default());
    let active = active_for_control(PlaybackSessionState::Stopping, None);
    *service.active.lock().expect("active") = Some(active.clone());
    let error = service
        .command(
            "playback.skip",
            active.session_id.clone(),
            active.control_projection().pause_generation,
            events,
        )
        .expect_err("skip after stopping must be rejected");
    assert!(error.contains("live playback session"));
}

#[test]
fn repeated_pending_controls_and_invalid_transitions_match_command_contract() {
    let events = Arc::new(Mutex::new(NativeEventHub::default()));
    let service = NativePlaybackService::new(ActivityCoordinator::default());
    let active = active_for_control(
        PlaybackSessionState::Playing,
        Some(PlaybackPendingControl::Pause),
    );
    *service.active.lock().expect("active") = Some(active.clone());
    let repeated = service
        .command(
            "playback.pause",
            active.session_id.clone(),
            active.control_projection().pause_generation,
            events.clone(),
        )
        .expect("repeated pause");
    assert_eq!(repeated.reason.as_deref(), Some("already_pending"));

    let service = NativePlaybackService::new(ActivityCoordinator::default());
    let active = active_for_control(
        PlaybackSessionState::Paused,
        Some(PlaybackPendingControl::Pause),
    );
    *service.active.lock().expect("active") = Some(active.clone());
    let conflict = service
        .command(
            "playback.resume",
            active.session_id.clone(),
            active.control_projection().pause_generation,
            events.clone(),
        )
        .expect_err("resume conflicts with pending pause");
    assert!(conflict.contains("another playback control is awaiting acknowledgement"));

    let service = NativePlaybackService::new(ActivityCoordinator::default());
    let active = active_for_control(
        PlaybackSessionState::Paused,
        Some(PlaybackPendingControl::Resume),
    );
    *service.active.lock().expect("active") = Some(active.clone());
    let repeated = service
        .command(
            "playback.resume",
            active.session_id.clone(),
            active.control_projection().pause_generation,
            events.clone(),
        )
        .expect("repeated resume");
    assert_eq!(repeated.reason.as_deref(), Some("already_pending"));

    let service = NativePlaybackService::new(ActivityCoordinator::default());
    let active = active_for_control(
        PlaybackSessionState::Paused,
        Some(PlaybackPendingControl::Resume),
    );
    *service.active.lock().expect("active") = Some(active.clone());
    let cancelled = service
        .command(
            "playback.pause",
            active.session_id.clone(),
            active.control_projection().pause_generation,
            events.clone(),
        )
        .expect("manual Pause cancels a pending Resume");
    assert_eq!(cancelled.state, PlaybackSessionState::Paused);
    assert_eq!(cancelled.pending_command, None);

    let service = NativePlaybackService::new(ActivityCoordinator::default());
    let active = active_for_control(PlaybackSessionState::Paused, None);
    *service.active.lock().expect("active") = Some(active.clone());
    let repeated = service
        .command(
            "playback.pause",
            active.session_id.clone(),
            active.control_projection().pause_generation,
            events.clone(),
        )
        .expect("Pause is idempotent in the acknowledged Paused state");
    assert_eq!(repeated.reason.as_deref(), Some("already_paused"));

    let service = NativePlaybackService::new(ActivityCoordinator::default());
    let active = active_for_control(PlaybackSessionState::Starting, None);
    *service.active.lock().expect("active") = Some(active.clone());
    let pause_error = service
        .command(
            "playback.pause",
            active.session_id.clone(),
            active.control_projection().pause_generation,
            events.clone(),
        )
        .expect_err("pause before playing");
    assert!(pause_error.contains("pause requires a playing or resuming session"));

    let service = NativePlaybackService::new(ActivityCoordinator::default());
    let active = active_for_control(PlaybackSessionState::Playing, None);
    *service.active.lock().expect("active") = Some(active.clone());
    let resume_error = service
        .command(
            "playback.resume",
            active.session_id.clone(),
            active.control_projection().pause_generation,
            events.clone(),
        )
        .expect_err("resume before pause");
    assert!(resume_error.contains("resume requires a paused session"));

    let foreign_error = service
        .command("playback.stop", "f".repeat(32), 0, events)
        .expect_err("foreign session");
    assert!(foreign_error.contains("stale or foreign"));
}

#[test]
fn stale_supervisor_observation_cannot_clear_a_newer_pending_generation() {
    let old = PendingPlaybackControl {
        command: PlaybackPendingControl::Resume,
        generation: 4,
    };
    let newer = PendingPlaybackControl {
        command: PlaybackPendingControl::Resume,
        generation: 5,
    };
    let pending = Mutex::new(Some(old));

    let observed = pending
        .lock()
        .expect("first pending token")
        .expect("old pending control");
    *pending.lock().expect("replace pending token") = Some(newer);

    assert!(!clear_pending_if_matches(&pending, observed));
    assert_eq!(
        *pending.lock().expect("new pending token remains"),
        Some(newer)
    );
}

#[test]
fn manual_cancel_allows_a_fresh_resume_and_stop_retires_old_intent() {
    let events = Arc::new(Mutex::new(NativeEventHub::default()));
    let service = NativePlaybackService::new(ActivityCoordinator::default());
    let active = active_for_control(
        PlaybackSessionState::Paused,
        Some(PlaybackPendingControl::Resume),
    );
    *service.active.lock().expect("active") = Some(active.clone());
    let canceled_generation = active.control_projection().pause_generation;

    let cancelled = service
        .command(
            "playback.pause",
            active.session_id.clone(),
            canceled_generation,
            events.clone(),
        )
        .expect("manual Pause cancels the pending generation");
    assert_eq!(cancelled.pending_command, None);
    assert!(cancelled.control.pause_generation > canceled_generation);
    let delayed_resume = service
        .command(
            "playback.resume",
            active.session_id.clone(),
            canceled_generation,
            events.clone(),
        )
        .expect_err("delayed Resume cannot rebind after Pause supersedes its generation");
    assert!(delayed_resume.contains("pause generation is stale"));
    let fresh = service
        .command(
            "playback.resume",
            active.session_id.clone(),
            cancelled.control.pause_generation,
            events.clone(),
        )
        .expect("fresh Resume is not stuck behind the canceled token");
    assert_eq!(fresh.state, PlaybackSessionState::Playing);
    assert_eq!(fresh.pending_command, None);

    let active = active_for_control(
        PlaybackSessionState::Paused,
        Some(PlaybackPendingControl::Resume),
    );
    *service.active.lock().expect("replace active") = Some(active.clone());
    let stopped = service
        .command(
            "playback.stop",
            active.session_id.clone(),
            active.control_projection().pause_generation,
            events.clone(),
        )
        .expect("Stop retires the queued Resume");
    assert_eq!(stopped.state, PlaybackSessionState::Stopping);
    assert_eq!(stopped.pending_command, None);
    assert!(
        service
            .command(
                "playback.resume",
                active.session_id.clone(),
                active.control_projection().pause_generation,
                events,
            )
            .is_err()
    );
}

#[test]
fn command_ack_and_stop_lock_interleaving_is_bounded_and_stop_wins() {
    let service = Arc::new(NativePlaybackService::new(ActivityCoordinator::default()));
    let active = active_for_control(PlaybackSessionState::Paused, None);
    *service.active.lock().expect("active slot") = Some(active.clone());
    let events = Arc::new(Mutex::new(NativeEventHub::default()));
    let held_pending = active.pending.lock().expect("hold pending lock");

    let (ack_snapshot_tx, ack_snapshot_rx) = mpsc::channel();
    let (ack_result_tx, ack_result_rx) = mpsc::channel();
    let ack_active = active.clone();
    let ack_session_id = active.session_id.clone();
    let ack_thread = thread::spawn(move || {
        let result =
            active_command_ack_with_checkpoint(&ack_active, ack_session_id, None, None, || {
                ack_snapshot_tx
                    .send(())
                    .expect("signal scoped state snapshot")
            });
        ack_result_tx
            .send(result)
            .expect("send command acknowledgement");
    });

    ack_snapshot_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("ACK reached the point before reading pending control");
    assert!(
        active.state.try_lock().is_ok(),
        "ACK must release state before it can wait for pending"
    );

    let (pause_started_tx, pause_started_rx) = mpsc::channel();
    let (pause_result_tx, pause_result_rx) = mpsc::channel();
    let pause_service = Arc::clone(&service);
    let pause_active = active.clone();
    let pause_events = Arc::clone(&events);
    let pause_thread = thread::spawn(move || {
        pause_started_tx.send(()).expect("signal concurrent Pause");
        let result = pause_service.command(
            "playback.pause",
            pause_active.session_id.clone(),
            pause_active.control_projection().pause_generation,
            pause_events,
        );
        pause_result_tx.send(result).expect("send Pause result");
    });
    pause_started_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("concurrent Pause thread started");

    let (stop_result_tx, stop_result_rx) = mpsc::channel();
    let stop_service = Arc::clone(&service);
    let stop_active = active.clone();
    let stop_events = Arc::clone(&events);
    let stop_thread = thread::spawn(move || {
        let result = stop_service.command(
            "playback.stop",
            stop_active.session_id.clone(),
            stop_active.control_projection().pause_generation,
            stop_events,
        );
        stop_result_tx.send(result).expect("send Stop result");
    });

    let stop_deadline = Instant::now() + Duration::from_secs(3);
    while !active.stop_requested.load(Ordering::Acquire) {
        assert!(
            Instant::now() < stop_deadline,
            "Stop did not establish precedence"
        );
        thread::yield_now();
    }
    drop(held_pending);

    assert!(
        ack_result_rx
            .recv_timeout(Duration::from_secs(3))
            .expect("ACK completes after pending unlock")
            .expect("ACK succeeds")
            .accepted
    );
    let pause_error = pause_result_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("Pause completes after pending unlock")
        .expect_err("Stop has precedence over concurrent Pause");
    assert!(pause_error.contains("playback is stopping"));
    let stopped = stop_result_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("Stop completes after pending unlock")
        .expect("Stop acknowledgement");
    assert_eq!(stopped.state, PlaybackSessionState::Stopping);
    assert_eq!(stopped.pending_command, None);
    assert_eq!(
        *active.state.lock().expect("final state"),
        PlaybackSessionState::Stopping
    );

    ack_thread.join().expect("ACK thread joined");
    pause_thread.join().expect("Pause thread joined");
    stop_thread.join().expect("Stop thread joined");
}
