#![cfg(feature = "real-input-acceptance")]
#![recursion_limit = "512"]
#[rustfmt::skip]
mod acceptance {
#[path = "generation_stress.rs"] mod generation_stress;
#[path = "snapshot_report.rs"] mod snapshot_report;
#[path = "scenarios.rs"] mod scenarios;
#[path = "acceptance_limits.rs"] mod acceptance_limits;
#[path = "entrypoint.rs"] mod entrypoint;
#[path = "modifier_guard.rs"] mod modifier_guard;
#[path = "sink_event_log.rs"] mod sink_event_log;
#[path = "arguments.rs"] mod arguments;
#[path = "owner_identity.rs"] mod owner_identity;
#[cfg(windows)]
#[path = "lifecycle_lease_qualification.rs"] mod lifecycle_lease_qualification;
#[cfg(windows)]
#[path = "lifecycle_wait.rs"] mod lifecycle_wait;
#[cfg(windows)]
#[path = "preterminal.rs"] mod preterminal;
#[cfg(windows)]
#[path = "minimal_receiver.rs"] mod minimal_receiver;
#[path = "evidence_report.rs"] mod evidence_report;
#[cfg(windows)]
use lifecycle_wait::{
    OperatorForegroundResult, current_foreground_hwnd, wait_for_focus_pause,
    background_resume_call_evidence_is_ordered, background_resume_evidence_is_ordered,
    wait_for_operator_foreground, wait_for_resume, wait_for_startup_armed,
    wait_for_terminal_outcome,
};
#[cfg(windows)]
use lifecycle_wait::publish_foreground_focus_hint;
#[cfg(windows)]
use preterminal::{PreTerminalResult, finish_preterminal, wait_for_sink_events};
#[cfg(all(test, windows))]
use preterminal::wait_for_sink_events_with;
use evidence_report::{Verdict, write_report};
use sink_event_log::read_log_window_status;
use acceptance_limits::*;
pub(super) use entrypoint::main;
use generation_stress::{attach_sink_window_provenance, generation_stress_scenario_plan, healthy_generation_qualification, production_visibility_qualification};
use scenarios::{expected_physical_keys, onset, scenario_plan_for_settings_with_pilot};
#[cfg(test)]
use scenarios::{acceptance_min_hold_us, scenario_plan};
use arguments::{ParsedCommand, RunArgs, Scenario, parse_args};
#[cfg(test)]
pub(crate) use arguments::AdmissionVariantChoice;
#[cfg(test)]
pub(super) use scenarios::noncanonical_profile_spec;
use snapshot_report::{
    NativeCleanupEvidence, ambiguous_packet_cleanup_qualified,
    ambiguous_packet_event_sequence_matches, cleanup_evidence_clean, focus_evidence_clean,
    preflight_user_held_result, preterminal_verdict, snapshot_json,
    supervisor_expiry_cleanup_exception, target_change_cleanup_exception,
    target_change_preflight_error,
};
#[cfg(test)]
use generation_stress::SHORT_UP_GAP_STRESS_CYCLES;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
fn background_resume_request_evidence(
    expected_probe_hwnd: Option<isize>,
    observed_foreground_hwnd: Option<isize>,
    resume_requested: bool,
    request_qpc_ticks: Option<u64>,
    call_completed_qpc_ticks: Option<u64>,
    worker_commit_qpc_ticks: Option<u64>,
) -> Value {
    json!({
        "expected_probe_hwnd": expected_probe_hwnd,
        "observed_foreground_hwnd": observed_foreground_hwnd,
        "resume_requested": resume_requested,
        "request_qpc_ticks": request_qpc_ticks,
        "call_completed_qpc_ticks": call_completed_qpc_ticks,
        "worker_commit_qpc_ticks": worker_commit_qpc_ticks,
    })
}

fn terminal_error_matches_reason(terminal_error: Option<&str>, expected: &str) -> bool {
    terminal_error.is_some_and(|error| {
        error == expected
            || error
                .strip_suffix(expected)
                .is_some_and(|prefix| prefix.ends_with(": "))
    })
}
use sky_dispatch_win32::focus::{
    WindowIdentity, focus_window_and_verify, foreground_window_matches, inspect_window_identity,
};
#[cfg(feature = "qpc-read-counting")]
use sky_dispatch_win32::clock::{qpc_read_count, reset_qpc_read_count};
#[cfg(test)]
use sky_dispatch_win32::input::MaterializedInstrumentKeyProfile;
use sky_dispatch_win32::input::InstrumentKeyProfileSpec;
#[cfg(test)]
use sky_dispatch_win32::input::FULL_INSTRUMENT_MASK;
#[cfg(test)]
pub(super) use sky_dispatch_win32::input::PHYSICAL_INSTRUMENT_SCAN_CODES;
use sky_player::engine::NativeDispatchSession;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
#[cfg(windows)]
use std::thread;
#[cfg(windows)]
use std::time::{Duration, Instant};
const MAX_RUN_ID_BYTES: usize = 128;
const MAX_PATH_BYTES: usize = 4096;
const READY_SCHEMA_VERSION: u32 = 3;
const EVENT_SCHEMA_VERSION: u32 = 3;
const DRAIN_DEADLINE_MS: u64 = 1_000; const PRETERMINAL_DEADLINE_MS: u64 = 2_000;
const DRAIN_QUIET_MS: u64 = 100;
const DRAIN_POLL_MS: u64 = 10;
const RECEIVE_ONLY_ROLE: &str = "ReceiveOnly";
const PROBE_ROLE: &str = "InertFocusProbe";
const SINK_KIND: &str = "SkyAutoPlayer.NativeAcceptanceSink";
const PROBE_KIND: &str = "SkyAutoPlayer.NativeAcceptanceFocusProbe";
const SINK_TITLE: &str = "Sky Auto Player — Native Acceptance Sink";
const PROBE_TITLE: &str = "Sky Auto Player — Native Acceptance Focus Probe";
const TARGET_CLASS_RECEIVE_ONLY: &str = "project-owned-non-game-receive-only";
const TARGET_CLASS_PROBE: &str = "project-owned-inert-focus-probe";
const SCRIPT_MARKER: &str = "native_acceptance_sink.ps1";
const INPUT_POLICY: &str = concat!("receives_only; benchmark must use ", "Send", "Input");
const REQUIRED_IMAGE_BASENAME: &str = "pwsh.exe";
#[derive(Debug, Deserialize, Clone, PartialEq, Eq)]
struct ReadyRecord {
    schema_version: u32,
    run_id: String,
    role: String,
    sink_kind: String,
    target_class: String,
    target_name: String,
    game_target: bool,
    pid: u32,
    hwnd: i64,
    title: String,
    process: String,
    input_policy: String,
    event_log_id: String,
    event_schema_version: u32,
    process_start_time_filetime: u64,
}
#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Eq)] struct EventRecord { schema_version: u32, run_id: String, role: String, event_log_id: String, sequence: u64, kind: String, scan_code: u16, extended: bool, virtual_key: i32, message: u32, observed_utc: String }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] struct LogCursor { offset: u64, sequence: u64 }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] struct PhysicalExpectation { scan_code: u16, extended: bool }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] enum DrainMode { ExpectedEvents { allow_unpaired_cleanup_ups: bool }, ZeroEventSafety }
#[derive(Debug, Clone, PartialEq, Eq)] struct EventWindow { events: Vec<EventRecord>, complete: bool }
#[derive(Debug, Clone, PartialEq, Eq)] enum DrainResult { Pass(Vec<EventRecord>), Fail(String, Vec<EventRecord>), Inconclusive(String) }
#[derive(Debug, Clone)]
struct ScenarioPlan {
    schedule: sky_dispatch_core::model::OnsetPlan, profile: Option<InstrumentKeyProfileSpec>,
    expected_down_slots: Vec<usize>, expected_up_slots: Vec<usize>, allow_unpaired_cleanup_ups: bool, expected_authored_up_slots: Vec<usize>, expected_safety_up_slots: Vec<usize>,
}
fn authored_timestamp_group_projection(
    schedule: &sky_dispatch_core::model::OnsetPlan,
) -> Vec<Value> {
    let mut groups = BTreeMap::<u64, (u16, u16, Vec<u32>, Vec<u32>)>::new();
    for chord in schedule.chords() {
        let group = groups.entry(chord.scheduled_us).or_default();
        group.1 |= chord.key_mask;
        group.2.push(chord.source_action_index);
        let nominal_up_us = chord.scheduled_us.saturating_add(schedule.hold_us());
        let up_group = groups.entry(nominal_up_us).or_default();
        up_group.0 |= chord.key_mask;
        up_group.3.push(chord.source_action_index);
    }
    groups
        .into_iter()
        .map(|(scheduled_us, (up_mask, down_mask, mut down_sources, mut up_sources))| {
            down_sources.sort_unstable();
            down_sources.dedup();
            up_sources.sort_unstable();
            up_sources.dedup();
            json!({
                "scheduled_us": scheduled_us,
                "up_mask": up_mask,
                "down_mask": down_mask,
                "down_source_action_indices": down_sources,
                "up_source_action_indices": up_sources,
            })
        })
        .collect()
}
fn active_cleanup_resume_evidence_is_ordered(
    pause_request_qpc_ticks: Option<u64>,
    cleanup_ack_qpc_ticks: Option<u64>,
    resume_request_qpc_ticks: Option<u64>,
    _resume_call_completed_qpc_ticks: Option<u64>,
    resume_worker_commit_qpc_ticks: Option<u64>,
    resume_down_sender_pre_call_qpc_ticks: Option<u64>,
) -> bool {
    matches!(
        (
            pause_request_qpc_ticks,
            cleanup_ack_qpc_ticks,
            resume_request_qpc_ticks,
            resume_worker_commit_qpc_ticks,
            resume_down_sender_pre_call_qpc_ticks,
        ),
        (Some(pause), Some(cleanup), Some(resume), Some(worker_commit), Some(sender_down))
            if pause <= cleanup
                && cleanup <= resume
                && resume <= worker_commit
                && worker_commit <= sender_down
    )
}

fn active_cleanup_resumed_down_identity(
    plan: &sky_dispatch_core::model::OnsetPlan,
) -> Option<(u32, u16)> {
    let chord = plan.chords().get(1)?;
    Some((chord.source_action_index, chord.key_mask))
}

fn active_cleanup_resumed_down_sender_qpc_ticks(
    telemetry: &Value,
    expected_source_action_index: u32,
    expected_down_mask: u16,
) -> Option<u64> {
    let records = telemetry.get("records")?.as_array()?;
    let mut resumed_downs = records.iter().filter(|record| {
        record.get("source_action_index").and_then(Value::as_u64)
            == Some(u64::from(expected_source_action_index))
            && record.get("down_mask").and_then(Value::as_u64)
                == Some(u64::from(expected_down_mask))
            && record.get("up_mask").and_then(Value::as_u64) == Some(0)
    });
    let record = resumed_downs.next()?;
    if resumed_downs.next().is_some()
        || record
            .get("pre_call_qpc_available")
            .and_then(Value::as_bool)
            != Some(true)
    {
        return None;
    }
    record.get("pre_call_qpc_ticks").and_then(Value::as_u64)
}

fn count_telemetry_mixed_packets(telemetry: &Value) -> u64 {
    telemetry
        .get("records")
        .and_then(Value::as_array)
        .map(|records| {
            records
                .iter()
                .filter(|record| {
                    record.get("up_mask").and_then(Value::as_u64).unwrap_or(0) != 0
                        && record.get("down_mask").and_then(Value::as_u64).unwrap_or(0) != 0
                })
                .count() as u64
        })
        .unwrap_or(0)
}
#[derive(Debug, Clone)]
struct AuthorizedTargets {
    sink: ReadyRecord,
    probe: Option<ReadyRecord>,
}
fn usage() -> &'static str {
    "Usage: rt-native-acceptance run --allow-real-input --run-id <id> --sink-ready <path> --sink-events <path> --target-hwnd <decimal|0xhex> --scenario <name> --evidence <path> [--admission-variant <control-a|candidate-b-up-diagnostic>] [--timing-observer-for-qualification] [--timing-margin-us <0..3000, step 100>] [--sample-seconds 15] [--game-fps <60|120>] [--operator-foreground-only] [--focus-probe-ready <path> --focus-probe-events <path> --focus-probe-hwnd <decimal|0xhex> --focus-activation-request <path>]"
}
fn protocol_expectation(role: &str) -> Result<(&'static str, &'static str, &'static str, &'static str), String> {
    match role {
        RECEIVE_ONLY_ROLE => Ok((SINK_KIND, SINK_TITLE, RECEIVE_ONLY_ROLE, TARGET_CLASS_RECEIVE_ONLY)),
        PROBE_ROLE => Ok((PROBE_KIND, PROBE_TITLE, PROBE_ROLE, TARGET_CLASS_PROBE)),
        _ => Err(format!("unsupported ready-file role {role:?}")),
    }
}
fn validate_ready_record(
    record: &ReadyRecord,
    run_id: &str,
    target_hwnd: isize,
    role: &str,
) -> Result<(), String> {
    let (expected_kind, expected_title, expected_role, expected_class) = protocol_expectation(role)?;
    if record.schema_version != READY_SCHEMA_VERSION || record.event_schema_version != EVENT_SCHEMA_VERSION { return Err("ready-file schema/event schema version must be 3".into()); }
    if record.run_id != run_id { return Err("ready-file run_id does not match --run-id".into()); }
    if record.role != expected_role
        || record.sink_kind != expected_kind
        || record.title != expected_title
        || record.target_class != expected_class
        || record.target_name != expected_title
        || record.game_target
        || record.process != SCRIPT_MARKER
        || record.input_policy != INPUT_POLICY
    {
        return Err("ready-file protocol markers do not match the expected project-owned role".into());
    }
    let ready_hwnd = isize::try_from(record.hwnd).map_err(|_| "ready-file HWND is outside the isize range".to_string())?;
    if ready_hwnd <= 0 || ready_hwnd != target_hwnd { return Err("ready-file HWND does not match the explicit target HWND".into()); }
    if record.pid == 0 || record.process_start_time_filetime == 0 || record.event_log_id.is_empty() || record.event_log_id.len() > MAX_RUN_ID_BYTES { return Err("ready-file process/event identity is incomplete".into()); }
    Ok(())
}
fn validate_live_identity(record: &ReadyRecord, live: &WindowIdentity) -> Result<(), String> {
    if live.hwnd != record.hwnd as isize
        || live.owner_pid != record.pid
        || live.title != record.title
        || live.process_start_time_filetime != record.process_start_time_filetime
        || live.process_image_basename != REQUIRED_IMAGE_BASENAME
    {
        return Err("live HWND identity does not match PID, title, FILETIME, or exact pwsh.exe owner".into());
    }
    Ok(())
}
fn read_ready(path: &Path) -> Result<ReadyRecord, String> {
    let bytes = fs::read(path).map_err(|error| format!("failed to read ready file: {error}"))?;
    serde_json::from_slice(&bytes).map_err(|error| format!("malformed ready JSON: {error}"))
}
fn validate_target_ready(
    path: &Path,
    run_id: &str,
    target_hwnd: isize,
    role: &str,
) -> Result<ReadyRecord, String> {
    let record = read_ready(path)?;
    validate_ready_record(&record, run_id, target_hwnd, role)?;
    let live = inspect_window_identity(target_hwnd)?;
    validate_live_identity(&record, &live)?;
    Ok(record)
}
fn authorize(args: &RunArgs) -> Result<AuthorizedTargets, String> {
    if !args.sink_events.is_file() { return Err("sink event log does not exist".into()); }
    let sink = validate_target_ready(&args.sink_ready, &args.run_id, args.target_hwnd, RECEIVE_ONLY_ROLE)?;
    let probe = if args.scenario.needs_focus_probe() {
        let ready = args.focus_probe_ready.as_deref().ok_or_else(|| "focus probe ready file is missing".to_string())?;
        let events = args.focus_probe_events.as_deref().ok_or_else(|| "focus probe event log is missing".to_string())?;
        if !events.is_file() { return Err("focus probe event log does not exist".into()); }
        let hwnd = args.focus_probe_hwnd.ok_or_else(|| "focus probe HWND is missing".to_string())?;
        Some(validate_target_ready(ready, &args.run_id, hwnd, PROBE_ROLE)?)
    } else {
        None
    };
    Ok(AuthorizedTargets { sink, probe })
}
fn parse_event_log(bytes: &[u8], context: &str) -> Result<Vec<EventRecord>, String> {
    if !bytes.is_empty() && !bytes.ends_with(b"\n") { return Err(format!("{context} does not end at a complete JSONL record")); }
    let text = String::from_utf8(bytes.to_vec()).map_err(|_| format!("{context} is not valid UTF-8"))?;
    text.lines().filter(|line| !line.is_empty()).map(|line| serde_json::from_str(line).map_err(|error| format!("{context} contains non-schema-v3 JSON: {error}"))).collect()
}
fn validate_event_stream(records: &[EventRecord], ready: &ReadyRecord, role: &str) -> Result<u64, String> {
    if ready.schema_version != READY_SCHEMA_VERSION || ready.event_schema_version != EVENT_SCHEMA_VERSION { return Err("ready-file schema/event schema version must be 3".into()); }
    let mut expected_sequence = 0_u64;
    for event in records {
        if event.schema_version != EVENT_SCHEMA_VERSION || event.run_id != ready.run_id || event.role != role || event.event_log_id != ready.event_log_id { return Err("event log is not bound to the ready-file process stream".into()); }
        if event.sequence != expected_sequence { return Err("event log sequence has a duplicate or gap".into()); }
        if expected_sequence == 0 { if event.kind != "stream_start" { return Err("event log binding header is missing".into()); } } else if event.kind == "stream_start" { return Err("event log has a duplicate/start header".into()); }
        expected_sequence = expected_sequence.saturating_add(1);
    }
    if expected_sequence == 0 { return Err("event log binding header is missing".into()); }
    Ok(expected_sequence - 1)
}
fn validate_log_binding(path: &Path, ready: &ReadyRecord, role: &str) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|error| format!("failed to read event log: {error}"))?;
    let records = parse_event_log(&bytes, "event log")?;
    validate_event_stream(&records, ready, role).map(|_| ())
}
fn read_log_cursor(path: &Path, ready: &ReadyRecord, role: &str) -> Result<LogCursor, String> {
    let bytes = fs::read(path).map_err(|error| format!("failed to read event log: {error}"))?;
    let records = parse_event_log(&bytes, "event log")?;
    let sequence = validate_event_stream(&records, ready, role)?;
    Ok(LogCursor { offset: bytes.len() as u64, sequence })
}
fn physical_event(event: &EventRecord) -> PhysicalExpectation {
    PhysicalExpectation { scan_code: event.scan_code, extended: event.extended }
}
fn expected_sink_physical_keys(
    scenario: Scenario,
    profile: Option<&InstrumentKeyProfileSpec>,
    expected_down: &[PhysicalExpectation],
    expected_up: &[PhysicalExpectation],
) -> (Vec<PhysicalExpectation>, Vec<PhysicalExpectation>) {
    if scenario == Scenario::SuspendResume {
        // System suspend is terminal for this physical session. Only the first
        // committed Down and its safety Up can be observed; later authored
        // events are not expected after terminal cleanup.
        let first_key = expected_physical_keys(profile, &[0]);
        (first_key.clone(), first_key)
    } else if scenario == Scenario::FocusReturnNoResume {
        // This row deliberately stops after a latched focus loss and a verified
        // return without Resume. The later authored note is intentionally not
        // part of the expected receive-only stream.
        let first_key = expected_physical_keys(profile, &[0]);
        (first_key.clone(), first_key)
    } else {
        (expected_down.to_vec(), expected_up.to_vec())
    }
}
fn validate_event_prefix(
    events: &[EventRecord],
    expected_down: &[PhysicalExpectation],
    expected_up: &[PhysicalExpectation],
    allow_unpaired_cleanup_ups: bool,
) -> Result<bool, String> {
    let mut remaining_down = HashMap::new();
    let mut remaining_up = HashMap::new();
    for physical in expected_down { *remaining_down.entry(*physical).or_insert(0_usize) += 1; }
    for physical in expected_up { *remaining_up.entry(*physical).or_insert(0_usize) += 1; }
    let mut observed_down = HashMap::new();
    let mut observed_up = HashMap::new();
    for event in events { let physical = physical_event(event); match event.kind.as_str() {
        "key_press" => { let Some(remaining) = remaining_down.get_mut(&physical) else { return Err(format!("unexpected or duplicate KeyDown scan=0x{:02X} extended={}", physical.scan_code, physical.extended)); }; if *remaining == 0 { return Err(format!("unexpected or duplicate KeyDown scan=0x{:02X} extended={}", physical.scan_code, physical.extended)); } *remaining -= 1; *observed_down.entry(physical).or_insert(0_usize) += 1; },
        "key_release" => { let Some(remaining) = remaining_up.get_mut(&physical) else { return Err(format!("unexpected or duplicate KeyUp scan=0x{:02X} extended={}", physical.scan_code, physical.extended)); }; if *remaining == 0 { return Err(format!("unexpected or duplicate KeyUp scan=0x{:02X} extended={}", physical.scan_code, physical.extended)); }; if !allow_unpaired_cleanup_ups && observed_down.get(&physical).copied().unwrap_or(0) <= observed_up.get(&physical).copied().unwrap_or(0) { return Err(format!("KeyUp arrived before its matching KeyDown scan=0x{:02X} extended={}", physical.scan_code, physical.extended)); }; *remaining -= 1; *observed_up.entry(physical).or_insert(0_usize) += 1; },
        "sys_key_press" | "sys_key_release" => return Err("SYSKEY event cannot satisfy gameplay evidence".into()),
        other => return Err(format!("unexpected event kind {other:?}")),
    } }
    Ok(remaining_down.values().all(|count| *count == 0) && remaining_up.values().all(|count| *count == 0))
}
fn reconcile_events(
    events: &[EventRecord],
    expected_down: &[PhysicalExpectation],
    expected_up: &[PhysicalExpectation],
    allow_unpaired_cleanup_ups: bool,
) -> Result<(), String> {
    if validate_event_prefix(events, expected_down, expected_up, allow_unpaired_cleanup_ups)? {
        Ok(())
    } else {
        Err("event log is missing an expected physical KeyDown or KeyUp".into())
    }
}
fn reconcile_event_sequence(events: &[EventRecord], expected: &[(&str, PhysicalExpectation)]) -> Result<(), String> {
    if events.len() != expected.len() { return Err(format!("event count {} does not match expected {}", events.len(), expected.len())); }
    for (index, (event, (kind, physical))) in events.iter().zip(expected).enumerate() { if event.kind != *kind || physical_event(event) != *physical { return Err(format!("event {index} does not match expected {kind} scan=0x{:02X}", physical.scan_code)); } }
    Ok(())
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MixedUpDownObservation {
    mixed_order_cycles: usize,
    split_order_cycles: usize,
}

fn reconcile_mixed_up_down_events(
    events: &[EventRecord],
    down: &[PhysicalExpectation],
    up: &[PhysicalExpectation],
) -> Result<MixedUpDownObservation, String> {
    if down.len() < 2 || down.len() != up.len() || !down.len().is_multiple_of(2) {
        return Err("mixed-up-down expected Down/Up slots must have equal, nonzero, even counts".into());
    }
    let expected_events = down.len() * 2;
    if events.len() != expected_events {
        return Err(format!(
            "mixed-up-down event count {} does not match expected {expected_events}",
            events.len()
        ));
    }
    let (down_pairs, _) = down.as_chunks::<2>();
    let (up_pairs, _) = up.as_chunks::<2>();
    let (event_cycles, _) = events.as_chunks::<4>();
    let mut mixed_order_cycles = 0usize;
    let mut split_order_cycles = 0usize;
    for (cycle_index, (cycle_events, (d, u))) in event_cycles
        .iter()
        .zip(down_pairs.iter().zip(up_pairs.iter()))
        .enumerate()
    {
        let mixed_seq = [
            ("key_press", d[0]),
            ("key_release", u[0]),
            ("key_press", d[1]),
            ("key_release", u[1]),
        ];
        let split_seq = [
            ("key_press", d[0]),
            ("key_press", d[1]),
            ("key_release", u[0]),
            ("key_release", u[1]),
        ];
        if reconcile_event_sequence(cycle_events, &mixed_seq).is_ok() {
            mixed_order_cycles += 1;
        } else if reconcile_event_sequence(cycle_events, &split_seq).is_ok() {
            split_order_cycles += 1;
        } else {
            return Err(format!(
                "mixed-up-down cycle {cycle_index} matched neither valid mixed nor valid split per-key order"
            ));
        }
    }
    Ok(MixedUpDownObservation {
        mixed_order_cycles,
        split_order_cycles,
    })
}

#[cfg(test)]
fn expected_mixed_up_down_event_sequence(down: &[PhysicalExpectation], up: &[PhysicalExpectation]) -> Result<Vec<(&'static str, PhysicalExpectation)>, &'static str> {
    if down.len() < 2 || down.len() != up.len() || !down.len().is_multiple_of(2) { return Err("mixed-up-down expected Down/Up slots must have equal, nonzero, even counts"); }
    let (down_pairs, _) = down.as_chunks::<2>(); let (up_pairs, _) = up.as_chunks::<2>();
    Ok(down_pairs.iter().zip(up_pairs).flat_map(|(down, up)| [("key_press", down[0]), ("key_release", up[0]), ("key_press", down[1]), ("key_release", up[1])]).collect())
}
trait EventWindowReader {
    fn read(&mut self) -> Result<EventWindow, String>;
}
trait DrainClock {
    fn elapsed_ms(&self) -> u64;
    fn wait_poll(&mut self);
}
fn drain_event_window_with<R: EventWindowReader, C: DrainClock>(
    reader: &mut R,
    clock: &mut C,
    mode: DrainMode,
    expected_down: &[PhysicalExpectation],
    expected_up: &[PhysicalExpectation],
) -> DrainResult {
    let mut last_events = Vec::new();
    let mut stable_since = None;
    loop {
        let now = clock.elapsed_ms();
        let sample = match reader.read() { Ok(sample) => sample, Err(error) => return DrainResult::Inconclusive(error) };
        if sample.events != last_events { last_events = sample.events.clone(); stable_since = None; }

        match mode {
            DrainMode::ZeroEventSafety => {
                if !sample.events.is_empty() { return DrainResult::Fail("zero-event safety observed a keyboard event in the bound probe stream".into(), sample.events); }
                if now >= DRAIN_DEADLINE_MS { return if sample.complete { DrainResult::Pass(sample.events) } else { DrainResult::Inconclusive("zero-event stream remained truncated at the full deadline".into()) }; }
            }
            DrainMode::ExpectedEvents { allow_unpaired_cleanup_ups } => {
                let complete = match validate_event_prefix(&sample.events, expected_down, expected_up, allow_unpaired_cleanup_ups) { Ok(complete) => complete, Err(error) => return DrainResult::Fail(error, sample.events) };
                if complete && sample.complete {
                    let since = stable_since.get_or_insert(now);
                    if now.saturating_sub(*since) >= DRAIN_QUIET_MS { return DrainResult::Pass(sample.events); }
                } else {
                    stable_since = None;
                }
                if now >= DRAIN_DEADLINE_MS { return if sample.complete { DrainResult::Fail("expected physical evidence did not settle before the drain deadline".into(), sample.events) } else { DrainResult::Inconclusive("event stream remained truncated at the drain deadline".into()) }; }
            }
        }
        clock.wait_poll();
    }
}
#[cfg(windows)]
struct FileEventWindowReader<'a> { path: &'a Path, cursor: LogCursor, ready: &'a ReadyRecord, role: &'a str }
#[cfg(windows)]
impl EventWindowReader for FileEventWindowReader<'_> { fn read(&mut self) -> Result<EventWindow, String> { read_log_window_status(self.path, self.cursor, self.ready, self.role) } }
#[cfg(windows)]
struct RealDrainClock { started: Instant, poll_ms: u64 }
#[cfg(windows)]
impl DrainClock for RealDrainClock {
    fn elapsed_ms(&self) -> u64 { self.started.elapsed().as_millis() as u64 }
    fn wait_poll(&mut self) { thread::sleep(Duration::from_millis(self.poll_ms)); }
}
#[cfg(windows)]
fn drain_event_window(
    path: &Path,
    cursor: LogCursor,
    ready: &ReadyRecord,
    role: &str,
    mode: DrainMode,
    expected_down: &[PhysicalExpectation],
    expected_up: &[PhysicalExpectation],
) -> DrainResult {
    let mut reader = FileEventWindowReader { path, cursor, ready, role }; let mut clock = RealDrainClock { started: Instant::now(), poll_ms: DRAIN_POLL_MS };
    drain_event_window_with(&mut reader, &mut clock, mode, expected_down, expected_up)
}
#[cfg(any(windows, test))]
fn needs_supervisor_progress_heartbeat(scenario: Scenario, sample_seconds: Option<u8>) -> bool { !matches!(scenario, Scenario::SupervisorLeaseExpiry | Scenario::LeaseAgeWatchdogDelayed) && (sample_seconds.is_some() || matches!(scenario, Scenario::ShortUpGapStress | Scenario::FocusLoss | Scenario::FocusReturnNoResume | Scenario::FocusLossBackgroundResume | Scenario::SuspendResume)) }

#[cfg(windows)]
fn run_windows(args: RunArgs) -> i32 {
    macro_rules! inconclusive {
        ($reason:expr, $details:expr) => {
            return write_report(&args, Verdict::Inconclusive, $reason, $details)
        };
    }
    if let Some(reason) = modifier_guard::unsupported_query_seam_reason(args.scenario) {
        inconclusive!(reason, json!({ "modifier_query_seam_enabled": false }));
    }
    let (targets, minimal) = if let Some(image) = &args.minimal_receiver_image {
        match minimal_receiver::MinimalReceiver::bind(&args, image) {
            Ok(receiver) => (None, Some(receiver)),
            Err(error) => inconclusive!(&error, json!({})),
        }
    } else {
        match authorize(&args) {
            Ok(targets) => (Some(targets), None),
            Err(error) => inconclusive!(&error, json!({})),
        }
    };
    let sink_hwnd = args.target_hwnd;
    let original_sink = targets.as_ref().map(|targets| &targets.sink);
    let original_probe = targets.as_ref().and_then(|targets| targets.probe.as_ref());
    if let Some(sink) = original_sink && let Err(error) = validate_log_binding(&args.sink_events, sink, RECEIVE_ONLY_ROLE) { inconclusive!(&error, json!({})); }
    let probe_cursor = match original_probe {
        Some(probe) => match read_log_cursor(args.focus_probe_events.as_deref().expect("focus probe event path"), probe, PROBE_ROLE) {
            Ok(cursor) => Some(cursor),
            Err(error) => inconclusive!(&error, json!({})),
        },
        None => None,
    };
    // A receive-only sink that is already the exact foreground HWND needs no
    // focus request. Keep the product focus admission helper strict about a
    // successful SetForegroundWindow call; this harness pre-check is only a
    // setup convenience for an already-satisfied target state.
    if !foreground_window_matches(sink_hwnd)
        && (args.operator_foreground_only
            || args.scenario.uses_operator_focus()
            || minimal.is_some()
            || !focus_window_and_verify(sink_hwnd, Duration::from_millis(250)))
    {
        inconclusive!("receive-only sink could not be made the exact foreground HWND", json!({}));
    }
    let plan = match scenario_plan_for_settings_with_pilot(
        args.scenario,
        args.timing_margin_us,
        args.game_fps,
        args.sample_seconds,
        args.pilot_chord_width,
    ) {
        Ok(plan) => plan,
        Err(error) => return write_report(&args, Verdict::Fail, &error, json!({})),
    };
    let expected_down = expected_physical_keys(plan.profile.as_ref(), &plan.expected_down_slots); let expected_up = expected_physical_keys(plan.profile.as_ref(), &plan.expected_up_slots);
    let active_cleanup_key_mask = plan
        .schedule
        .chords()
        .first()
        .map(|chord| chord.key_mask & chord.key_mask.wrapping_neg())
        .unwrap_or(0);
    let resumed_down_identity = (args.scenario == Scenario::PauseResumeActiveCleanup)
        .then(|| active_cleanup_resumed_down_identity(&plan.schedule))
        .flatten();
    let scenario_hold_us = plan.schedule.hold_us();
    let scenario_uses_isolated_long_hold =
        self::scenarios::scenario_uses_isolated_long_hold(args.scenario);
    let workload_definition_identity =
        self::scenarios::workload_definition_identity(args.scenario);
    let (sink_expected_down, sink_expected_up) = expected_sink_physical_keys(args.scenario, plan.profile.as_ref(), &expected_down, &expected_up);
    let authored_timestamp_group_targets = authored_timestamp_group_projection(&plan.schedule);
    let authored_timestamp_group_count = authored_timestamp_group_targets.len();
    let down_generation_count = plan.schedule.generation_count();
    let (mut options, modifier_query_count, modifier_held_latch) =
        match modifier_guard::native_session_options(
            plan.schedule,
            plan.profile,
            args.timing_margin_us,
            args.scenario,
            args.game_fps,
        ) {
            Ok(options) => options,
            Err(error) => {
                return write_report(&args, Verdict::Inconclusive, &error, json!({}));
            }
        };
    options.timing_observer_for_qualification = args.timing_observer_for_qualification;
    let mut acceptance_hook = lifecycle_lease_qualification::hook_for_scenario(args.scenario);
    if args.hol_stall_us > 0 {
        let hook = acceptance_hook.unwrap_or_else(|| Arc::new(sky_player::engine::StartupOrderingHook::default()));
        let cycles = args.hol_cycles.unwrap_or(if args.scenario == Scenario::HolInterleaved { u32::from(args.sample_seconds.unwrap_or(15)) * 10 } else { 1 });
        hook.enable_hol_stall_cycles(args.hol_stall_us, 0x0001, cycles);
        acceptance_hook = Some(hook);
    }
    options.startup_ordering_hook = acceptance_hook.clone();
    let _hook_cleanup = lifecycle_lease_qualification::AcceptanceHookCleanup::new(acceptance_hook.clone());
    let sink_verified_receive_only = minimal.is_some() || original_sink.is_some_and(|sink|
        sink.target_class == TARGET_CLASS_RECEIVE_ONLY && !sink.game_target);
    let (session, mut owner_binding) = match owner_identity::create_session(
        options,
        sink_hwnd,
        args.scenario,
        args.admission_variant,
        sink_verified_receive_only,
    ) {
        Ok(binding) => binding,
        Err(error) => inconclusive!(&error, json!({})),
    };
    let session = Arc::new(session);
    session.set_focus_hint(true);
    let legacy_window = if let Some(receiver) = &minimal {
        if let Err(error) = receiver.recheck() { inconclusive!(&error, json!({})); }
        if !foreground_window_matches(sink_hwnd) { inconclusive!("minimal receiver lost foreground before Arm", json!({})); }
        None
    } else {
        let fresh_sink = match validate_target_ready(&args.sink_ready, &args.run_id, sink_hwnd, RECEIVE_ONLY_ROLE) {
            Ok(record) => record,
            Err(error) => inconclusive!(&error, json!({})),
        };
        if original_sink.is_none_or(|sink| fresh_sink.event_log_id != sink.event_log_id) { inconclusive!("sink ready identity changed before arm", json!({})); }
        match read_log_cursor(&args.sink_events, &fresh_sink, RECEIVE_ONLY_ROLE) {
            Ok(cursor) => Some((cursor, fresh_sink)),
            Err(error) => inconclusive!(&error, json!({})),
        }
    };
    let lifecycle_qpc_frequency_hz =
        sky_dispatch_win32::clock::qpc_frequency_checked().ok();
    // This parent-process sample precedes NativeDispatchSession::arm; retain
    // it only as a harness diagnostic, never as playback admission evidence.
    let acceptance_pre_arm_qpc_ticks = sky_dispatch_win32::clock::qpc_now_ticks_checked()
        .ok()
        .map(|ticks| ticks.as_u64());
    #[cfg(feature = "qpc-read-counting")]
    reset_qpc_read_count();
    if let Err(error) = session.arm(0) {
        inconclusive!(&error, json!({}));
    }
    if needs_supervisor_progress_heartbeat(args.scenario, args.sample_seconds)
        && let Err(error) = generation_stress::start_heartbeat(Arc::clone(&session))
    {
        inconclusive!(&error, json!({}));
    }
    let historical_sink = || legacy_window.as_ref().expect("historical scenario receiver");
    let mut final_probe = original_probe.cloned();
    let mut independent_helper_probe: Option<generation_stress::IndependentHelperLivenessProbe> = None;
    let mut watchdog_was_held = false;
    let mut owner_process_terminated_at_first_down_checkpoint = false;
    let mut system_suspend_terminal_observed = false;
    let mut stop_requested_qpc_ticks = None;
    let mut pause_requested_qpc_ticks = None;
    let mut pause_cleanup_verified_qpc_ticks = None;
    let mut resume_requested_qpc_ticks = None;
    let mut resume_call_completed_qpc_ticks = None;
    let mut background_resume_request_foreground_hwnd = None;
    let mut pause_cleanup_obligation_mask = None;
    let mut resume_worker_commit_qpc_ticks = None;
    let mut resume_worker_commit_elapsed_ticks = None;
    let mut pause_cleanup_verified = false;
    let (mut pause_observed, mut resume_requested, mut target_changed, mut stop_requested, mut skip_requested, mut first_physical_commit_observed) = (false, false, false, false, false, false);
    if args.scenario == Scenario::OwnerProcessTermination {
        let hook = acceptance_hook
            .as_deref()
            .expect("owner-process-termination admission checkpoint");
        if let Err(error) = owner_identity::terminate_at_first_down_admission(&mut owner_binding, hook) {
            let _ = session.quit();
            let _ = session.join(Duration::from_secs(5));
            inconclusive!(&error, snapshot_json(&session.snapshot()));
        }
        owner_process_terminated_at_first_down_checkpoint = true;
    }
    let focus_gate_observed = if args.scenario.needs_focus_probe() {
        if !wait_for_startup_armed(&session) {
            let _ = session.quit();
            let _ = session.join(Duration::from_secs(5));
            inconclusive!("production session did not reach Armed publication before focus challenge", json!({}));
        }
        let first_pair = expected_physical_keys(plan.profile.as_ref(), &[0]);
        if let Some(code) = finish_preterminal(&args, &session, wait_for_sink_events(&args.sink_events, historical_sink().0, &historical_sink().1, &first_pair, &first_pair)) { return code; }
        let probe_hwnd = original_probe.expect("focus scenario probe").hwnd as isize;
        if args.scenario.uses_operator_focus() {
            println!("WP4 lifecycle focus case armed. The next transition is limited to this run's ReceiveOnly sink and inert focus probe.");
            if args.scenario == Scenario::FocusLossBackgroundResume {
                println!("After the probe is foreground, this harness will request one explicit background Resume. Do not request a separate Resume from the desktop UI.");
            }
            match wait_for_operator_foreground(
                probe_hwnd,
                &[sink_hwnd, probe_hwnd],
                "inert focus probe",
                Duration::from_secs(30),
            ) {
                OperatorForegroundResult::TargetObserved { .. } => {}
                OperatorForegroundResult::UnexpectedForeground { hwnd } => {
                    let _ = session.quit();
                    let _ = session.join(Duration::from_secs(5));
                    inconclusive!(
                        &format!("unexpected third-party foreground HWND observed during controlled focus transition: 0x{hwnd:X}"),
                        json!({"operator_focus_transition": {"target_hwnd": probe_hwnd, "allowed_hwnds": [sink_hwnd, probe_hwnd], "unexpected_foreground_hwnd": hwnd, "poll_interval_ms": 20, "transient_edges_may_be_unobserved": true}})
                    );
                }
                OperatorForegroundResult::TimedOut { last_hwnd } => {
                    let _ = session.quit();
                    let _ = session.join(Duration::from_secs(5));
                    inconclusive!(
                        &format!("operator did not focus the exact project-owned probe before the bounded deadline; last sampled HWND 0x{last_hwnd:X}"),
                        json!({"operator_focus_transition": {"target_hwnd": probe_hwnd, "allowed_hwnds": [sink_hwnd, probe_hwnd], "last_sampled_foreground_hwnd": last_hwnd, "poll_interval_ms": 20, "transient_edges_may_be_unobserved": true}})
                    );
                }
            }
        } else {
            if !focus_window_and_verify(probe_hwnd, Duration::from_millis(250)) {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                inconclusive!("focus probe could not become the exact foreground HWND", json!({}));
            }
        }
        if publish_foreground_focus_hint(&session, sink_hwnd) {
            let _ = session.quit();
            let _ = session.join(Duration::from_secs(5));
            inconclusive!("focus probe transition did not produce a foreground loss for the target HWND", snapshot_json(&session.snapshot()));
        }
        let probe = original_probe.expect("focus scenario probe");
        let fresh_probe = match validate_target_ready(args.focus_probe_ready.as_deref().expect("focus probe ready path"), &args.run_id, probe_hwnd, PROBE_ROLE) {
            Ok(record) => record,
            Err(error) => { let _ = session.quit(); let _ = session.join(Duration::from_secs(5)); inconclusive!(&error, json!({})); }
        };
        if fresh_probe.event_log_id != probe.event_log_id { let _ = session.quit(); let _ = session.join(Duration::from_secs(5)); inconclusive!("focus probe ready identity changed after focus transition", json!({})); }
        if let Err(error) = validate_log_binding(args.focus_probe_events.as_deref().expect("focus probe event path"), &fresh_probe, PROBE_ROLE) { let _ = session.quit(); let _ = session.join(Duration::from_secs(5)); inconclusive!(&error, json!({})); }
        final_probe = Some(fresh_probe);
        let observed = wait_for_focus_pause(&session);
        if !observed {
            let _ = session.quit();
            let _ = session.join(Duration::from_secs(5));
            inconclusive!("focus loss did not commit before the bounded proof deadline", snapshot_json(&session.snapshot()));
        }
        pause_observed = observed;
        if args.scenario == Scenario::FocusReturnNoResume {
            match wait_for_operator_foreground(
                sink_hwnd,
                &[sink_hwnd, probe_hwnd],
                "ReceiveOnly sink",
                Duration::from_secs(30),
            ) {
                OperatorForegroundResult::TargetObserved { .. } => {}
                OperatorForegroundResult::UnexpectedForeground { hwnd } => {
                    let _ = session.quit();
                    let _ = session.join(Duration::from_secs(5));
                    inconclusive!(
                        &format!("unexpected third-party foreground HWND observed during controlled focus return: 0x{hwnd:X}"),
                        json!({"operator_focus_transition": {"target_hwnd": sink_hwnd, "allowed_hwnds": [sink_hwnd, probe_hwnd], "unexpected_foreground_hwnd": hwnd, "poll_interval_ms": 20, "transient_edges_may_be_unobserved": true}})
                    );
                }
                OperatorForegroundResult::TimedOut { last_hwnd } => {
                    let _ = session.quit();
                    let _ = session.join(Duration::from_secs(5));
                    inconclusive!(
                        &format!("operator did not return foreground to the exact ReceiveOnly sink before the bounded deadline; last sampled HWND 0x{last_hwnd:X}"),
                        json!({"operator_focus_transition": {"target_hwnd": sink_hwnd, "allowed_hwnds": [sink_hwnd, probe_hwnd], "last_sampled_foreground_hwnd": last_hwnd, "poll_interval_ms": 20, "transient_edges_may_be_unobserved": true}})
                    );
                }
            }
            if !publish_foreground_focus_hint(&session, sink_hwnd) {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                inconclusive!("operator return did not produce an exact focused-target hint", snapshot_json(&session.snapshot()));
            }
            // The second onset is at 5 s. Wait beyond it while the worker is
            // latched, then stop and require only the first note pair.
            thread::sleep(Duration::from_millis(5_500));
            if !session.poll_state().is_paused {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                return write_report(&args, Verdict::Fail, "focus return resumed playback without an explicit Resume", snapshot_json(&session.snapshot()));
            }
            stop_requested_qpc_ticks = sky_dispatch_win32::clock::qpc_now_ticks_checked()
                .ok()
                .map(|ticks| ticks.as_u64());
            if let Err(error) = session.quit() {
                inconclusive!(&error, snapshot_json(&session.snapshot()));
            }
            stop_requested = true;
        } else if args.scenario == Scenario::FocusLossBackgroundResume {
            background_resume_request_foreground_hwnd = Some(current_foreground_hwnd());
            if background_resume_request_foreground_hwnd != Some(probe_hwnd) {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                inconclusive!(
                    &format!("background Resume was not requested while the exact inert probe was foreground; observed HWND 0x{:X}", background_resume_request_foreground_hwnd.unwrap_or_default()),
                    json!({"background_resume_request": {"expected_probe_hwnd": probe_hwnd, "observed_foreground_hwnd": background_resume_request_foreground_hwnd, "resume_requested": false}})
                );
            }
            resume_requested_qpc_ticks = sky_dispatch_win32::clock::qpc_now_ticks_checked()
                .ok()
                .map(|ticks| ticks.as_u64());
            if let Err(error) = session.resume() {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                inconclusive!(&format!("background explicit Resume request was rejected: {error}"), snapshot_json(&session.snapshot()));
            }
            resume_call_completed_qpc_ticks = sky_dispatch_win32::clock::qpc_now_ticks_checked()
                .ok()
                .map(|ticks| ticks.as_u64());
            if !background_resume_call_evidence_is_ordered(resume_requested_qpc_ticks, resume_call_completed_qpc_ticks) {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                inconclusive!("background Resume request/completion QPC evidence is missing or out of order", snapshot_json(&session.snapshot()));
            }
            resume_requested = true;
            let (_, pending) = session.pause_control_projection();
            if !pending || !session.poll_state().is_paused {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                return write_report(&args, Verdict::Fail, "background Resume did not remain pending while the target was unfocused", snapshot_json(&session.snapshot()));
            }
            match wait_for_operator_foreground(
                sink_hwnd,
                &[sink_hwnd, probe_hwnd],
                "ReceiveOnly sink",
                Duration::from_secs(30),
            ) {
                OperatorForegroundResult::TargetObserved { .. } => {}
                OperatorForegroundResult::UnexpectedForeground { hwnd } => {
                    let _ = session.quit();
                    let _ = session.join(Duration::from_secs(5));
                    inconclusive!(
                        &format!("unexpected third-party foreground HWND observed during controlled focus return: 0x{hwnd:X}"),
                        json!({"operator_focus_transition": {"target_hwnd": sink_hwnd, "allowed_hwnds": [sink_hwnd, probe_hwnd], "unexpected_foreground_hwnd": hwnd, "poll_interval_ms": 20, "transient_edges_may_be_unobserved": true}})
                    );
                }
                OperatorForegroundResult::TimedOut { last_hwnd } => {
                    let _ = session.quit();
                    let _ = session.join(Duration::from_secs(5));
                    inconclusive!(
                        &format!("operator did not return foreground to the exact ReceiveOnly sink before the bounded deadline; last sampled HWND 0x{last_hwnd:X}"),
                        json!({"operator_focus_transition": {"target_hwnd": sink_hwnd, "allowed_hwnds": [sink_hwnd, probe_hwnd], "last_sampled_foreground_hwnd": last_hwnd, "poll_interval_ms": 20, "transient_edges_may_be_unobserved": true}})
                    );
                }
            }
            if !publish_foreground_focus_hint(&session, sink_hwnd) {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                inconclusive!("operator return did not produce an exact focused-target hint", snapshot_json(&session.snapshot()));
            }
            let resume_commit_deadline = Instant::now() + Duration::from_secs(2);
            loop {
                if let Some((commit_qpc, commit_elapsed)) = session.manual_resume_commit_for_test() {
                    resume_worker_commit_qpc_ticks = Some(commit_qpc);
                    resume_worker_commit_elapsed_ticks = Some(commit_elapsed);
                    break;
                }
                if Instant::now() >= resume_commit_deadline {
                    let _ = session.quit();
                    let _ = session.join(Duration::from_secs(5));
                    inconclusive!("worker did not publish the committed background Resume QPC", snapshot_json(&session.snapshot()));
                }
                thread::yield_now();
            }
            if !background_resume_evidence_is_ordered(resume_requested_qpc_ticks, resume_call_completed_qpc_ticks, resume_worker_commit_qpc_ticks) {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                inconclusive!("background Resume request, call completion and worker commit QPC evidence is missing or out of order", snapshot_json(&session.snapshot()));
            }
            if !wait_for_resume(&session) {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                inconclusive!("background Resume did not commit after exact foreground return", snapshot_json(&session.snapshot()));
            }
        } else {
            if let Err(error) = fs::write(args.focus_activation_request.as_deref().expect("focus activation request path"), b"activate") {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                inconclusive!(&format!("failed to record the sink focus-activation request: {error}"), snapshot_json(&session.snapshot()));
            }
            if !focus_window_and_verify(sink_hwnd, Duration::from_millis(250)) {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                inconclusive!("sink could not be restored as the exact foreground HWND", snapshot_json(&session.snapshot()));
            }
            if !publish_foreground_focus_hint(&session, sink_hwnd) {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                inconclusive!("foreground restoration did not publish a focused target hint", snapshot_json(&session.snapshot()));
            }
            resume_requested_qpc_ticks = sky_dispatch_win32::clock::qpc_now_ticks_checked()
                .ok()
                .map(|ticks| ticks.as_u64());
            if let Err(error) = session.resume() {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                inconclusive!(&format!("explicit Resume after focus return was rejected: {error}"), snapshot_json(&session.snapshot()));
            }
            resume_call_completed_qpc_ticks = sky_dispatch_win32::clock::qpc_now_ticks_checked()
                .ok()
                .map(|ticks| ticks.as_u64());
            resume_requested = true;
            let resume_commit_deadline = Instant::now() + Duration::from_secs(2);
            loop {
                if let Some((commit_qpc, commit_elapsed)) = session.manual_resume_commit_for_test() {
                    resume_worker_commit_qpc_ticks = Some(commit_qpc);
                    resume_worker_commit_elapsed_ticks = Some(commit_elapsed);
                    break;
                }
                if Instant::now() >= resume_commit_deadline {
                    let _ = session.quit();
                    let _ = session.join(Duration::from_secs(5));
                    inconclusive!("worker did not publish its committed focus-loss Resume QPC", snapshot_json(&session.snapshot()));
                }
                thread::yield_now();
            }
            if !wait_for_resume(&session) {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                inconclusive!("explicit Resume did not commit before the bounded proof deadline", snapshot_json(&session.snapshot()));
            }
        }
        observed
    } else if args.scenario == Scenario::CleanupFullRelease {
        if !wait_for_startup_armed(&session) { let _ = session.quit(); let _ = session.join(Duration::from_secs(5)); inconclusive!("production session did not reach Armed publication before cleanup proof", json!({})); }
        if let Some(code) = finish_preterminal(&args, &session, wait_for_sink_events(&args.sink_events, historical_sink().0, &historical_sink().1, &expected_down, &[])) { return code; }
        let _ = session.quit();
        false
    } else if args.scenario == Scenario::SuspendResume {
        if !wait_for_startup_armed(&session) { let _ = session.quit(); let _ = session.join(Duration::from_secs(5)); inconclusive!("production session did not reach Armed publication before suspend/resume proof", json!({})); }
        let first_down = expected_physical_keys(plan.profile.as_ref(), &[0]);
        if let Some(code) = finish_preterminal(&args, &session, wait_for_sink_events(&args.sink_events, historical_sink().0, &historical_sink().1, &first_down, &[])) { return code; }
        first_physical_commit_observed = true;
        if !session.notify_system_power(true) { inconclusive!("system suspend transition was not accepted", snapshot_json(&session.snapshot())); }
        system_suspend_terminal_observed = wait_for_terminal_outcome(
            &session,
            "system_suspend",
            Duration::from_secs(5),
        );
        if !system_suspend_terminal_observed {
            let _ = session.quit();
            let _ = session.join(Duration::from_secs(5));
            inconclusive!(
                "system suspend did not terminate the physical session before the bounded proof deadline",
                snapshot_json(&session.snapshot())
            );
        }
        false
    } else if args.scenario == Scenario::ModifierHeldAfterOwned {
        let hook = acceptance_hook
            .as_deref()
            .expect("modifier-held-after-owned commit checkpoint");
        if let Err(exit_code) = modifier_guard::arm_after_owned_down(
            &args,
            &session,
            hook,
            historical_sink().0,
            &historical_sink().1,
            expected_down[0],
            &modifier_held_latch,
            &modifier_query_count,
        ) {
            return exit_code;
        }
        first_physical_commit_observed = true;
        false
    } else if args.scenario == Scenario::PauseResume {
        if !wait_for_startup_armed(&session) { let _ = session.quit(); let _ = session.join(Duration::from_secs(5)); inconclusive!("production session did not reach Armed publication before pause/resume proof", json!({})); }; let first_pair = expected_physical_keys(plan.profile.as_ref(), &[0]); if let Some(code) = finish_preterminal(&args, &session, wait_for_sink_events(&args.sink_events, historical_sink().0, &historical_sink().1, &first_pair, &first_pair)) { return code; } first_physical_commit_observed = true; if let Err(error) = session.pause() { let _ = session.quit(); let _ = session.join(Duration::from_secs(5)); inconclusive!(&error, json!({})); }; pause_observed = wait_for_focus_pause(&session); if !pause_observed { let _ = session.quit(); let _ = session.join(Duration::from_secs(5)); inconclusive!("pause request did not commit after the first physical note pair", json!({})); }; thread::sleep(Duration::from_millis(50)); if let Err(error) = session.resume() { let _ = session.quit(); let _ = session.join(Duration::from_secs(5)); inconclusive!(&error, json!({})); }; resume_requested = true; false
    } else if args.scenario == Scenario::PauseResumeActiveCleanup {
        if !wait_for_startup_armed(&session) {
            let _ = session.quit();
            let _ = session.join(Duration::from_secs(5));
            inconclusive!("production session did not reach Armed publication before active-key pause proof", json!({}));
        }
        let first_down = expected_physical_keys(plan.profile.as_ref(), &[0]);
        if let Some(code) = finish_preterminal(
            &args,
            &session,
            wait_for_sink_events(&args.sink_events, historical_sink().0, &historical_sink().1, &first_down, &[]),
        ) {
            return code;
        }
        first_physical_commit_observed = true;
        let pause_generation = match session.pause_with_timing_token() {
            Ok(generation) => generation,
            Err(error) => {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                inconclusive!(&error, json!({}));
            }
        };
        pause_observed = wait_for_focus_pause(&session);
        if !pause_observed {
            let _ = session.quit();
            let _ = session.join(Duration::from_secs(5));
            inconclusive!("pause did not commit after the first Down while its key was active", snapshot_json(&session.snapshot()));
        }
        let paused_snapshot = session.snapshot();
        pause_cleanup_verified = paused_snapshot.is_paused
            && paused_snapshot.active_count == 0
            && paused_snapshot.possibly_active_count == 0
            && paused_snapshot.final_release_obligation_mask == 0
            && paused_snapshot.failed_release_count == 0
            && paused_snapshot.terminal_error.is_none();
        if !pause_cleanup_verified {
            let _ = session.quit();
            let _ = session.join(Duration::from_secs(5));
            return write_report(
                &args,
                Verdict::Fail,
                "active-key pause acknowledged without clean, verified release state",
                snapshot_json(&session.snapshot()),
            );
        }
        let pause_timing_deadline = Instant::now() + Duration::from_secs(2);
        let pause_timing = loop {
            match session.pause_timing_result(pause_generation) {
                Ok(Some(timing)) => break timing,
                Ok(None) => {
                    if Instant::now() >= pause_timing_deadline {
                        let _ = session.quit();
                        let _ = session.join(Duration::from_secs(5));
                        inconclusive!("worker pause timing did not publish cleanup acknowledgment", snapshot_json(&session.snapshot()));
                    }
                    thread::yield_now();
                }
                Err(error) => {
                    let _ = session.quit();
                    let _ = session.join(Duration::from_secs(5));
                    inconclusive!(&error, snapshot_json(&session.snapshot()));
                }
            }
        };
        pause_requested_qpc_ticks = Some(pause_timing.requested_ticks.as_u64());
        pause_cleanup_verified_qpc_ticks = Some(pause_timing.acknowledged_ticks.as_u64());
        pause_cleanup_obligation_mask = Some(pause_timing.cleanup_obligation_mask);
        if active_cleanup_key_mask == 0
            || pause_timing.cleanup_obligation_mask & active_cleanup_key_mask == 0
        {
            let _ = session.quit();
            let _ = session.join(Duration::from_secs(5));
            inconclusive!(
                "worker did not observe the active key's release obligation; the first Up cannot be qualified as pause cleanup",
                json!({"cleanup_obligation_mask": pause_timing.cleanup_obligation_mask, "active_key_mask": active_cleanup_key_mask})
            );
        }
        // Resume immediately after the worker has acknowledged verified
        // cleanup. The final event-sequence assertion proves cleanup Up
        // precedes the next same-key authored Down.
        resume_requested_qpc_ticks = sky_dispatch_win32::clock::qpc_now_ticks_checked()
            .ok()
            .map(|ticks| ticks.as_u64());
        if let Err(error) = session.resume() {
            let _ = session.quit();
            let _ = session.join(Duration::from_secs(5));
            inconclusive!(&error, json!({}));
        }
        resume_call_completed_qpc_ticks = sky_dispatch_win32::clock::qpc_now_ticks_checked()
            .ok()
            .map(|ticks| ticks.as_u64());
        resume_requested = true;
        let resume_commit_deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if let Some((commit_qpc, commit_elapsed)) = session.manual_resume_commit_for_test() {
                resume_worker_commit_qpc_ticks = Some(commit_qpc);
                resume_worker_commit_elapsed_ticks = Some(commit_elapsed);
                break;
            }
            if Instant::now() >= resume_commit_deadline {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                inconclusive!("worker did not publish its committed manual Resume QPC", snapshot_json(&session.snapshot()));
            }
            thread::yield_now();
        }
        false
    } else if args.scenario == Scenario::TargetHwndChange {
        if !wait_for_startup_armed(&session) { let _ = session.quit(); let _ = session.join(Duration::from_secs(5)); inconclusive!("production session did not reach Armed publication before target-change proof", json!({})); } session.invalidate_target_for_test(); target_changed = true; false
    } else if args.scenario == Scenario::SupervisorLeaseExpiry {
        if !wait_for_startup_armed(&session) { let _ = session.quit(); let _ = session.join(Duration::from_secs(5)); inconclusive!("production session did not reach Armed publication before supervisor-lease proof", json!({})); }
        // This native case isolates the session lease/watchdog. It seeds a
        // session-level progress point directly; the desktop monitor runtime
        // is exercised by the tauri-test regression instead.
        session.publish_supervisor_progress().expect("seed session supervisor progress");
        independent_helper_probe = match generation_stress::IndependentHelperLivenessProbe::start() {
            Ok(probe) => Some(probe),
            Err(error) => {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                inconclusive!(&format!("could not start independent helper liveness probe: {error}"), snapshot_json(&session.snapshot()));
            }
        };
        false
    } else if args.scenario == Scenario::LeaseAgeWatchdogDelayed {
        let hook = acceptance_hook.as_deref().expect("delayed-watchdog acceptance hook");
        match lifecycle_lease_qualification::begin_delayed_watchdog_case(&session, hook) {
            Ok((helper_probe, helper_observed_watchdog_hold)) => {
                independent_helper_probe = Some(helper_probe);
                watchdog_was_held = helper_observed_watchdog_hold;
            }
            Err(error) => {
                let _ = session.quit();
                let _ = session.join(Duration::from_secs(5));
                inconclusive!(&error, snapshot_json(&session.snapshot()));
            }
        }
        false
    } else if args.scenario == Scenario::StopCleanup {
        if !wait_for_startup_armed(&session) { let _ = session.quit(); let _ = session.join(Duration::from_secs(5)); inconclusive!("production session did not reach Armed publication before stop proof", json!({})); }; let first_down = expected_physical_keys(plan.profile.as_ref(), &[0]); if let Some(code) = finish_preterminal(&args, &session, wait_for_sink_events(&args.sink_events, historical_sink().0, &historical_sink().1, &first_down, &[])) { return code; } first_physical_commit_observed = true; stop_requested_qpc_ticks = sky_dispatch_win32::clock::qpc_now_ticks_checked().ok().map(|ticks| ticks.as_u64()); if let Err(error) = session.quit() { inconclusive!(&error, json!({})); }; stop_requested = true; false
    } else if args.scenario == Scenario::SkipCleanup {
        if !wait_for_startup_armed(&session) { let _ = session.quit(); let _ = session.join(Duration::from_secs(5)); inconclusive!("production session did not reach Armed publication before skip proof", json!({})); }; let first_down = expected_physical_keys(plan.profile.as_ref(), &[0]); if let Some(code) = finish_preterminal(&args, &session, wait_for_sink_events(&args.sink_events, historical_sink().0, &historical_sink().1, &first_down, &[])) { return code; } first_physical_commit_observed = true; if let Err(error) = session.skip() { inconclusive!(&error, json!({})); }; skip_requested = true; false
    } else {
        false
    };
    let join_timeout_seconds = args.sample_seconds.map_or_else(
        || {
            if args.scenario == Scenario::ShortUpGapStress {
                60
            } else {
                10
            }
        },
        |seconds| u64::from(seconds).saturating_add(15),
    );
    let joined = session
        .join(Duration::from_secs(join_timeout_seconds))
        .unwrap_or(false);
    let worker_joined_qpc_ticks = joined
        .then(|| sky_dispatch_win32::clock::qpc_now_ticks_checked().ok())
        .flatten()
        .map(|ticks| ticks.as_u64());
    let lifecycle_evidence = session.native_acceptance_lifecycle_evidence();
    #[cfg(feature = "qpc-read-counting")]
    let qpc_read_count = Some(qpc_read_count());
    #[cfg(not(feature = "qpc-read-counting"))]
    let qpc_read_count: Option<u64> = None;
    let independent_helper_liveness_ticks = independent_helper_probe
        .map(generation_stress::IndependentHelperLivenessProbe::stop_and_read)
        .unwrap_or(0);
    owner_identity::clear_test_override(args.scenario);
    let snapshot = session.snapshot();
    if !joined {
        if minimal.is_some() {
            let _ = session.quit();
            let _ = session.join(Duration::from_secs(5));
        }
        inconclusive!("production session did not join within the bounded timeout", snapshot_json(&session.snapshot()));
    }
    let (timing_telemetry, timing_telemetry_available, timing_telemetry_unavailable_reason) = match session
        .take_telemetry_json()
        .and_then(|output| serde_json::from_str(&output).map_err(|error| error.to_string()))
    {
        Ok(output) => (output, true, None),
        Err(error)
            if args.scenario == Scenario::PreflightUserHeld && !snapshot.startup_ready =>
        {
            (
                Value::Null,
                false,
                Some(format!(
                    "worker timing telemetry was not published after startup preflight rejection ({error})"
                )),
            )
        }
        Err(error) => inconclusive!(&format!("native timing telemetry unavailable: {error}"), snapshot_json(&snapshot)),
    };
    let sink_drain_mode = DrainMode::ExpectedEvents { allow_unpaired_cleanup_ups: plan.allow_unpaired_cleanup_ups };
    let (sink_events, sink_drain_failure) = if let Some(receiver) = &minimal {
        let Some(joined_at) = worker_joined_qpc_ticks else { inconclusive!("missing worker join QPC", snapshot_json(&snapshot)); };
        if snapshot.outcome.as_deref() != Some("finished") || snapshot.final_release_obligation_mask != 0
            || snapshot.terminal_error.is_some() || snapshot.failed_release_count != 0
            || snapshot.active_count != 0 || snapshot.possibly_active_count != 0
            || snapshot.sendinput_partial_events != 0 || snapshot.sendinput_zero_progress_failures != 0
            || snapshot.release_outcome.as_ref().is_none_or(|release| !release.released_successfully
                || release.stuck_mask != 0 || release.verification_inconclusive || release.transport_anomaly) {
            inconclusive!("minimal receiver requires clean natural worker completion before signaling", snapshot_json(&snapshot));
        }
        match receiver.finish(joined_at, sink_expected_down.len() + sink_expected_up.len()) {
            Ok(events) => (events, None),
            Err(error) => inconclusive!(&error, snapshot_json(&snapshot)),
        }
    } else { match drain_event_window(
        &args.sink_events,
        historical_sink().0,
        &historical_sink().1,
        RECEIVE_ONLY_ROLE,
        sink_drain_mode,
        &sink_expected_down,
        &sink_expected_up,
    ) {
        DrainResult::Pass(events) => (events, None),
        DrainResult::Fail(reason, events) => (events, Some(reason)),
        DrainResult::Inconclusive(error) => inconclusive!(&error, snapshot_json(&snapshot)),
    }};
    let (probe_events, probe_drain_failure) = match (probe_cursor, args.focus_probe_events.as_deref(), final_probe.as_ref()) {
        (Some(cursor), Some(path), Some(probe)) => match drain_event_window(
            path,
            cursor,
            probe,
            PROBE_ROLE,
            DrainMode::ZeroEventSafety,
            &[],
            &[],
        ) {
            DrainResult::Pass(events) => (events, None),
            DrainResult::Fail(reason, events) => (events, Some(reason)),
            DrainResult::Inconclusive(error) => inconclusive!(&error, snapshot_json(&snapshot)),
        },
        (None, None, None) => (Vec::new(), None),
        _ => inconclusive!("focus probe evidence paths are incomplete", snapshot_json(&snapshot)),
    };
    // This diagnostic intentionally marks post-join telemetry/log settling;
    // it is separate from the worker-recorded physical release boundary.
    let post_join_report_and_receiveonly_validation_completed_qpc_ticks =
        sky_dispatch_win32::clock::qpc_now_ticks_checked()
            .ok()
            .map(|ticks| ticks.as_u64());
    let release_sample_gate_proof_complete = args.scenario == Scenario::StopCleanup
        && stop_requested_qpc_ticks.is_some()
        && lifecycle_evidence.worker_release_verified_qpc_ticks.is_some()
        && joined
        && worker_joined_qpc_ticks.is_some_and(|joined_ticks| {
            lifecycle_evidence
                .worker_release_verified_qpc_ticks
                .is_some_and(|release_ticks| joined_ticks >= release_ticks)
        })
        && snapshot.final_release_obligation_mask == 0
        && sink_drain_failure.is_none()
        && sink_events.iter().any(|event| event.kind == "key_release");
    let down_sender_attempt_count = acceptance_hook
        .as_deref()
        .map(|hook| hook.down_sender_attempt_count());
    let resume_down_sender_pre_call_qpc_ticks = resumed_down_identity
        .and_then(|(expected_source_index, expected_down_mask)| {
            active_cleanup_resumed_down_sender_qpc_ticks(
                &timing_telemetry,
                expected_source_index,
                expected_down_mask,
            )
        });
    let observed_telemetry_mixed_packet_count = count_telemetry_mixed_packets(&timing_telemetry);
    let mut details = snapshot_json(&snapshot);
    if let Some((cursor, sink)) = &legacy_window {
        attach_sink_window_provenance(&mut details, sink, *cursor, &sink_events, sink_expected_down.len() + sink_expected_up.len(), args.scenario);
    } else if let Some(receiver) = &minimal {
        details["minimal_receiver_ready"] = receiver.ready.clone();
        details["sink_event_count"] = json!(sink_events.len());
        details["expected_sink_event_count"] = json!(sink_expected_down.len() + sink_expected_up.len());
        details["observed_sink_event_count"] = json!(sink_events.len());
    }
    if let Value::Object(object) = &mut details {
        object.insert("timing_observer_for_qualification".to_string(), json!(args.timing_observer_for_qualification));
        object.insert("qpc_read_count_available".to_string(), json!(qpc_read_count.is_some()));
        object.insert("qpc_read_count".to_string(), json!(qpc_read_count));
        let mut lifecycle = evidence_report::lifecycle_identity(&args, lifecycle_qpc_frequency_hz,
            lifecycle_evidence.playback_armed_qpc_ticks, worker_joined_qpc_ticks);
        lifecycle.extend(json!({
            "qpc_clock_source": "Windows QueryPerformanceCounter",
            "playback_admission_event": "system_power_ready_to_armed_publication",
            "acceptance_pre_arm_qpc_ticks_diagnostic": acceptance_pre_arm_qpc_ticks,
            "stop_requested_qpc_ticks": stop_requested_qpc_ticks,
            "worker_release_verified_qpc_ticks": lifecycle_evidence.worker_release_verified_qpc_ticks,
            "post_join_report_and_receiveonly_validation_completed_qpc_ticks": post_join_report_and_receiveonly_validation_completed_qpc_ticks,
            "release_sample_gate_proof_complete": release_sample_gate_proof_complete,
            "raw_up_syscall_count": lifecycle_evidence.raw_up_syscall_count,
            "raw_up_syscall_count_source": "sum of worker TerminalSendAttemptEvidence.raw_calls",
        }).as_object().expect("lifecycle diagnostics object").clone());
        object.insert("lifecycle_measurement".into(), Value::Object(lifecycle));
        object.insert("native_timing_telemetry".to_string(), timing_telemetry);
        object.insert("native_timing_telemetry_available".to_string(), json!(timing_telemetry_available));
        object.insert("native_timing_telemetry_unavailable_reason".to_string(), json!(timing_telemetry_unavailable_reason));
        if args.scenario == Scenario::SupervisorLeaseExpiry {
            object.insert("supervisor_progress".to_string(), json!({"source":"direct_native_session_seed","desktop_monitor_exercised":false}));
        }
        lifecycle_lease_qualification::attach_case_details(
            object,
            lifecycle_lease_qualification::CaseDetails {
                scenario: args.scenario,
                watchdog_was_held,
                hook: acceptance_hook.as_deref(),
                terminal_outcome: snapshot.outcome.as_deref(),
                final_gate_lease_expirations: snapshot.final_gate_lease_expirations,
                terminal_error: snapshot.terminal_error.as_deref(),
                terminal_trigger_reason: snapshot.terminal_trigger_reason.as_deref(),
                helper_liveness_ticks: independent_helper_liveness_ticks,
            },
        );
        object.insert(
            "focus_probe_event_count".to_string(),
            json!(probe_events.len()),
        );
        object.insert(
            "focus_gate_observed".to_string(),
            json!(focus_gate_observed),
        );
        object.insert(
            "background_resume_request".to_string(),
            background_resume_request_evidence(
                if args.scenario == Scenario::FocusLossBackgroundResume {
                    args.focus_probe_hwnd
                } else {
                    None
                },
                background_resume_request_foreground_hwnd,
                resume_requested,
                resume_requested_qpc_ticks,
                resume_call_completed_qpc_ticks,
                resume_worker_commit_qpc_ticks,
            ),
        );
        object.insert("sink_drain_deadline_ms".to_string(), json!(DRAIN_DEADLINE_MS));
        object.insert("sink_drain_quiet_ms".to_string(), json!(DRAIN_QUIET_MS));
        object.insert("probe_zero_event_full_deadline".to_string(), json!(args.scenario.needs_focus_probe()));
        object.insert("independent_helper_liveness_ticks".to_string(), json!(independent_helper_liveness_ticks));
        object.insert("authored_timestamp_group_targets".to_string(), json!(authored_timestamp_group_targets));
        object.insert("authored_timestamp_group_count".to_string(), json!(authored_timestamp_group_count));
        object.insert("down_generation_count".to_string(), json!(down_generation_count));
        object.insert("scenario_hold_us".to_string(), json!(scenario_hold_us));
        object.insert("scenario_uses_isolated_long_hold".to_string(), json!(scenario_uses_isolated_long_hold));
        object.insert("workload_definition_identity".to_string(), json!(workload_definition_identity));
        evidence_report::attach_pilot_geometry(object, &args);
        object.insert("observed_telemetry_mixed_packet_count".to_string(), json!(observed_telemetry_mixed_packet_count));
        object.insert("physical_packet_attempt_count".to_string(), json!(snapshot.precision_packet_attempts));
        object.insert("expected_down_key_count".to_string(), json!(sink_expected_down.len())); object.insert("expected_up_key_count".to_string(), json!(sink_expected_up.len())); object.insert("control_actions".to_string(), json!({"first_physical_commit_observed": first_physical_commit_observed, "pause_observed": pause_observed, "pause_cleanup_verified": pause_cleanup_verified, "pause_cleanup_obligation_mask": pause_cleanup_obligation_mask, "pause_requested_qpc_ticks": pause_requested_qpc_ticks, "pause_cleanup_verified_qpc_ticks": pause_cleanup_verified_qpc_ticks, "resume_requested_qpc_ticks": resume_requested_qpc_ticks, "resume_call_completed_qpc_ticks": resume_call_completed_qpc_ticks, "resume_worker_commit_qpc_ticks": resume_worker_commit_qpc_ticks, "resume_worker_commit_elapsed_ticks": resume_worker_commit_elapsed_ticks, "resume_down_sender_pre_call_qpc_ticks": resume_down_sender_pre_call_qpc_ticks, "background_resume_request_foreground_hwnd": background_resume_request_foreground_hwnd, "resume_requested": resume_requested, "system_suspend_terminal_observed": system_suspend_terminal_observed, "owner_process_terminated_at_first_down_checkpoint": owner_process_terminated_at_first_down_checkpoint, "target_changed": target_changed, "stop_requested": stop_requested, "skip_requested": skip_requested}));
        object.insert("expected_authored_up_slots".to_string(), json!(plan.expected_authored_up_slots)); object.insert("expected_safety_up_slots".to_string(), json!(plan.expected_safety_up_slots)); object.insert("ambiguous_packet_outcome_injection_requested".to_string(), json!(args.scenario == Scenario::AmbiguousPacket)); object.insert("preflight_user_held_injection_requested".to_string(), json!(args.scenario == Scenario::PreflightUserHeld));
        if args.scenario == Scenario::SuspendResume {
            object.insert("system_suspend_fixture".to_string(), json!({"injection_method": "NativeDispatchSession::notify_system_power(true)", "physical_os_suspend_performed": false, "resume_notified": false, "physical_session_terminal": system_suspend_terminal_observed}));
        }
        modifier_guard::attach_query_evidence(object, args.scenario, modifier_query_count.load(Ordering::SeqCst));
        owner_binding.insert_report_fields(args.scenario, object, down_sender_attempt_count);
        let power = session.system_power_snapshot();
        object.insert("system_power".to_string(), json!({"suspended": power.suspended, "down_blocked": power.down_blocked, "suspend_notifications": power.suspend_notifications, "resume_notifications": power.resume_notifications, "duplicate_notifications": power.duplicate_notifications}));
        if let Some(hook) = acceptance_hook.as_ref() {
            let (count, pre_qpc, post_qpc, clock_error) = hook.hol_stall_evidence();
            object.extend([("hol_stall_count".into(), json!(count)), ("hol_last_stall_pre_qpc".into(), json!(pre_qpc)), ("hol_last_stall_post_qpc".into(), json!(post_qpc)), ("hol_clock_error".into(), json!(clock_error)), ("hol_stall_cycles".into(), json!(hook.hol_stall_cycle_records()))]);
            if clock_error {
                return write_report(&args, Verdict::Inconclusive, "HOL stall encountered QPC clock error", details);
            }
        }
    }
    if args.scenario == Scenario::PreflightUserHeld {
        let (verdict, reason) = preflight_user_held_result(&snapshot, &sink_events);
        return write_report(&args, verdict, reason, details);
    }
    let Some(outcome) = snapshot.release_outcome.as_ref() else { inconclusive!("missing cleanup/release evidence", details); };
    if !cleanup_evidence_clean(args.scenario == Scenario::CleanupFullRelease, outcome.attempted_mask, outcome.attempts, outcome.released_successfully, outcome.stuck_mask, outcome.verification_inconclusive, outcome.transport_anomaly) && !target_change_cleanup_exception(&snapshot) && !supervisor_expiry_cleanup_exception(&snapshot) {
        return write_report(
            &args,
            Verdict::Fail,
            "cleanup/release evidence is not clean",
            details,
        );
    }
    let expected_target_preflight_failure = args.scenario == Scenario::TargetHwndChange && target_change_preflight_error(&snapshot);
    let target_cleanup_exception = target_change_cleanup_exception(&snapshot);
    let expected_supervisor_expiry = args.scenario == Scenario::SupervisorLeaseExpiry && supervisor_expiry_cleanup_exception(&snapshot); let expected_ambiguous_cleanup = args.scenario == Scenario::AmbiguousPacket && ambiguous_packet_cleanup_qualified(&snapshot, 0b11);
    let expected_delayed_watchdog_expiry = lifecycle_lease_qualification::expected_delayed_watchdog_expiry(
        args.scenario,
        snapshot.terminal_trigger_reason.as_deref(),
        snapshot.terminal_error.as_deref(),
        snapshot.final_gate_lease_expirations,
    ) && snapshot.outcome.as_deref() == Some("error")
        && snapshot.secondary_errors.is_empty();
    if snapshot.active_count != 0 || snapshot.possibly_active_count != 0 || snapshot.final_release_obligation_mask != 0 || (snapshot.failed_release_count != 0 && !target_cleanup_exception && !expected_supervisor_expiry) || (snapshot.sendinput_partial_events != 0 && !expected_ambiguous_cleanup) || snapshot.sendinput_zero_progress_failures != 0 || (snapshot.terminal_error.is_some() && !expected_target_preflight_failure && !expected_supervisor_expiry && !expected_delayed_watchdog_expiry && !expected_ambiguous_cleanup && !modifier_guard::requires_test_query_seam(args.scenario) && !owner_identity::failure_matches(args.scenario, snapshot.terminal_error.as_deref(), owner_binding.process_termination_verified()))
    {
        return write_report(
            &args,
            Verdict::Fail,
            "native session evidence contains a transport or residue anomaly",
            details,
        );
    }
    if let Some(error) = sink_drain_failure {
        return write_report(&args, Verdict::Fail, &error, details);
    }
    if let Some(error) = probe_drain_failure {
        return write_report(&args, Verdict::Fail, &error, details);
    }
    if args.scenario == Scenario::TargetHwndChange && (!target_changed || !target_change_cleanup_exception(&snapshot) || !sink_events.is_empty()) { return write_report(&args, Verdict::Fail, "target HWND transition did not fail closed before gameplay delivery with zero transport events", details); }
    if let Some((verdict, reason)) = owner_identity::failure_result(args.scenario, snapshot.terminal_error.as_deref(), sink_events.is_empty(), snapshot.final_release_obligation_mask, owner_binding.process_termination_verified(), down_sender_attempt_count) { return write_report(&args, verdict, reason, details); }
    if args.scenario == Scenario::StopCleanup && (!first_physical_commit_observed || snapshot.outcome.as_deref() != Some("quit") || sink_events.is_empty() || (outcome.attempted_mask & 1) == 0 || outcome.attempts == 0) { return write_report(&args, Verdict::Fail, "explicit stop did not clean up an active physical key", details); }
    if args.scenario == Scenario::SkipCleanup && (!first_physical_commit_observed || snapshot.outcome.as_deref() != Some("skipped") || sink_events.is_empty() || (outcome.attempted_mask & 1) == 0 || outcome.attempts == 0) { return write_report(&args, Verdict::Fail, "explicit skip did not clean up an active physical key", details); }
    if args.scenario == Scenario::PauseResume && (!first_physical_commit_observed || !pause_observed || !resume_requested) { return write_report(&args, Verdict::Fail, "pause/resume control evidence is incomplete", details); }
    if args.scenario == Scenario::PauseResumeActiveCleanup
        && (!first_physical_commit_observed
            || !pause_observed
            || !pause_cleanup_verified
            || !resume_requested
            || !matches!(pause_cleanup_obligation_mask, Some(mask) if mask & 1 != 0)
            || resume_worker_commit_elapsed_ticks.is_none()
            || !active_cleanup_resume_evidence_is_ordered(
                pause_requested_qpc_ticks,
                pause_cleanup_verified_qpc_ticks,
                resume_requested_qpc_ticks,
                resume_call_completed_qpc_ticks,
                resume_worker_commit_qpc_ticks,
                resume_down_sender_pre_call_qpc_ticks,
            ))
    {
        return write_report(
            &args,
            Verdict::Fail,
            "active-key pause/resume evidence is missing verified active-key cleanup or worker-committed Resume ordering",
            details,
        );
    }
    if args.scenario == Scenario::PauseResumeActiveCleanup {
        let key = expected_physical_keys(plan.profile.as_ref(), &[0])[0];
        let expected = [
            ("key_press", key),
            ("key_release", key),
            ("key_press", key),
            ("key_release", key),
        ];
        if let Err(error) = reconcile_event_sequence(&sink_events, &expected) {
            return write_report(&args, Verdict::Fail, &error, details);
        }
    }
    if args.scenario == Scenario::SuspendResume {
        let power = session.system_power_snapshot();
        if !first_physical_commit_observed
            || !system_suspend_terminal_observed
            || resume_requested
            || (outcome.attempted_mask & 1) == 0
            || outcome.attempts == 0
            || power.suspend_notifications == 0
            || power.resume_notifications != 0
            || !power.suspended
            || !power.down_blocked
            || snapshot.outcome.as_deref() != Some("system_suspend")
            || snapshot.timeline_rebase_count != 0
        {
            return write_report(&args, Verdict::Fail, "suspend/resume control evidence is incomplete", details);
        }
        let first = sink_expected_down[0];
        let expected = [("key_press", first), ("key_release", first)];
        if let Err(error) = reconcile_event_sequence(&sink_events, &expected) { return write_report(&args, Verdict::Fail, &error, details); }
    }
    if args.scenario == Scenario::LeaseAgeWatchdogDelayed {
        let hook = acceptance_hook.as_deref().expect("delayed-watchdog acceptance hook");
        return lifecycle_lease_qualification::finish_delayed_watchdog_case(
            &args,
            hook,
            lifecycle_lease_qualification::DelayedWatchdogOracle {
                watchdog_was_held,
                down_sender_attempt_count: hook.down_sender_attempt_count(),
                final_gate_lease_expirations: snapshot.final_gate_lease_expirations,
                terminal_outcome: snapshot.outcome.as_deref(),
                terminal_error: snapshot.terminal_error.as_deref(),
                terminal_trigger_reason: snapshot.terminal_trigger_reason.as_deref(),
                final_release_obligation_mask: snapshot.final_release_obligation_mask,
                sink_events_empty: sink_events.is_empty(),
                helper_liveness_ticks: independent_helper_liveness_ticks,
                details,
            },
        );
    }
    if args.scenario == Scenario::SupervisorLeaseExpiry {
        if !expected_supervisor_expiry
            || snapshot.wait_interrupted_count == 0
            || snapshot.timeline_rebase_count != 0
            || !sink_events.is_empty()
            || independent_helper_liveness_ticks == 0
        {
            return write_report(&args, Verdict::Fail, "session supervisor lease did not fail closed after session progress stopped while the unrelated helper remained alive", details);
        }
        return write_report(&args, Verdict::Pass, "session watchdog expired after session progress stopped while the unrelated helper remained alive", details);
    }
    if args.scenario == Scenario::RapidRetrigger { let key = expected_physical_keys(plan.profile.as_ref(), &[0])[0]; let expected = [("key_press", key), ("key_release", key), ("key_press", key), ("key_release", key), ("key_press", key), ("key_release", key)]; if let Err(error) = reconcile_event_sequence(&sink_events, &expected) { return write_report(&args, Verdict::Fail, &error, details); } }
    if args.scenario == Scenario::MixedUpDown {
        let observation = match reconcile_mixed_up_down_events(&sink_events, &expected_down, &expected_up) {
            Ok(observation) => observation,
            Err(error) => return write_report(&args, Verdict::Fail, &error, details),
        };
        if let Value::Object(object) = &mut details {
            object.insert("observed_mixed_order_cycles".to_string(), json!(observation.mixed_order_cycles));
            object.insert("observed_split_order_cycles".to_string(), json!(observation.split_order_cycles));
        }
    }
    if args.scenario == Scenario::AmbiguousPacket {
        if snapshot.sendinput_partial_events == 0 {
            return write_report(
                &args,
                Verdict::Inconclusive,
                "ambiguous packet injection mask 0b11 was never reached (no mixed packet occurred under timely split dispatch)",
                details,
            );
        }
        if !expected_ambiguous_cleanup
            || !ambiguous_packet_event_sequence_matches(
                &sink_events,
                expected_physical_keys(plan.profile.as_ref(), &[0])[0],
                expected_physical_keys(plan.profile.as_ref(), &[1])[0],
            )
        {
            return write_report(
                &args,
                Verdict::Fail,
                "ambiguous packet did not reconcile to its exact bounded cleanup mask and event sequence",
                details,
            );
        }
    }
    if args.scenario.needs_focus_probe() {
        let sink_events_clean = reconcile_events(&sink_events, &sink_expected_down, &sink_expected_up, plan.allow_unpaired_cleanup_ups).is_ok();
        if !focus_evidence_clean(focus_gate_observed, snapshot.final_gate_focus_losses, snapshot.final_gate_target_changes, sink_events_clean, probe_events.is_empty()) {
            return write_report(
                &args,
                Verdict::Fail,
                "authoritative focus-gate evidence was not clean",
                details,
            );
        }
    } else if let Err(error) = reconcile_events(
        &sink_events,
        &sink_expected_down,
        &sink_expected_up,
        plan.allow_unpaired_cleanup_ups,
    ) {
        return write_report(&args, Verdict::Fail, &error, details);
    }
    let mut modifier_terminal_details = Some(details);
    if let Some(code) = modifier_guard::terminal_result(&args, &mut modifier_terminal_details, args.scenario, snapshot.terminal_error.as_deref(), modifier_query_count.load(Ordering::SeqCst), &sink_events, plan.profile.as_ref(), outcome.attempted_mask as u64, outcome.attempts as u64) {
        return code;
    }
    let details = modifier_terminal_details.expect("non-modifier scenario report evidence is available");
    let (generation_verdict, generation_reason) = healthy_generation_qualification(
        args.scenario,
        snapshot.generation_accounting,
    );
    if generation_verdict != Verdict::Pass {
        return write_report(&args, generation_verdict, generation_reason, details);
    }
    let (visibility_verdict, visibility_reason) = production_visibility_qualification(
        args.scenario,
        snapshot.production_hold_pair_samples,
        snapshot.production_hold_floor_violation_count,
    );
    if visibility_verdict != Verdict::Pass { return write_report(&args, visibility_verdict, visibility_reason, details); }
    write_report(
        &args,
        Verdict::Pass,
        "controlled production-path evidence is clean",
        details,
    )
}
#[cfg(not(windows))]
fn run_windows(args: RunArgs) -> i32 {
    write_report(
        &args,
        Verdict::Inconclusive,
        "Windows-only qualification harness",
        json!({"physical_run": false}),
    )
}
#[cfg(test)]
#[path = "suspend_terminal_tests.rs"]
mod suspend_terminal_tests;
#[cfg(test)]
#[path = "rt_native_acceptance_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "observer_protocol_tests.rs"]
mod observer_protocol_tests;
}

fn main() {
    acceptance::main();
}
