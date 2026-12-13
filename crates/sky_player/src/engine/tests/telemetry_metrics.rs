use super::support::*;
use super::*;

fn trace_span_us(
    qpc_clock: sky_dispatch_win32::clock::QpcClock,
    start: Option<u64>,
    end: Option<u64>,
) -> Option<u64> {
    let ticks = end?.checked_sub(start?)?;
    qpc_clock
        .duration_to_us(sky_dispatch_win32::clock::DurationTicks::from_raw(ticks))
        .ok()
}

fn trace_duration_us(
    qpc_clock: sky_dispatch_win32::clock::QpcClock,
    ticks: Option<u64>,
) -> Option<u64> {
    qpc_clock
        .duration_to_us(sky_dispatch_win32::clock::DurationTicks::from_raw(ticks?))
        .ok()
}

fn print_mock_span_stats(label: &str, samples: &mut [u64]) {
    if samples.is_empty() {
        println!("mock_dispatch_measurement {label} count=0 unavailable");
        return;
    }
    samples.sort_unstable();
    let nearest_rank = |percentile: usize| {
        let rank = (samples.len() * percentile).div_ceil(100).max(1);
        samples[rank - 1]
    };
    println!(
        "mock_dispatch_measurement {label} count={} p50_us={} p95_us={} p99_us={} max_us={}",
        samples.len(),
        nearest_rank(50),
        nearest_rank(95),
        nearest_rank(99),
        samples[samples.len() - 1],
    );
}

fn assert_snapshot_common_projection(
    full: &crate::engine::EngineSnapshot,
    lite: &crate::engine::EngineProgressSnapshot,
) {
    // These APIs independently sample QPC; tiny clock advancement between
    // calls is expected even though both derive from the same source snapshot
    // logic. Keep exact parity for lifecycle and counters, with a narrow bound
    // for the two time-varying projection fields.
    const PROJECTION_SAMPLE_DRIFT_US: u64 = 5_000;
    assert!(
        full.elapsed_us.abs_diff(lite.elapsed_us) <= PROJECTION_SAMPLE_DRIFT_US,
        "snapshot projection elapsed_us drift: full={} lite={}",
        full.elapsed_us,
        lite.elapsed_us,
    );
    assert!(
        full.pre_roll_remaining_us
            .abs_diff(lite.pre_roll_remaining_us)
            <= PROJECTION_SAMPLE_DRIFT_US,
        "snapshot projection pre_roll_remaining_us drift: full={} lite={}",
        full.pre_roll_remaining_us,
        lite.pre_roll_remaining_us,
    );
    macro_rules! same_fields {
        ($($field:ident),+ $(,)?) => {$(
            assert_eq!(full.$field, lite.$field, "snapshot projection field {}", stringify!($field));
        )+};
    }
    same_fields!(
        total_us,
        max_lateness_us,
        late_2ms,
        late_5ms,
        late_10ms,
        max_sendinput_pre_call_lateness_us,
        precision_packet_attempts,
        pre_call_qpc_unavailable_attempts,
        sendinput_completion_qpc_unavailable_attempts,
        authored_lateness_samples,
        max_authored_lateness_ticks,
        max_authored_lateness_abs_ticks,
        physical_floor_displacement_samples,
        max_physical_floor_displacement_ticks,
        residual_lateness_samples,
        max_residual_lateness_ticks,
        max_residual_lateness_abs_ticks,
        hol_delay_lower_bound_samples,
        max_hol_delay_lower_bound_ticks,
        unattributed_lateness_samples,
        max_unattributed_lateness_ticks,
        sendinput_envelope_samples,
        max_sendinput_envelope_ticks,
        overdue_packet_observations,
        transport_anomalies,
        timing_arithmetic_anomalies,
        pre_call_lt_250us,
        pre_call_250_500us,
        pre_call_500_750us,
        pre_call_750_1000us,
        pre_call_1000_1500us,
        pre_call_1500_2000us,
        pre_call_ge_2000us,
        pre_call_late_2ms,
        pre_call_late_5ms,
        pre_call_late_10ms,
        release_max_us,
        release_late_2ms,
        recent_latencies_us,
        recent_latency_samples_available,
        is_running,
        is_finished,
        is_paused,
        status,
        active_count,
        possibly_active_count,
        failed_release_count,
        last_error,
        keys_dropped,
        chord_split_events,
        sendinput_partial_events,
        sendinput_zero_progress_failures,
        chords_rejected,
        authored_conflict_events,
        authored_chords_rejected,
        authored_keys_rejected,
        missed_down_boundaries,
        missed_down_keys,
        missed_unobserved_backlog_boundaries,
        missed_physical_window_boundaries,
        final_gate_control_rejections,
        final_gate_target_changes,
        final_gate_focus_losses,
        final_gate_lease_expirations,
        final_sender_window_expirations,
        hold_floor_delay_boundaries,
        max_hold_floor_delay_us,
        max_missed_lateness_ticks,
        keys_inserted_before_failure,
        keys_rolled_back,
        rollback_residue_keys,
        production_forensics_available,
        production_forensics_version,
        production_hold_pair_samples,
        production_min_hold_start_after_down_completion_ticks,
        production_hold_floor_violation_count,
        production_same_key_overlap_forensics_count,
        production_anchor_overwrite_count,
        production_unmatched_up_count,
        production_anomaly_ring_overwrite_count,
        production_forensics_anomaly_count,
        input_path_degraded,
        sendinput_path_degraded,
        core_post_send_degraded,
        post_send_metrics_available,
        observer_degraded,
        wait_path_degraded,
        sendinput_warn_threshold_us,
        core_post_send_warn_threshold_us,
        observer_warn_threshold_us,
        wait_warn_threshold_us,
        sendinput_degraded_samples,
        core_post_send_degraded_samples,
        observer_degraded_samples,
        wait_degraded_samples,
        wait_backend_failures,
        wait_clock_failures,
        wait_interrupted_count,
        sendinput_window_bad_count,
        core_post_send_window_bad_count,
        observer_window_bad_count,
        wait_window_bad_count,
        sendinput_window_sample_count,
        core_post_send_window_sample_count,
        observer_window_sample_count,
        wait_window_sample_count,
        timeline_rebase_count,
        timeline_rebase_total_us,
        timeline_rebase_max_us,
        dispatch_occupancy_max_us,
        core_post_send_max_us,
        wake_to_send_max_us,
        observer_duration_max_us,
        observer_dropped_samples,
        observer_queue_high_watermark,
        recovered_zero_progress_but_late,
        recovered_zero_progress_retries,
        recovered_partial_up_retries,
    );
    assert_eq!(full.terminal_error.is_some(), lite.has_terminal_error);
}

#[test]
fn engine_snapshots_project_always_on_timing_with_trace_on_and_off() {
    for telemetry_mode in [TelemetryMode::Ring, TelemetryMode::Off] {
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
        options.telemetry.mode = telemetry_mode;
        let session = NativeDispatchSession::new(options).expect("production-normal test session");
        session.arm(0).expect("zero-count-in arm");

        let deadline = Instant::now() + Duration::from_secs(5);
        while !session.poll_state().status.is_terminal() {
            assert!(Instant::now() < deadline, "prepared session did not finish");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(session.join(Duration::from_secs(5)).expect("worker join"));

        let lite = session.snapshot_lite();
        let full = session.snapshot();
        assert_snapshot_common_projection(&full, &lite);
        assert_eq!(lite.precision_packet_attempts, 2);
        assert_eq!(full.precision_packet_attempts, 2);
        assert_eq!(lite.authored_lateness_samples, 2);
        assert_eq!(full.authored_lateness_samples, 2);
        assert_eq!(lite.physical_floor_displacement_samples, 2);
        assert_eq!(full.physical_floor_displacement_samples, 2);
        assert_eq!(lite.sendinput_envelope_samples, 2);
        assert_eq!(full.sendinput_envelope_samples, 2);
        assert_eq!(full.pre_call_qpc_unavailable_attempts, 0);
        assert_eq!(full.sendinput_completion_qpc_unavailable_attempts, 0);

        let telemetry: serde_json::Value =
            serde_json::from_str(&session.take_telemetry_json().expect("telemetry JSON"))
                .expect("valid telemetry JSON");
        let records = telemetry["records"].as_array().expect("trace records");
        if telemetry_mode == TelemetryMode::Ring {
            assert_eq!(records.len(), 2);
            assert_eq!(records[0]["down_mask"].as_u64(), Some(1));
            assert_eq!(records[0]["up_mask"].as_u64(), Some(0));
            assert_eq!(records[1]["down_mask"].as_u64(), Some(0));
            assert_eq!(records[1]["up_mask"].as_u64(), Some(1));
            assert!(
                records
                    .iter()
                    .all(|record| record["send_attempts"].as_u64() == Some(1))
            );
        } else {
            assert!(records.is_empty());
        }
    }
}

#[test]
fn production_without_observer_keeps_scalar_timing_and_exports_empty_current_schema_trace() {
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
    options.telemetry.mode = TelemetryMode::Ring;
    options.telemetry.capacity = 4_096;

    let session = NativeDispatchSession::new(options).expect("production-normal session");
    session.arm(0).expect("zero-count-in arm");

    let deadline = Instant::now() + Duration::from_secs(5);
    while !session.poll_state().status.is_terminal() {
        assert!(Instant::now() < deadline, "prepared session did not finish");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));

    let snapshot = session.snapshot();
    assert_eq!(snapshot.precision_packet_attempts, 2);
    assert_eq!(snapshot.authored_lateness_samples, 2);
    assert_eq!(snapshot.physical_floor_displacement_samples, 2);
    assert_eq!(snapshot.residual_lateness_samples, 2);
    assert_eq!(snapshot.sendinput_envelope_samples, 2);
    assert!(!snapshot.recent_latency_samples_available);
    assert!(snapshot.recent_latencies_us.is_empty());
    assert_eq!(send_calls.load(Ordering::SeqCst), 2);

    let telemetry: serde_json::Value =
        serde_json::from_str(&session.take_telemetry_json().expect("telemetry JSON"))
            .expect("valid telemetry JSON");
    assert_eq!(telemetry["schema_version"], NATIVE_TELEMETRY_SCHEMA_VERSION);
    assert_eq!(telemetry["records"].as_array().map(Vec::len), Some(0));
    assert_eq!(telemetry["attempted"], 0);
    assert_eq!(telemetry["accepted"], 0);
    assert_eq!(telemetry["dropped"], 0);
    assert_eq!(telemetry["observer_queue_dropped"], 0);
    assert_eq!(telemetry["truncated"], false);
}

#[test]
fn production_qualification_observer_keeps_requested_ring_capture() {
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
    options.timing_observer_for_qualification = true;
    options.telemetry.mode = TelemetryMode::Ring;
    options.telemetry.capacity = 4_096;

    let session = NativeDispatchSession::new(options).expect("qualification session");
    session.arm(0).expect("zero-count-in arm");

    let deadline = Instant::now() + Duration::from_secs(5);
    while !session.poll_state().status.is_terminal() {
        assert!(Instant::now() < deadline, "prepared session did not finish");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));

    let snapshot = session.snapshot();
    assert_eq!(snapshot.precision_packet_attempts, 2);
    assert_eq!(snapshot.authored_lateness_samples, 2);
    assert_eq!(snapshot.physical_floor_displacement_samples, 2);
    assert_eq!(snapshot.sendinput_envelope_samples, 2);
    assert!(snapshot.recent_latency_samples_available);
    assert_eq!(send_calls.load(Ordering::SeqCst), 2);

    let telemetry: serde_json::Value =
        serde_json::from_str(&session.take_telemetry_json().expect("telemetry JSON"))
            .expect("valid telemetry JSON");
    let records = telemetry["records"].as_array().expect("trace records");
    assert_eq!(records.len(), 2);
    assert_eq!(telemetry["attempted"], 2);
    assert_eq!(telemetry["accepted"], 2);
    let qpc_clock = sky_dispatch_win32::clock::QpcClock::initialize().expect("QPC clock");
    let mut wake_to_gate_start_us = Vec::new();
    let mut timer_return_to_wake_us = Vec::new();
    let mut gate_start_to_end_us = Vec::new();
    let mut gate_end_to_pre_call_us = Vec::new();
    let mut pre_call_to_completion_us = Vec::new();
    let mut physical_floor_displacement_us = Vec::new();
    let mut hold_floor_displacement_us = Vec::new();
    let mut down_eligibility_displacement_us = Vec::new();
    let mut eligible_to_pre_call_us = Vec::new();
    for record in records {
        assert_eq!(record["target_crossing_qpc_available"], true);
        assert_eq!(record["final_policy_qpc_available"], true);
        assert_eq!(record["pre_call_qpc_available"], true);
        assert_eq!(record["sendinput_completion_qpc_available"], true);
        let gate_start = record["target_crossing_qpc_ticks"]
            .as_u64()
            .expect("final gate start QPC");
        let gate_end = record["final_policy_qpc_ticks"]
            .as_u64()
            .expect("final gate end QPC");
        let pre_call = record["pre_call_qpc_ticks"]
            .as_u64()
            .expect("SendInput pre-call QPC");
        let completion = record["sendinput_completion_qpc_ticks"]
            .as_u64()
            .expect("SendInput completion QPC");
        assert!(gate_start <= gate_end);
        assert!(gate_end <= pre_call);
        assert!(pre_call <= completion);
        if let Some(span) = trace_span_us(
            qpc_clock,
            record["wake_qpc_ticks"].as_u64(),
            Some(gate_start),
        ) {
            wake_to_gate_start_us.push(span);
        }
        if let Some(span) = trace_span_us(
            qpc_clock,
            record["timer_return_qpc_ticks"].as_u64(),
            record["wake_qpc_ticks"].as_u64(),
        ) {
            timer_return_to_wake_us.push(span);
        }
        if let Some(span) = trace_span_us(qpc_clock, Some(gate_start), Some(gate_end)) {
            gate_start_to_end_us.push(span);
        }
        if let Some(span) = trace_span_us(qpc_clock, Some(gate_end), Some(pre_call)) {
            gate_end_to_pre_call_us.push(span);
        }
        if let Some(span) = trace_span_us(qpc_clock, Some(pre_call), Some(completion)) {
            pre_call_to_completion_us.push(span);
        }
        if record["floor_displacement_available"] == true {
            if let Some(span) = trace_duration_us(
                qpc_clock,
                record["physical_floor_displacement_ticks"].as_u64(),
            ) {
                physical_floor_displacement_us.push(span);
            }
            if let Some(span) =
                trace_duration_us(qpc_clock, record["hold_floor_displacement_ticks"].as_u64())
            {
                hold_floor_displacement_us.push(span);
            }
            if let Some(span) = trace_duration_us(
                qpc_clock,
                record["down_eligibility_displacement_ticks"].as_u64(),
            ) {
                down_eligibility_displacement_us.push(span);
            }
        }
        if let Some(span) = trace_span_us(
            qpc_clock,
            record["physical_eligibility_qpc_ticks"].as_u64(),
            Some(pre_call),
        ) {
            eligible_to_pre_call_us.push(span);
        }
        if record["wake_qpc_available"] == true {
            let wake = record["wake_qpc_ticks"].as_u64().expect("wake QPC");
            assert!(wake <= gate_start);
        }
    }
    print_mock_span_stats("wake_to_gate_start", &mut wake_to_gate_start_us);
    print_mock_span_stats("timer_return_to_wake", &mut timer_return_to_wake_us);
    print_mock_span_stats("gate_start_to_end", &mut gate_start_to_end_us);
    print_mock_span_stats("gate_end_to_pre_call", &mut gate_end_to_pre_call_us);
    print_mock_span_stats("pre_call_to_completion", &mut pre_call_to_completion_us);
    print_mock_span_stats(
        "physical_floor_displacement",
        &mut physical_floor_displacement_us,
    );
    print_mock_span_stats("hold_floor_displacement", &mut hold_floor_displacement_us);
    print_mock_span_stats(
        "down_eligibility_displacement",
        &mut down_eligibility_displacement_us,
    );
    print_mock_span_stats("eligible_to_pre_call", &mut eligible_to_pre_call_us);
    println!(
        "mock_dispatch_measurement cpu_spin aggregate worker_cpu_us={} process_cpu_us={} idle_wakes={} spin_us={:?} spin_expected={} spin_missing={} spin_dropped={}",
        snapshot.worker_cpu_time_us,
        snapshot.process_cpu_time_us,
        snapshot.idle_wake_count,
        snapshot.spin_time_us,
        snapshot.spin_observation_expected_samples,
        snapshot.spin_observation_missing_samples,
        snapshot.spin_observation_dropped_samples,
    );
}

#[test]
fn progress_snapshot_advances_during_idle_gap_with_telemetry_off() {
    let mut options = test_session_options(
        progress_idle_gap_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    );
    options.telemetry.mode = TelemetryMode::Off;

    let session = NativeDispatchSession::new(options).expect("test session admission");
    start_with_test_wall_clock_slack(&session);
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let snapshot = session.snapshot_lite();
        if snapshot.is_running && snapshot.elapsed_us >= 50_000 {
            break;
        }
        assert!(Instant::now() < deadline, "progress did not start");
        std::thread::sleep(Duration::from_millis(5));
    }

    let first_lite = session.snapshot_lite();
    let first_full = session.snapshot();
    assert_snapshot_common_projection(&first_full, &first_lite);
    std::thread::sleep(Duration::from_millis(100));
    let second_lite = session.snapshot_lite();
    let second_full = session.snapshot();
    assert_snapshot_common_projection(&second_full, &second_lite);

    assert!(second_lite.elapsed_us > first_lite.elapsed_us);
    assert!(second_full.elapsed_us > first_full.elapsed_us);
    assert!(second_lite.elapsed_us >= first_lite.elapsed_us);
    assert!(second_full.elapsed_us >= first_full.elapsed_us);
    assert!(second_lite.elapsed_us > 0);
    assert!(second_full.elapsed_us > 0);

    session.quit().expect("quit request");
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
}

#[test]
fn progress_snapshot_freezes_for_manual_pause_and_resumes_afterward() {
    // Observer fault/cost tests mutate process-global hooks. Keep the default
    // observer policy installed for this session's entire lifetime.
    let _observer_test_hook_guard = crate::engine::observer_test_hooks::observer_test_hook_guard();
    let capture = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_input_capture = Some(Arc::clone(&capture));
    let mut options = test_session_options(
        progress_idle_gap_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.telemetry.mode = TelemetryMode::Off;

    let session = NativeDispatchSession::new(options).expect("test session admission");
    start_with_test_wall_clock_slack(&session);
    let key_mask = sky_dispatch_win32::input::PHYSICAL_INSTRUMENT_SCAN_CODES
        .iter()
        .position(|scan_code| *scan_code == 0x15)
        .map(|slot| 1u16 << slot)
        .expect("authored test key has an instrument slot");
    let first_authored_note_committed =
        |snapshot: &crate::engine::EngineSnapshot, captures: &[MockSendInputCapture]| {
            let completed_down_and_up = matches!(
                captures,
                [
                    MockSendInputCapture::Packet {
                        packet: PhysicalPacket {
                            up_mask: 0,
                            down_mask,
                        },
                        status: sky_dispatch_win32::input::SendTransactionStatus::Complete,
                        confirmed_mask: down_confirmed,
                        ..
                    },
                    MockSendInputCapture::Packet {
                        packet: PhysicalPacket {
                            up_mask,
                            down_mask: 0,
                        },
                        status: sky_dispatch_win32::input::SendTransactionStatus::Complete,
                        confirmed_mask: up_confirmed,
                        ..
                    }
                ] if *down_mask == key_mask
                    && *down_confirmed == key_mask
                    && *up_mask == key_mask
                    && *up_confirmed == key_mask
            );

            snapshot.is_running
                && !snapshot.is_paused
                && (300_000..5_000_000).contains(&snapshot.elapsed_us)
                && snapshot.active_count == 0
                && snapshot.possibly_active_count == 0
                && snapshot.failed_release_count == 0
                && snapshot.final_release_obligation_mask == 0
                && snapshot.terminal_error.is_none()
                && completed_down_and_up
        };
    // This diagnostic test profile still publishes snapshot latency samples
    // when the telemetry ring is Off. Those samples do not identify this
    // authored key's completed Down and Up, so use the transport receipts and
    // live release state within the scheduled 300ms–5s idle interval.
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let snapshot = session.snapshot();
        let captures = capture.lock().expect("mock SendInput capture").clone();
        if first_authored_note_committed(&snapshot, &captures) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "first authored Down/Up did not commit in the idle interval: snapshot={snapshot:?}, captures={captures:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }

    let pause_generation = session.pause_with_timing_token().expect("pause request");
    let mut pause_timing = None;
    let pause_deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let snapshot = session.snapshot_lite();
        if pause_timing.is_none() {
            pause_timing = session
                .pause_timing_result(pause_generation)
                .expect("pause timing result");
        }
        if snapshot.is_paused && pause_timing.is_some() {
            break;
        }
        assert!(
            Instant::now() < pause_deadline,
            "pause was not committed: snapshot={snapshot:?}"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    let paused_at = session.snapshot_lite().elapsed_us;
    assert_snapshot_common_projection(&session.snapshot(), &session.snapshot_lite());
    let paused_sample_deadline = Instant::now() + Duration::from_millis(100);
    while Instant::now() < paused_sample_deadline {
        std::thread::sleep(Duration::from_millis(2));
    }
    let paused_after = session.snapshot_lite().elapsed_us;
    assert!(paused_after.saturating_sub(paused_at) < 20_000);

    session.resume().expect("resume request");
    let resume_deadline = Instant::now() + Duration::from_secs(2);
    let resumed_after = loop {
        let snapshot = session.snapshot_lite();
        if !snapshot.is_paused && snapshot.elapsed_us > paused_after + 20_000 {
            break snapshot.elapsed_us;
        }
        assert!(
            Instant::now() < resume_deadline,
            "resume did not commit progress: snapshot={snapshot:?}, terminal_error={:?}",
            session.snapshot().terminal_error
        );
        std::thread::sleep(Duration::from_millis(2));
    };
    assert!(resumed_after > paused_after + 20_000);

    session.quit().expect("quit request");
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
}

#[test]
fn manual_pause_verifies_active_cleanup_before_immediate_same_key_resume() {
    // Observer fault/cost tests mutate process-global test hooks. Hold their
    // guard while this session's observer runs so it sees the default policy.
    let _observer_test_hook_guard = crate::engine::observer_test_hooks::observer_test_hook_guard();
    let chords = [
        OnsetChordInput {
            source_action_index: 0,
            scheduled_us: 50_000,
            scan_codes: smallvec::smallvec![0x15],
        },
        OnsetChordInput {
            source_action_index: 2,
            scheduled_us: 100_000,
            scan_codes: smallvec::smallvec![0x15],
        },
    ];
    let schedule = sky_dispatch_core::plan::build_onset_plan(&chords, &[0x15], 50_000)
        .expect("valid active-pause schedule");
    let send_calls = Arc::new(AtomicU64::new(0));
    let capture = Arc::new(std::sync::Mutex::new(Vec::new()));
    let (first_packet_send_entered_tx, first_packet_send_entered_rx) = std::sync::mpsc::channel();
    let (release_first_packet_send_tx, release_first_packet_send_rx) = std::sync::mpsc::channel();
    let (release_entered_tx, release_entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    fault_script.send_input_capture = Some(Arc::clone(&capture));
    fault_script.first_packet_send_entered = Some(Arc::new(first_packet_send_entered_tx));
    fault_script.release_first_packet_send = Some(Arc::new(std::sync::Mutex::new(
        release_first_packet_send_rx,
    )));
    fault_script.first_release_send_entered = Some(Arc::new(release_entered_tx));
    fault_script.release_first_release_send = Some(Arc::new(std::sync::Mutex::new(release_rx)));
    let session = NativeDispatchSession::new(test_session_options(
        schedule,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    ))
    .expect("mock worker session admission");

    start_with_test_wall_clock_slack(&session);
    // Hold the first Down inside the mock SendInput boundary. The QPC target
    // lets the test request Pause after the next same-key Down is due while
    // keeping the worker from racing ahead to the authored Up.
    first_packet_send_entered_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("first Down did not reach the bounded mock send gate");
    assert_eq!(send_calls.load(Ordering::SeqCst), 1);
    let qpc_clock = QpcClock::initialize().expect("QPC clock");
    let epoch = session.epoch_qpc_for_test();
    assert_ne!(
        epoch,
        QpcTicks::ZERO,
        "worker must publish its playback epoch"
    );
    let due_ticks = qpc_clock
        .duration_from_us(100_000)
        .expect("next Down QPC duration");
    let due_qpc = epoch
        .checked_add_duration(due_ticks)
        .expect("next Down QPC deadline");
    let due_deadline = Instant::now() + Duration::from_secs(2);
    while qpc_clock.now().expect("QPC now") < due_qpc {
        assert!(
            Instant::now() < due_deadline,
            "next Down QPC deadline was not reached"
        );
        std::thread::yield_now();
    }

    let pause_generation = session
        .pause_with_timing_token()
        .expect("active-key pause request");
    release_first_packet_send_tx
        .send(())
        .expect("release first packet mock send gate");
    release_entered_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("pause cleanup entered its first Up send");
    assert_eq!(send_calls.load(Ordering::SeqCst), 2);
    assert!(
        session
            .pause_timing_result(pause_generation)
            .expect("pending pause timing")
            .is_none(),
        "pause must not acknowledge before the in-flight cleanup Up completes"
    );
    let during_cleanup = session.snapshot_lite();
    assert!(!during_cleanup.is_paused);
    assert_eq!(
        capture
            .lock()
            .expect("capture while cleanup is in flight")
            .len(),
        2,
        "Down and the in-flight cleanup Up are captured before pause acknowledgment"
    );

    release_tx.send(()).expect("release the cleanup Up barrier");
    let pause_deadline = Instant::now() + Duration::from_secs(2);
    let pause_timing = loop {
        if let Some(timing) = session
            .pause_timing_result(pause_generation)
            .expect("pause timing result")
        {
            break timing;
        }
        assert!(
            Instant::now() < pause_deadline,
            "verified pause cleanup acknowledgment did not publish: {:?}",
            session.snapshot()
        );
        std::thread::sleep(Duration::from_millis(1));
    };
    let paused_snapshot = loop {
        let snapshot = session.snapshot();
        if snapshot.is_paused {
            break snapshot;
        }
        assert!(
            Instant::now() < pause_deadline,
            "verified pause did not publish after cleanup acknowledgment: {snapshot:?}"
        );
        std::thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(paused_snapshot.active_count, 0);
    assert_eq!(paused_snapshot.possibly_active_count, 0);
    assert_eq!(paused_snapshot.final_release_obligation_mask, 0);
    assert_eq!(paused_snapshot.failed_release_count, 0);
    assert_eq!(paused_snapshot.terminal_error, None);
    assert_eq!(
        pause_timing.cleanup_obligation_mask, 1,
        "worker must observe an active-key release obligation before cleanup"
    );
    assert!(pause_timing.acknowledged_ticks >= pause_timing.observed_ticks);

    let paused_capture = capture.lock().expect("verified pause capture");
    assert!(matches!(
        paused_capture.as_slice(),
        [
            MockSendInputCapture::Packet {
                packet: PhysicalPacket {
                    up_mask: 0,
                    down_mask: 1
                },
                status: sky_dispatch_win32::input::SendTransactionStatus::Complete,
                ..
            },
            MockSendInputCapture::SingleEmitter {
                scan_codes,
                key_up: true
            }
        ] if scan_codes == &[0x15]
    ));
    drop(paused_capture);

    assert!(session.snapshot_lite().is_paused);
    assert_eq!(
        send_calls.load(Ordering::SeqCst),
        2,
        "no authored send may cross the pause barrier"
    );

    // Resume as soon as verified cleanup is acknowledged. The next same-key
    // Down cannot be sent until this command opens playback admission.
    session
        .resume()
        .expect("immediate Resume after verified cleanup");
    let resumed_down_deadline = Instant::now() + Duration::from_secs(3);
    while send_calls.load(Ordering::SeqCst) < 3 {
        assert!(
            Instant::now() < resumed_down_deadline,
            "same-key authored Down did not resume: {:?}",
            session.snapshot()
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    let (resume_commit_qpc, resume_commit_elapsed_ticks) = session
        .manual_resume_commit_for_test()
        .expect("worker Resume commit evidence");
    assert!(resume_commit_qpc >= pause_timing.acknowledged_ticks.as_u64());
    assert!(
        resume_commit_elapsed_ticks >= due_ticks.as_u64(),
        "next same-key Down must already be due at the worker's committed Resume"
    );
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    let final_snapshot = session.snapshot();
    assert_eq!(
        final_snapshot.status,
        EnginePollStatus::Finished.as_str(),
        "final snapshot after immediate resume: {final_snapshot:?}"
    );
    assert_eq!(final_snapshot.active_count, 0);
    assert_eq!(final_snapshot.possibly_active_count, 0);
    assert_eq!(final_snapshot.failed_release_count, 0);
    assert_eq!(final_snapshot.terminal_error, None);
    assert_eq!(send_calls.load(Ordering::SeqCst), 4);

    let captures = capture.lock().expect("final mock SendInput capture");
    let resumed_down_send_ticks = match captures.get(2) {
        Some(MockSendInputCapture::Packet {
            packet:
                PhysicalPacket {
                    up_mask: 0,
                    down_mask: 1,
                },
            send_started_qpc_ticks: Some(ticks),
            ..
        }) => *ticks,
        capture => panic!("resumed same-key Down lacks a measured send timestamp: {capture:?}"),
    };
    assert!(resumed_down_send_ticks >= resume_commit_qpc);
    assert!(matches!(
        captures.as_slice(),
        [
            MockSendInputCapture::Packet {
                packet: PhysicalPacket {
                    up_mask: 0,
                    down_mask: 1
                },
                ..
            },
            MockSendInputCapture::SingleEmitter { key_up: true, .. },
            MockSendInputCapture::Packet {
                packet: PhysicalPacket {
                    up_mask: 0,
                    down_mask: 1
                },
                ..
            },
            MockSendInputCapture::Packet {
                packet: PhysicalPacket {
                    up_mask: 1,
                    down_mask: 0
                },
                ..
            }
        ]
    ));
}

#[test]
fn preroll_manual_pause_retains_countdown_and_resumes_without_error() {
    struct ReleaseInitialWait(Arc<StartupOrderingHook>);
    impl Drop for ReleaseInitialWait {
        fn drop(&mut self) {
            self.0.release_startup_checkpoint();
        }
    }

    let mut fault_script = FaultInjectionScript::none();
    let send_calls = Arc::new(AtomicU64::new(0));
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    let mut options = support::test_session_options(
        support::startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.profile = DispatchProfile::MockTest;
    options.telemetry.mode = TelemetryMode::Off;
    let hook = Arc::new(StartupOrderingHook::default());
    hook.arm_startup_checkpoint(StartupCheckpoint::InitialWait, 1);
    options.startup_ordering_hook = Some(Arc::clone(&hook));

    let session = NativeDispatchSession::new(options).expect("test session admission");
    let _release_initial_wait = ReleaseInitialWait(Arc::clone(&hook));
    session.bind_initial_target_for_test(123);
    session.arm(1_000_000).expect("arm request");
    assert!(
        hook.wait_for_startup_checkpoint(Duration::from_secs(5)),
        "worker did not reach the post-Armed initial wait"
    );
    assert_eq!(session.poll_state().status, EnginePollStatus::Preroll);
    assert_eq!(send_calls.load(Ordering::Acquire), 0);

    let pause_token = session
        .pause_with_timing_token()
        .expect("pause during armed preroll");
    hook.release_startup_checkpoint();
    let pause_deadline = Instant::now() + Duration::from_secs(2);
    let pause_ack = loop {
        if let Some(result) = session
            .pause_timing_result(pause_token)
            .expect("pause timing acknowledgment")
        {
            break result;
        }
        assert!(
            Instant::now() < pause_deadline,
            "pre-roll pause was not acknowledged: {:?}",
            session.snapshot_lite()
        );
        std::thread::yield_now();
    };
    let paused = session.snapshot();
    assert_eq!(paused.status, EnginePollStatus::Paused.as_str());
    assert!(paused.is_paused);
    assert!(paused.pre_roll_remaining_us > 50_000);
    assert_eq!(pause_ack.cleanup_obligation_mask, 0);
    assert_eq!(send_calls.load(Ordering::Acquire), 0);

    std::thread::sleep(Duration::from_millis(30));
    assert_eq!(
        session.snapshot().pre_roll_remaining_us,
        paused.pre_roll_remaining_us,
        "acknowledged pause freezes the positive pre-roll remainder"
    );

    session.resume().expect("explicit resume during pre-roll");
    let resume_deadline = Instant::now() + Duration::from_secs(2);
    let post_resume = loop {
        let snapshot = session.snapshot();
        if !snapshot.is_paused {
            break snapshot;
        }
        assert!(
            Instant::now() < resume_deadline,
            "explicit resume did not commit: {:?}",
            session.snapshot_lite()
        );
        std::thread::yield_now();
    };
    assert_eq!(post_resume.status, EnginePollStatus::Preroll.as_str());
    assert!(post_resume.pre_roll_remaining_us > 0);
    assert_eq!(send_calls.load(Ordering::Acquire), 0);

    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    let final_snapshot = session.snapshot();
    assert_eq!(final_snapshot.terminal_error, None);
    assert_eq!(final_snapshot.status, EnginePollStatus::Finished.as_str());
    assert_eq!(
        send_calls.load(Ordering::Acquire),
        2,
        "one Down/Up pair only"
    );
}

fn preroll_test_options(scheduled_down_us: u64, scheduled_up_us: u64) -> NativeSessionOptions {
    let hold_us = scheduled_up_us.saturating_sub(scheduled_down_us);
    let chords = [OnsetChordInput {
        source_action_index: 0,
        scheduled_us: scheduled_down_us,
        scan_codes: smallvec::smallvec![0x15],
    }];
    let schedule = sky_dispatch_core::plan::build_onset_plan(&chords, &[0x15], hold_us)
        .expect("compile schedule");
    let mut options = support::test_session_options(
        schedule,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    );
    options.telemetry.mode = TelemetryMode::Off;
    options
}

#[test]
fn repeated_preroll_pause_retains_countdown_across_resumptions() {
    let options = preroll_test_options(100_000, 200_000);
    let session = NativeDispatchSession::new(options).expect("test session admission");
    session.bind_initial_target_for_test(123);
    session.set_focus_hint(true);
    // Arm with 600ms pre-roll.
    session.arm(600_000).expect("arm request");

    // Wait until preroll is active.
    let preroll_deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let snapshot = session.snapshot_lite();
        if snapshot.is_running && snapshot.status == EnginePollStatus::Preroll.as_str() {
            break;
        }
        assert!(Instant::now() < preroll_deadline, "preroll did not start");
        std::thread::sleep(Duration::from_millis(5));
    }

    // First pause:
    session.pause().expect("first pause during preroll");
    let pause1_deadline = Instant::now() + Duration::from_secs(2);
    let rem1 = loop {
        let snapshot = session.snapshot();
        if snapshot.is_paused {
            break snapshot.pre_roll_remaining_us;
        }
        assert!(
            Instant::now() < pause1_deadline,
            "first pause not acknowledged"
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(rem1 > 100_000, "countdown retained: {rem1}");
    std::thread::sleep(Duration::from_millis(50));

    // First resume:
    session.resume().expect("first resume");
    let resume1_deadline = Instant::now() + Duration::from_secs(2);
    let post_resume1 = loop {
        let snapshot = session.snapshot();
        if !snapshot.is_paused {
            break snapshot;
        }
        assert!(Instant::now() < resume1_deadline, "first unpause timed out");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(post_resume1.pre_roll_remaining_us > 0);
    assert_eq!(post_resume1.status, EnginePollStatus::Preroll.as_str());

    // Second pause while still in preroll:
    session.pause().expect("second pause during preroll");
    let pause2_deadline = Instant::now() + Duration::from_secs(2);
    let rem2 = loop {
        let snapshot = session.snapshot();
        if snapshot.is_paused {
            break snapshot.pre_roll_remaining_us;
        }
        assert!(
            Instant::now() < pause2_deadline,
            "second pause not acknowledged"
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(rem2 > 50_000, "second countdown retained: {rem2}");
    std::thread::sleep(Duration::from_millis(50));

    // Second resume:
    session.resume().expect("second resume");
    let resume2_deadline = Instant::now() + Duration::from_secs(2);
    let post_resume2 = loop {
        let snapshot = session.snapshot();
        if !snapshot.is_paused {
            break snapshot;
        }
        assert!(
            Instant::now() < resume2_deadline,
            "second unpause timed out"
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(post_resume2.pre_roll_remaining_us > 0);
    assert_eq!(post_resume2.status, EnginePollStatus::Preroll.as_str());

    // Finish successfully:
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    let final_snapshot = session.snapshot();
    assert_eq!(final_snapshot.terminal_error, None);
    assert_eq!(final_snapshot.status, EnginePollStatus::Finished.as_str());
}

#[test]
fn frozen_terminal_projection_preserves_preroll_countdown_at_termination() {
    let options = preroll_test_options(100_000, 200_000);
    let session = NativeDispatchSession::new(options).expect("test session admission");
    session.bind_initial_target_for_test(123);
    session.set_focus_hint(true);
    // Arm with generous 1s preroll.
    session.arm(1_000_000).expect("arm request");

    // Wait until in preroll:
    let preroll_deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let snapshot = session.snapshot();
        if snapshot.is_running && snapshot.status == EnginePollStatus::Preroll.as_str() {
            break;
        }
        assert!(Instant::now() < preroll_deadline, "preroll did not start");
        std::thread::sleep(Duration::from_millis(5));
    }

    // Quit session while in preroll:
    session.quit().expect("quit during preroll");
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));

    let terminal_snapshot1 = session.snapshot();
    assert_eq!(terminal_snapshot1.status, EnginePollStatus::Quit.as_str());
    let frozen_remaining = terminal_snapshot1.pre_roll_remaining_us;

    // Sleep 50ms and snapshot again: frozen remaining must not drift!
    std::thread::sleep(Duration::from_millis(50));
    let terminal_snapshot2 = session.snapshot();
    assert_eq!(
        terminal_snapshot2.pre_roll_remaining_us, frozen_remaining,
        "frozen terminal projection must remain consistent across queries"
    );
}

#[test]
fn native_telemetry_does_not_block_dispatch() {
    let chords: Vec<OnsetChordInput> = (0_u32..3)
        .map(|index| {
            let cycle_us = (u64::from(index) + 1) * 800_000;
            OnsetChordInput {
                source_action_index: index,
                scheduled_us: cycle_us,
                scan_codes: smallvec::smallvec![0x15],
            }
        })
        .collect();
    let expected_packets = chords.len() * 2;
    let schedule = sky_dispatch_core::plan::build_onset_plan(&chords, &[0x15], 500_000)
        .expect("long telemetry schedule must compile");
    let mut options = test_session_options(
        schedule,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    );
    options.wait.supervisor_lease_timeout_us = 3_000_000;
    options.telemetry.capacity = expected_packets;

    let session = NativeDispatchSession::new(options).expect("test session admission");
    session.arm(1_000_000).expect("worker arm");
    while !session.snapshot().is_finished {
        session
            .publish_supervisor_progress()
            .expect("supervisor heartbeat");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));

    let snapshot = session.snapshot();
    assert_eq!(
        snapshot.outcome,
        Some("finished".to_string()),
        "native telemetry snapshot: {snapshot:?}"
    );
    assert_eq!(snapshot.terminal_error, None);
    let telemetry: serde_json::Value =
        serde_json::from_str(&session.take_telemetry_json().expect("telemetry"))
            .expect("valid telemetry JSON");
    assert_eq!(telemetry["attempted"], telemetry["accepted"]);
    assert_eq!(telemetry["dropped"], 0);
    assert_eq!(telemetry["truncated"], false);
    // Queue pressure is scheduler-dependent; the invariant is that it stays
    // bounded and never changes the successful physical/telemetry result.
    assert!(snapshot.observer_dropped_samples <= expected_packets as u64);
    let records = telemetry["records"].as_array().expect("records array");
    assert_eq!(
        records.len(),
        telemetry["accepted"].as_u64().unwrap() as usize
    );
    let indices: Vec<u64> = records
        .iter()
        .map(|record| record["event_index"].as_u64().expect("event index"))
        .collect();
    assert!(!indices.is_empty());
    assert!(
        indices
            .iter()
            .all(|index| *index < expected_packets as u64 * 2)
    );
}

#[test]
fn startup_failure_does_not_publish_ready_boundary() {
    let send_calls = Arc::new(AtomicU64::new(0));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.wait_failure = true;
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    let session = NativeDispatchSession::new(test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    ))
    .expect("test session admission");
    session.start().expect("worker start");
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    assert!(!session.snapshot().startup_ready);
    assert_eq!(session.snapshot().startup_latency_us, None);
    assert_eq!(session.snapshot().status, EnginePollStatus::Error.as_str());
    assert_eq!(session.snapshot().outcome.as_deref(), Some("error"));
    assert_snapshot_common_projection(&session.snapshot(), &session.snapshot_lite());
    assert_eq!(send_calls.load(Ordering::SeqCst), 0);
}

#[test]
fn startup_failure_prevents_dispatch_ready_publication() {
    let session = NativeDispatchSession::new(test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript {
                wait_failure: true,
                ..FaultInjectionScript::none()
            },
        },
    ))
    .expect("test session admission");
    session.start().expect("worker start");
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    assert!(!session.snapshot().startup_ready);
    assert_eq!(session.snapshot().startup_latency_us, None);
    assert_eq!(session.snapshot().status, EnginePollStatus::Error.as_str());
    assert_eq!(session.snapshot().outcome.as_deref(), Some("error"));
    assert_snapshot_common_projection(&session.snapshot(), &session.snapshot_lite());
}

#[test]
fn dispatch_ready_boundary_publishes_only_after_full_bootstrap() {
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
    session.start().expect("worker start");
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    assert!(session.snapshot().startup_ready);
    assert!(session.snapshot().startup_latency_us.is_some());
}

#[test]
fn worker_takes_runtime_schedule_only_once() {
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
    let worker_options = test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    );
    let admitted_options = super::config::AdmittedNativeSessionOptions {
        options: worker_options,
        instrument_key_profile:
            sky_dispatch_win32::input::MaterializedInstrumentKeyProfile::canonical(),
    };
    let mut worker = Worker::new(admitted_options, session.shared_for_test());

    assert!(worker.take_schedule_for_test().is_ok());
    assert!(matches!(
        worker.take_schedule_for_test(),
        Err("worker runtime plan was already consumed")
    ));
}

#[test]
fn invalid_instrument_profile_is_rejected_before_worker_start() {
    let mut options = test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    );
    let mut spec = InstrumentKeyProfileSpec::canonical();
    spec.keys[0] = PhysicalKey {
        scan_code: 0x3a,
        extended: false,
    };
    options.instrument_key_profile = Some(spec);
    let error = NativeDispatchSession::new(options)
        .err()
        .expect("invalid profile must fail at admission");
    assert!(error.contains("native instrument profile admission failed"));
}

#[test]
fn permuted_and_differing_plan_registry_rejected_before_worker_start() {
    let permuted_plan = sky_dispatch_core::plan::build_onset_plan(
        &[OnsetChordInput {
            source_action_index: 0,
            scheduled_us: 0,
            scan_codes: smallvec::smallvec![0x16],
        }],
        &[0x16, 0x15],
        20_000,
    )
    .expect("permuted allowlist builds a valid core plan");
    let send_calls = Arc::new(AtomicU64::new(0));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    let options = test_session_options(
        permuted_plan,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    let error = NativeDispatchSession::new(options)
        .err()
        .expect("permuted registry must be rejected against canonical profile");
    assert!(error.contains("native instrument profile admission failed"));
    assert!(error.contains("slot 0 expects scan code 0x16"));
    assert_eq!(send_calls.load(Ordering::SeqCst), 0);

    let differing_plan = sky_dispatch_core::plan::build_onset_plan(
        &[OnsetChordInput {
            source_action_index: 0,
            scheduled_us: 0,
            scan_codes: smallvec::smallvec![0x02],
        }],
        &[0x02, 0x16],
        20_000,
    )
    .expect("differing allowlist builds a valid core plan");
    let options = test_session_options(
        differing_plan,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    );
    let error = NativeDispatchSession::new(options)
        .err()
        .expect("differing registry must be rejected against canonical profile");
    assert!(error.contains("native instrument profile admission failed"));
    assert!(error.contains("slot 0 expects scan code 0x2"));

    let mut non_canonical_spec = InstrumentKeyProfileSpec::canonical();
    non_canonical_spec.keys[0] = PhysicalKey {
        scan_code: 0x02,
        extended: false,
    };
    let mut canonical_options = test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    );
    canonical_options.instrument_key_profile = Some(non_canonical_spec);
    let error = NativeDispatchSession::new(canonical_options)
        .err()
        .expect("canonical plan must be rejected against mismatched non-canonical profile");
    assert!(error.contains("native instrument profile admission failed"));
    assert!(error.contains("slot 0 expects scan code 0x15"));
}

#[test]
fn matching_canonical_prefix_and_noncanonical_profiles_emit_and_attribute_intended_scan_codes() {
    // 1. Full 15-key canonical registry with default canonical profile.
    let canonical_full = sky_dispatch_core::plan::build_onset_plan(
        &[OnsetChordInput {
            source_action_index: 0,
            scheduled_us: 0,
            scan_codes: smallvec::smallvec![0x15, 0x35],
        }],
        &sky_dispatch_win32::input::PHYSICAL_INSTRUMENT_SCAN_CODES,
        1_000,
    )
    .expect("canonical full plan");
    let full_capture = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut full_script = FaultInjectionScript::none();
    full_script.send_input_capture = Some(Arc::clone(&full_capture));
    let full_session = NativeDispatchSession::new(test_session_options(
        canonical_full,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: full_script,
        },
    ))
    .expect("canonical full profile must admit");
    start_with_test_wall_clock_slack(&full_session);
    assert!(
        full_session
            .join(Duration::from_secs(5))
            .expect("full join")
    );
    let full_snapshot = full_session.snapshot();
    assert_eq!(full_snapshot.status, "finished");
    assert_eq!(full_snapshot.generation_accounting.released, 2);
    let expected_mask = (1u16 << 0) | (1u16 << 14);
    assert!(matches!(
        full_capture.lock().expect("full capture").as_slice(),
        [
            MockSendInputCapture::Packet {
                packet: PhysicalPacket {
                    up_mask: 0,
                    down_mask,
                },
                ..
            },
            MockSendInputCapture::Packet {
                packet: PhysicalPacket {
                    up_mask,
                    down_mask: 0,
                },
                ..
            }
        ] if *down_mask == expected_mask && *up_mask == expected_mask
    ));

    // 2. Supported prefix registry with canonical profile.
    let canonical_prefix = sky_dispatch_core::plan::build_onset_plan(
        &[OnsetChordInput {
            source_action_index: 0,
            scheduled_us: 0,
            scan_codes: smallvec::smallvec![0x15, 0x16],
        }],
        &[0x15, 0x16],
        1_000,
    )
    .expect("canonical prefix plan");
    let prefix_capture = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut prefix_script = FaultInjectionScript::none();
    prefix_script.send_input_capture = Some(Arc::clone(&prefix_capture));
    let prefix_session = NativeDispatchSession::new(test_session_options(
        canonical_prefix,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: prefix_script,
        },
    ))
    .expect("canonical prefix profile must admit");
    start_with_test_wall_clock_slack(&prefix_session);
    assert!(
        prefix_session
            .join(Duration::from_secs(5))
            .expect("prefix join")
    );
    assert_eq!(prefix_session.snapshot().status, "finished");
    assert!(matches!(
        prefix_capture.lock().expect("prefix capture").as_slice(),
        [
            MockSendInputCapture::Packet {
                packet: PhysicalPacket {
                    up_mask: 0,
                    down_mask: 0b11,
                },
                ..
            },
            MockSendInputCapture::Packet {
                packet: PhysicalPacket {
                    up_mask: 0b11,
                    down_mask: 0,
                },
                ..
            }
        ]
    ));

    // 3. Matching non-canonical profile: prove both packet emission and
    // cleanup/release scan-code attribution match the non-canonical mapping.
    let mut non_canonical_spec = InstrumentKeyProfileSpec::canonical();
    non_canonical_spec.keys[0] = PhysicalKey {
        scan_code: 0x02,
        extended: false,
    };
    non_canonical_spec.keys[1] = PhysicalKey {
        scan_code: 0x03,
        extended: false,
    };
    let non_canonical_plan = sky_dispatch_core::plan::build_onset_plan(
        &[OnsetChordInput {
            source_action_index: 0,
            scheduled_us: 0,
            scan_codes: smallvec::smallvec![0x02, 0x03],
        }],
        &[0x02, 0x03],
        1_000,
    )
    .expect("non-canonical plan");
    let nc_capture = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut nc_script = FaultInjectionScript::none();
    nc_script.send_input_capture = Some(Arc::clone(&nc_capture));
    let mut nc_options = test_session_options(
        non_canonical_plan,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: nc_script,
        },
    );
    nc_options.instrument_key_profile = Some(non_canonical_spec);
    let nc_session = NativeDispatchSession::new(nc_options).expect("non-canonical must admit");
    start_with_test_wall_clock_slack(&nc_session);
    assert!(nc_session.join(Duration::from_secs(5)).expect("nc join"));
    let nc_snapshot = nc_session.snapshot();
    assert_eq!(nc_snapshot.status, "finished");
    assert_eq!(nc_snapshot.generation_accounting.released, 2);
    assert_eq!(nc_snapshot.possibly_active_count, 0);
    assert_eq!(nc_snapshot.final_release_obligation_mask, 0);
    assert_eq!(nc_snapshot.failed_release_count, 0);
    assert!(matches!(
        nc_capture.lock().expect("nc capture").as_slice(),
        [
            MockSendInputCapture::Packet {
                packet: PhysicalPacket {
                    up_mask: 0,
                    down_mask: 0b11,
                },
                ..
            },
            MockSendInputCapture::Packet {
                packet: PhysicalPacket {
                    up_mask: 0b11,
                    down_mask: 0,
                },
                ..
            }
        ]
    ));

    // Also prove physical release attribution under cleanup emits 0x02/0x03 (not 0x15/0x16).
    let cleanup_plan = sky_dispatch_core::plan::build_onset_plan(
        &[OnsetChordInput {
            source_action_index: 0,
            scheduled_us: 0,
            scan_codes: smallvec::smallvec![0x02, 0x03],
        }],
        &[0x02, 0x03],
        500_000,
    )
    .expect("non-canonical cleanup plan");
    let cleanup_capture = Arc::new(std::sync::Mutex::new(Vec::new()));
    let send_calls = Arc::new(AtomicU64::new(0));
    let mut cleanup_script = FaultInjectionScript::none();
    cleanup_script.send_call_count = Some(Arc::clone(&send_calls));
    cleanup_script.send_input_capture = Some(Arc::clone(&cleanup_capture));
    let mut cleanup_options = test_session_options(
        cleanup_plan,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: cleanup_script,
        },
    );
    cleanup_options.instrument_key_profile = Some(non_canonical_spec);
    let cleanup_session =
        NativeDispatchSession::new(cleanup_options).expect("non-canonical cleanup must admit");
    start_with_test_wall_clock_slack(&cleanup_session);
    let down_deadline = Instant::now() + Duration::from_secs(3);
    while send_calls.load(Ordering::SeqCst) < 1 {
        assert!(Instant::now() < down_deadline, "timed out waiting for Down");
        std::thread::sleep(Duration::from_millis(1));
    }
    cleanup_session.quit().expect("quit while chord active");
    assert!(
        cleanup_session
            .join(Duration::from_secs(5))
            .expect("cleanup join")
    );
    let cleanup_snapshot = cleanup_session.snapshot();
    assert_eq!(cleanup_snapshot.outcome.as_deref(), Some("quit"));
    assert_eq!(cleanup_snapshot.possibly_active_count, 0);
    assert_eq!(cleanup_snapshot.final_release_obligation_mask, 0);
    assert_eq!(cleanup_snapshot.failed_release_count, 0);
    assert!(matches!(
        cleanup_capture.lock().expect("cleanup capture").as_slice(),
        [
            MockSendInputCapture::Packet {
                packet: PhysicalPacket {
                    up_mask: 0,
                    down_mask: 0b11,
                },
                ..
            },
            MockSendInputCapture::SingleEmitter {
                scan_codes,
                key_up: true,
            }
        ] if scan_codes == &[0x02, 0x03]
    ));
}

#[test]
fn large_runtime_schedule_starts_and_quits_cleanly() {
    const CHORD_COUNT: usize = 50_000;
    let mut chords = Vec::with_capacity(CHORD_COUNT);
    for chord_index in 0..CHORD_COUNT {
        chords.push(OnsetChordInput {
            source_action_index: chord_index as u32,
            scheduled_us: (chord_index as u64) * 40_000,
            scan_codes: smallvec::smallvec![0x15],
        });
    }
    let schedule = sky_dispatch_core::plan::build_onset_plan(&chords, &[0x15], 20_000)
        .expect("large schedule must compile");
    assert_eq!(schedule.chords().len(), CHORD_COUNT);
    assert_eq!(schedule.generation_count(), CHORD_COUNT as u64);

    let session = NativeDispatchSession::new(test_session_options(
        schedule,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    ))
    .expect("large schedule session admission");
    session.start().expect("large schedule worker start");
    session.quit().expect("large schedule quit request");
    assert!(
        session
            .join(Duration::from_secs(5))
            .expect("large schedule join")
    );
    assert!(session.snapshot().is_finished);
    let snapshot = session.snapshot();
    assert_eq!(snapshot.outcome.as_deref(), Some("quit"));
    assert_eq!(snapshot.terminal_trigger_reason.as_deref(), Some("quit"));
    let progress = session.snapshot_lite();
    assert_eq!(progress.terminal_outcome, Some(EnginePollStatus::Quit));
    assert!(!progress.has_terminal_error);
}

#[test]
fn request_moves_idle_to_requested() {
    let timing = CommandTimingState::default();
    let generation = timing
        .request_pause(QpcTicks::from_raw(100))
        .expect("request must succeed");
    assert_eq!(generation, 1);
    assert_eq!(
        *timing.phase.lock(),
        PauseTimingPhase::Requested {
            generation,
            requested_ticks: QpcTicks::from_raw(100),
        }
    );
}

#[test]
fn second_request_coalesces_to_same_generation() {
    let timing = CommandTimingState::default();
    let first = timing.request_pause(QpcTicks::from_raw(100)).unwrap();
    let second = timing.request_pause(QpcTicks::from_raw(200)).unwrap();
    assert_eq!(first, second);
    assert_eq!(
        *timing.phase.lock(),
        PauseTimingPhase::Requested {
            generation: first,
            requested_ticks: QpcTicks::from_raw(100),
        }
    );
}

#[test]
fn observe_moves_requested_to_observed_and_is_idempotent() {
    let timing = CommandTimingState::default();
    let generation = timing.request_pause(QpcTicks::from_raw(100)).unwrap();
    assert_eq!(
        timing.observe_pause(QpcTicks::from_raw(120)),
        Some(generation)
    );
    assert_eq!(timing.observe_pause(QpcTicks::from_raw(130)), None);
    assert_eq!(
        *timing.phase.lock(),
        PauseTimingPhase::Observed {
            generation,
            requested_ticks: QpcTicks::from_raw(100),
            observed_ticks: QpcTicks::from_raw(120),
        }
    );
}

#[test]
fn ack_before_observe_does_nothing() {
    let timing = CommandTimingState::default();
    timing.request_pause(QpcTicks::from_raw(100)).unwrap();
    assert_eq!(timing.acknowledge_pause(QpcTicks::from_raw(120)), None);
}

#[test]
fn ack_moves_observed_to_acknowledged_and_is_not_rewritten() {
    let timing = CommandTimingState::default();
    let generation = timing.request_pause(QpcTicks::from_raw(100)).unwrap();
    timing.observe_pause(QpcTicks::from_raw(120));
    assert_eq!(
        timing.acknowledge_pause(QpcTicks::from_raw(150)),
        Some(generation)
    );
    assert_eq!(timing.acknowledge_pause(QpcTicks::from_raw(200)), None);
    assert_eq!(
        *timing.phase.lock(),
        PauseTimingPhase::Acknowledged {
            generation,
            requested_ticks: QpcTicks::from_raw(100),
            observed_ticks: QpcTicks::from_raw(120),
            acknowledged_ticks: QpcTicks::from_raw(150),
        }
    );
}

#[test]
fn observation_then_later_acknowledgment_succeeds() {
    let timing = CommandTimingState::default();
    let generation = timing.request_pause(QpcTicks::from_raw(100)).unwrap();
    timing.observe_pause(QpcTicks::from_raw(120));
    assert_eq!(
        timing.acknowledge_pause(QpcTicks::from_raw(150)),
        Some(generation)
    );
    assert!(matches!(
        *timing.phase.lock(),
        PauseTimingPhase::Acknowledged { .. }
    ));
}

#[test]
fn resume_cancels_requested_and_observed() {
    let requested = CommandTimingState::default();
    let requested_generation = requested.request_pause(QpcTicks::from_raw(100)).unwrap();
    assert_eq!(requested.cancel_pause_request(), Some(requested_generation));
    assert_eq!(
        *requested.phase.lock(),
        PauseTimingPhase::Cancelled {
            generation: requested_generation
        }
    );

    let observed = CommandTimingState::default();
    let observed_generation = observed.request_pause(QpcTicks::from_raw(100)).unwrap();
    observed.observe_pause(QpcTicks::from_raw(120));
    assert_eq!(observed.cancel_pause_request(), Some(observed_generation));
}

#[test]
fn completed_result_is_not_cancelled_by_resume() {
    let timing = CommandTimingState::default();
    let generation = timing.request_pause(QpcTicks::from_raw(100)).unwrap();
    timing.observe_pause(QpcTicks::from_raw(120));
    timing.acknowledge_pause(QpcTicks::from_raw(150));
    assert_eq!(timing.cancel_pause_request(), None);
    assert!(matches!(
        timing
            .result(generation, QpcClock::initialize().unwrap())
            .unwrap(),
        PauseTimingLookup::Complete(CommandTimingResult { generation: value, .. })
            if value == generation
    ));
}

#[test]
fn cancelled_token_returns_cancelled() {
    let timing = CommandTimingState::default();
    let generation = timing.request_pause(QpcTicks::from_raw(100)).unwrap();
    timing.cancel_pause_request();
    assert_eq!(
        timing
            .result(generation, QpcClock::initialize().unwrap())
            .unwrap(),
        PauseTimingLookup::Cancelled
    );
}

#[test]
fn consume_completed_result_returns_to_idle() {
    let timing = CommandTimingState::default();
    let generation = timing.request_pause(QpcTicks::from_raw(100)).unwrap();
    timing.observe_pause(QpcTicks::from_raw(120));
    timing.acknowledge_pause(QpcTicks::from_raw(150));
    assert!(matches!(
        timing
            .result(generation, QpcClock::initialize().unwrap())
            .unwrap(),
        PauseTimingLookup::Complete(_)
    ));
    let next_generation = timing.request_pause(QpcTicks::from_raw(200)).unwrap();
    assert_ne!(next_generation, generation);
    assert!(matches!(
        *timing.phase.lock(),
        PauseTimingPhase::Requested { .. }
    ));
}

#[test]
fn generation_never_uses_zero_and_wrap_skips_zero() {
    let timing = CommandTimingState::default();
    assert_eq!(timing.next_generation(), 1);
    timing.next_generation.store(u64::MAX, Ordering::Relaxed);
    assert_eq!(timing.next_generation(), 1);
    assert_eq!(timing.next_generation(), 2);
}

#[test]
fn unknown_generation_is_rejected() {
    let timing = CommandTimingState::default();
    assert_eq!(
        timing.result(1, QpcClock::initialize().unwrap()).unwrap(),
        PauseTimingLookup::UnknownGeneration
    );
    assert!(matches!(
        timing.result(0, QpcClock::initialize().unwrap()),
        Err(CommandTimingError::InvalidGeneration)
    ));
}

#[test]
fn telemetry_off_does_not_build_trace_records() {
    let mut telemetry = TelemetryCollector::new(TelemetryMode::Off, 4);
    let mut builds = 0;
    telemetry
        .try_push(|| {
            builds += 1;
            Err(sky_dispatch_core::time::TimeArithmeticError::Overflow)
        })
        .expect("telemetry off must not evaluate the builder");
    assert_eq!(builds, 0);
    assert_eq!(telemetry.output.attempted, 1);
    assert!(telemetry.output.records.is_empty());
}

#[test]
fn telemetry_ring_builds_once_and_propagates_build_error() {
    let mut telemetry = TelemetryCollector::new(TelemetryMode::Ring, 4);
    let mut builds = 0;
    telemetry
        .try_push(|| {
            builds += 1;
            Ok(RtTraceRecord {
                trace_record_index: 0,
                authored_down_chord_index: 0,
                authored_down_chord_index_available: false,
                source_action_index: 0,
                event_index: 0,
                kind: TRACE_KIND_DOWN,
                outcome: 0,
                polyphony: 1,
                flags: TRACE_FLAG_SENT_FULL,
                send_status: 0,
                up_mask: 0,
                down_mask: 1,
                requested_count: 1,
                sent_count: 1,
                skipped_count: 0,
                send_attempts: 1,
                ..RtTraceRecord::default()
            })
        })
        .unwrap();
    assert_eq!(builds, 1);
    assert_eq!(telemetry.output.accepted, 1);

    let result = telemetry.try_push(|| Err(sky_dispatch_core::time::TimeArithmeticError::Overflow));
    assert!(result.is_err());
    assert_eq!(telemetry.output.accepted, 1);
}

#[test]
fn cpu_metrics_sampling_is_due_only_at_the_interval_boundary() {
    assert!(!cpu_metrics_sample_due(99_999, 0, 100_000));
    assert!(cpu_metrics_sample_due(100_000, 0, 100_000));
    assert!(cpu_metrics_sample_due(100_001, 0, 100_000));
    assert!(!cpu_metrics_sample_due(u64::MAX, u64::MAX, 100_000));
    assert!(cpu_metrics_sample_due(u64::MAX, 0, 100_000));
}

#[test]
fn cpu_metrics_sampling_uses_the_same_interval_in_a_non_microsecond_qpc_domain() {
    let qpc_clock = sky_dispatch_win32::clock::QpcClock::from_frequency_hz(
        std::num::NonZeroU64::new(10_000_000).expect("nonzero test frequency"),
    );
    let interval = qpc_clock
        .duration_from_us(100_000)
        .expect("CPU sample interval conversion")
        .as_u64();
    assert_eq!(interval, 1_000_000);
    assert!(!cpu_metrics_sample_due(interval - 1, 0, interval));
    assert!(cpu_metrics_sample_due(interval, 0, interval));
}

#[test]
fn healthy_metric_publication_is_throttled_but_force_is_immediate() {
    let shared = SharedMetrics::default();
    let mut local = WorkerMetricsLocal::default();
    let qpc_clock = QpcClock::from_frequency_hz(std::num::NonZeroU64::new(1_000_000).unwrap());
    try_publish_metrics(
        &mut local,
        &shared,
        qpc_clock,
        sky_dispatch_win32::clock::QpcTicks::from_raw(0),
        false,
    );
    try_publish_metrics(
        &mut local,
        &shared,
        qpc_clock,
        sky_dispatch_win32::clock::QpcTicks::from_raw(49_999),
        false,
    );
    assert_eq!(shared.publish_count.load(Ordering::Relaxed), 0);
    try_publish_metrics(
        &mut local,
        &shared,
        qpc_clock,
        sky_dispatch_win32::clock::QpcTicks::from_raw(50_000),
        false,
    );
    assert_eq!(shared.publish_count.load(Ordering::Relaxed), 1);
    try_publish_metrics(
        &mut local,
        &shared,
        qpc_clock,
        sky_dispatch_win32::clock::QpcTicks::from_raw(50_001),
        true,
    );
    assert_eq!(shared.publish_count.load(Ordering::Relaxed), 2);
}

#[test]
fn native_trace_constructor_rejects_inconsistent_counts() {
    let result = RtTraceRecord::dispatched(
        TraceContext {
            event_index: 0,
            source_action_index: 0,
            authored_down_chord_index: None,
            kind: TRACE_KIND_DOWN,
            outcome: trace_outcome_code("sent"),
            polyphony: 1,
            flags: 0,
            send_status: 0,
            win32_error: 0,
            up_mask: 0,
            down_mask: 1,
        },
        TraceTiming {
            authored_ticks: TimelineTicks::ZERO,
            effective_deadline_ticks: TimelineTicks::ZERO,
            wake_ticks: None,
            physical_target_qpc_ticks: None,
            physical_not_before_qpc_ticks: None,
            hold_floor_qpc_ticks: None,
            down_not_before_qpc_ticks: None,
            hold_floor_mask: 0,
            pre_call_qpc_ticks: None,
            sendinput_completion_qpc_ticks: None,
            observation_qpc_ticks: None,
            core_post_send_duration_us: 0,
            post_send_metrics_available: false,
            completion_error_ticks: 0,
            authored_completion_error_ticks: 0,
            ..TraceTiming::default()
        },
        TraceDelivery {
            requested: 1,
            sent: 2,
            skipped: 0,
            send_attempts: 1,
        },
    );
    assert!(matches!(
        result,
        Err(sky_dispatch_core::time::TimeArithmeticError::Overflow)
    ));
}

#[test]
fn native_summary_ignores_non_backend_trace() {
    let record = RtTraceRecord::dispatched(
        TraceContext {
            event_index: 0,
            source_action_index: 0,
            authored_down_chord_index: None,
            kind: TRACE_KIND_DOWN,
            outcome: trace_outcome_code("blocked_unfocused"),
            polyphony: 3,
            flags: 0,
            send_status: 8,
            win32_error: 0,
            up_mask: 0,
            down_mask: 0b111,
        },
        TraceTiming {
            authored_ticks: TimelineTicks::ZERO,
            effective_deadline_ticks: TimelineTicks::ZERO,
            wake_ticks: None,
            physical_target_qpc_ticks: None,
            physical_not_before_qpc_ticks: None,
            hold_floor_qpc_ticks: None,
            down_not_before_qpc_ticks: None,
            hold_floor_mask: 0,
            pre_call_qpc_ticks: None,
            sendinput_completion_qpc_ticks: None,
            observation_qpc_ticks: None,
            core_post_send_duration_us: 0,
            post_send_metrics_available: false,
            completion_error_ticks: 0,
            authored_completion_error_ticks: 0,
            ..TraceTiming::default()
        },
        TraceDelivery {
            requested: 0,
            sent: 0,
            skipped: 0,
            send_attempts: 0,
        },
    )
    .unwrap();
    let mut summary = super::NativeTelemetrySummary::default();

    summary.observe(&record);

    assert_eq!(summary.dispatch_count, 0);
    assert_eq!(summary.requested_key_count, 0);
}

#[test]
fn deadline_mapper_uses_the_current_sample_without_overhead_drift() {
    let now_ticks = QpcTicks::from_raw(10_000_000);
    let logical_now_us = qpc_ticks_to_us(now_ticks).unwrap();
    let target = deadline_target_ticks(now_ticks, logical_now_us, logical_now_us + 1_000);
    assert_eq!(
        target.as_u64() - now_ticks.as_u64(),
        qpc_us_to_ticks(1_000).unwrap()
    );
}

#[test]
fn first_authored_zero_timestamp_can_use_a_future_physical_anchor() {
    let now_ticks = QpcTicks::from_raw(10_000_000);
    let now_qpc_us = qpc_ticks_to_us(now_ticks).unwrap();
    let startup_guard_us = 1_000;
    let lead_us = 500;
    let anchor_us = now_qpc_us
        .saturating_add(startup_guard_us)
        .saturating_add(lead_us);
    let clock = QpcClock::from_frequency_hz(std::num::NonZeroU64::new(qpc_frequency()).unwrap());
    let target =
        anchored_dispatch_target_ticks(clock, now_ticks, now_qpc_us, anchor_us, 0, lead_us)
            .unwrap();

    assert_eq!(
        target.as_u64() - now_ticks.as_u64(),
        qpc_us_to_ticks(startup_guard_us).unwrap()
    );
}

#[test]
fn startup_completion_cost_uses_exact_waited_target_after_wake() {
    let clock = QpcClock::from_frequency_hz(std::num::NonZeroU64::new(1_000_000).unwrap());
    let target =
        anchored_dispatch_target_ticks(clock, QpcTicks::from_raw(9_540), 9_540, 10_000, 0, 500)
            .unwrap();

    assert_eq!(target, QpcTicks::from_raw(9_500));
    assert_eq!(
        QpcTicks::from_raw(9_700)
            .checked_duration_since(target)
            .unwrap()
            .as_u64(),
        200
    );
}

#[test]
fn focus_gate_requires_both_validation_and_foreground_match() {
    assert!(!focus_gate_matches(true, false, 123, true));
    assert!(!focus_gate_matches(true, true, 123, false));
    assert!(focus_gate_matches(true, true, 123, true));
    assert!(!focus_gate_matches(true, true, 0, false));
    assert!(focus_gate_matches(false, false, 123, false));
}

#[test]
fn input_path_degraded_is_not_key_drop_state() {
    let mut window = HealthWindow::<64>::default();
    let policy = HealthWindowPolicy {
        minimum_samples: 64,
        bad_sample_count: 4,
        degrade_hold_us: 1_000_000,
        recovery_hold_us: 2_000_000,
    };

    for elapsed_us in (0..=1_070_000).step_by(1_000) {
        record_input_path_health(400, 300, elapsed_us, policy, &mut window);
    }

    assert!(window.is_degraded());
}

#[test]
fn input_path_health_window_stays_bounded_and_tracks_latest_samples() {
    let mut window = HealthWindow::<64>::default();
    let policy = HealthWindowPolicy {
        minimum_samples: 64,
        bad_sample_count: 4,
        degrade_hold_us: 1_000_000,
        recovery_hold_us: 2_000_000,
    };

    for _ in 0..10_000 {
        record_input_path_health(400, 300, 0, policy, &mut window);
    }

    assert_eq!(window.sample_count(), 64);
    assert_eq!(window.bad_count(), 64);

    for _ in 0..64 {
        record_input_path_health(100, 300, 0, policy, &mut window);
    }

    assert_eq!(window.sample_count(), 64);
    assert_eq!(window.bad_count(), 0);
}

#[test]
fn input_path_health_uses_full_window_and_recovers_without_latching() {
    let mut window = HealthWindow::<64>::default();
    let policy = HealthWindowPolicy {
        minimum_samples: 64,
        bad_sample_count: 4,
        degrade_hold_us: 1_000_000,
        recovery_hold_us: 2_000_000,
    };

    for sample in 0..64 {
        record_input_path_health(400, 300, sample as u64 * 1_000, policy, &mut window);
    }
    assert!(
        !window.is_degraded(),
        "a partial duration must not degrade the warning"
    );
    record_input_path_health(400, 300, 1_063_000, policy, &mut window);
    assert!(window.is_degraded());

    for elapsed_us in (1_064_000..=1_127_000).step_by(1_000) {
        record_input_path_health(100, 300, elapsed_us, policy, &mut window);
    }
    assert!(
        window.is_degraded(),
        "healthy samples need the full recovery duration"
    );
    record_input_path_health(100, 300, 3_127_000, policy, &mut window);
    assert!(!window.is_degraded());

    let disabled = HealthWindowPolicy {
        minimum_samples: 0,
        ..policy
    };
    record_input_path_health(400, 0, 3_128_000, disabled, &mut window);
    assert_eq!(window.sample_count(), 0);
}

#[test]
fn only_live_dispatch_executor_sources_remain() {
    let engine = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/engine");
    for legacy in [
        "worker/dispatch/authored.rs",
        "worker/dispatch/prepared.rs",
        "worker/dispatch/recovery.rs",
        "worker/planning.rs",
        "worker/prepared.rs",
        "worker/physical_timing_guard.rs",
    ] {
        assert!(
            !engine.join(legacy).exists(),
            "legacy dispatch source must not remain: {legacy}"
        );
    }
    let dispatch_core =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../sky_dispatch_core/src");
    assert!(dispatch_core.join("executor.rs").exists());
    assert!(
        !dispatch_core.join("coordinator").exists(),
        "the old coordinator scheduler must not be present in source"
    );
    let lib = std::fs::read_to_string(dispatch_core.join("lib.rs"))
        .expect("dispatch core crate root is present");
    assert!(
        !lib.contains("pub mod coordinator"),
        "all-features builds must not expose the old scheduler"
    );
}

#[test]
fn failed_release_outcome_and_completion_metrics_are_distinguishable() {
    assert_eq!(
        crate::engine::worker::dispatch::observation::release_outcome(0, 1, 1),
        "sent"
    );
    assert_eq!(
        crate::engine::worker::dispatch::observation::release_outcome(100, 1, 2),
        "deferred_partial_note_off"
    );
    assert_eq!(
        crate::engine::worker::dispatch::observation::release_outcome(0, 0, 1),
        "failed_note_off"
    );
    assert_eq!(
        crate::engine::worker::dispatch::observation::release_outcome(100, 0, 1),
        "deferred_failed_note_off"
    );
}

#[test]
fn termination_error_aggregation_preserves_primary_and_secondary_errors() {
    let mut primary = None;
    let mut secondary = Vec::new();
    record_termination_error(
        &mut primary,
        &mut secondary,
        "coordinator pre-cleanup mismatch".to_string(),
    );
    record_termination_error(
        &mut primary,
        &mut secondary,
        "release verification failed".to_string(),
    );
    record_termination_error(
        &mut primary,
        &mut secondary,
        "release verification failed".to_string(),
    );

    assert_eq!(primary.as_deref(), Some("coordinator pre-cleanup mismatch"));
    assert_eq!(secondary, vec!["release verification failed"]);
}

#[test]
fn persistent_zero_progress_down_is_not_replayed_and_terminates_playback() {
    let chords = vec![
        OnsetChordInput {
            source_action_index: 0,
            scheduled_us: 0,
            scan_codes: smallvec::smallvec![0x15],
        },
        OnsetChordInput {
            source_action_index: 2,
            scheduled_us: 2_000,
            scan_codes: smallvec::smallvec![0x16],
        },
    ];
    let schedule = sky_dispatch_core::plan::build_onset_plan(&chords, &[0x15, 0x16], 1_000)
        .expect("valid fault-injection schedule");
    let send_input_capture = Arc::new(std::sync::Mutex::new(Vec::new()));
    let script = FaultInjectionScript {
        entries: vec![
            (
                0,
                InjectedSendOutcome::Zero {
                    latency_ticks: 0,
                    win32_error: 1460,
                },
            ),
            (
                1,
                InjectedSendOutcome::Zero {
                    latency_ticks: 0,
                    win32_error: 1460,
                },
            ),
        ],
        send_input_capture: Some(Arc::clone(&send_input_capture)),
        ..FaultInjectionScript::default()
    };
    let session = NativeDispatchSession::new(test_session_options(
        schedule,
        2,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: script,
        },
    ))
    .expect("test session admission");

    start_with_test_wall_clock_slack(&session);
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));

    let snapshot = session.snapshot();
    assert_eq!(
        snapshot.status, "error",
        "zero progress snapshot: {snapshot:?}"
    );
    assert_eq!(snapshot.precision_packet_attempts, 1);
    assert_eq!(snapshot.sendinput_zero_progress_failures, 1);
    assert_eq!(snapshot.sendinput_partial_events, 0);
    assert_eq!(snapshot.transport_anomalies, 1);
    assert_eq!(snapshot.sendinput_completion_qpc_unavailable_attempts, 0);
    assert!(
        snapshot.terminal_error.as_deref().is_some_and(
            |error| error.starts_with("musical playback terminated after proven raw-zero Down")
        ),
        "zero progress must retain the transport terminal cause: {snapshot:?}"
    );
    assert_eq!(snapshot.generation_accounting.cancelled, 2);
    assert_eq!(snapshot.generation_accounting.released, 0);
    let send_calls = send_input_capture.lock().expect("mock SendInput capture");
    assert_eq!(
        send_calls.len(),
        1,
        "a proven raw-zero Down consumes this onset and terminates without replay: {send_calls:?}"
    );
    assert!(matches!(
        send_calls.first(),
        Some(MockSendInputCapture::Packet {
            packet: PhysicalPacket {
                up_mask: 0,
                down_mask: 1
            },
            status: sky_dispatch_win32::input::SendTransactionStatus::ZeroProgress,
            attempts: 1,
            ..
        })
    ));
    assert!(!matches!(
        send_calls.first(),
        Some(MockSendInputCapture::Packet {
            packet: PhysicalPacket { down_mask: 2, .. },
            ..
        })
    ));
    drop(send_calls);
    let telemetry: serde_json::Value =
        serde_json::from_str(&session.take_telemetry_json().expect("telemetry"))
            .expect("valid telemetry JSON");
    let records = telemetry["records"].as_array().expect("records array");
    assert!(
        !records
            .iter()
            .any(|record| { record["source_action_index"] == 0 && record["sent_count"] != 0 }),
        "attempted zero-progress onset must not publish a successful packet"
    );
    assert!(
        !records
            .iter()
            .any(|record| { record["source_action_index"] == 2 && record["sent_count"] == 1 }),
        "no later onset may dispatch after the first transport anomaly"
    );
}

#[test]
fn post_send_qpc_failure_is_reconciled_without_reconstructed_completion() {
    let send_calls = Arc::new(AtomicU64::new(0));
    let mut fault_script = FaultInjectionScript::qpc_failure_after_send();
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    let session = NativeDispatchSession::new(test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    ))
    .expect("test session admission");

    session.arm(0).expect("worker arm");
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));

    let snapshot = session.snapshot();
    assert_eq!(
        snapshot.status, "error",
        "post-send QPC snapshot: {snapshot:?}"
    );
    assert_eq!(snapshot.precision_packet_attempts, 1);
    assert_eq!(snapshot.pre_call_qpc_unavailable_attempts, 0);
    assert_eq!(snapshot.sendinput_completion_qpc_unavailable_attempts, 1);
    assert_eq!(snapshot.sendinput_envelope_samples, 0);
    assert_eq!(snapshot.authored_lateness_samples, 0);
    assert_eq!(snapshot.residual_lateness_samples, 0);
    assert_eq!(snapshot.hol_delay_lower_bound_samples, 0);
    assert_eq!(snapshot.unattributed_lateness_samples, 0);
    assert_eq!(snapshot.physical_floor_displacement_samples, 0);
    assert_eq!(snapshot.transport_anomalies, 1);
    assert_eq!(snapshot.sendinput_partial_events, 0);
    assert_eq!(snapshot.sendinput_zero_progress_failures, 0);
    assert!(
        snapshot.terminal_error.as_deref().is_some_and(
            |error| error.contains("musical playback terminated after first sender anomaly")
        ),
        "the anomaly remains fail-closed for final session outcome: {snapshot:?}"
    );
    assert!(snapshot.secondary_errors.iter().any(|error| {
        error.contains("post-call attempted anomaly")
            && error.contains("ClockFailureAfterSend")
            && error.contains("completion_qpc=unavailable")
    }));
    assert_eq!(
        send_calls.load(Ordering::SeqCst),
        2,
        "one musical packet and one terminal cleanup Up were sent"
    );
    assert_eq!(snapshot.active_count, 0);
    assert_eq!(snapshot.possibly_active_count, 0);
}

#[test]
fn invalid_sender_qpc_order_is_reconciled_without_qualified_timing_samples() {
    let send_calls = Arc::new(AtomicU64::new(0));
    let mut fault_script = FaultInjectionScript::invalid_qpc_order_after_send();
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    let session = NativeDispatchSession::new(test_session_options(
        startup_boundary_schedule(),
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script,
        },
    ))
    .expect("test session admission");

    session.arm(0).expect("worker arm");
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));

    let snapshot = session.snapshot();
    assert_eq!(
        snapshot.status, "error",
        "invalid-QPC-order snapshot: {snapshot:?}"
    );
    assert_eq!(snapshot.precision_packet_attempts, 1);
    assert_eq!(snapshot.pre_call_qpc_unavailable_attempts, 0);
    assert_eq!(snapshot.sendinput_completion_qpc_unavailable_attempts, 0);
    assert_eq!(snapshot.transport_anomalies, 1);
    assert_eq!(snapshot.authored_lateness_samples, 0);
    assert_eq!(snapshot.residual_lateness_samples, 0);
    assert_eq!(snapshot.hol_delay_lower_bound_samples, 0);
    assert_eq!(snapshot.unattributed_lateness_samples, 0);
    assert_eq!(snapshot.physical_floor_displacement_samples, 0);
    assert_eq!(snapshot.sendinput_envelope_samples, 0);
    assert_eq!(snapshot.sendinput_partial_events, 0);
    assert_eq!(snapshot.sendinput_zero_progress_failures, 0);
    assert!(
        snapshot.terminal_error.as_deref().is_some_and(
            |error| error.starts_with("musical playback terminated after first sender anomaly")
        ),
        "an anomaly cannot publish a clean completion: {snapshot:?}"
    );
    assert!(
        snapshot.secondary_errors.iter().any(|error| {
            error.contains("post-call attempted anomaly")
                && error.contains("pre_call_qpc=")
                && error.contains("completion_qpc=")
        }),
        "invalid sender QPC evidence should remain visible: {snapshot:?}"
    );
    assert_eq!(send_calls.load(Ordering::SeqCst), 2);
    assert_eq!(snapshot.active_count, 0);
    assert_eq!(snapshot.possibly_active_count, 0);
}

#[test]
fn mixed_disjoint_packet_telemetry_preserves_two_events() {
    // Keep the authored epoch comfortably ahead of worker startup. This is a
    // test-only epoch choice made before arm(); the worker must not rebase the
    // frozen schedule after arm or derive a new target from observed runtime.
    // With a 30ms mock send latency and 20ms hold, chord 0's completion-anchored
    // Up (t0 + 50ms) and chord 2's Down (t0 + 45ms) are both due when chord 1
    // finishes (t0 + 60ms), deterministically producing one disjoint mixed packet.
    const TEST_AUTHORED_EPOCH_US: u64 = 200_000;
    let chords = vec![
        OnsetChordInput {
            source_action_index: 0,
            scheduled_us: TEST_AUTHORED_EPOCH_US,
            scan_codes: smallvec::smallvec![0x15],
        },
        OnsetChordInput {
            source_action_index: 1,
            scheduled_us: TEST_AUTHORED_EPOCH_US + 5_000,
            scan_codes: smallvec::smallvec![0x16],
        },
        OnsetChordInput {
            source_action_index: 2,
            scheduled_us: TEST_AUTHORED_EPOCH_US + 45_000,
            scan_codes: smallvec::smallvec![0x17],
        },
    ];
    let schedule = sky_dispatch_core::plan::build_onset_plan(&chords, &[0x15, 0x16, 0x17], 20_000)
        .expect("valid disjoint mixed schedule");
    let send_calls = Arc::new(AtomicU64::new(0));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    let options = test_session_options_with_timing_margin(
        schedule,
        BackendConfig::Mock {
            latency_base_us: 30_000,
            latency_per_key_us: 0,
            fault_script,
        },
        20_000,
    );
    // This test asserts mixed-packet telemetry cardinality, not the production
    // 500-us deadline policy. Keep the real worker/QPC path, but give the
    // Windows test runner enough scheduling margin that host preemption does
    // not turn the telemetry assertion into an unrelated startup deadline
    // failure. Production configuration remains unchanged.
    let session = NativeDispatchSession::new(options).expect("test session admission");

    start_with_test_wall_clock_slack(&session);
    assert!(session.join(Duration::from_secs(5)).expect("worker join"));
    let snapshot = session.snapshot();
    assert_eq!(
        snapshot.status, "finished",
        "terminal error: {:?}",
        snapshot.terminal_error
    );
    assert_eq!(snapshot.precision_packet_attempts, 5);
    assert_eq!(snapshot.sendinput_completion_qpc_unavailable_attempts, 0);
    assert_eq!(send_calls.load(Ordering::SeqCst), 5);

    let telemetry: serde_json::Value =
        serde_json::from_str(&session.take_telemetry_json().expect("telemetry"))
            .expect("valid telemetry JSON");
    let mixed = telemetry["records"]
        .as_array()
        .expect("records array")
        .iter()
        .find(|record| record["kind"].as_u64() == Some(2))
        .expect("successful disjoint mixed record");
    assert_eq!(mixed["requested_count"].as_u64(), Some(2));
    assert_eq!(mixed["sent_count"].as_u64(), Some(2));
    assert_eq!(mixed["polyphony"].as_u64(), Some(2));
}

#[cfg(feature = "real-input-acceptance")]
#[test]
fn native_acceptance_lifecycle_evidence_unstarted_session_is_unavailable() {
    let chords = [OnsetChordInput {
        source_action_index: 0,
        scheduled_us: 0,
        scan_codes: smallvec::smallvec![0x15],
    }];
    let schedule = sky_dispatch_core::plan::build_onset_plan(&chords, &[0x15], 20_000)
        .expect("valid schedule");
    let options = test_session_options_with_timing_margin(
        schedule,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
        20_000,
    );
    let session = NativeDispatchSession::new(options).expect("test session admission");
    let evidence = session.native_acceptance_lifecycle_evidence();
    assert_eq!(
        evidence,
        crate::engine::NativeAcceptanceLifecycleEvidence::default(),
        "Unstarted session must report default unavailable lifecycle evidence"
    );
}
