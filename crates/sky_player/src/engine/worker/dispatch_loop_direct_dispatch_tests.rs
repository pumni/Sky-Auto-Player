use super::super::{PreWaitAdmission, pre_wait_admission};
use super::support::ProductionDispatchTestHarness;
use crate::engine::EngineSnapshot;
use crate::engine::config::{
    BackendConfig, DispatchProfile, EffectiveRuntimePolicy, TestWaitPolicy,
};
use crate::engine::session::NativeDispatchSession;
use crate::engine::telemetry::TelemetryMode;
use crate::engine::test_support::{FaultInjectionScript, MockSendInputCapture};
use sky_dispatch_core::model::OnsetChordInput;
use sky_dispatch_core::plan::build_onset_plan;
use sky_dispatch_win32::input::{PHYSICAL_INSTRUMENT_SCAN_CODES, PhysicalPacket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn run_mock_worker_packets(
    chords: &[OnsetChordInput],
    scan_codes: &[u16],
    hold_us: u64,
    latency_base_us: u64,
    with_observer: bool,
) -> (Vec<PhysicalPacket>, EngineSnapshot) {
    let plan = build_onset_plan(chords, scan_codes, hold_us).expect("valid onset plan");
    let captures = Arc::new(Mutex::new(Vec::new()));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_input_capture = Some(Arc::clone(&captures));
    let mut options = crate::engine::tests::support::test_session_options(
        plan,
        1,
        BackendConfig::Mock {
            latency_base_us,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.profile = DispatchProfile::MockTest;
    options.timing_observer_for_qualification = with_observer;

    let session = NativeDispatchSession::new(options).expect("mock session admission");
    session.arm(0).expect("arm worker");
    assert!(
        session.join(Duration::from_secs(5)).expect("worker join"),
        "worker must complete within timeout"
    );
    let snapshot = session.snapshot();
    let packets = captures
        .lock()
        .expect("capture lock")
        .iter()
        .filter_map(|entry| match entry {
            MockSendInputCapture::Packet { packet, .. } => Some(*packet),
            MockSendInputCapture::SingleEmitter { .. } => None,
        })
        .collect();
    (packets, snapshot)
}

#[test]
fn direct_dispatch_worker_1_5_15_width_and_dense_same_key_repeat_i_eq_h() {
    let hold_us = 17_167;
    for width in [1_usize, 5, 15] {
        let keys = &PHYSICAL_INSTRUMENT_SCAN_CODES[..width];
        let full_mask = (1_u16 << width) - 1;
        // Same-key repeat at exact I = H (hold-only, no G).
        let chords = [
            OnsetChordInput {
                source_action_index: 0,
                scheduled_us: 0,
                scan_codes: keys.iter().copied().collect(),
            },
            OnsetChordInput {
                source_action_index: 1,
                scheduled_us: hold_us,
                scan_codes: keys.iter().copied().collect(),
            },
        ];
        for with_observer in [false, true] {
            let (packets, snapshot) =
                run_mock_worker_packets(&chords, keys, hold_us, 0, with_observer);
            assert_eq!(
                snapshot.status, "finished",
                "width={width} obs={with_observer}"
            );
            assert_eq!(snapshot.final_release_obligation_mask, 0);
            assert_eq!(snapshot.generation_accounting.activated, (width * 2) as u64);
            assert_eq!(snapshot.generation_accounting.released, (width * 2) as u64);
            assert_eq!(snapshot.generation_accounting.cancelled, 0);
            assert_eq!(
                packets,
                vec![
                    PhysicalPacket::new(0, full_mask),
                    PhysicalPacket::new(full_mask, 0),
                    PhysicalPacket::new(0, full_mask),
                    PhysicalPacket::new(full_mask, 0),
                ],
                "exact I=H repeat must commit Up before next Down with no overlap (width={width}, obs={with_observer})"
            );
            for packet in &packets {
                assert_eq!(
                    packet.up_mask & packet.down_mask,
                    0,
                    "no overlapping up/down masks"
                );
            }
        }
    }
}

const WP1R_WORKER_CHORD_COUNT: usize = 150;
const WP1R_WORKER_PAIR_COUNT: usize = 6;
const WP1R_TELEMETRY_CAPACITY: usize = 8_192;

fn parse_wp1r_observer_label(label: &str) -> Result<bool, &'static str> {
    match label {
        "qualification_observer_off" => Ok(false),
        "qualification_observer_on" => Ok(true),
        _ => Err("observer label must be qualification_observer_off or qualification_observer_on"),
    }
}

fn validate_wp1r_runtime_policy(
    observer_label: &str,
    observer_enabled: bool,
    production_wait: bool,
) -> Result<(), &'static str> {
    if parse_wp1r_observer_label(observer_label)? != observer_enabled {
        return Err("observer label does not match EffectiveRuntimePolicy");
    }
    if !production_wait {
        return Err("worker benchmark requires the effective production wait policy");
    }
    Ok(())
}

fn wp1r_percentile(sorted: &[u64], percentile: usize) -> Option<u64> {
    if sorted.is_empty() {
        return None;
    }
    let rank = percentile.saturating_mul(sorted.len()).saturating_add(99) / 100;
    sorted
        .get(rank.saturating_sub(1).min(sorted.len() - 1))
        .copied()
}

fn wp1r_quantiles(samples: &mut [u64]) -> serde_json::Value {
    samples.sort_unstable();
    serde_json::json!({
        "sample_count": samples.len(),
        "p50": wp1r_percentile(samples, 50),
        "p95": wp1r_percentile(samples, 95),
        "p99": wp1r_percentile(samples, 99),
        "max": samples.last().copied(),
    })
}

fn wp1r_block_per_call_quantiles(samples: &[u64], calls_per_block: usize) -> serde_json::Value {
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let per_call = |percentile| {
        wp1r_percentile(&sorted, percentile).map(|ticks| ticks as f64 / calls_per_block as f64)
    };
    serde_json::json!({
        "sample_count": sorted.len(),
        "calls_per_block": calls_per_block,
        "p50": per_call(50),
        "p95": per_call(95),
        "p99": per_call(99),
        "max": sorted.last().map(|ticks| *ticks as f64 / calls_per_block as f64),
        "block_total_qpc_ticks": wp1r_quantiles(&mut sorted),
        "fractional_qpc_ticks_retained": true,
    })
}

fn wp1r_ticks_to_us(ticks: u64, qpc_frequency_hz: u64) -> u64 {
    u64::try_from(
        u128::from(ticks)
            .saturating_mul(1_000_000)
            .checked_div(u128::from(qpc_frequency_hz))
            .unwrap_or_default(),
    )
    .unwrap_or(u64::MAX)
}

fn wp1r_signed_delta_ticks(later: u64, earlier: u64) -> i64 {
    i64::try_from(i128::from(later) - i128::from(earlier))
        .expect("QPC delta fits a signed 64-bit sample")
}

fn wp1r_signed_quantiles(samples: &mut [i64]) -> serde_json::Value {
    samples.sort_unstable();
    let percentile = |percentile: usize| {
        if samples.is_empty() {
            return None;
        }
        let rank = percentile.saturating_mul(samples.len()).saturating_add(99) / 100;
        samples
            .get(rank.saturating_sub(1).min(samples.len() - 1))
            .copied()
    };
    serde_json::json!({
        "sample_count": samples.len(),
        "p50": percentile(50),
        "p95": percentile(95),
        "p99": percentile(99),
        "min": samples.first().copied(),
        "max": samples.last().copied(),
    })
}

fn wp1r_event_quantiles(telemetry: &serde_json::Value, qpc_frequency_hz: u64) -> serde_json::Value {
    let mut wake_to_gate_us = Vec::new();
    let mut gate_us = Vec::new();
    let mut gate_to_pre_call_us = Vec::new();
    let mut pre_call_to_completion_us = Vec::new();
    let mut gate_start_to_pre_call_us = Vec::new();
    let mut send_minus_deadline_ticks = Vec::new();
    let mut wake_minus_deadline_ticks = Vec::new();
    let mut no_wake_count = 0usize;
    let mut timer_arm_sample_count = 0usize;
    let mut timer_return_sample_count = 0usize;
    let records = telemetry["records"]
        .as_array()
        .expect("native telemetry records array");
    let mut relevant_records = 0usize;
    for record in records {
        if record["sendinput_completion_qpc_available"] != true || record["send_status"] != 0 {
            continue;
        }
        relevant_records += 1;
        if record["timer_arm_qpc_available"] == true {
            timer_arm_sample_count += 1;
        }
        if record["timer_return_qpc_available"] == true {
            timer_return_sample_count += 1;
        }
        let Some(pre_call) = record["pre_call_qpc_ticks"].as_u64() else {
            continue;
        };
        let Some(completion) = record["sendinput_completion_qpc_ticks"].as_u64() else {
            continue;
        };
        pre_call_to_completion_us.push(wp1r_ticks_to_us(completion - pre_call, qpc_frequency_hz));

        if record["physical_eligibility_qpc_available"] == true {
            let deadline = record["physical_eligibility_qpc_ticks"]
                .as_u64()
                .expect("available physical eligibility QPC");
            send_minus_deadline_ticks.push(wp1r_signed_delta_ticks(pre_call, deadline));
            if record["wake_qpc_available"] == true {
                let wake = record["wake_qpc_ticks"]
                    .as_u64()
                    .expect("available wake QPC");
                wake_minus_deadline_ticks.push(wp1r_signed_delta_ticks(wake, deadline));
            } else {
                no_wake_count += 1;
            }
        }

        let Some(gate_start) = record["target_crossing_qpc_ticks"].as_u64() else {
            continue;
        };
        let Some(policy) = record["final_policy_qpc_ticks"].as_u64() else {
            continue;
        };
        assert!(gate_start <= policy && policy <= pre_call && pre_call <= completion);
        gate_us.push(wp1r_ticks_to_us(policy - gate_start, qpc_frequency_hz));
        gate_to_pre_call_us.push(wp1r_ticks_to_us(pre_call - policy, qpc_frequency_hz));
        gate_start_to_pre_call_us.push(wp1r_ticks_to_us(pre_call - gate_start, qpc_frequency_hz));
        if record["wake_qpc_available"] == true {
            let wake = record["wake_qpc_ticks"]
                .as_u64()
                .expect("available wake QPC");
            if wake <= gate_start {
                wake_to_gate_us.push(wp1r_ticks_to_us(gate_start - wake, qpc_frequency_hz));
            }
        }
    }
    serde_json::json!({
        "relevant_successful_packet_records": relevant_records,
        "wake_to_final_gate_start_us": wp1r_quantiles(&mut wake_to_gate_us),
        "final_gate_us": wp1r_quantiles(&mut gate_us),
        "final_gate_to_precall_us": wp1r_quantiles(&mut gate_to_pre_call_us),
        "gate_start_to_pre_call_us": wp1r_quantiles(&mut gate_start_to_pre_call_us),
        "precall_to_mock_completion_us": wp1r_quantiles(&mut pre_call_to_completion_us),
        "authored_deadline_relative_qpc_ticks": {
            "D": "physical_eligibility_qpc_ticks (current physical not-before target)",
            "S": "pre_call_qpc_ticks (mock transport boundary)",
            "W": "wake_qpc_ticks when available",
            "S_minus_D": wp1r_signed_quantiles(&mut send_minus_deadline_ticks),
            "W_minus_D": wp1r_signed_quantiles(&mut wake_minus_deadline_ticks),
            "no_wake_count": no_wake_count,
        },
        "wait_observations": {
            "successful_packet_records": relevant_records,
            "timer_arm_sample_count": timer_arm_sample_count,
            "timer_return_sample_count": timer_return_sample_count,
            "records_without_timer_arm_sample_count": relevant_records.saturating_sub(timer_arm_sample_count),
        },
        "wake_to_gate_definition": "final gate start minus wake; not a deadline-relative delta",
    })
}

fn expected_wp1r_packets(case: &str, chord_masks: &[u16], full_mask: u16) -> Vec<PhysicalPacket> {
    match case {
        "dense_repeat_i_eq_h" => chord_masks
            .iter()
            .flat_map(|mask| [PhysicalPacket::new(0, *mask), PhysicalPacket::new(*mask, 0)])
            .collect(),
        "sparse_100ms" => chord_masks
            .iter()
            .flat_map(|_| {
                [
                    PhysicalPacket::new(0, full_mask),
                    PhysicalPacket::new(full_mask, 0),
                ]
            })
            .collect(),
        "calibration_single" => chord_masks
            .iter()
            .flat_map(|mask| [PhysicalPacket::new(0, *mask), PhysicalPacket::new(*mask, 0)])
            .collect(),
        "alternating_disjoint_mixed" => {
            let mut packets = Vec::with_capacity(chord_masks.len() + 1);
            packets.push(PhysicalPacket::new(0, chord_masks[0]));
            for pair in chord_masks.windows(2) {
                packets.push(PhysicalPacket::new(pair[0], pair[1]));
            }
            packets.push(PhysicalPacket::new(
                *chord_masks.last().expect("nonempty chords"),
                0,
            ));
            packets
        }
        _ => panic!("unrecognized WP1-R worker case: {case}"),
    }
}

struct Wp1rWorkerCase<'a> {
    name: &'a str,
    chords: &'a [OnsetChordInput],
    scan_codes: &'a [u16],
    hold_us: u64,
    mock_latency_base_us: u64,
    spin_threshold_override_us: Option<u64>,
    observer: bool,
    run_order: &'a str,
    pair_index: usize,
    load_mode: &'a str,
    save_raw: bool,
}

fn run_wp1r_worker_case(case: Wp1rWorkerCase<'_>) -> serde_json::Value {
    let Wp1rWorkerCase {
        name,
        chords,
        scan_codes,
        hold_us,
        mock_latency_base_us,
        spin_threshold_override_us,
        observer,
        run_order,
        pair_index,
        load_mode,
        save_raw,
    } = case;
    let clock = sky_dispatch_win32::clock::QpcClock::initialize().expect("host QPC");
    let started = clock.now().expect("QPC before mock worker session");
    let process_cpu_started = sky_dispatch_win32::cpu::current_process_cpu_time_us();
    let plan = build_onset_plan(chords, scan_codes, hold_us).expect("valid benchmark onset plan");
    let captures = Arc::new(Mutex::new(Vec::new()));
    let send_calls = Arc::new(AtomicU64::new(0));
    let mut fault_script = FaultInjectionScript::none();
    fault_script.send_input_capture = Some(Arc::clone(&captures));
    fault_script.send_call_count = Some(Arc::clone(&send_calls));
    let mut options = crate::engine::tests::support::test_session_options(
        plan,
        scan_codes.len(),
        BackendConfig::Mock {
            latency_base_us: mock_latency_base_us,
            latency_per_key_us: 0,
            fault_script,
        },
    );
    options.profile = DispatchProfile::Production;
    options.timing_observer_for_qualification = observer;
    options.wait.test_spin_threshold_us = spin_threshold_override_us;
    options.wait.test_wait_policy = TestWaitPolicy::ProductionFixed;
    options.telemetry.mode = TelemetryMode::Ring;
    options.telemetry.capacity = WP1R_TELEMETRY_CAPACITY;
    options.focus.require_focus = false;
    // Existing session test options provide only a synthetic all-clear modifier
    // query. They do not install foreground authority or enable physical input.
    let policy = EffectiveRuntimePolicy::for_native(&options);
    let observer_label = if observer {
        "qualification_observer_on"
    } else {
        "qualification_observer_off"
    };
    validate_wp1r_runtime_policy(
        observer_label,
        policy.observer_enabled,
        policy.production_wait,
    )
    .expect("benchmark options must resolve to their explicit labels");
    assert_eq!(
        policy.telemetry_mode,
        if observer {
            TelemetryMode::Ring
        } else {
            TelemetryMode::Off
        }
    );
    assert_eq!(
        policy.telemetry_capacity,
        if observer { WP1R_TELEMETRY_CAPACITY } else { 0 }
    );

    let session = NativeDispatchSession::new(options).expect("corrected mock worker admission");
    session.arm(0).expect("arm corrected worker");
    assert!(
        session
            .join(Duration::from_secs(30))
            .expect("corrected worker join"),
        "corrected worker must finish within timeout"
    );
    let snapshot = session.snapshot();
    let telemetry_json = session.take_telemetry_json().expect("worker telemetry");
    let telemetry: serde_json::Value =
        serde_json::from_str(&telemetry_json).expect("valid worker telemetry JSON");
    let completed = clock.now().expect("QPC after mock worker session");
    let elapsed_ticks = completed
        .checked_duration_since(started)
        .expect("QPC session timing ordering")
        .as_u64();
    let process_cpu_us =
        sky_dispatch_win32::cpu::current_process_cpu_time_us().saturating_sub(process_cpu_started);
    let captures = captures.lock().expect("capture lock");
    let packets: Vec<_> = captures
        .iter()
        .filter_map(|entry| match entry {
            MockSendInputCapture::Packet { packet, .. } => Some(*packet),
            MockSendInputCapture::SingleEmitter { .. } => None,
        })
        .collect();
    let statuses: Vec<_> = captures
        .iter()
        .filter_map(|entry| match entry {
            MockSendInputCapture::Packet { status, .. } => Some(*status),
            MockSendInputCapture::SingleEmitter { .. } => None,
        })
        .collect();
    let width = scan_codes.len();
    let full_mask = (1_u16 << width) - 1;
    let chord_masks: Vec<u16> = chords
        .iter()
        .map(|chord| {
            chord.scan_codes.iter().fold(0_u16, |mask, scan_code| {
                let slot = scan_codes
                    .iter()
                    .position(|candidate| candidate == scan_code)
                    .expect("benchmark scan code is within the authored profile");
                mask | (1_u16 << slot)
            })
        })
        .collect();
    let expected_packets = if name == "alternating_disjoint_mixed" {
        let mut active_mask = 0_u16;
        let mut seen_downs = Vec::new();
        let mut seen_ups = Vec::new();
        let mut mixed_packets = 0usize;
        for packet in &packets {
            assert_eq!(packet.up_mask & packet.down_mask, 0);
            assert_eq!(packet.up_mask & !active_mask, 0, "Up must own active keys");
            active_mask &= !packet.up_mask;
            if packet.down_mask != 0 {
                assert_eq!(
                    packet.down_mask & active_mask,
                    0,
                    "Down cannot overlap active keys"
                );
                seen_downs.push(packet.down_mask);
                active_mask |= packet.down_mask;
            }
            if packet.up_mask != 0 {
                seen_ups.push(packet.up_mask);
            }
            if packet.up_mask != 0 && packet.down_mask != 0 {
                mixed_packets += 1;
            }
        }
        assert_eq!(seen_downs, chord_masks, "mixed workload Down order");
        assert_eq!(seen_ups, chord_masks, "mixed workload Up order");
        assert_eq!(active_mask, 0, "mixed workload ends with no active keys");
        assert!(
            mixed_packets > 0,
            "calibrated mixed workload must include a real mixed packet"
        );
        assert_eq!(packets.len(), chords.len() * 2 - mixed_packets);
        packets.clone()
    } else {
        expected_wp1r_packets(name, &chord_masks, full_mask)
    };
    assert_eq!(
        snapshot.status, "finished",
        "case={name} width={width} observer={observer}"
    );
    assert_eq!(snapshot.final_release_obligation_mask, 0, "case={name}");
    assert_eq!(
        snapshot.generation_accounting.activated,
        chords
            .iter()
            .map(|chord| chord.scan_codes.len() as u64)
            .sum::<u64>()
    );
    assert_eq!(
        snapshot.generation_accounting.released,
        snapshot.generation_accounting.activated
    );
    assert_eq!(snapshot.generation_accounting.cancelled, 0);
    assert_eq!(
        packets, expected_packets,
        "exact mock packet order for case={name} width={width}"
    );
    assert!(
        packets
            .iter()
            .all(|packet| packet.up_mask & packet.down_mask == 0)
    );
    assert_eq!(statuses.len(), expected_packets.len());
    assert!(
        statuses
            .iter()
            .all(|status| *status == sky_dispatch_win32::input::SendTransactionStatus::Complete)
    );
    assert_eq!(
        send_calls.load(Ordering::SeqCst),
        expected_packets.len() as u64
    );
    assert_eq!(
        snapshot.precision_packet_attempts,
        expected_packets.len() as u64
    );
    assert_eq!(snapshot.requested_wait_policy, "production_fixed");
    assert_eq!(snapshot.effective_wait_policy, "production_fixed");
    assert_eq!(
        snapshot.effective_spin_threshold_us,
        spin_threshold_override_us.unwrap_or(1_000)
    );
    assert_eq!(
        snapshot.spin_threshold_source,
        if spin_threshold_override_us.is_some() {
            "test_fixed_override"
        } else {
            "production_fixed_1000us"
        }
    );
    assert_eq!(
        snapshot.wait_strategy_acquired,
        "event+high_resolution_timer"
    );
    assert_eq!(snapshot.observer_dropped_samples, 0);
    assert_eq!(
        telemetry["records"]
            .as_array()
            .expect("telemetry records")
            .len(),
        if observer { expected_packets.len() } else { 0 }
    );
    if observer {
        assert_eq!(
            telemetry["accepted"].as_u64(),
            Some(expected_packets.len() as u64)
        );
        assert_eq!(telemetry["dropped"].as_u64(), Some(0));
        assert_eq!(telemetry["observer_queue_dropped"].as_u64(), Some(0));
    }
    drop(captures);

    let raw_output_path = if save_raw && observer {
        std::env::var_os("SKY_WP1R_WORKER_RAW_DIR").map(|raw_dir| {
            let path = std::path::PathBuf::from(raw_dir).join(format!(
                "{}_width{}_pair{}_{}_{}.json",
                name,
                width,
                pair_index + 1,
                run_order,
                load_mode
            ));
            std::fs::create_dir_all(path.parent().expect("raw directory parent"))
                .expect("create external raw evidence directory");
            std::fs::write(&path, &telemetry_json).expect("write raw worker event samples");
            path.to_string_lossy().into_owned()
        })
    } else {
        None
    };
    let event_quantiles = if observer {
        wp1r_event_quantiles(&telemetry, clock.frequency_hz().get())
    } else {
        serde_json::Value::Null
    };
    let first_send_completion_after_physical_eligibility_ticks = telemetry["records"]
        .as_array()
        .and_then(|records| {
            records.iter().find(|record| {
                record["sendinput_completion_qpc_available"] == true
                    && record["physical_eligibility_qpc_available"] == true
            })
        })
        .map(|record| {
            record["sendinput_completion_qpc_ticks"]
                .as_u64()
                .expect("first completion QPC")
                .saturating_sub(
                    record["physical_eligibility_qpc_ticks"]
                        .as_u64()
                        .expect("first physical eligibility QPC"),
                )
        });
    let mut output = serde_json::json!({
        "case": name,
        "observer_label": observer_label,
        "effective_observer_enabled": policy.observer_enabled,
        "requested_wait_policy": snapshot.requested_wait_policy,
        "effective_wait_policy": snapshot.effective_wait_policy,
        "effective_spin_threshold_us": snapshot.effective_spin_threshold_us,
        "spin_threshold_source": snapshot.spin_threshold_source,
        "spin_threshold_override_us": spin_threshold_override_us,
        "actual_wait_strategy_acquired": snapshot.wait_strategy_acquired,
        "run_order": run_order,
        "pair_index": pair_index + 1,
        "load_mode": load_mode,
        "first_send_completion_after_physical_eligibility_ticks": first_send_completion_after_physical_eligibility_ticks,
        "mock_latency_base_us": mock_latency_base_us,
        "chord_count": chords.len(),
        "max_authored_chord_width": chords
            .iter()
            .map(|chord| chord.scan_codes.len())
            .max()
            .unwrap_or_default(),
        "mock_backend_only": true,
        "mock_send_calls": send_calls.load(Ordering::SeqCst),
        "physical_sendinput_calls": 0,
        "modifier_source": "existing synthetic all-clear test query",
        "foreground_owner_authority": "disabled; worker benchmark does not reach focus-owner Win32 branch",
        "priority_mode": "off",
        "supervisor_lease_timeout_us": 0,
    });
    let packets_and_status = serde_json::json!({
        "packets": packets.len(),
        "packet_order": packets.iter().map(|packet| serde_json::json!({"up_mask":packet.up_mask,"down_mask":packet.down_mask})).collect::<Vec<_>>(),
        "packet_statuses": statuses.iter().map(|status| format!("{status:?}")).collect::<Vec<_>>(),
        "status": snapshot.status,
        "release_obligation_mask": snapshot.final_release_obligation_mask,
        "generation_accounting": {
            "activated": snapshot.generation_accounting.activated,
            "released": snapshot.generation_accounting.released,
            "cancelled": snapshot.generation_accounting.cancelled,
        },
        "mock_send_calls": send_calls.load(Ordering::SeqCst),
        "physical_sendinput_calls": 0,
    });
    let runtime_metrics = serde_json::json!({
        "elapsed_pre_plan_through_join_snapshot_and_telemetry_extraction_qpc_ticks": elapsed_ticks,
        "qpc_frequency_hz": clock.frequency_hz().get(),
        "process_cpu_us_pre_plan_through_telemetry_extraction_including_bounded_load_thread": process_cpu_us,
        "worker_cpu_us": snapshot.worker_cpu_time_us,
        "worker_process_cpu_us": snapshot.process_cpu_time_us,
        "spin_time_fraction_of_playback_wall_ppm": snapshot.spin_duty_cycle_ppm,
        "spin_time_us": snapshot.spin_time_us,
        "playback_wall_time_us": snapshot.playback_wall_time_us,
        "idle_wake_count": snapshot.idle_wake_count,
        "wait_interrupted_count": snapshot.wait_interrupted_count,
        "wait_planned_gap_max_us": snapshot.wait_planned_gap_max_us,
        "wait_planned_gap_hot_count": snapshot.wait_planned_gap_hot_count,
        "wait_planned_gap_cold_count": snapshot.wait_planned_gap_cold_count,
    });
    let stage_metrics = serde_json::json!({
        "physical_target_to_wake_max_us": snapshot.physical_target_to_wake_max_us,
        "wake_to_send_max_us": snapshot.wake_to_send_max_us,
        "wake_to_final_policy_max_us": snapshot.wake_to_final_policy_max_us,
        "final_policy_to_pre_call_max_us": snapshot.final_policy_to_pre_call_max_us,
        "sendinput_duration_max_us": snapshot.sendinput_duration_max_us,
        "core_post_send_max_us": snapshot.core_post_send_max_us,
        "observer_duration_max_us": snapshot.observer_duration_max_us,
        "observer_dropped_samples": snapshot.observer_dropped_samples,
        "startup_latency_us": snapshot.startup_latency_us,
        "wait_window_sample_count": snapshot.wait_window_sample_count,
        "core_post_send_window_sample_count": snapshot.core_post_send_window_sample_count,
        "sendinput_window_sample_count": snapshot.sendinput_window_sample_count,
    });
    let raw_metrics = serde_json::json!({
        "observer_event_quantiles_us": event_quantiles,
        "raw_telemetry_json": raw_output_path,
    });
    for extra in [
        packets_and_status,
        runtime_metrics,
        stage_metrics,
        raw_metrics,
    ] {
        for (key, value) in extra.as_object().expect("benchmark result object") {
            output[key] = value.clone();
        }
    }
    output
}

fn wp1r_build_worker_chords(
    name: &str,
    keys: &[u16],
    count: usize,
    chord_gap_us: u64,
) -> Vec<OnsetChordInput> {
    (0..count)
        .map(|index| {
            let chord_keys: Vec<u16> = match name {
                "alternating_disjoint_mixed" if index % 2 == 0 => vec![keys[0]],
                "alternating_disjoint_mixed" => keys[1..].to_vec(),
                "calibration_single" => vec![keys[0]],
                _ => keys.to_vec(),
            };
            OnsetChordInput {
                source_action_index: index as u32,
                scheduled_us: (index as u64) * chord_gap_us,
                scan_codes: chord_keys.into_iter().collect(),
            }
        })
        .collect()
}

fn wp1r_calibrated_mixed_interval_us(keys: &[u16], hold_us: u64, load_mode: &str) -> (u64, u64) {
    let calibration_chords = wp1r_build_worker_chords("calibration_single", keys, 1, 0);
    let calibration = run_wp1r_worker_case(Wp1rWorkerCase {
        name: "calibration_single",
        chords: &calibration_chords,
        scan_codes: keys,
        hold_us,
        mock_latency_base_us: 25_000,
        spin_threshold_override_us: None,
        observer: true,
        run_order: "calibration",
        pair_index: 0,
        load_mode,
        save_raw: false,
    });
    let offset_ticks = calibration["first_send_completion_after_physical_eligibility_ticks"]
        .as_u64()
        .expect("calibration captured first completion offset");
    let qpc_frequency_hz = calibration["qpc_frequency_hz"]
        .as_u64()
        .expect("calibration QPC frequency");
    let offset_us = u64::try_from(
        u128::from(offset_ticks)
            .saturating_mul(1_000_000)
            .saturating_add(u128::from(qpc_frequency_hz) - 1)
            .checked_div(u128::from(qpc_frequency_hz))
            .unwrap_or_default(),
    )
    .unwrap_or(u64::MAX);
    (hold_us.saturating_add(offset_us), offset_ticks)
}

struct Wp1rBoundedLoad {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Wp1rBoundedLoad {
    fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("wp1r-bounded-load".to_string())
            .spawn(move || {
                while !worker_stop.load(Ordering::Acquire) {
                    let busy_start = Instant::now();
                    while busy_start.elapsed() < Duration::from_millis(5)
                        && !worker_stop.load(Ordering::Acquire)
                    {
                        std::hint::spin_loop();
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            })
            .expect("start one bounded load thread");
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Wp1rBoundedLoad {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.join().expect("bounded load worker join");
        }
    }
}

#[test]
fn wp1r_worker_benchmark_rejects_mislabeled_observer_and_legacy_wait_policy() {
    assert_eq!(
        parse_wp1r_observer_label("qualification_observer_off"),
        Ok(false)
    );
    assert_eq!(
        parse_wp1r_observer_label("qualification_observer_on"),
        Ok(true)
    );
    assert!(parse_wp1r_observer_label("observer_off").is_err());
    assert!(validate_wp1r_runtime_policy("qualification_observer_off", true, true).is_err());
    assert!(validate_wp1r_runtime_policy("qualification_observer_on", true, false).is_err());
    assert!(validate_wp1r_runtime_policy("qualification_observer_on", true, true).is_ok());
}

#[test]
fn wp1r_corrected_worker_nonphysical_benchmark_when_enabled() {
    let bench_mode = match std::env::var("SKY_WP1R_WORKER_BENCH") {
        Ok(mode) => mode,
        Err(_) if std::env::var_os("SKY_WP1R_WORKER_BENCH_LOAD").is_some() => "full".to_string(),
        Err(_) => return,
    };
    if !matches!(bench_mode.as_str(), "full" | "mixed_width5") {
        panic!("SKY_WP1R_WORKER_BENCH must be full or mixed_width5");
    }
    let load_mode = if std::env::var_os("SKY_WP1R_WORKER_BENCH_LOAD").is_some() {
        assert_eq!(
            bench_mode, "full",
            "bounded load uses the full width-15 slice"
        );
        "one_core_approx_50pct_bounded"
    } else {
        "quiet"
    };
    if bench_mode == "mixed_width5" && load_mode != "quiet" {
        panic!("mixed_width5 focused run is only defined for a quiet host");
    }
    let bounded_load = (load_mode != "quiet").then(Wp1rBoundedLoad::start);

    let hold_us = 17_167;
    let mut cases = Vec::new();
    let widths: &[usize] = if bench_mode == "mixed_width5" {
        &[5]
    } else if load_mode == "quiet" {
        &[1, 5, 15]
    } else {
        &[15]
    };
    for width in widths.iter().copied() {
        let keys = &PHYSICAL_INSTRUMENT_SCAN_CODES[..width];
        let workloads: &[&str] = if bench_mode == "mixed_width5" {
            &["alternating_disjoint_mixed"]
        } else if width > 1 {
            &[
                "dense_repeat_i_eq_h",
                "sparse_100ms",
                "alternating_disjoint_mixed",
            ]
        } else {
            &["dense_repeat_i_eq_h", "sparse_100ms"]
        };
        for name in workloads.iter().copied() {
            // Equal full-geometry warmups for both observer modes, excluded from evidence.
            for observer in [false, true] {
                let (chord_gap_us, mock_latency_base_us) = if name == "alternating_disjoint_mixed" {
                    let (interval_us, _) =
                        wp1r_calibrated_mixed_interval_us(keys, hold_us, load_mode);
                    (interval_us, 25_000)
                } else if name == "sparse_100ms" {
                    (100_000, 0)
                } else {
                    (hold_us, 0)
                };
                let chords =
                    wp1r_build_worker_chords(name, keys, WP1R_WORKER_CHORD_COUNT, chord_gap_us);
                let _ = run_wp1r_worker_case(Wp1rWorkerCase {
                    name,
                    chords: &chords,
                    scan_codes: keys,
                    hold_us,
                    mock_latency_base_us,
                    spin_threshold_override_us: None,
                    observer,
                    run_order: "warmup",
                    pair_index: 0,
                    load_mode,
                    save_raw: false,
                });
            }
            for pair_index in 0..WP1R_WORKER_PAIR_COUNT {
                let (chord_gap_us, mock_latency_base_us, calibration_offset_ticks) =
                    if name == "alternating_disjoint_mixed" {
                        let (interval_us, offset_ticks) =
                            wp1r_calibrated_mixed_interval_us(keys, hold_us, load_mode);
                        (interval_us, 25_000, Some(offset_ticks))
                    } else if name == "sparse_100ms" {
                        (100_000, 0, None)
                    } else {
                        (hold_us, 0, None)
                    };
                let chords =
                    wp1r_build_worker_chords(name, keys, WP1R_WORKER_CHORD_COUNT, chord_gap_us);
                let observer_order = if pair_index % 2 == 0 {
                    [false, true]
                } else {
                    [true, false]
                };
                for (side, observer) in observer_order.into_iter().enumerate() {
                    let run_order = if side == 0 { "A" } else { "B" };
                    let mut result = run_wp1r_worker_case(Wp1rWorkerCase {
                        name,
                        chords: &chords,
                        scan_codes: keys,
                        hold_us,
                        mock_latency_base_us,
                        spin_threshold_override_us: None,
                        observer,
                        run_order,
                        pair_index,
                        load_mode,
                        save_raw: true,
                    });
                    result["authored_interval_us"] = serde_json::json!(chord_gap_us);
                    result["mixed_completion_offset_calibration_ticks"] =
                        serde_json::json!(calibration_offset_ticks);
                    cases.push(result);
                }
            }
        }
    }
    drop(bounded_load);

    println!(
        "WP1R_WORKER_BENCH_JSON={}",
        serde_json::json!({
            "schema_version": 2,
            "benchmark": "wp1r_corrected_worker_nonphysical",
            "session_path": "NativeDispatchSession worker thread + production HybridWaiter + mock transport",
            "qpc_frequency_hz": sky_dispatch_win32::clock::qpc_frequency_checked().expect("QPC frequency"),
            "load_mode": load_mode,
            "chords_per_session": WP1R_WORKER_CHORD_COUNT,
            "balanced_observer_pairs_per_condition": WP1R_WORKER_PAIR_COUNT,
            "observer_order": "AB then BA alternating by pair",
            "target_authority": "focus disabled; no owner authority; no foreground query",
            "qualification_observer": "matches EffectiveRuntimePolicy asserted before session creation",
            "wait_policy": "Production profile + ProductionFixed, no test spin threshold override; real snapshot asserted at 1000us",
            "packet_capture": "mock backend; real physical SendInput path is unreachable",
            "synthetic_test_support": "all-clear modifier query; no native parity claim",
            "probe_overhead": "observer-on runs capture bounded per-packet QPC records; observer-off reports aggregate session values only",
            "spin_metric_definition": "spin-time fraction of playback wall time; not CPU utilization",
            "raw_telemetry_directory": std::env::var("SKY_WP1R_WORKER_RAW_DIR").ok(),
            "cases": cases,
        })
    );
}

#[test]
fn wp1r_targeted_worker_case_when_enabled() {
    if std::env::var_os("SKY_WP1R_TARGETED_WORKER").is_none() {
        return;
    }

    let targeted_case =
        std::env::var("SKY_WP1R_WORKER_CASE").expect("targeted worker case selector");
    let (width, workload) = match targeted_case.as_str() {
        "width1_sparse" => (1, "sparse_100ms"),
        "width15_dense" => (15, "dense_repeat_i_eq_h"),
        "width15_sparse" => (15, "sparse_100ms"),
        "width15_mixed" => (15, "alternating_disjoint_mixed"),
        _ => panic!("unsupported targeted worker case {targeted_case}"),
    };
    let observer = match std::env::var("SKY_WP1R_WORKER_OBSERVER").as_deref() {
        Ok("off") => false,
        Ok("on") => true,
        _ => panic!("SKY_WP1R_WORKER_OBSERVER must be off or on"),
    };
    let spin_threshold_us = match std::env::var("SKY_WP1R_FIXED_SPIN_US").as_deref() {
        Ok("250") => Some(250),
        Ok("500") => Some(500),
        Ok("1000") | Err(_) => None,
        _ => panic!("SKY_WP1R_FIXED_SPIN_US must be 250, 500, or 1000"),
    };
    let load_mode = if std::env::var_os("SKY_WP1R_WORKER_BENCH_LOAD").is_some() {
        assert_eq!(width, 15, "the bounded-load lane uses width 15 only");
        "one_core_approx_50pct_bounded"
    } else {
        "quiet"
    };
    let bounded_load = (load_mode != "quiet").then(Wp1rBoundedLoad::start);

    let hold_us = 17_167;
    let authored_interval_us = match workload {
        "dense_repeat_i_eq_h" => hold_us,
        "sparse_100ms" => 100_000,
        // Hold plus the fixed synthetic transport delay gives each source
        // variant identical mixed-packet geometry; no per-run recalibration.
        "alternating_disjoint_mixed" => hold_us + 25_000,
        _ => unreachable!(),
    };
    let mock_latency_base_us = if workload == "alternating_disjoint_mixed" {
        25_000
    } else {
        0
    };
    let scan_codes = &PHYSICAL_INSTRUMENT_SCAN_CODES[..width];
    let chords = wp1r_build_worker_chords(
        workload,
        scan_codes,
        WP1R_WORKER_CHORD_COUNT,
        authored_interval_us,
    );
    let run_order =
        std::env::var("SKY_WP1R_WORKER_RUN_ORDER").unwrap_or_else(|_| "single".to_string());
    let pair_index = std::env::var("SKY_WP1R_WORKER_PAIR_INDEX")
        .ok()
        .map(|value| value.parse::<usize>().expect("numeric pair index"))
        .unwrap_or(0);
    let mut result = run_wp1r_worker_case(Wp1rWorkerCase {
        name: workload,
        chords: &chords,
        scan_codes,
        hold_us,
        mock_latency_base_us,
        spin_threshold_override_us: spin_threshold_us,
        observer,
        run_order: &run_order,
        pair_index,
        load_mode,
        save_raw: observer,
    });
    drop(bounded_load);
    result["targeted_case"] = serde_json::json!(targeted_case);
    result["authored_interval_us"] = serde_json::json!(authored_interval_us);
    result["requested_spin_arm_us"] = serde_json::json!(spin_threshold_us.unwrap_or(1_000));
    result["onsets_per_run"] = serde_json::json!(WP1R_WORKER_CHORD_COUNT);
    println!("WP1R_TARGETED_WORKER_JSON={result}");
}

#[test]
fn wp1r_event_quantiles_keep_gate_completion_and_authored_deadline_distinct() {
    let telemetry = serde_json::json!({
        "records": [
            {
                "sendinput_completion_qpc_available": true,
                "send_status": 0,
                "timer_arm_qpc_available": true,
                "timer_return_qpc_available": false,
                "physical_eligibility_qpc_available": true,
                "physical_eligibility_qpc_ticks": 100,
                "target_crossing_qpc_ticks": 110,
                "final_policy_qpc_ticks": 115,
                "pre_call_qpc_ticks": 120,
                "sendinput_completion_qpc_ticks": 125,
                "wake_qpc_available": true,
                "wake_qpc_ticks": 90
            },
            {
                "sendinput_completion_qpc_available": true,
                "send_status": 0,
                "timer_arm_qpc_available": false,
                "timer_return_qpc_available": false,
                "physical_eligibility_qpc_available": true,
                "physical_eligibility_qpc_ticks": 200,
                "target_crossing_qpc_ticks": 210,
                "final_policy_qpc_ticks": 215,
                "pre_call_qpc_ticks": 220,
                "sendinput_completion_qpc_ticks": 225,
                "wake_qpc_available": false
            }
        ]
    });
    let result = wp1r_event_quantiles(&telemetry, 1_000_000);

    assert_eq!(result["gate_start_to_pre_call_us"]["p50"], 10);
    assert_eq!(result["precall_to_mock_completion_us"]["p50"], 5);
    assert_eq!(
        result["authored_deadline_relative_qpc_ticks"]["S_minus_D"]["p50"],
        20
    );
    assert_eq!(
        result["authored_deadline_relative_qpc_ticks"]["W_minus_D"]["p50"],
        -10
    );
    assert_eq!(
        result["authored_deadline_relative_qpc_ticks"]["no_wake_count"],
        1
    );
    assert_eq!(result["wait_observations"]["timer_arm_sample_count"], 1);
    assert_eq!(result["wait_observations"]["timer_return_sample_count"], 0);
    assert!(
        result
            .get("target_crossing_to_mock_completion_us")
            .is_none()
    );
}

const WP1R_FOREGROUND_BLOCKS: usize = 1_000;
const WP1R_FOREGROUND_CALLS_PER_BLOCK: usize = 16;
const WP1R_FOREGROUND_WARMUP_CALLS: usize = 256;

fn wp1r_measure_foreground_blocks<F>(
    clock: sky_dispatch_win32::clock::QpcClock,
    expected_hwnd: isize,
    mut operation: F,
) -> Vec<u64>
where
    F: FnMut(),
{
    let mut samples = Vec::with_capacity(WP1R_FOREGROUND_BLOCKS);
    for _ in 0..WP1R_FOREGROUND_BLOCKS {
        let started = clock.now().expect("foreground block start QPC");
        for _ in 0..WP1R_FOREGROUND_CALLS_PER_BLOCK {
            operation();
        }
        let completed = clock.now().expect("foreground block end QPC");
        let elapsed = completed
            .checked_duration_since(started)
            .expect("foreground block QPC ordering")
            .as_u64();
        samples.push(elapsed);
        assert_eq!(
            sky_dispatch_win32::focus::current_foreground_window_for_benchmark(),
            Some(expected_hwnd),
            "focused project window changed during the foreground baseline"
        );
    }
    samples
}

fn wp1r_measure_qpc_pair_overhead(clock: sky_dispatch_win32::clock::QpcClock) -> Vec<u64> {
    let mut samples = Vec::with_capacity(WP1R_FOREGROUND_BLOCKS);
    for _ in 0..WP1R_FOREGROUND_BLOCKS {
        let started = clock.now().expect("probe overhead start QPC");
        let completed = clock.now().expect("probe overhead end QPC");
        samples.push(
            completed
                .checked_duration_since(started)
                .expect("QPC pair ordering")
                .as_u64(),
        );
    }
    samples
}

fn wp1r_foreground_group(
    label: &str,
    hwnd: isize,
    authority: &sky_dispatch_win32::focus::WindowIdentityAuthority,
    clock: sky_dispatch_win32::clock::QpcClock,
) -> serde_json::Value {
    let owner_pid = authority.identity().owner_pid;
    for _ in 0..WP1R_FOREGROUND_WARMUP_CALLS {
        let _ = clock.now().expect("foreground warmup QPC");
        assert_eq!(
            sky_dispatch_win32::focus::current_foreground_window_for_benchmark(),
            Some(hwnd),
            "focused project window changed during foreground warmup"
        );
        assert_eq!(
            sky_dispatch_win32::focus::foreground_window_owner_matches(hwnd, owner_pid),
            sky_dispatch_win32::focus::ForegroundOwnerMatch::Match,
            "fresh HWND/PID owner match changed during foreground warmup"
        );
        assert_eq!(
            authority.verify_final_process_identity(hwnd, owner_pid),
            sky_dispatch_win32::focus::WindowIdentityContinuity::Continuous,
            "retained process liveness check failed during foreground warmup"
        );
        assert_eq!(
            sky_dispatch_win32::input::observe_current_modifier_keys(),
            sky_dispatch_win32::input::ModifierKeyObservation::NoHeldObserved,
            "a supported modifier was held during foreground warmup"
        );
    }
    let qpc_pair_overhead = wp1r_measure_qpc_pair_overhead(clock);

    let f1 = wp1r_measure_foreground_blocks(clock, hwnd, || {
        assert_eq!(
            sky_dispatch_win32::focus::current_foreground_window_for_benchmark(),
            Some(hwnd),
            "raw GetForegroundWindow returned a different project window"
        );
    });

    sky_dispatch_win32::focus::reset_foreground_query_count();
    let f2 = wp1r_measure_foreground_blocks(clock, hwnd, || {
        assert_eq!(
            sky_dispatch_win32::focus::foreground_window_owner_matches(hwnd, owner_pid),
            sky_dispatch_win32::focus::ForegroundOwnerMatch::Match,
            "fresh HWND/PID owner match changed during measurement"
        );
    });
    let f2_foreground_queries = sky_dispatch_win32::focus::real_foreground_query_count();
    let f2_owner_queries = sky_dispatch_win32::focus::owner_query_count();
    let f2_query_calls = sky_dispatch_win32::focus::foreground_query_count();
    let expected_f2_calls = (WP1R_FOREGROUND_BLOCKS * WP1R_FOREGROUND_CALLS_PER_BLOCK) as u64;
    assert_eq!(f2_foreground_queries, expected_f2_calls);
    assert_eq!(f2_owner_queries, expected_f2_calls);
    assert_eq!(f2_query_calls, expected_f2_calls);

    sky_dispatch_win32::focus::reset_process_identity_counts_for_test();
    let f3 = wp1r_measure_foreground_blocks(clock, hwnd, || {
        assert_eq!(
            authority.verify_final_process_identity(hwnd, owner_pid),
            sky_dispatch_win32::focus::WindowIdentityContinuity::Continuous,
            "retained process liveness check failed"
        );
    });
    let f3_liveness_checks = sky_dispatch_win32::focus::process_liveness_check_count_for_test();
    let f3_process_time_calls = sky_dispatch_win32::focus::get_process_times_call_count_for_test();
    let f3_process_wait_calls = sky_dispatch_win32::focus::process_wait_call_count_for_test();
    assert_eq!(f3_liveness_checks, expected_f2_calls);
    assert_eq!(f3_process_wait_calls, expected_f2_calls);
    assert_eq!(
        f3_process_time_calls, 0,
        "final liveness proof must not call GetProcessTimes"
    );

    sky_dispatch_win32::focus::reset_process_identity_counts_for_test();
    sky_dispatch_win32::input::reset_async_key_state_query_count_for_test();
    let f4 = wp1r_measure_foreground_blocks(clock, hwnd, || {
        assert_eq!(
            authority.verify_final_process_identity(hwnd, owner_pid),
            sky_dispatch_win32::focus::WindowIdentityContinuity::Continuous,
            "combined F4 retained process liveness check failed"
        );
        assert_eq!(
            sky_dispatch_win32::input::observe_current_modifier_keys(),
            sky_dispatch_win32::input::ModifierKeyObservation::NoHeldObserved,
            "a supported modifier was held during F4"
        );
    });
    let f4_liveness_checks = sky_dispatch_win32::focus::process_liveness_check_count_for_test();
    let f4_process_wait_calls = sky_dispatch_win32::focus::process_wait_call_count_for_test();
    let f4_modifier_queries = sky_dispatch_win32::input::async_key_state_query_count_for_test();
    let expected_modifier_queries = expected_f2_calls * 5;
    assert_eq!(f4_liveness_checks, expected_f2_calls);
    assert_eq!(f4_process_wait_calls, expected_f2_calls);
    assert_eq!(f4_modifier_queries, expected_modifier_queries);

    serde_json::json!({
        "load_mode": label,
        "warmup_calls_per_api": WP1R_FOREGROUND_WARMUP_CALLS,
        "block_count": WP1R_FOREGROUND_BLOCKS,
        "calls_per_block": WP1R_FOREGROUND_CALLS_PER_BLOCK,
        "qpc_frequency_hz": clock.frequency_hz().get(),
        "probe_overhead_qpc_pair_ticks": wp1r_quantiles(&mut qpc_pair_overhead.clone()),
        "f1_getforegroundwindow_per_call_qpc_ticks":
            wp1r_block_per_call_quantiles(&f1, WP1R_FOREGROUND_CALLS_PER_BLOCK),
        "f1_timed_getforegroundwindow_calls": expected_f2_calls,
        "f1_focus_stability_getforegroundwindow_calls": WP1R_FOREGROUND_BLOCKS,
        "f1_total_getforegroundwindow_calls": expected_f2_calls + WP1R_FOREGROUND_BLOCKS as u64,
        "f2_hwnd_pid_match_per_call_qpc_ticks":
            wp1r_block_per_call_quantiles(&f2, WP1R_FOREGROUND_CALLS_PER_BLOCK),
        "f2_real_foreground_queries": f2_foreground_queries,
        "f2_owner_pid_queries": f2_owner_queries,
        "f2_total_counted_foreground_queries": f2_query_calls,
        "f2_focus_stability_getforegroundwindow_calls": WP1R_FOREGROUND_BLOCKS,
        "f2_total_getforegroundwindow_calls": expected_f2_calls + WP1R_FOREGROUND_BLOCKS as u64,
        "f3_retained_liveness_per_call_qpc_ticks":
            wp1r_block_per_call_quantiles(&f3, WP1R_FOREGROUND_CALLS_PER_BLOCK),
        "f3_retained_liveness_checks": f3_liveness_checks,
        "f3_waitforsingleobject_calls": f3_process_wait_calls,
        "f3_getprocesstimes_calls": f3_process_time_calls,
        "f4_liveness_plus_five_real_modifiers_per_call_qpc_ticks":
            wp1r_block_per_call_quantiles(&f4, WP1R_FOREGROUND_CALLS_PER_BLOCK),
        "f4_retained_liveness_checks": f4_liveness_checks,
        "f4_waitforsingleobject_calls": f4_process_wait_calls,
        "f4_getasynckeystate_calls": f4_modifier_queries,
        "modifier_queries_per_down_bearing_gate": 5,
        "query_count_instrumentation": "test-support thread-local counters at API boundaries; timings include this instrumentation",
        "qpc_pair_overhead_is_reported_not_subtracted": true,
        "raw_block_total_qpc_ticks": {
            "f1_getforegroundwindow": f1,
            "f2_hwnd_pid_match": f2,
            "f3_retained_liveness": f3,
            "f4_liveness_plus_modifiers": f4,
            "qpc_pair_overhead_ticks": qpc_pair_overhead,
        },
    })
}

fn wp1r_wait_until_qpc(
    clock: sky_dispatch_win32::clock::QpcClock,
    deadline: sky_dispatch_win32::clock::QpcTicks,
) {
    loop {
        let now = clock.now().expect("foreground admission wait QPC");
        if now >= deadline {
            return;
        }
        let remaining = deadline
            .checked_duration_since(now)
            .expect("foreground admission wait ordering");
        let sleep_us = clock
            .duration_to_us(remaining)
            .expect("foreground admission wait conversion")
            .saturating_sub(300)
            .max(1);
        std::thread::sleep(Duration::from_micros(sleep_us));
    }
}

fn wp1r_drain_dispatch_observation(
    harness: &ProductionDispatchTestHarness,
    expected_kind: &str,
    candidate_started: sky_dispatch_win32::clock::QpcTicks,
    packet: PhysicalPacket,
    hwnd: isize,
) -> serde_json::Value {
    use crate::engine::worker::dispatch::observation::DispatchObservation;

    let observation = harness
        .observer
        .pop_front()
        .expect("one direct dispatch observation");
    let (kind, gate_start, gate_end, pre_call, completion, status) = match observation {
        DispatchObservation::Down(observation) => {
            let kind = match (
                observation.requested_packet.up_mask != 0,
                observation.requested_packet.down_mask != 0,
            ) {
                (false, true) => "down_only",
                (true, true) => "mixed",
                (true, false) => "up_only",
                other => panic!("unexpected Down observation masks {other:?}"),
            };
            let handoff = observation
                .precision_handoff
                .expect("observed final gate boundaries");
            (
                kind,
                handoff
                    .target_crossing_qpc
                    .expect("final gate start QPC")
                    .as_u64(),
                observation
                    .final_policy_qpc
                    .expect("final policy QPC")
                    .as_u64(),
                observation
                    .pre_call_qpc
                    .expect("mock pre-call QPC")
                    .as_u64(),
                observation.sendinput_completion_qpc.as_u64(),
                observation.trace.result_status,
            )
        }
        DispatchObservation::Up(observation) => (
            "up_only",
            observation
                .precision_handoff
                .expect("observed Up final gate boundaries")
                .target_crossing_qpc
                .expect("Up final gate start QPC")
                .as_u64(),
            observation.final_policy_qpc.as_u64(),
            observation.pre_call_qpc.as_u64(),
            observation.sendinput_completion_qpc.as_u64(),
            observation.result_status,
        ),
        DispatchObservation::Wait(_) => panic!("direct candidate produced a wait observation"),
    };
    assert_eq!(kind, expected_kind, "observed packet type");
    assert!(
        gate_start <= gate_end && gate_end <= pre_call && pre_call <= completion,
        "final-gate timestamp ordering for {kind}: target={gate_start} policy={gate_end} pre_call={pre_call} completion={completion}"
    );
    assert_eq!(
        sky_dispatch_win32::focus::current_foreground_window_for_benchmark(),
        Some(hwnd),
        "focused project window changed during direct admission"
    );
    assert_eq!(
        status,
        sky_dispatch_win32::input::SendTransactionStatus::Complete
    );

    let real_foreground_queries = sky_dispatch_win32::focus::real_foreground_query_count();
    let owner_pid_queries = sky_dispatch_win32::focus::owner_query_count();
    let liveness_checks = sky_dispatch_win32::focus::process_liveness_check_count_for_test();
    let process_wait_calls = sky_dispatch_win32::focus::process_wait_call_count_for_test();
    let modifier_queries = sky_dispatch_win32::input::async_key_state_query_count_for_test();
    assert_eq!(
        real_foreground_queries, 1,
        "one actual GetForegroundWindow query per gate"
    );
    assert_eq!(owner_pid_queries, 1, "one exact owner PID query per gate");
    assert_eq!(
        sky_dispatch_win32::focus::foreground_query_count(),
        1,
        "one counted fresh foreground check per gate"
    );
    assert_eq!(
        liveness_checks, 1,
        "one retained process liveness check per gate"
    );
    assert_eq!(
        process_wait_calls, 1,
        "one real zero-time process wait per gate"
    );
    assert_eq!(
        modifier_queries,
        if expected_kind == "up_only" { 0 } else { 5 },
        "actual modifier API queries follow packet Down-bearing semantics"
    );
    serde_json::json!({
        "packet_type": kind,
        "candidate_to_precall_ticks": pre_call.saturating_sub(candidate_started.as_u64()),
        "final_gate_ticks": gate_end.saturating_sub(gate_start),
        "gate_to_precall_ticks": pre_call.saturating_sub(gate_end),
        "precall_to_mock_completion_ticks": completion.saturating_sub(pre_call),
        "packet": {"up_mask": packet.up_mask, "down_mask": packet.down_mask},
        "status": format!("{status:?}"),
        "real_foreground_queries": real_foreground_queries,
        "owner_pid_queries": owner_pid_queries,
        "retained_process_liveness_checks": liveness_checks,
        "waitforsingleobject_calls": process_wait_calls,
        "actual_getasynckeystate_queries": modifier_queries,
        "physical_sendinput_calls": 0,
    })
}

fn wp1r_dispatch_unmeasured_candidate(
    harness: &mut ProductionDispatchTestHarness,
    candidate: crate::engine::worker::DispatchCandidate,
) {
    assert_eq!(
        harness.dispatch_candidate_for_test(candidate, false),
        crate::engine::worker::DispatchOutcome::Dispatched,
        "mock-only setup/cleanup candidate dispatch"
    );
}

fn wp1r_prepare_direct_candidate(
    harness: &mut ProductionDispatchTestHarness,
    up_mask: u16,
    down_chord: Option<sky_dispatch_core::executor::PreparedChord>,
    offset_us: u64,
) -> crate::engine::worker::DispatchCandidate {
    let offset_ticks = harness
        .qpc_duration_from_us_for_test(offset_us)
        .expect("direct candidate offset conversion");
    harness
        .prepare_candidate_with_observer_for_test(
            up_mask,
            down_chord,
            sky_dispatch_core::time::TimelineTicks::from_raw(offset_ticks.as_u64()),
            true,
        )
        .expect("prepare direct final-gate candidate")
        .expect("direct final-gate candidate")
}

fn wp1r_measured_direct_gate_sample(
    gate_kind: &str,
    sample_index: usize,
    hwnd: isize,
    authority: &Arc<sky_dispatch_win32::focus::WindowIdentityAuthority>,
) -> serde_json::Value {
    let hold_us = 17_167;
    let chords = if gate_kind == "mixed" {
        vec![
            OnsetChordInput {
                source_action_index: 0,
                scheduled_us: 0,
                scan_codes: smallvec::smallvec![PHYSICAL_INSTRUMENT_SCAN_CODES[0]],
            },
            OnsetChordInput {
                source_action_index: 1,
                scheduled_us: hold_us,
                scan_codes: smallvec::smallvec![PHYSICAL_INSTRUMENT_SCAN_CODES[1]],
            },
        ]
    } else {
        vec![OnsetChordInput {
            source_action_index: 0,
            scheduled_us: 0,
            scan_codes: smallvec::smallvec![PHYSICAL_INSTRUMENT_SCAN_CODES[0]],
        }]
    };
    let mut harness = ProductionDispatchTestHarness::new_with_real_foreground_owner_for_benchmark(
        &chords,
        hwnd,
        Arc::clone(authority),
    );
    let clock = harness.resources.clock;
    let epoch = clock.now().expect("direct gate sample epoch");
    harness
        .reanchor_playback_clock_for_test(epoch)
        .expect("direct gate sample reanchor");
    let packets = harness.configure_mock_packet_sender_for_test(&[]);
    harness
        .attach_executor_for_test()
        .expect("direct gate executor");
    let first_down_chord = harness.current_executor_chord_for_test();
    let first_candidate = wp1r_prepare_direct_candidate(&mut harness, 0, first_down_chord, 0);
    if gate_kind != "down" {
        wp1r_dispatch_unmeasured_candidate(&mut harness, first_candidate);
    }

    let measured_offset_us = match gate_kind {
        "down" => 0,
        "up" | "mixed" => {
            let due = epoch
                .checked_add_duration(
                    clock
                        .duration_from_us(hold_us + 1_000)
                        .expect("hold boundary conversion"),
                )
                .expect("hold boundary target");
            wp1r_wait_until_qpc(clock, due);
            hold_us + 1_000
        }
        _ => panic!("unknown direct final-gate sample kind"),
    };
    let (up_mask, down_chord, expected_kind) = match gate_kind {
        "down" => (0, harness.current_executor_chord_for_test(), "down_only"),
        "up" => (1, None, "up_only"),
        "mixed" => (1, harness.current_executor_chord_for_test(), "mixed"),
        _ => unreachable!(),
    };
    let candidate_started = clock.now().expect("candidate-to-precall start QPC");
    let candidate =
        wp1r_prepare_direct_candidate(&mut harness, up_mask, down_chord, measured_offset_us);
    let packet = candidate.packet_masks();
    let expected_packet = match gate_kind {
        "down" => PhysicalPacket::new(0, 1),
        "up" => PhysicalPacket::new(1, 0),
        "mixed" => PhysicalPacket::new(1, 2),
        _ => unreachable!(),
    };
    assert_eq!(
        packet, expected_packet,
        "production scheduler packet geometry"
    );

    sky_dispatch_win32::focus::reset_foreground_query_count();
    sky_dispatch_win32::focus::reset_process_identity_counts_for_test();
    sky_dispatch_win32::input::reset_async_key_state_query_count_for_test();
    assert_eq!(
        harness.dispatch_candidate_for_test(candidate, true),
        crate::engine::worker::DispatchOutcome::Dispatched,
        "actual final admission passed with the mock packet sender"
    );
    let measured =
        wp1r_drain_dispatch_observation(&harness, expected_kind, candidate_started, packet, hwnd);

    if gate_kind == "down" {
        let due = epoch
            .checked_add_duration(
                clock
                    .duration_from_us(hold_us + 1_000)
                    .expect("cleanup hold conversion"),
            )
            .expect("cleanup hold target");
        wp1r_wait_until_qpc(clock, due);
        let cleanup = harness
            .prepare_candidate_for_test(
                1,
                None,
                sky_dispatch_core::time::TimelineTicks::from_raw(
                    clock
                        .duration_from_us(hold_us + 1_000)
                        .expect("cleanup candidate conversion")
                        .as_u64(),
                ),
            )
            .expect("prepare mock Up after Down sample")
            .expect("cleanup Up candidate");
        wp1r_dispatch_unmeasured_candidate(&mut harness, cleanup);
    } else if gate_kind == "mixed" {
        // The normal mixed admission can shift the synthetic scheduler's release
        // deadline slightly past the nominal onset-plus-hold boundary. Keep the
        // unmeasured cleanup well beyond that boundary so setup never treats a
        // valid production Wait as a failed Up candidate.
        let cleanup_offset_us = hold_us * 2 + 5_000;
        let due = epoch
            .checked_add_duration(
                clock
                    .duration_from_us(cleanup_offset_us)
                    .expect("mixed cleanup offset conversion"),
            )
            .expect("mixed cleanup target");
        wp1r_wait_until_qpc(clock, due);
        let cleanup = harness
            .prepare_candidate_for_test(
                2,
                None,
                sky_dispatch_core::time::TimelineTicks::from_raw(
                    clock
                        .duration_from_us(cleanup_offset_us)
                        .expect("mixed cleanup candidate conversion")
                        .as_u64(),
                ),
            )
            .expect("prepare mock Up after mixed sample")
            .expect("mixed cleanup Up candidate");
        wp1r_dispatch_unmeasured_candidate(&mut harness, cleanup);
    }
    assert_eq!(harness.release_obligation_mask_for_test(), 0);
    let capture = packets.lock().expect("mock packet evidence");
    let captured_packets: Vec<_> = capture.iter().map(|entry| entry.0).collect();
    let expected_packets: &[PhysicalPacket] = match gate_kind {
        "down" | "up" => &[PhysicalPacket::new(0, 1), PhysicalPacket::new(1, 0)],
        "mixed" => &[
            PhysicalPacket::new(0, 1),
            PhysicalPacket::new(1, 2),
            PhysicalPacket::new(2, 0),
        ],
        _ => unreachable!(),
    };
    assert_eq!(captured_packets.as_slice(), expected_packets);
    assert!(capture.iter().all(|(packet, evidence)| {
        evidence.confirmed_mask == (packet.up_mask | packet.down_mask)
            && evidence.skipped_mask == 0
            && evidence.attempts == 1
    }));
    drop(capture);

    let mut result = measured;
    result["sample_index"] = serde_json::json!(sample_index);
    result["mock_packet_count"] = serde_json::json!(captured_packets.len());
    result
}

fn wp1r_direct_gate_summary(samples: &[serde_json::Value], gate_kind: &str) -> serde_json::Value {
    let selected: Vec<_> = samples
        .iter()
        .filter(|sample| sample["packet_type"] == gate_kind)
        .collect();
    let mut gate_ticks: Vec<u64> = selected
        .iter()
        .filter_map(|sample| sample["final_gate_ticks"].as_u64())
        .collect();
    let mut candidate_to_precall_ticks: Vec<u64> = selected
        .iter()
        .filter_map(|sample| sample["candidate_to_precall_ticks"].as_u64())
        .collect();
    let mut gate_to_precall_ticks: Vec<u64> = selected
        .iter()
        .filter_map(|sample| sample["gate_to_precall_ticks"].as_u64())
        .collect();
    let mut precall_to_completion_ticks: Vec<u64> = selected
        .iter()
        .filter_map(|sample| sample["precall_to_mock_completion_ticks"].as_u64())
        .collect();
    assert_eq!(
        selected.len(),
        100,
        "direct final gate samples per packet type"
    );
    serde_json::json!({
        "packet_type": gate_kind,
        "sample_count": selected.len(),
        "final_gate_qpc_ticks": wp1r_quantiles(&mut gate_ticks),
        "candidate_to_precall_qpc_ticks": wp1r_quantiles(&mut candidate_to_precall_ticks),
        "gate_to_precall_qpc_ticks": wp1r_quantiles(&mut gate_to_precall_ticks),
        "precall_to_mock_completion_qpc_ticks": wp1r_quantiles(&mut precall_to_completion_ticks),
        "foreground_owner_queries_per_gate": 1,
        "retained_liveness_checks_per_gate": 1,
        "modifier_queries_per_gate": if gate_kind == "up_only" { 0 } else { 5 },
        "physical_sendinput_calls": 0,
        "probe_boundary": "candidate start precedes scheduler evaluation and stack preparation; final gate timestamps are from the dispatch observation",
    })
}

fn wp1r_reject_mismatched_expected_owner(hwnd: isize, actual_owner_pid: u32) -> serde_json::Value {
    let mismatched_expected_pid = if actual_owner_pid == u32::MAX {
        actual_owner_pid - 1
    } else {
        actual_owner_pid + 1
    };
    sky_dispatch_win32::focus::reset_foreground_query_count();
    assert_eq!(
        sky_dispatch_win32::focus::foreground_window_owner_matches(hwnd, mismatched_expected_pid),
        sky_dispatch_win32::focus::ForegroundOwnerMatch::OwnerMismatch,
        "the current project HWND must reject a deliberately mismatched expected owner"
    );
    assert_eq!(sky_dispatch_win32::focus::real_foreground_query_count(), 1);
    assert_eq!(sky_dispatch_win32::focus::owner_query_count(), 1);
    assert_eq!(sky_dispatch_win32::focus::foreground_query_count(), 1);
    assert_eq!(
        sky_dispatch_win32::focus::current_foreground_window_for_benchmark(),
        Some(hwnd),
        "mismatch rejection must leave the manually focused project window unchanged"
    );
    serde_json::json!({
        "result": "mismatch_rejected",
        "mismatch_kind": "wrong_expected_owner_for_same_project_hwnd",
        "real_foreground_queries": 1,
        "owner_pid_queries": 1,
        "physical_sendinput_calls": 0,
        "included_in_healthy_timing_samples": false,
    })
}

#[test]
fn wp1r_project_window_foreground_and_admission_baseline_when_enabled() {
    if std::env::var_os("SKY_WP1R_FOREGROUND_BENCH").is_none() {
        return;
    }
    sky_dispatch_win32::focus::set_foreground_window_for_test(None);
    sky_dispatch_win32::focus::set_foreground_owner_for_test(None);
    sky_dispatch_win32::focus::set_window_live_for_test(None);
    let hwnd = sky_dispatch_win32::focus::current_foreground_window_for_benchmark()
        .expect("manually focused visible Sky Auto Player window");
    let authority = Arc::new(
        sky_dispatch_win32::focus::retain_window_identity(hwnd)
            .expect("retain read-only identity for focused project window"),
    );
    let identity = authority.identity();
    assert_eq!(identity.hwnd, hwnd);
    assert_eq!(
        identity.process_image_basename.to_ascii_lowercase(),
        "sky_desktop_shell.exe",
        "foreground target must belong to the project desktop shell"
    );
    assert_eq!(identity.title, "Sky Auto Player");
    assert_eq!(
        authority.continuity(),
        sky_dispatch_win32::focus::WindowIdentityContinuity::Continuous
    );

    let clock = sky_dispatch_win32::clock::QpcClock::initialize().expect("host QPC");
    let mut groups = Vec::new();
    groups.push(wp1r_foreground_group("quiet", hwnd, &authority, clock));
    {
        let _bounded_load = Wp1rBoundedLoad::start();
        groups.push(wp1r_foreground_group(
            "one_core_approx_50pct_bounded",
            hwnd,
            &authority,
            clock,
        ));
    }

    let mut direct_gate_samples = Vec::with_capacity(300);
    for gate_kind in ["down", "up", "mixed"] {
        for sample_index in 0..100 {
            direct_gate_samples.push(wp1r_measured_direct_gate_sample(
                gate_kind,
                sample_index,
                hwnd,
                &authority,
            ));
        }
    }
    assert_eq!(
        sky_dispatch_win32::focus::current_foreground_window_for_benchmark(),
        Some(hwnd),
        "project focus changed during F5/F6 direct gate samples"
    );
    let direct_gate_summaries = ["down_only", "up_only", "mixed"]
        .map(|gate_kind| wp1r_direct_gate_summary(&direct_gate_samples, gate_kind));
    let mismatched_owner_rejection =
        wp1r_reject_mismatched_expected_owner(hwnd, authority.identity().owner_pid);

    if let Some(raw_dir) = std::env::var_os("SKY_WP1R_FOREGROUND_RAW_DIR") {
        let path = std::path::PathBuf::from(raw_dir).join("foreground-baseline-raw.json");
        std::fs::create_dir_all(path.parent().expect("foreground raw directory"))
            .expect("create foreground raw directory");
        std::fs::write(
            &path,
            serde_json::to_vec_pretty(&serde_json::json!({
                "foreground_groups": groups.clone(),
                "direct_gate_samples": direct_gate_samples.clone(),
                "mismatched_owner_rejection": mismatched_owner_rejection.clone(),
            }))
            .expect("serialize foreground raw samples"),
        )
        .expect("write foreground raw and direct-gate samples");
    }
    println!(
        "WP1R_FOREGROUND_GROUPS_JSON={}",
        serde_json::json!({
            "schema_version": 1,
            "target": "visible project-owned Sky Auto Player development window",
            "target_identity": "sky_desktop_shell.exe, title verified in memory; HWND and PID intentionally omitted",
            "manual_focus_only": true,
            "foreground_override_used": false,
            "setforegroundwindow_used": false,
            "api_scope": "GetForegroundWindow + exact HWND/PID ownership; no input capture and no physical SendInput",
            "groups": groups,
            "direct_final_gate_samples": direct_gate_summaries,
            "mismatched_owner_rejection": mismatched_owner_rejection,
            "direct_candidate_gate_seam": "existing ProductionDispatchTestHarness; real retained owner authority, actual foreground and modifiers, mock packet sender",
            "mixed_fallback": "not exercised; all mixed samples passed normal admission with no supported modifier held",
        })
    );
}

#[test]
fn direct_dispatch_worker_blocked_overlap_commits_up_before_repeat_down_on_late_wake() {
    // 25ms mock transport latency pushes completion + H well past Chord 1's authored onset,
    // exercising late wake bursts on an overlapping repeat and a disjoint chord.
    let hold_us = 17_167;
    let chords = [
        OnsetChordInput {
            source_action_index: 0,
            scheduled_us: 0,
            scan_codes: smallvec::smallvec![0x15],
        },
        OnsetChordInput {
            source_action_index: 1,
            scheduled_us: hold_us,
            scan_codes: smallvec::smallvec![0x15],
        },
        OnsetChordInput {
            source_action_index: 2,
            scheduled_us: hold_us + 1_000,
            scan_codes: smallvec::smallvec![0x16],
        },
    ];
    let (packets, snapshot) =
        run_mock_worker_packets(&chords, &[0x15, 0x16], hold_us, 25_000, true);
    assert_eq!(snapshot.status, "finished");
    assert_eq!(snapshot.final_release_obligation_mask, 0);
    assert_eq!(snapshot.generation_accounting.activated, 3);
    assert_eq!(snapshot.generation_accounting.released, 3);
    // Packet 0: Down 0x15 (bit 1).
    // Packet 1: Up 0x15 (bit 1) — repeat Down 0x15 is blocked while bit 1 is active!
    // Packet 2: Down 0x15 (bit 1) — unblocked immediately after Up commit.
    // Packet 3: Down 0x16 (bit 2) — disjoint from active bit 1, already overdue!
    // Remaining Ups release both bit 1 and bit 2 cleanly.
    assert_eq!(packets[0], PhysicalPacket::new(0, 0b01));
    assert_eq!(packets[1], PhysicalPacket::new(0b01, 0));
    assert_eq!(packets[2], PhysicalPacket::new(0, 0b01));
    assert_eq!(packets[3].down_mask, 0b10);
    for packet in &packets {
        assert_eq!(packet.up_mask & packet.down_mask, 0);
    }
}

#[test]
fn direct_dispatch_worker_paused_idle_performs_zero_periodic_wakes() {
    let chords = [
        OnsetChordInput {
            source_action_index: 0,
            scheduled_us: 0,
            scan_codes: smallvec::smallvec![0x15],
        },
        OnsetChordInput {
            source_action_index: 1,
            scheduled_us: 500_000,
            scan_codes: smallvec::smallvec![0x16],
        },
    ];
    let plan = build_onset_plan(&chords, &[0x15, 0x16], 17_167).expect("valid pause plan");
    let mut options = crate::engine::tests::support::test_session_options(
        plan,
        1,
        BackendConfig::Mock {
            latency_base_us: 0,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    );
    options.profile = DispatchProfile::MockTest;
    options.timing_observer_for_qualification = true;

    let session = NativeDispatchSession::new(options).expect("session admission");
    session.arm(0).expect("arm worker");
    session.pause().expect("pause worker");

    let deadline = Instant::now() + Duration::from_secs(2);
    while !session.snapshot_lite().is_paused && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(session.snapshot_lite().is_paused, "worker entered pause");

    let before = session.snapshot();
    std::thread::sleep(Duration::from_millis(80));
    let after = session.snapshot();

    assert_eq!(
        after.spin_observation_expected_samples, before.spin_observation_expected_samples,
        "clean paused worker must perform zero periodic timer wakes"
    );
    assert_eq!(
        after.wait_interrupted_count, before.wait_interrupted_count,
        "clean paused worker must not spuriously interrupt"
    );

    session.quit().expect("quit paused session");
    assert!(session.join(Duration::from_secs(2)).expect("join worker"));
    assert_eq!(session.snapshot().final_release_obligation_mask, 0);
}

#[test]
fn direct_dispatch_pre_wait_admission_rejects_controls_focus_and_invalid_target_without_staging() {
    let mut harness = ProductionDispatchTestHarness::new_down_only();

    // Healthy -> Proceed
    assert_eq!(
        harness.pre_wait_admission_for_test(),
        PreWaitAdmission::Proceed
    );

    // Focus loss -> Replan
    harness.config.focus.require_focus = true;
    harness.focus_active.store(false, Ordering::Release);
    assert_eq!(
        harness.pre_wait_admission_for_test(),
        PreWaitAdmission::Replan
    );
    harness.focus_active.store(true, Ordering::Release);
    harness.config.focus.require_focus = false;

    // Manual pause -> Replan
    harness.set_pause_requested_for_test(true);
    assert_eq!(
        harness.pre_wait_admission_for_test(),
        PreWaitAdmission::Replan
    );
    harness.set_pause_requested_for_test(false);

    // Quit, Skip, Panic -> Exit
    for control in ["quit", "skip", "panic"] {
        match control {
            "quit" => harness.quit_requested.store(true, Ordering::Release),
            "skip" => harness.skip_requested.store(true, Ordering::Release),
            _ => harness.panic_requested.store(true, Ordering::Release),
        }
        assert_eq!(
            harness.pre_wait_admission_for_test(),
            PreWaitAdmission::Exit,
            "{control} must exit pre-wait admission"
        );
        match control {
            "quit" => harness.quit_requested.store(false, Ordering::Release),
            "skip" => harness.skip_requested.store(false, Ordering::Release),
            _ => harness.panic_requested.store(false, Ordering::Release),
        }
    }

    // System suspend -> Exit with SystemSuspend trigger
    harness.system_power.notify(true, &harness.interrupt);
    assert_eq!(
        harness.pre_wait_admission_for_test(),
        PreWaitAdmission::Exit
    );
    assert_eq!(
        harness.runtime.terminal_trigger,
        Some(super::super::super::control::TerminalTrigger::SystemSuspend)
    );

    // Invalid target -> Exit with terminal_error
    let mut inv = ProductionDispatchTestHarness::new_down_only();
    inv.target.invalidate_target();
    let result = pre_wait_admission(
        &inv.target,
        inv.config.focus.require_focus,
        &inv.focus_active,
        super::super::FinalControlSignals {
            quit_requested: &inv.quit_requested,
            skip_requested: &inv.skip_requested,
            panic_requested: &inv.panic_requested,
            pause_control: &inv.pause_control,
            supervisor_expired: &inv.supervisor_expired,
            system_power: Some(&inv.system_power),
        },
        &mut inv.runtime,
    );
    assert_eq!(result, PreWaitAdmission::Exit);
    assert!(inv.runtime.terminal_error.is_some());
}

#[test]
fn wait_authored_target_preserves_h_displacement_nonintegral_qpc_and_drain_wait_error() {
    use crate::engine::telemetry::WorkerMetricsLocal;
    use crate::engine::worker::WorkerHealthState;
    use crate::engine::worker::dispatch::observation::drain_wait_observation;
    use crate::engine::worker::dispatch::observer::PendingObservationQueue;
    use crate::engine::worker::dispatch::record_wait_attempt;
    use crate::engine::worker::health::DispatchHealthOptions;
    use sky_dispatch_core::executor::{
        DispatchDecision, DispatchExecutor, PreparedDispatchSchedule,
        reset_scheduler_evaluation_count_for_test, scheduler_evaluation_count_for_test,
        us_to_timeline_ticks_ceil,
    };
    use sky_dispatch_core::time::{DurationTicks, QpcTicks, TimelineTicks};
    use sky_dispatch_win32::clock::QpcClock;
    use sky_dispatch_win32::wait::{WaitOutcome, WaitResult};
    use std::num::NonZeroU64;

    // Nonintegral PM-timer QPC frequency (3,579,545 Hz) to exercise exact ceil rounding.
    let freq = NonZeroU64::new(3_579_545).unwrap();
    let clock = QpcClock::from_frequency_hz(freq);
    let hold_us = 17_167;
    let chords = [
        OnsetChordInput {
            source_action_index: 0,
            scheduled_us: 0,
            scan_codes: smallvec::smallvec![0x15],
        },
        OnsetChordInput {
            source_action_index: 1,
            scheduled_us: 5_000,
            scan_codes: smallvec::smallvec![0x16],
        },
    ];
    let plan = build_onset_plan(&chords, &[0x15, 0x16], hold_us).expect("valid onset plan");
    let prepared = PreparedDispatchSchedule::prepare(&plan, freq, 0).expect("prepare");
    let mut executor = DispatchExecutor::from_prepared_schedule(prepared);
    let epoch = QpcTicks::from_raw(1_000_000);

    // 1. Complete Chord 0 Down late by +25,000 us so completion + H > nominal Up.
    let late_down_completion = epoch
        .checked_add_duration(clock.duration_from_us(25_000).unwrap())
        .unwrap();
    executor
        .on_send_completed_at(0, 0b01, late_down_completion)
        .expect("commit late Down 0");
    // Complete Chord 1 Down at +26,000 us.
    let late_down1_completion = epoch
        .checked_add_duration(clock.duration_from_us(26_000).unwrap())
        .unwrap();
    executor
        .on_send_completed_at(0, 0b10, late_down1_completion)
        .expect("commit late Down 1");

    let eval_now = late_down1_completion;
    let DispatchDecision::Wait { deadline_qpc } = executor
        .evaluate_at(eval_now, epoch)
        .expect("wait for displaced Up 0")
    else {
        panic!("expected Wait before displaced Up 0");
    };
    let expected_physical_up0 = late_down_completion
        .checked_add_duration(executor.hold_ticks())
        .unwrap();
    assert_eq!(deadline_qpc, expected_physical_up0);

    // Projection must NOT increment scheduler evaluation counter and must return
    // exact diagnostic nominal Up offset `ceil((0 + 17_167) * f / 1e6)`.
    reset_scheduler_evaluation_count_for_test();
    let authored_ticks = super::super::wait_authored_target_ticks_for_observation(
        true,
        &executor,
        deadline_qpc,
        epoch,
    )
    .expect("authored target ticks");
    assert_eq!(
        scheduler_evaluation_count_for_test(),
        0,
        "diagnostic wait attribution must not perform speculative scheduler evaluations"
    );
    let expected_nominal_up0 = us_to_timeline_ticks_ceil(hold_us, freq).unwrap();
    assert_eq!(authored_ticks, expected_nominal_up0);
    let physical_offset = TimelineTicks::from_raw(deadline_qpc.as_u64() - epoch.as_u64());
    assert!(
        physical_offset > authored_ticks,
        "H displacement separates physical wait target from authored nominal target"
    );

    // Feed through record_wait_attempt + drain_wait_observation and verify
    // wait_target_error_us reflects the ~25,000 us H displacement, while
    // physical_target_to_wake_max_ticks reflects only the 10-tick wake overshoot.
    let wake_qpc = deadline_qpc
        .checked_add_duration(DurationTicks::from_raw(10))
        .unwrap();
    let queue = PendingObservationQueue::default();
    let mut metrics = WorkerMetricsLocal::default();
    let obs = record_wait_attempt(
        Some(&queue),
        Some(WaitResult {
            outcome: WaitOutcome::Deadline,
            wake_qpc: Some(wake_qpc),
            spin_ticks: DurationTicks::ZERO,
            timer_return_qpc: Some(wake_qpc),
            timer_arm_target_qpc: Some(deadline_qpc),
            timer_arm_qpc: None,
            timer_arm_generation: None,
            timer_return_generation: None,
        }),
        deadline_qpc,
        DurationTicks::from_raw(100),
        authored_ticks,
        epoch,
        None,
        &mut metrics,
    )
    .expect("wait observation");
    let mut health = WorkerHealthState::new(DispatchHealthOptions::default());
    drain_wait_observation(&obs, &mut health, &mut metrics, clock).expect("drain wait");
    assert_eq!(metrics.physical_target_to_wake_max_ticks, 10);
    assert!(
        metrics.wait_target_error_us >= 25_000,
        "wait_target_error_us must preserve H displacement (~25ms), got {} us",
        metrics.wait_target_error_us
    );
    assert!(
        metrics.wait_window_bad_count >= 1,
        "wait observation drain must classify the ~25ms H-displaced wait in wait health window"
    );

    // 2. Release both keys and check tail-only wait uses physical target.
    executor
        .on_send_completed_at(0b11, 0, wake_qpc)
        .expect("release both keys");
    let tail_qpc = epoch
        .checked_add_duration(DurationTicks::from_raw(
            executor.schedule_end_offset_ticks().as_u64(),
        ))
        .unwrap();
    let tail_authored =
        super::super::wait_authored_target_ticks_for_observation(true, &executor, tail_qpc, epoch)
            .expect("tail authored ticks");
    assert_eq!(tail_authored, executor.schedule_end_offset_ticks());
}

#[test]
fn live_worker_observer_preserves_h_displacement_in_wait_target_error_us() {
    let hold_us = 17_167;
    let chords = [OnsetChordInput {
        source_action_index: 0,
        scheduled_us: 0,
        scan_codes: smallvec::smallvec![0x15],
    }];
    // 30 ms mock transport latency on Down displaces Up's physical deadline by +30 ms
    // relative to its diagnostic nominal release (0 + H). Use default test profile
    // (not MockTest, which forces latency_base_us = 0) with qualification observer enabled.
    let plan = build_onset_plan(&chords, &[0x15], hold_us).expect("valid onset plan");
    let mut options = crate::engine::tests::support::test_session_options(
        plan,
        1,
        BackendConfig::Mock {
            latency_base_us: 30_000,
            latency_per_key_us: 0,
            fault_script: FaultInjectionScript::none(),
        },
    );
    options.timing_observer_for_qualification = true;
    let session = NativeDispatchSession::new(options).expect("mock session admission");
    session.arm(0).expect("arm worker");
    assert!(
        session.join(Duration::from_secs(5)).expect("worker join"),
        "worker must complete within timeout"
    );
    let snapshot = session.snapshot();
    assert_eq!(snapshot.status, "finished");
    assert!(
        snapshot.wait_target_error_us >= 25_000,
        "live production worker wait observation must preserve H displacement in wait_target_error_us; got {} us",
        snapshot.wait_target_error_us
    );
}
