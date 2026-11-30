use super::{
    ACCEPTANCE_FRAME_US, ACCEPTANCE_TIMING_MARGIN_US, AdmissionVariantChoice,
    background_resume_request_evidence,
    active_cleanup_resume_evidence_is_ordered, active_cleanup_resumed_down_identity,
    active_cleanup_resumed_down_sender_qpc_ticks,
    DRAIN_DEADLINE_MS, DrainClock, DrainMode, DrainResult, EVENT_SCHEMA_VERSION, EventRecord,
    EventWindow, EventWindowReader, FULL_INSTRUMENT_MASK, INPUT_POLICY,
    MaterializedInstrumentKeyProfile, MixedUpDownObservation, NativeCleanupEvidence,
    PHYSICAL_INSTRUMENT_SCAN_CODES, PRETERMINAL_DEADLINE_MS, PROBE_KIND, PROBE_TITLE,
    ParsedCommand, PhysicalExpectation, SHORT_UP_GAP_STRESS_CYCLES,
    PreTerminalResult, READY_SCHEMA_VERSION, RECEIVE_ONLY_ROLE, ReadyRecord, SCRIPT_MARKER,
    SINK_KIND, SINK_TITLE, TARGET_CLASS_RECEIVE_ONLY, TARGET_CLASS_PROBE, Scenario, Verdict,
    acceptance_min_hold_us, cleanup_evidence_clean, drain_event_window_with,
    expected_physical_keys, focus_evidence_clean, parse_args, preterminal_verdict,
    healthy_generation_qualification, production_visibility_qualification,
    expected_mixed_up_down_event_sequence, reconcile_event_sequence, reconcile_events,
    reconcile_mixed_up_down_events, scenario_plan,
    validate_event_stream, validate_ready_record, noncanonical_profile_spec, wait_for_sink_events_with,
};
use super::scenarios::production_options;
use super::generation_stress::{
    strict_physical_forensics_qualification, SHORT_UP_GAP_STRESS_MIN_HOLD_SAMPLES,
};
use sky_dispatch_core::{accounting::GenerationAccounting, model::MAX_KEYS};

#[test]
fn rust_background_resume_serializer_matches_wp4b_node_evidence_contract() {
    use serde_json::json;
    use std::process::Command;

    const PROBE_HWND: isize = 8429112;
    let request = background_resume_request_evidence(
        Some(PROBE_HWND),
        Some(PROBE_HWND),
        true,
        Some(1000),
        Some(1001),
        Some(1010),
    );
    let fixture = json!({
        "details": {
            "focus_gate_observed": true,
            "background_resume_request": request,
            "control_actions": {
                "pause_observed": true,
                "resume_requested": true,
                "background_resume_request_foreground_hwnd": PROBE_HWND,
                "resume_requested_qpc_ticks": 1000,
                "resume_call_completed_qpc_ticks": 1001,
                "resume_worker_commit_qpc_ticks": 1010,
            },
        },
        "probeReady": { "hwnd": PROBE_HWND },
    });

    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|path| path.parent())
        .expect("repo root")
        .to_path_buf();
    let reporter = repo_root.join("scripts/report_lean_playback_wp4b.mjs");
    let temp_path = std::env::temp_dir().join(format!(
        "sky-wp4b-resume-serializer-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock")
            .as_nanos(),
    ));
    std::fs::write(&temp_path, serde_json::to_vec(&fixture).expect("serialize fixture"))
        .expect("write serializer fixture");
    let script = "import fs from 'node:fs'; import { pathToFileURL } from 'node:url'; const report = await import(pathToFileURL(process.argv[2])); const fixture = JSON.parse(fs.readFileSync(process.argv[3], 'utf8')); report.validateBackgroundResumeEvidence(fixture.details, fixture.probeReady);";
    let result = Command::new("node")
        .arg("--input-type=module")
        .arg("-e")
        .arg(script)
        .arg("wp4b-contract-test")
        .arg(&reporter)
        .arg(&temp_path)
        .output()
        .expect("run WP4B Node evidence contract");
    let _ = std::fs::remove_file(&temp_path);
    assert!(
        result.status.success(),
        "Rust serializer to Node evidence contract failed: stdout={} stderr={}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr),
    );
}

#[test]
fn active_cleanup_resume_ordering_uses_worker_commit_and_down_sender_qpc() {
    assert!(active_cleanup_resume_evidence_is_ordered(
        Some(100),
        Some(110),
        Some(120),
        Some(125), // caller returned after worker commit
        Some(122),
        Some(123),
    ));
    assert!(active_cleanup_resume_evidence_is_ordered(
        Some(100),
        Some(110),
        Some(120),
        None, // caller-return sampling is diagnostic only
        Some(122),
        Some(123),
    ));
    assert!(!active_cleanup_resume_evidence_is_ordered(
        Some(100),
        Some(110),
        Some(120),
        Some(125),
        Some(122),
        Some(121), // same-key Down sender sampled before worker commit
    ));
    assert!(!active_cleanup_resume_evidence_is_ordered(
        Some(100),
        Some(110),
        Some(123),
        Some(125),
        Some(122), // Resume request cannot follow the worker commit
        Some(124),
    ));
}

#[test]
fn active_cleanup_resume_sender_qpc_derives_identity_from_actual_plan_and_rejects_stale_ids() {
    let plan = scenario_plan(
        Scenario::PauseResumeActiveCleanup,
        ACCEPTANCE_TIMING_MARGIN_US,
    )
    .expect("pause-resume-active-cleanup plan");
    let (expected_source_index, expected_down_mask) =
        active_cleanup_resumed_down_identity(&plan.schedule)
            .expect("plan must expose resumed Down identity");
    assert_eq!(expected_source_index, 1);
    assert_eq!(expected_down_mask, 1);

    let telemetry = serde_json::json!({
        "records": [
            {
                "source_action_index": 0,
                "down_mask": 1,
                "up_mask": 0,
                "pre_call_qpc_available": true,
                "pre_call_qpc_ticks": 90
            },
            {
                "source_action_index": expected_source_index,
                "down_mask": expected_down_mask,
                "up_mask": 0,
                "pre_call_qpc_available": true,
                "pre_call_qpc_ticks": 123
            }
        ]
    });
    assert_eq!(
        active_cleanup_resumed_down_sender_qpc_ticks(
            &telemetry,
            expected_source_index,
            expected_down_mask,
        ),
        Some(123)
    );

    // Negative: stale paired-action ID 2 must NOT match the onset-only plan's resumed Down.
    let stale_id_telemetry = serde_json::json!({
        "records": [{
            "source_action_index": 2,
            "down_mask": 1,
            "up_mask": 0,
            "pre_call_qpc_available": true,
            "pre_call_qpc_ticks": 123
        }]
    });
    assert_eq!(
        active_cleanup_resumed_down_sender_qpc_ticks(
            &stale_id_telemetry,
            expected_source_index,
            expected_down_mask,
        ),
        None
    );

    // Negative: wrong down_mask rejected.
    let wrong_mask = serde_json::json!({
        "records": [{
            "source_action_index": expected_source_index,
            "down_mask": 2,
            "up_mask": 0,
            "pre_call_qpc_available": true,
            "pre_call_qpc_ticks": 123
        }]
    });
    assert_eq!(
        active_cleanup_resumed_down_sender_qpc_ticks(
            &wrong_mask,
            expected_source_index,
            expected_down_mask,
        ),
        None
    );

    let unavailable = serde_json::json!({
        "records": [{
            "source_action_index": expected_source_index,
            "down_mask": expected_down_mask,
            "up_mask": 0,
            "pre_call_qpc_available": false,
            "pre_call_qpc_ticks": 0
        }]
    });
    assert_eq!(
        active_cleanup_resumed_down_sender_qpc_ticks(
            &unavailable,
            expected_source_index,
            expected_down_mask,
        ),
        None
    );

    let ambiguous = serde_json::json!({
        "records": [
            {"source_action_index": expected_source_index, "down_mask": expected_down_mask, "up_mask": 0, "pre_call_qpc_available": true, "pre_call_qpc_ticks": 123},
            {"source_action_index": expected_source_index, "down_mask": expected_down_mask, "up_mask": 0, "pre_call_qpc_available": true, "pre_call_qpc_ticks": 124}
        ]
    });
    assert_eq!(
        active_cleanup_resumed_down_sender_qpc_ticks(
            &ambiguous,
            expected_source_index,
            expected_down_mask,
        ),
        None
    );
}

fn base_arguments(scenario: &str) -> Vec<String> {
    [
        "run",
        "--allow-real-input",
        "--run-id",
        "test-run",
        "--sink-ready",
        "sink.json",
        "--sink-events",
        "sink-events.json",
        "--target-hwnd",
        "0x42",
        "--scenario",
        scenario,
        "--evidence",
        "evidence.jsonl",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

fn ready(role: &str) -> ReadyRecord {
    let (sink_kind, title, target_class) = if role == RECEIVE_ONLY_ROLE {
        (SINK_KIND, SINK_TITLE, TARGET_CLASS_RECEIVE_ONLY)
    } else {
        (PROBE_KIND, PROBE_TITLE, TARGET_CLASS_PROBE)
    };
    ReadyRecord {
        schema_version: READY_SCHEMA_VERSION,
        run_id: "test-run".into(),
        role: role.into(),
        sink_kind: sink_kind.into(),
        target_class: target_class.into(),
        target_name: title.into(),
        game_target: false,
        pid: 7,
        hwnd: 0x42,
        title: title.into(),
        process: SCRIPT_MARKER.into(),
        input_policy: INPUT_POLICY.into(),
        event_log_id: "event-stream-test".into(),
        event_schema_version: EVENT_SCHEMA_VERSION,
        process_start_time_filetime: 123,
    }
}
fn physical(scan_code: u16) -> PhysicalExpectation {
    PhysicalExpectation {
        scan_code,
        extended: false,
    }
}
fn event_with(
    sequence: u64,
    kind: &str,
    scan_code: u16,
    extended: bool,
    virtual_key: i32,
) -> EventRecord {
    let message = match kind {
        "key_press" => 0x0100,
        "key_release" => 0x0101,
        "sys_key_press" => 0x0104,
        "sys_key_release" => 0x0105,
        _ => 0,
    };
    EventRecord {
        schema_version: EVENT_SCHEMA_VERSION,
        run_id: "test-run".into(),
        role: RECEIVE_ONLY_ROLE.into(),
        event_log_id: "event-stream-test".into(),
        sequence,
        kind: kind.into(),
        scan_code,
        extended,
        virtual_key,
        message,
        observed_utc: "2026-01-01T00:00:00Z".into(),
    }
}
fn event(sequence: u64, kind: &str, scan_code: u16) -> EventRecord {
    event_with(sequence, kind, scan_code, false, 89)
}
#[derive(Debug)]
struct FakeReader {
    samples: Vec<EventWindow>,
    index: usize,
}
impl EventWindowReader for FakeReader {
    fn read(&mut self) -> Result<EventWindow, String> {
        let sample = self
            .samples
            .get(self.index)
            .or_else(|| self.samples.last())
            .cloned()
            .ok_or_else(|| "fake reader has no samples".to_string())?;
        self.index = self.index.saturating_add(1);
        Ok(sample)
    }
}
struct FailingReader;
impl EventWindowReader for FailingReader {
    fn read(&mut self) -> Result<EventWindow, String> {
        Err("event log sequence has a duplicate or gap".into())
    }
}
#[derive(Debug)]
struct FakeClock {
    now_ms: u64,
    step_ms: u64,
}
impl DrainClock for FakeClock {
    fn elapsed_ms(&self) -> u64 {
        self.now_ms
    }
    fn wait_poll(&mut self) {
        self.now_ms = self.now_ms.saturating_add(self.step_ms);
    }
}
fn complete_window(events: Vec<EventRecord>) -> EventWindow {
    EventWindow {
        events,
        complete: true,
    }
}
fn partial_window(events: Vec<EventRecord>) -> EventWindow {
    EventWindow {
        events,
        complete: false,
    }
}
#[test]
fn schema_v3_rejects_v2_and_requires_bound_header() {
    let ready = ready(RECEIVE_ONLY_ROLE);
    let mut old = ready.clone();
    old.schema_version = 2;
    old.event_schema_version = 2;
    assert!(validate_ready_record(&old, "test-run", 0x42, RECEIVE_ONLY_ROLE).is_err());
    assert_eq!(
        validate_event_stream(&[event(0, "stream_start", 0)], &ready, RECEIVE_ONLY_ROLE),
        Ok(0)
    );
    assert!(validate_event_stream(&[], &ready, RECEIVE_ONLY_ROLE).is_err());
    let mut wrong = event(0, "stream_start", 0);
    wrong.event_log_id = "rebound".into();
    assert!(validate_event_stream(&[wrong], &ready, RECEIVE_ONLY_ROLE).is_err());
    assert!(
        validate_event_stream(
            &[event(0, "stream_start", 0), event(2, "key_press", 0x15)],
            &ready,
            RECEIVE_ONLY_ROLE
        )
        .is_err()
    );
}

#[test]
fn canonical_and_noncanonical_expectations_are_physical() {
    assert_eq!(
        expected_physical_keys(None, &[0]),
        vec![physical(PHYSICAL_INSTRUMENT_SCAN_CODES[0])]
    );
    let profile = noncanonical_profile_spec();
    assert_eq!(
        expected_physical_keys(Some(&profile), &[0]),
        vec![physical(0x02)]
    );
    for name in [
        "canonical-max-chord",
        "hold",
        "long-single-sequence",
        "dense-alternating",
        "chord-sweep",
        "near-minimum-retrigger",
        "rapid-retrigger",
        "short-up-gap-stress",
        "mixed-up-down",
        "ambiguous-packet",
        "preflight-user-held",
        "modifier-held-final-boundary",
        "modifier-held-after-owned",
        "focus-return-no-resume",
        "focus-loss-background-resume",
        "target-hwnd-change",
        "owner-mismatch",
        "owner-query-failure",
        "owner-process-termination",
        "pause-resume",
        "pause-resume-active-cleanup",
        "suspend-resume",
        "stop-cleanup",
        "skip-cleanup",
        "supervisor-lease-expiry",
        "lease-age-watchdog-delayed",
        "timing-margin-sweep",
    ] {
        assert!(
            scenario_plan(Scenario::parse(name).unwrap(), ACCEPTANCE_TIMING_MARGIN_US).is_ok(),
            "scenario {name}"
        );
    }
}

#[test]
fn wp4_manual_focus_plans_keep_the_original_note_and_bound_the_resume_window() {
    for scenario in [Scenario::FocusReturnNoResume, Scenario::FocusLossBackgroundResume] {
        let plan = scenario_plan(scenario, ACCEPTANCE_TIMING_MARGIN_US).unwrap();
        assert_eq!(plan.schedule.chords().len(), 2);
        assert_eq!(plan.schedule.chords()[0].scheduled_us, 500_000);
        assert_eq!(plan.schedule.chords()[1].scheduled_us, 5_000_000);
        assert_eq!(plan.expected_down_slots, vec![0, 1]);
        assert_eq!(plan.expected_up_slots, vec![0, 1]);
        assert!(scenario.needs_focus_probe());
        assert!(scenario.uses_operator_focus());
    }
    let historical = scenario_plan(Scenario::FocusLoss, ACCEPTANCE_TIMING_MARGIN_US).unwrap();
    assert_eq!(historical.schedule.chords()[1].scheduled_us, 3_000_000);
}
#[test]
fn ownership_scoped_lifecycle_scenarios_expect_only_owned_cleanup_keys() {
    let pause = scenario_plan(Scenario::PauseResume, ACCEPTANCE_TIMING_MARGIN_US).unwrap();
    assert_eq!(pause.expected_down_slots, vec![0, 1]);
    assert_eq!(pause.expected_up_slots, vec![0, 1]);
    assert_eq!(pause.expected_authored_up_slots, vec![0, 1]);
    assert!(pause.expected_safety_up_slots.is_empty());
    assert!(pause.allow_unpaired_cleanup_ups);

    let pause_active = scenario_plan(
        Scenario::PauseResumeActiveCleanup,
        ACCEPTANCE_TIMING_MARGIN_US,
    )
    .unwrap();
    assert_eq!(pause_active.expected_down_slots, vec![0, 0]);
    assert_eq!(pause_active.expected_up_slots, vec![0, 0]);
    assert_eq!(pause_active.expected_authored_up_slots, vec![0]);
    assert_eq!(pause_active.expected_safety_up_slots, vec![0]);
    assert!(pause_active.allow_unpaired_cleanup_ups);
    assert_eq!(pause_active.schedule.chords()[0].scheduled_us, 50_000);
    assert_eq!(pause_active.schedule.chords()[1].scheduled_us, 600_000);
    assert_eq!(pause_active.schedule.hold_us(), 450_000);

    let suspend = scenario_plan(Scenario::SuspendResume, ACCEPTANCE_TIMING_MARGIN_US).unwrap();
    assert_eq!(suspend.expected_down_slots, vec![0, 1]);
    assert_eq!(suspend.expected_up_slots, vec![0, 0, 1]);
    assert_eq!(suspend.expected_authored_up_slots, vec![0, 1]);
    assert_eq!(suspend.expected_safety_up_slots, vec![0]);
    assert_eq!(suspend.schedule.hold_us(), 450_000);
    assert!(suspend.allow_unpaired_cleanup_ups);

    let ambiguous = scenario_plan(Scenario::AmbiguousPacket, ACCEPTANCE_TIMING_MARGIN_US).unwrap();
    assert_eq!(ambiguous.expected_down_slots, vec![0, 1]);
    assert_eq!(ambiguous.expected_up_slots, vec![0, 0, 1]);
    assert_eq!(ambiguous.expected_authored_up_slots, vec![0]);
    assert_eq!(ambiguous.expected_safety_up_slots, vec![0, 1]);
    assert_eq!(
        ambiguous.schedule.chords()[1].scheduled_us,
        50_000 + ambiguous.schedule.hold_us()
    );
    assert_eq!(ambiguous.schedule.chords()[1].key_mask, 0b10);
    assert!(ambiguous.allow_unpaired_cleanup_ups);

    let preflight = scenario_plan(Scenario::PreflightUserHeld, ACCEPTANCE_TIMING_MARGIN_US).unwrap();
    assert!(preflight.expected_down_slots.is_empty());
    assert!(preflight.expected_up_slots.is_empty());
    assert!(preflight.expected_authored_up_slots.is_empty());
    assert!(preflight.expected_safety_up_slots.is_empty());
    assert!(preflight.allow_unpaired_cleanup_ups);

    let modifier_first =
        scenario_plan(Scenario::ModifierHeldFinalBoundary, ACCEPTANCE_TIMING_MARGIN_US).unwrap();
    assert!(modifier_first.expected_down_slots.is_empty());
    assert!(modifier_first.expected_up_slots.is_empty());
    assert!(modifier_first.expected_safety_up_slots.is_empty());

    let modifier_owned =
        scenario_plan(Scenario::ModifierHeldAfterOwned, ACCEPTANCE_TIMING_MARGIN_US).unwrap();
    assert_eq!(modifier_owned.expected_down_slots, vec![0]);
    assert_eq!(modifier_owned.expected_up_slots, vec![0]);
    assert!(modifier_owned.expected_authored_up_slots.is_empty());
    assert_eq!(modifier_owned.expected_safety_up_slots, vec![0]);

    for scenario in [
        Scenario::TargetHwndChange,
        Scenario::OwnerMismatch,
        Scenario::OwnerQueryFailure,
        Scenario::OwnerProcessTermination,
        Scenario::SupervisorLeaseExpiry,
        Scenario::LeaseAgeWatchdogDelayed,
    ] {
        let plan = scenario_plan(scenario, ACCEPTANCE_TIMING_MARGIN_US).unwrap();
        assert!(plan.expected_down_slots.is_empty(), "{scenario:?} Down");
        assert!(plan.expected_up_slots.is_empty(), "{scenario:?} Up");
        assert!(plan.expected_authored_up_slots.is_empty(), "{scenario:?} authored Up");
        assert!(plan.expected_safety_up_slots.is_empty(), "{scenario:?} safety Up");
        assert!(plan.allow_unpaired_cleanup_ups);
    }

    let delayed = scenario_plan(
        Scenario::LeaseAgeWatchdogDelayed,
        ACCEPTANCE_TIMING_MARGIN_US,
    )
    .unwrap();
    assert_eq!(delayed.schedule.chords()[0].key_mask, 1);
    assert!(delayed.schedule.chords()[0].scheduled_us > 3_000_000);
    assert!(delayed.expected_down_slots.is_empty());
    assert!(delayed.expected_up_slots.is_empty());
}
#[test]
fn processkey_correct_scan_passes_and_wrong_scan_fails() {
    let e = [physical(0x15)];
    assert!(
        reconcile_events(
            &[
                event_with(1, "key_press", 0x15, false, 0xE5),
                event_with(2, "key_release", 0x15, false, 0x59)
            ],
            &e,
            &e,
            false
        )
        .is_ok()
    );
    assert!(
        reconcile_events(
            &[
                event_with(1, "key_press", 0x16, false, 0xE5),
                event_with(2, "key_release", 0x16, false, 0x59)
            ],
            &e,
            &e,
            false
        )
        .is_err()
    );
}
#[test]
fn physical_reconciliation_rejects_extended_duplicate_direction_and_syskey() {
    let e = [physical(0x15)];
    assert!(reconcile_events(&[event_with(1, "key_press", 0x15, true, 0xE5), event_with(2, "key_release", 0x15, true, 0x59)], &e, &e, false).is_err());
    assert!(reconcile_events(&[event(1, "key_press", 0x15), event(2, "key_press", 0x15), event(3, "key_release", 0x15)], &e, &e, false).is_err());
    assert!(reconcile_events(&[event_with(1, "sys_key_press", 0x15, false, 0xE5)], &e, &[], false).is_err());
    let retrigger = [
        event(1, "key_press", 0x15),
        event(2, "key_release", 0x15),
        event(3, "key_press", 0x15),
        event(4, "key_release", 0x15),
    ];
    assert!(reconcile_events(&retrigger, &[e[0], e[0]], &[e[0], e[0]], false).is_ok());
}

#[test]
fn mixed_up_down_oracle_matches_repeated_cycles_and_rejects_mutations() {
    let event_records = |expected: &[(&str, PhysicalExpectation)]| expected.iter().enumerate().map(|(index, (kind, key))| event_with(index as u64 + 1, kind, key.scan_code, key.extended, 89)).collect::<Vec<_>>();
    let plan = scenario_plan(Scenario::MixedUpDown, ACCEPTANCE_TIMING_MARGIN_US).unwrap();
    let authored_down = expected_physical_keys(plan.profile.as_ref(), &plan.expected_down_slots);
    let authored_up = expected_physical_keys(plan.profile.as_ref(), &plan.expected_up_slots);
    assert_eq!(authored_down.len(), 2);
    for (cycles, event_count) in [(1, 4), (2, 8), (129, 516)] {
        let down = authored_down.iter().cycle().take(cycles * 2).copied().collect::<Vec<_>>();
        let up = authored_up.iter().cycle().take(cycles * 2).copied().collect::<Vec<_>>();
        let expected = expected_mixed_up_down_event_sequence(&down, &up).unwrap();
        let events = event_records(&expected);
        assert_eq!(expected.len(), event_count);
        assert!(expected.as_chunks::<4>().0.iter().all(|cycle| cycle == &[("key_press", authored_down[0]), ("key_release", authored_up[0]), ("key_press", authored_down[1]), ("key_release", authored_up[1])]));
        reconcile_event_sequence(&events, &expected).unwrap();
    }
    let down = [physical(0x15), PhysicalExpectation { scan_code: 0x16, extended: true }];
    let expected = expected_mixed_up_down_event_sequence(&down, &down).unwrap();
    let valid = event_records(&expected);
    let mut invalid = vec![valid.clone(); 7];
    invalid[0].swap(0, 1); invalid[1].pop(); invalid[2].push(event(5, "key_press", 0x15));
    invalid[3][2] = valid[0].clone(); invalid[4][0].scan_code = 0x16; invalid[5][0].extended = true; invalid[6][0].kind = "sys_key_press".into();
    assert!(invalid.iter().all(|events| reconcile_event_sequence(events, &expected).is_err()));
    assert!(expected_mixed_up_down_event_sequence(&down[..1], &down[..1]).is_err());
    assert!(expected_mixed_up_down_event_sequence(&down, &down[..1]).is_err());
    let up = [physical(0x17), PhysicalExpectation { scan_code: 0x18, extended: true }];
    assert_eq!(expected_mixed_up_down_event_sequence(&down, &up).unwrap(), vec![("key_press", down[0]), ("key_release", up[0]), ("key_press", down[1]), ("key_release", up[1])]);

    // Completion-anchored MixedUpDown reconciliation accepts both mixed-order and
    // split-order cycles and counts each explicitly, while rejecting invalid order.
    let mixed_and_split_events = vec![
        event(1, "key_press", 0x15),
        event(2, "key_release", 0x15),
        event(3, "key_press", 0x16),
        event(4, "key_release", 0x16),
        event(5, "key_press", 0x15),
        event(6, "key_press", 0x16),
        event(7, "key_release", 0x15),
        event(8, "key_release", 0x16),
    ];
    let obs = reconcile_mixed_up_down_events(
        &mixed_and_split_events,
        &[physical(0x15), physical(0x16), physical(0x15), physical(0x16)],
        &[physical(0x15), physical(0x16), physical(0x15), physical(0x16)],
    )
    .expect("mixed + split cycles are valid under completion-anchored semantics");
    assert_eq!(
        obs,
        MixedUpDownObservation {
            mixed_order_cycles: 1,
            split_order_cycles: 1,
        }
    );
    let mut bad_order = mixed_and_split_events[..4].to_vec();
    bad_order.swap(0, 2); // B Down before A Down
    assert!(
        reconcile_mixed_up_down_events(
            &bad_order,
            &[physical(0x15), physical(0x16)],
            &[physical(0x15), physical(0x16)],
        )
        .is_err()
    );
}
#[test]
fn expected_drain_waits_for_late_event_and_quiet() {
    let e = [physical(0x15)];
    let events = vec![event(1, "key_press", 0x15), event(2, "key_release", 0x15)];
    let mut r = FakeReader {
        samples: vec![complete_window(Vec::new()), complete_window(events.clone())],
        index: 0,
    };
    let mut c = FakeClock {
        now_ms: 0,
        step_ms: 10,
    };
    assert_eq!(
        drain_event_window_with(
            &mut r,
            &mut c,
            DrainMode::ExpectedEvents {
                allow_unpaired_cleanup_ups: false
            },
            &e,
            &e
        ),
        DrainResult::Pass(events)
    );
}
#[test]
fn expected_drain_missing_fails_and_partial_is_inconclusive() {
    let e = [physical(0x15)];
    let mut r = FakeReader {
        samples: vec![complete_window(Vec::new())],
        index: 0,
    };
    let mut c = FakeClock {
        now_ms: 0,
        step_ms: 10,
    };
    assert!(matches!(
        drain_event_window_with(
            &mut r,
            &mut c,
            DrainMode::ExpectedEvents {
                allow_unpaired_cleanup_ups: false
            },
            &e,
            &e
        ),
        DrainResult::Fail(_, _)
    ));
    let mut r = FakeReader {
        samples: vec![partial_window(Vec::new())],
        index: 0,
    };
    let mut c = FakeClock {
        now_ms: 0,
        step_ms: 10,
    };
    assert!(matches!(
        drain_event_window_with(
            &mut r,
            &mut c,
            DrainMode::ExpectedEvents {
                allow_unpaired_cleanup_ups: false
            },
            &e,
            &e
        ),
        DrainResult::Inconclusive(_)
    ));
}
#[test]
fn preterminal_classification_is_typed_and_fail_closed() {
    let e = [physical(0x15)];
    let events = vec![event(1, "key_press", 0x15), event(2, "key_release", 0x15)];
    let mut r = FakeReader {
        samples: vec![complete_window(Vec::new()), complete_window(events)],
        index: 0,
    };
    let mut c = FakeClock {
        now_ms: 0,
        step_ms: 10,
    };
    assert_eq!(
        wait_for_sink_events_with(&mut r, &mut c, &e, &e),
        PreTerminalResult::Satisfied
    );
    let mut r = FakeReader {
        samples: vec![complete_window(vec![event(1, "key_press", 0x16)])],
        index: 0,
    };
    let mut c = FakeClock {
        now_ms: 0,
        step_ms: 10,
    };
    assert!(matches!(
        wait_for_sink_events_with(&mut r, &mut c, &e, &e),
        PreTerminalResult::TrustedFailure(_)
    ));
    let mut r = FakeReader {
        samples: vec![complete_window(vec![event(1, "sys_key_press", 0x15)])],
        index: 0,
    };
    let mut c = FakeClock {
        now_ms: 0,
        step_ms: 10,
    };
    assert!(matches!(
        wait_for_sink_events_with(&mut r, &mut c, &e, &e),
        PreTerminalResult::TrustedFailure(_)
    ));
    let mut r = FakeReader {
        samples: vec![complete_window(Vec::new())],
        index: 0,
    };
    let mut c = FakeClock {
        now_ms: PRETERMINAL_DEADLINE_MS,
        step_ms: 10,
    };
    let result = wait_for_sink_events_with(&mut r, &mut c, &e, &e);
    assert!(matches!(
        result,
        PreTerminalResult::IncompleteTimeout { complete: true }
    ));
    assert_eq!(result.verdict(), Verdict::Fail);
    let mut r = FakeReader {
        samples: vec![partial_window(Vec::new())],
        index: 0,
    };
    let mut c = FakeClock {
        now_ms: PRETERMINAL_DEADLINE_MS,
        step_ms: 10,
    };
    let result = wait_for_sink_events_with(&mut r, &mut c, &e, &e);
    assert!(matches!(
        result,
        PreTerminalResult::IncompleteTimeout { complete: false }
    ));
    assert_eq!(result.verdict(), Verdict::Inconclusive);
    let mut r = FailingReader;
    let mut c = FakeClock {
        now_ms: 0,
        step_ms: 10,
    };
    assert!(matches!(
        wait_for_sink_events_with(&mut r, &mut c, &e, &e),
        PreTerminalResult::ObservationInconclusive(_)
    ));
}
#[test]
fn preterminal_cleanup_verdict_precedence_is_fail_closed() {
    let clean = NativeCleanupEvidence {
        terminal_error: false,
        partial_events: 0,
        zero_progress_events: 0,
        active_count: 0,
        possibly_active_count: 0,
        failed_release_count: 0,
        release_obligation_mask: 0,
        release_failed: false,
        stuck_mask: 0,
        verification_inconclusive: false,
        transport_anomaly: false,
    };
    assert_eq!(
        preterminal_verdict(Verdict::Inconclusive, clean.is_anomalous()),
        Verdict::Inconclusive
    );
    let mut transport = clean;
    transport.transport_anomaly = true;
    assert_eq!(
        preterminal_verdict(Verdict::Inconclusive, transport.is_anomalous()),
        Verdict::Fail
    );
    let mut residue = clean;
    residue.active_count = 1;
    residue.possibly_active_count = 1;
    assert_eq!(
        preterminal_verdict(Verdict::Inconclusive, residue.is_anomalous()),
        Verdict::Fail
    );
    assert_eq!(
        preterminal_verdict(Verdict::Fail, clean.is_anomalous()),
        Verdict::Fail
    );
    assert_eq!(
        preterminal_verdict(Verdict::Fail, transport.is_anomalous()),
        Verdict::Fail
    );
}
#[test]
fn zero_event_safety_uses_full_deadline_and_catches_delayed_event() {
    let mut r = FakeReader {
        samples: vec![complete_window(Vec::new())],
        index: 0,
    };
    let mut c = FakeClock {
        now_ms: 0,
        step_ms: 10,
    };
    assert_eq!(
        drain_event_window_with(&mut r, &mut c, DrainMode::ZeroEventSafety, &[], &[]),
        DrainResult::Pass(Vec::new())
    );
    assert_eq!(c.now_ms, DRAIN_DEADLINE_MS);
    let mut s = vec![complete_window(Vec::new()); 20];
    s.push(complete_window(vec![event(1, "key_press", 0x15)]));
    let mut r = FakeReader {
        samples: s,
        index: 0,
    };
    let mut c = FakeClock {
        now_ms: 0,
        step_ms: 10,
    };
    assert!(matches!(
        drain_event_window_with(&mut r, &mut c, DrainMode::ZeroEventSafety, &[], &[]),
        DrainResult::Fail(_, _)
    ));
}
#[test]
fn cleanup_reconciles_fifteen_down_and_up_records() {
    let e = (0..MAX_KEYS)
        .map(|slot| physical(PHYSICAL_INSTRUMENT_SCAN_CODES[slot]))
        .collect::<Vec<_>>();
    let mut a = Vec::new();
    for (i, k) in e.iter().enumerate() {
        a.push(event_with(
            i as u64 + 1,
            "key_press",
            k.scan_code,
            k.extended,
            0,
        ));
    }
    for (i, k) in e.iter().enumerate() {
        a.push(event_with(
            MAX_KEYS as u64 + i as u64 + 1,
            "key_release",
            k.scan_code,
            k.extended,
            0,
        ));
    }
    assert!(reconcile_events(&a, &e, &e, false).is_ok());
}
#[test]
fn noncanonical_profile_and_cleanup_verdicts_remain_valid() {
    let p = MaterializedInstrumentKeyProfile::from_validated(
        sky_dispatch_win32::input::InstrumentKeyProfile::try_from_spec(noncanonical_profile_spec()).unwrap(),
    );
    assert_eq!(p.physical_key(0).scan_code, 0x02);
    let plan = scenario_plan(Scenario::CleanupFullRelease, ACCEPTANCE_TIMING_MARGIN_US).unwrap();
    assert_eq!(plan.schedule.chords()[0].key_mask, FULL_INSTRUMENT_MASK);
    assert_eq!(plan.schedule.hold_us(), 9_950_000);
    assert!(cleanup_evidence_clean(
        true,
        FULL_INSTRUMENT_MASK,
        1,
        true,
        0,
        false,
        false
    ));
}
#[test]
fn authorization_and_timing_contracts_remain_bounded() {
    let mut a = base_arguments("focus-loss");
    a.extend(
        [
            "--focus-probe-ready",
            "p",
            "--focus-probe-events",
            "e",
            "--focus-probe-hwnd",
            "0x43",
            "--focus-activation-request",
            "focus-activation.request",
        ]
        .into_iter()
        .map(str::to_owned),
    );
    let ParsedCommand::Run(args) = parse_args(a).expect("valid acceptance args") else {
        panic!("expected run command")
    };
    assert_eq!(args.timing_margin_us, ACCEPTANCE_TIMING_MARGIN_US);
    assert_eq!(
        args.focus_activation_request.as_deref(),
        Some(std::path::Path::new("focus-activation.request"))
    );
    assert_eq!(acceptance_min_hold_us(800), 17_467);
    assert_eq!(acceptance_min_hold_us(0), 16_667);
    assert!(focus_evidence_clean(true, 1, 0, true, true));
    assert!(focus_evidence_clean(true, 0, 0, true, true));
}
#[test]
fn timing_margin_override_accepts_only_bounded_hundred_microsecond_values() {
    for margin in ["0", "500", "800", "1000", "3000"] {
        let mut args = base_arguments("timing-margin-sweep");
        args.extend(
            ["--timing-margin-us", margin]
                .into_iter()
                .map(str::to_owned),
        );
        let ParsedCommand::Run(run) = parse_args(args).expect("valid timing margin") else {
            panic!("expected run command")
        };
        assert_eq!(run.timing_margin_us, margin.parse::<u64>().unwrap());
    }
    for margin in ["1", "799", "3001"] {
        let mut args = base_arguments("timing-margin-sweep");
        args.extend(
            ["--timing-margin-us", margin]
                .into_iter()
                .map(str::to_owned),
        );
        assert!(parse_args(args).is_err(), "invalid margin {margin}");
    }
}

#[test]
fn removed_calibration_placement_flag_is_rejected() {
    let ParsedCommand::Run(defaults) = parse_args(base_arguments("canonical-single"))
        .expect("canonical-single defaults")
    else {
        panic!("expected run command")
    };
    assert!(!defaults.timing_observer_for_qualification);

    for placement in ["baseline", "candidate", "after-ready"] {
        let mut args = base_arguments("canonical-single");
        args.extend(
            ["--calibration-placement", placement]
                .into_iter()
                .map(str::to_owned),
        );
        assert!(parse_args(args).is_err(), "removed placement {placement} must be rejected");
    }
}

#[test]
fn timing_margin_sweep_authors_hold_h_and_zero_up_gap_targets() {
    for margin in [0, 500, 800, 1_000, 3_000] {
        let plan = scenario_plan(Scenario::TimingMarginSweep, margin).unwrap();
        let hold = ACCEPTANCE_FRAME_US + margin;
        assert_eq!(plan.schedule.hold_us(), hold);
        assert_eq!(
            plan.schedule.chords()[1].scheduled_us - plan.schedule.chords()[0].scheduled_us,
            hold
        );
        assert_eq!(plan.schedule.generation_count(), 2);
        assert_eq!(plan.expected_down_slots, vec![0, 0]);
        assert_eq!(plan.expected_up_slots, vec![0, 0]);
    }
}

#[test]
fn short_up_gap_stress_authors_exact_holds_and_same_timestamp_repeats() {
    let plan = scenario_plan(Scenario::ShortUpGapStress, ACCEPTANCE_TIMING_MARGIN_US).unwrap();
    let hold = acceptance_min_hold_us(ACCEPTANCE_TIMING_MARGIN_US);

    assert_eq!(plan.schedule.hold_us(), hold);
    assert_eq!(plan.schedule.chords().len(), SHORT_UP_GAP_STRESS_CYCLES);
    assert_eq!(plan.schedule.generation_count(), SHORT_UP_GAP_STRESS_CYCLES as u64);
    assert_eq!(plan.expected_down_slots.len(), SHORT_UP_GAP_STRESS_CYCLES);
    assert_eq!(plan.expected_up_slots.len(), SHORT_UP_GAP_STRESS_CYCLES);
    for pair in plan.schedule.chords().windows(2) {
        assert_eq!(pair[1].scheduled_us - pair[0].scheduled_us, hold);
    }
    assert_eq!(SHORT_UP_GAP_STRESS_CYCLES - 1, SHORT_UP_GAP_STRESS_MIN_HOLD_SAMPLES as usize);
}

#[test]
fn native_acceptance_rejects_hold_floor_violations() {
    assert_eq!(
        production_visibility_qualification(Scenario::TimingMarginSweep, 4, 1).0,
        Verdict::Fail
    );
    assert_eq!(
        production_visibility_qualification(Scenario::TimingMarginSweep, 4, 0).0,
        Verdict::Pass
    );
}

#[test]
fn native_acceptance_uses_authoritative_activation_accounting() {
    let pre_activation_cancelled = GenerationAccounting {
        total: 1,
        cancelled: 1,
        ..GenerationAccounting::default()
    };
    assert_eq!(
        healthy_generation_qualification(Scenario::CanonicalSingle, pre_activation_cancelled).0,
        Verdict::Fail,
        "a pre-activation cancellation cannot be counted as activation"
    );

    let clean = GenerationAccounting {
        total: 1,
        activated: 1,
        released: 1,
        ..GenerationAccounting::default()
    };
    assert_eq!(
        healthy_generation_qualification(Scenario::CanonicalSingle, clean).0,
        Verdict::Pass
    );
    assert_eq!(
        healthy_generation_qualification(Scenario::StopCleanup, pre_activation_cancelled).0,
        Verdict::Pass,
        "lifecycle evidence reports cancellation without applying natural-completion gating"
    );
}

#[test]
fn strict_physical_forensics_still_reject_hold_floor_violations() {
    assert_eq!(
        strict_physical_forensics_qualification(1).0,
        Verdict::Fail
    );
    assert_eq!(
        strict_physical_forensics_qualification(0).0,
        Verdict::Pass
    );
}

#[test]
fn unrelated_shipping_invariants_remain_fail_closed() {
    let clean = NativeCleanupEvidence {
        terminal_error: false,
        partial_events: 0,
        zero_progress_events: 0,
        active_count: 0,
        possibly_active_count: 0,
        failed_release_count: 0,
        release_obligation_mask: 0,
        release_failed: false,
        stuck_mask: 0,
        verification_inconclusive: false,
        transport_anomaly: false,
    };
    assert_eq!(
        preterminal_verdict(Verdict::Fail, clean.is_anomalous()),
        Verdict::Fail,
        "a missing sink/order verdict cannot be converted by normal floor semantics"
    );
    for mut anomaly in [clean; 5] {
        anomaly.transport_anomaly = true;
        assert_eq!(
            preterminal_verdict(Verdict::Pass, anomaly.is_anomalous()),
            Verdict::Fail,
            "transport anomaly must remain fail-closed"
        );
    }
    assert!(
        reconcile_events(
            &[event(1, "key_press", 0x16), event(2, "key_release", 0x16)],
            &[physical(0x15)],
            &[physical(0x15)],
            false,
        )
        .is_err(),
        "wrong or missing sink events must remain a failure"
    );
}

#[test]
fn stress_qualification_requires_enough_hold_samples() {
    assert_eq!(
        production_visibility_qualification(Scenario::ShortUpGapStress, 511, 0).0,
        Verdict::NonQualifying
    );
    assert_eq!(
        production_visibility_qualification(Scenario::ShortUpGapStress, 512, 0).0,
        Verdict::Pass
    );
}
#[test]
fn acceptance_options_freeze_the_materialized_physical_timing_policy() {
    let authored_hold = acceptance_min_hold_us(ACCEPTANCE_TIMING_MARGIN_US);
    let plan = scenario_plan(Scenario::CanonicalSingle, ACCEPTANCE_TIMING_MARGIN_US).unwrap();
    let options = production_options(
        plan.schedule,
        None,
        ACCEPTANCE_TIMING_MARGIN_US,
        Scenario::CanonicalSingle,
        std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
    )
    .expect("prepared acceptance schedule");
    assert_eq!(options.timing.min_hold_us, authored_hold);
    assert_eq!(options.timing.frame_us, ACCEPTANCE_FRAME_US);
    assert_eq!(options.timing.frame_base_hold_us, ACCEPTANCE_FRAME_US);
    assert_eq!(options.timing.timing_margin_us, ACCEPTANCE_TIMING_MARGIN_US);
}

#[test]
fn validate_ready_record_rejects_game_target_or_class_mismatch() {
    let valid = ready(RECEIVE_ONLY_ROLE);
    assert!(validate_ready_record(&valid, "test-run", 0x42, RECEIVE_ONLY_ROLE).is_ok());

    let mut game_target_true = valid.clone();
    game_target_true.game_target = true;
    assert!(validate_ready_record(&game_target_true, "test-run", 0x42, RECEIVE_ONLY_ROLE).is_err());

    let mut wrong_class = valid.clone();
    wrong_class.target_class = "game".into();
    assert!(validate_ready_record(&wrong_class, "test-run", 0x42, RECEIVE_ONLY_ROLE).is_err());

    let mut wrong_title = valid.clone();
    wrong_title.target_name = "Wrong Name".into();
    assert!(validate_ready_record(&wrong_title, "test-run", 0x42, RECEIVE_ONLY_ROLE).is_err());

    let valid_probe = ready(super::PROBE_ROLE);
    assert!(validate_ready_record(&valid_probe, "test-run", 0x42, super::PROBE_ROLE).is_ok());

    let mut probe_with_sink_class = valid_probe.clone();
    probe_with_sink_class.target_class = TARGET_CLASS_RECEIVE_ONLY.into();
    assert!(validate_ready_record(&probe_with_sink_class, "test-run", 0x42, super::PROBE_ROLE).is_err());
}

#[test]
fn parse_args_defaults_to_control_a_and_fails_closed_on_retired_candidate_b_up_diagnostic() {
    let default_args = base_arguments("canonical-single");
    let parsed = parse_args(default_args).expect("parse default args");
    match parsed {
        ParsedCommand::Run(run) => {
            assert_eq!(run.admission_variant, AdmissionVariantChoice::ControlA);
        }
        ParsedCommand::Help => panic!("expected run command"),
    }

    let mut explicit_a_args = base_arguments("canonical-single");
    explicit_a_args.extend(["--admission-variant".into(), "control-a".into()]);
    let parsed_a = parse_args(explicit_a_args).expect("parse explicit control-a args");
    match parsed_a {
        ParsedCommand::Run(run) => {
            assert_eq!(run.admission_variant, AdmissionVariantChoice::ControlA);
        }
        ParsedCommand::Help => panic!("expected run command"),
    }

    let mut candidate_b_args = base_arguments("canonical-single");
    candidate_b_args.extend(["--admission-variant".into(), "candidate-b-up-diagnostic".into()]);
    let err = parse_args(candidate_b_args).expect_err("candidate-b-up-diagnostic must fail closed");
    assert!(
        err.contains("candidate-b-up-diagnostic has been retired following LAB4 evaluation"),
        "unexpected error message: {err}"
    );
}

#[test]
fn parse_args_rejects_invalid_or_duplicate_admission_variant() {
    let mut invalid_args = base_arguments("canonical-single");
    invalid_args.extend(["--admission-variant".into(), "variant-c".into()]);
    assert!(parse_args(invalid_args).is_err());

    let mut duplicate_args = base_arguments("canonical-single");
    duplicate_args.extend([
        "--admission-variant".into(),
        "control-a".into(),
        "--admission-variant".into(),
        "control-a".into(),
    ]);
    assert!(parse_args(duplicate_args).is_err());
}

#[test]
fn b6_ambiguous_packet_and_mixed_distinguish_order() {
    let ambiguous = scenario_plan(Scenario::AmbiguousPacket, ACCEPTANCE_TIMING_MARGIN_US).unwrap();
    assert_eq!(ambiguous.expected_down_slots, vec![0, 1]);
    assert!(ambiguous.allow_unpaired_cleanup_ups);

    let plan = scenario_plan(Scenario::MixedUpDown, ACCEPTANCE_TIMING_MARGIN_US).unwrap();
    let expected_down = expected_physical_keys(plan.profile.as_ref(), &plan.expected_down_slots);
    let expected_up = expected_physical_keys(plan.profile.as_ref(), &plan.expected_up_slots);
    let (down_pairs, _) = expected_down.as_chunks::<2>();
    let (up_pairs, _) = expected_up.as_chunks::<2>();
    let split_events: Vec<EventRecord> = down_pairs
        .iter()
        .zip(up_pairs.iter())
        .enumerate()
        .flat_map(|(i, (d, u))| {
            let base = (i as u64) * 10;
            [
                event(base + 1, "key_press", d[0].scan_code),
                event(base + 2, "key_press", d[1].scan_code),
                event(base + 3, "key_release", u[0].scan_code),
                event(base + 4, "key_release", u[1].scan_code),
            ]
        })
        .collect();
    let split_obs = reconcile_mixed_up_down_events(&split_events, &expected_down, &expected_up)
        .expect("split order is valid");
    assert_eq!(split_obs.mixed_order_cycles, 0);
    assert!(split_obs.split_order_cycles > 0);
}

#[path = "benchmark_schedule_tests.rs"]
mod benchmark_schedule_tests;
