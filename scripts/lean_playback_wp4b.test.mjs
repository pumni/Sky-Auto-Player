import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { wp1Fixture } from './analyze_chord_reception.test.mjs';
import {
  analyzeCase,
  rawEvidenceHashes,
  validateAttempt,
  validateBackgroundResumeEvidence,
  validateCompletionReceipt,
  validateInvocationBinding,
  validateMinimalAdmissionEvidence,
  validateMatrix,
  validateOwnerProcessTerminationEvidence,
  validateOperatorFocusEvidence,
  validateOperatorFocusContract,
  validatePlanAndArtifacts,
  validateReceiverAdmission,
  validateCompletedRow,
} from './report_lean_playback_wp4b.mjs';

const fixturePath = path.join(path.dirname(fileURLToPath(import.meta.url)), 'fixtures', 'lean-native-playback-wp4b-v1.json');
const fixture = JSON.parse(fs.readFileSync(fixturePath, 'utf8'));
const rows = [
  ...fixture.native_lifecycle_scenarios.map((row) => ({
    row_id: row.row_id, row_kind: 'lifecycle-safety', receiver: 'WinForms',
  })),
  ...fixture.timing_workload.rows.map((row) => ({
    row_id: row.row_id, row_kind: 'timing-characterization', receiver: 'lean-receive-only-v1', width: row.width,
  })),
];

function writeJson(file, value) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`, 'utf8');
}

function writeJsonLines(file, values) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, `${values.map((value) => JSON.stringify(value)).join('\n')}\n`, 'utf8');
}

function syntheticWinFormsEvidence(directory, row, producer, plan, manifest) {
  const { run_id: runId, pid, hwnd, start_filetime: startFiletime, event_log_id: eventLogId } = producer;
  const isTermination = row.scenario === 'owner-process-termination';
  const isFocusReturn = row.scenario === 'focus-return-no-resume';
  const isBackgroundResume = row.scenario === 'focus-loss-background-resume';
  const isUserHeld = row.scenario === 'preflight-user-held';
  const isAmbiguous = row.scenario === 'ambiguous-packet';
  const count = producer.expected_count;
  const ready = {
    schema_version: 3, event_schema_version: 3, role: 'ReceiveOnly', run_id: runId,
    sink_kind: 'SkyAutoPlayer.NativeAcceptanceSink', target_class: 'project-owned-non-game-receive-only',
    target_name: 'Sky Auto Player — Native Acceptance Sink', title: 'Sky Auto Player — Native Acceptance Sink',
    game_target: false, process: 'native_acceptance_sink.ps1',
    input_policy: 'receives_only; benchmark must use SendInput', pid, hwnd,
    process_start_time_filetime: 0, event_log_id: eventLogId,
    observer_mode: 'SchedulerQueuedV3Compat3', observer_version: 'scheduler-receiveonly-queue-v3-compat3',
    observer_queue_capacity: 32768,
  };
  const header = {
    schema_version: 3, run_id: runId, role: 'ReceiveOnly', event_log_id: eventLogId,
    sequence: 0, kind: 'stream_start', scan_code: 0, extended: false,
    observer_mode: 'SchedulerQueuedV3Compat3', observer_version: 'scheduler-receiveonly-queue-v3-compat3',
    target_hwnd: hwnd, target_pid: pid, foreground_hwnd: hwnd, foreground_pid: pid,
  };
  const events = [header];
  for (let sequence = 1; sequence <= count; sequence++) {
    events.push({ ...header, sequence, kind: sequence % 2 === 1 ? 'key_press' : 'key_release',
      scan_code: 0x15, message: sequence % 2 === 1 ? 0x0100 : 0x0101, virtual_key: 0x59 });
  }
  const details = {
    outcome: isTermination ? 'error' : 'finished',
    terminal_error: isTermination ? 'dispatch gate rejected before SendInput: source_action=0: prepared_down_owner_process_terminated' : null,
    terminal_trigger_reason: isTermination ? 'owner_authority_invalidated_during_preparation' : null,
    active_count: 0, possibly_active_count: 0, failed_release_count: 0,
    final_release_obligation_mask: 0, sendinput_partial_events: isAmbiguous ? 1 : 0,
    sendinput_zero_progress_failures: 0, release_attempts_total: 0,
    release_outcome: { attempted_mask: 0, transport_anomaly: false, released_successfully: true,
      stuck_mask: 0, verification_inconclusive: false, attempts: 0 },
    timing_observer_for_qualification: false, sink_event_log_id: eventLogId,
    sink_cursor_sequence_before_arm: 0, sink_cursor_offset_before_arm: 0,
    expected_sink_event_count: count, observed_sink_event_count: count, sink_event_count: count,
    first_authorized_sequence: count ? 1 : null, last_authorized_sequence: count ? count : null,
    owner_identity_failure_case: isTermination,
    down_sender_attempt_count: isTermination ? 0 : null,
    control_actions: {
      pause_observed: isFocusReturn || isBackgroundResume,
      resume_requested: isBackgroundResume,
      stop_requested: isFocusReturn,
      owner_process_terminated_at_first_down_checkpoint: isTermination,
    },
  };
  if (isUserHeld) details.preflight_user_held_injection_requested = true;
  if (isAmbiguous) details.ambiguous_packet_outcome_injection_requested = true;
  if (isFocusReturn || isBackgroundResume) details.focus_gate_observed = true;
  if (isBackgroundResume) {
    const probeHwnd = producer.focus_probe.hwnd;
    details.background_resume_request = { expected_probe_hwnd: probeHwnd, observed_foreground_hwnd: probeHwnd,
      resume_requested: true, request_qpc_ticks: 1000, call_completed_qpc_ticks: 1001, worker_commit_qpc_ticks: 1010 };
    Object.assign(details.control_actions, {
      resume_requested: true, background_resume_request_foreground_hwnd: probeHwnd,
      resume_requested_qpc_ticks: 1000, resume_call_completed_qpc_ticks: 1001,
      resume_worker_commit_qpc_ticks: 1010,
    });
  }
  if (isTermination) {
    details.owner_process_termination_fixture = {
      method: 'TerminateProcess on the identity-verified ReceiveOnly sink at FirstDownAdmission',
      os_process_terminated: true, owner_pid: pid, owner_hwnd: hwnd,
      owner_process_start_time_filetime: startFiletime,
      owner_process_image_basename: path.basename(plan.build.artifacts.winforms_host_executable_path),
      exit_code: 0x646,
    };
    details.lifecycle_measurement = {
      schema_version: 2, native_session_identity: { run_id: runId, scenario: row.scenario },
      playback_armed_qpc_ticks: 1000, worker_joined_qpc_ticks: 1200,
      worker_release_verified_qpc_ticks: 1100, raw_up_syscall_count: 0,
      raw_up_syscall_count_source: 'sum of worker TerminalSendAttemptEvidence.raw_calls',
    };
  }
  const report = { status: 'PASS', scenario: row.scenario, admission_variant: 'control-a', run_id: runId,
    timing_margin_us: 500, sample_seconds: null, game_fps: 60, reason: 'synthetic regression fixture', details,
    synthetic_test_only: true };
  const summary = {
    schema_version: 1, run_id: runId, role: 'ReceiveOnly', event_log_id: eventLogId,
    target_hwnd: hwnd, target_pid: pid, observer_mode: 'SchedulerQueuedV3Compat3',
    observer_version: 'scheduler-receiveonly-queue-v3-compat3', stream_header_flushed: true,
    events_flushed: true, consumer_stopped: true, queue_drained: true, observer_startup_failures: 0,
    writer_failures: 0, observer_internal_failures: 0, queue_dropped: 0, queue_overflow: false,
    events_seen: count, events_enqueued: count, events_written: count, queue_capacity: 32768,
  };
  writeJson(path.join(directory, 'attempt.json'), producer.attempt);
  fs.mkdirSync(directory, { recursive: true });
  fs.writeFileSync(path.join(directory, 'invocation.json'), `${producer.invocation_json}\n`, 'utf8');
  const readyJson = JSON.stringify(ready, null, 2).replace(
    /"process_start_time_filetime": 0\b/,
    `"process_start_time_filetime": ${startFiletime}`,
  );
  assert.notEqual(readyJson, JSON.stringify(ready, null, 2), 'synthetic WinForms FILETIME marker was not serialized');
  fs.writeFileSync(path.join(directory, 'sink-ready.json'), `${readyJson}\n`, 'utf8');
  writeJsonLines(path.join(directory, 'sink-events.jsonl'), events);
  writeJson(path.join(directory, 'receiver-admission.json'), producer.admission);
  writeJsonLines(path.join(directory, 'rt-native-acceptance.jsonl'), [report]);
  if (!isTermination) writeJson(path.join(directory, 'sink-observer-summary.json'), summary);

  let focusProbeReady = null;
  if (isFocusReturn || isBackgroundResume) {
    focusProbeReady = { schema_version: 3, role: 'InertFocusProbe', game_target: false, run_id: runId,
      pid: producer.focus_probe.pid, hwnd: producer.focus_probe.hwnd,
      process_start_time_filetime: producer.focus_probe.process_start_time_filetime,
      event_log_id: producer.focus_probe.event_log_id };
    writeJson(path.join(directory, 'focus-probe-ready.json'), focusProbeReady);
    writeJsonLines(path.join(directory, 'focus-probe-events.jsonl'), [{ schema_version: 3, run_id: runId,
      role: 'InertFocusProbe', event_log_id: focusProbeReady.event_log_id, sequence: 0, kind: 'stream_start' }]);
  }
  if (isTermination) {
    const fixtureEvidence = {
      schema: 1, contract: 'wp4b-owner-process-termination-evidence-v1', run_id: runId,
      receiver: 'WinForms', expected_exit_code: 0x646, observed_exit_code: 0x646,
      process_exited: true, process_termination_verified: true,
      identity: { pid, hwnd: String(hwnd), process_start_filetime: startFiletime,
        process_image_path: plan.build.artifacts.winforms_host_executable_path,
        process_image_basename: path.basename(plan.build.artifacts.winforms_host_executable_path),
        session_id: plan.machine_context.session_id, event_log_id: eventLogId,
        receiver_sha256: manifest.runner_script_provenance.find((item) => item.source_path === 'scripts/native_acceptance_sink.ps1').sha256 },
      fixture: details.owner_process_termination_fixture,
      receiver_stream: { path: 'sink-events.jsonl', record_count: 1, header_only: true, header,
        events_after_header: 0 },
      observer_summary: { path: 'sink-observer-summary.json', intentionally_absent_after_owner_termination: true },
      native_report: {
        status: report.status, outcome: details.outcome, terminal_error: details.terminal_error,
        terminal_trigger_reason: details.terminal_trigger_reason,
        owner_identity_failure_case: details.owner_identity_failure_case,
        down_sender_attempt_count: details.down_sender_attempt_count,
        owner_process_terminated_at_first_down_checkpoint: true,
        active_count: details.active_count, possibly_active_count: details.possibly_active_count,
        failed_release_count: details.failed_release_count,
        final_release_obligation_mask: details.final_release_obligation_mask,
        sendinput_partial_events: details.sendinput_partial_events,
        sendinput_zero_progress_failures: details.sendinput_zero_progress_failures,
        release_attempts_total: details.release_attempts_total, release_outcome: details.release_outcome,
        lifecycle_measurement: details.lifecycle_measurement, sink_event_log_id: eventLogId,
        sink_cursor_sequence_before_arm: 0, expected_sink_event_count: 0,
        observed_sink_event_count: 0, sink_event_count: 0,
      },
      window_report_match: true, synthetic_test_only: true,
    };
    writeJson(path.join(directory, 'owner-process-termination.json'), fixtureEvidence);
  }
  return { ready, events, report, details, summary, focusProbeReady };
}

test('WP4B finite schedule keeps the integration checkpoint, receiver split, and three counterbalanced blocks', () => {
  assert.equal(validateMatrix(rows, fixture.execution.row_order), true);
  const swapped = [...rows];
  [swapped[22], swapped[23]] = [swapped[23], swapped[22]];
  assert.throws(() => validateMatrix(swapped, fixture.execution.row_order), /approved row order|safety rows/);
  const changedWidth = rows.map((row) => ({ ...row }));
  changedWidth[24].width = 1;
  assert.throws(() => validateMatrix(changedWidth, fixture.execution.row_order), /width order/);
});

test('explicit background Resume requires the exact inert probe foreground and ordered QPC receipts', () => {
  const probeReady = { hwnd: 8429112 };
  const details = {
    focus_gate_observed: true,
    background_resume_request: {
      expected_probe_hwnd: probeReady.hwnd,
      observed_foreground_hwnd: probeReady.hwnd,
      resume_requested: true,
      request_qpc_ticks: 1000,
      call_completed_qpc_ticks: 1001,
      worker_commit_qpc_ticks: 1010,
    },
    control_actions: {
      pause_observed: true,
      resume_requested: true,
      background_resume_request_foreground_hwnd: probeReady.hwnd,
      resume_requested_qpc_ticks: 1000,
      resume_call_completed_qpc_ticks: 1001,
      resume_worker_commit_qpc_ticks: 1010,
    },
  };
  assert.equal(validateBackgroundResumeEvidence(details, probeReady), true);
  assert.throws(() => validateBackgroundResumeEvidence({
    ...details,
    background_resume_request: { ...details.background_resume_request, observed_foreground_hwnd: 7 },
  }, probeReady), /exact probe-foreground/);
  assert.throws(() => validateBackgroundResumeEvidence({
    ...details,
    background_resume_request: { ...details.background_resume_request, worker_commit_qpc_ticks: 999 },
  }, probeReady), /ordered request\/call\/worker-commit/);
  assert.throws(() => validateBackgroundResumeEvidence({
    ...details,
    control_actions: { ...details.control_actions, resume_worker_commit_qpc_ticks: null },
  }, probeReady), /ordered request\/call\/worker-commit/);
});

test('focus instructions record sampled-state limits and reject any other foreground HWND', () => {
  assert.equal(validateOperatorFocusContract({ wp4b: {
    operator_foreground_contract: 'sampled-20ms-exact-sink-probe-third-party-fail-closed-transient-edges-may-be-unobserved',
  } }), true);
  assert.throws(() => validateOperatorFocusContract({ wp4b: { operator_foreground_contract: 'any-foreground' } }), /polling limitations/);
});

test('third-party foreground observations remain structured fail-closed evidence', () => {
  const details = { operator_focus_transition: {
    target_hwnd: 22, allowed_hwnds: [11, 22], unexpected_foreground_hwnd: 33,
    poll_interval_ms: 20, transient_edges_may_be_unobserved: true,
  } };
  assert.equal(validateOperatorFocusEvidence(details, { status: 'INCONCLUSIVE' }), true);
  assert.throws(() => validateOperatorFocusEvidence(details, { status: 'PASS' }), /fail closed as INCONCLUSIVE/);
  assert.throws(() => validateOperatorFocusEvidence({ operator_focus_transition: {
    ...details.operator_focus_transition, allowed_hwnds: [11, 22, 33],
  } }, { status: 'INCONCLUSIVE' }), /exact project-window allowlist/);
});

test('minimal admission binds both live foreground samples, process incarnation, and ENG-US layout', () => {
  const ready = { kind: 'lean-receive-only-v1', schema: 1, run_id: 'c'.repeat(32), pid: 123,
    hwnd: '8429112', process_start_filetime: '133900000000000001', sender_sha256: 'a'.repeat(64),
    receiver_sha256: 'b'.repeat(64), expected_count: 1500, qpc_frequency: '10000000' };
  const manifest = { binary_sha256: 'a'.repeat(64), minimal_receiver_sha256: 'b'.repeat(64),
    minimal_receiver_path: 'C:/evidence/lean-receive-only.exe' };
  const row = { width: 5 };
  const plan = { machine_context: { session_id: 1 } };
  const invocation = { run_id: ready.run_id, hkl: '04090409', ime_state: 'non-composition',
    minimal_live: { pid: ready.pid, hwnd: ready.hwnd,
      process_start_filetime: ready.process_start_filetime, receiver_sha256: ready.receiver_sha256, exit_code: 0 } };
  const identity = { ...ready, receiver: 'Minimal', process_start_filetime: ready.process_start_filetime,
    session_id: 1, window_class: 'Sky Auto Player Minimal ReceiveOnly V1', process_image_path: manifest.minimal_receiver_path };
  const phase = (name) => ({ phase: name, expected_hwnd: Number(ready.hwnd), expected_pid: ready.pid,
    receiver: 'Minimal', run_id: ready.run_id,
    foreground_hwnd: Number(ready.hwnd), owner_pid: ready.pid, window_class: 'Sky Auto Player Minimal ReceiveOnly V1',
    thread_id: 101, hkl: '04090409', expected_hkl: '04090409', ime_state: 'non-composition',
    process_exited: false, session_id: 1, process_start_filetime: identity.process_start_filetime,
    expected_process_start_filetime: identity.process_start_filetime,
    ready_process_start_field: 'process_start_filetime', ready_process_start_field_present: true,
    ready_process_start_filetime: ready.process_start_filetime,
    process_image_path: identity.process_image_path, receiver_sha256: identity.receiver_sha256, failures: [] });
  const admission = { schema: 1, contract: 'wp4b-structured-receiver-admission-v1', receiver: 'Minimal',
    run_id: ready.run_id, ime_state: 'non-composition', identity,
    operator_wait: phase('operator_wait'), before_sender_launch: phase('before_sender_launch') };
  assert.equal(validateMinimalAdmissionEvidence(identity, admission, ready, invocation, row, plan, manifest), true);
  const wrongLayout = structuredClone(admission);
  wrongLayout.before_sender_launch.hkl = '0409040c';
  assert.throws(() => validateMinimalAdmissionEvidence(identity, wrongLayout, ready, invocation, row, plan, manifest), /Minimal admission lacks/);
  const wrongForeground = structuredClone(admission);
  wrongForeground.before_sender_launch.foreground_hwnd++;
  assert.throws(() => validateMinimalAdmissionEvidence(identity, wrongForeground, ready, invocation, row, plan, manifest), /Minimal admission lacks/);
  const wrongImage = { ...identity, process_image_path: 'C:/evidence/other.exe' };
  assert.throws(() => validateMinimalAdmissionEvidence(wrongImage, admission, ready, invocation, row, plan, manifest), /live identity/);
  const wrongReadyField = { ...ready, process_start_time_filetime: ready.process_start_filetime };
  delete wrongReadyField.process_start_filetime;
  assert.throws(() => validateReceiverAdmission(admission, 'Minimal', ready.run_id, wrongReadyField, identity,
    manifest.minimal_receiver_path, ready.process_start_filetime, manifest.minimal_receiver_sha256, plan.machine_context.session_id),
  /receiver-specific process FILETIME field/);
  const wrongPhaseField = structuredClone(admission);
  wrongPhaseField.operator_wait.ready_process_start_field = 'process_start_time_filetime';
  assert.throws(() => validateMinimalAdmissionEvidence(identity, wrongPhaseField, ready, invocation, row, plan, manifest),
    /admission lacks exact foreground/);
});

test('invocation and observed completion receipts reject row, artifact, exit, and timeout substitutions', () => {
  const plan = { execution_contract: 'lean-native-playback-wp4b-execution-v1', source: { revision: 'a'.repeat(40), tree: 'b'.repeat(40) },
    build: { artifacts: { fixture_sha256: 'c'.repeat(64), winforms_sink_script_sha256: '9'.repeat(64) }, wp4b_runner_provenance_sha256: 'd'.repeat(64) }, machine_context_sha256: 'e'.repeat(64) };
  const manifest = { source_revision: plan.source.revision, source_tree_sha: plan.source.tree, binary_sha256: 'f'.repeat(64), minimal_receiver_sha256: '8'.repeat(64) };
  const row = { row_id: 'safety-canonical-single', receiver: 'WinForms' };
  const invocation = { wp4b: { contract: plan.execution_contract, row_id: row.row_id, row_index: 0, receiver: row.receiver,
    plan_sha256: '1'.repeat(64), manifest_sha256: '2'.repeat(64), fixture_sha256: 'c'.repeat(64),
    runner_provenance_sha256: 'd'.repeat(64), machine_context_sha256: 'e'.repeat(64),
    operator_foreground_only: true, foreground_activation_policy: 'operator-only-fail-closed' },
    run_id: '3'.repeat(32), qualification_profile: 'PlaybackCoreLifecycleV4', owner_approved_receive_only_run: true,
    plan_sha256: '1'.repeat(64), manifest_sha256: '2'.repeat(64),
    row_id: row.row_id, receiver: 'WinForms', receiver_sha256: plan.build.artifacts.winforms_sink_script_sha256,
    hkl: '04090409', ime_state: 'non-composition', operator_foreground_only: true,
    foreground_activation_policy: 'operator-only-fail-closed', receiver_admission_path: 'receiver-admission.json',
    status: 'PASS', exit_code: 0, source_revision: plan.source.revision, source_tree_sha: plan.source.tree,
    harness_source_revision: plan.source.revision, harness_source_tree_sha: plan.source.tree,
    harness_source_role: 'Candidate', harness_binary_sha256: manifest.binary_sha256, source_tree_clean: true, cpu_contention: false };
  assert.equal(validateInvocationBinding(invocation, row, 0, plan, manifest, invocation.wp4b.plan_sha256,
    invocation.wp4b.manifest_sha256, invocation.run_id), true);
  assert.throws(() => validateInvocationBinding({ ...invocation, wp4b: { ...invocation.wp4b, row_id: 'other' } }, row, 0,
    plan, manifest, invocation.wp4b.plan_sha256, invocation.wp4b.manifest_sha256, invocation.run_id), /row or exact artifact/);

  const attempt = { row_id: row.row_id, run_id: invocation.run_id, plan_sha256: invocation.wp4b.plan_sha256,
    manifest_sha256: invocation.wp4b.manifest_sha256, case_process_id: 4321, case_process_start_filetime: '133900000000000001' };
  const result = { row_id: row.row_id, run_id: invocation.run_id, analysis_sha256: 'a'.repeat(64) };
  const receipt = { schema: 1, contract: 'wp4b-observed-case-exit-v1', row_id: row.row_id, run_id: invocation.run_id,
    plan_sha256: attempt.plan_sha256, manifest_sha256: attempt.manifest_sha256, case_process_id: attempt.case_process_id,
    case_process_start_filetime: attempt.case_process_start_filetime, wrapper_timeout: false, wrapper_timeout_ms: 900000,
    case_exit_code: 0, observer_started_utc: '2026-11-30T00:00:00.000Z', observed_exit_utc: '2026-11-30T00:00:01.000Z',
    analysis_sha256: result.analysis_sha256 };
  assert.equal(validateCompletionReceipt(receipt, attempt, result, attempt.plan_sha256, attempt.manifest_sha256), true);
  assert.throws(() => validateCompletionReceipt({ ...receipt, case_exit_code: 1 }, attempt, result,
    attempt.plan_sha256, attempt.manifest_sha256), /process result mismatch/);
  assert.throws(() => validateCompletionReceipt({ ...receipt, wrapper_timeout: true }, attempt, result,
    attempt.plan_sha256, attempt.manifest_sha256), /process result mismatch/);
  assert.throws(() => validateCompletionReceipt({ ...receipt, case_process_id: 9 }, attempt, result,
    attempt.plan_sha256, attempt.manifest_sha256), /process result mismatch/);
});

test('attempt proof binds the exact approved row and finishes before its observed case process', () => {
  const plan = { source: { revision: 'a'.repeat(40), tree: 'b'.repeat(40) } };
  const manifest = { source_revision: plan.source.revision };
  const row = { row_id: 'safety-canonical-single' };
  const proof = {
    contract: 'playback-core-lifecycle-v4-remote-tip-proof-v1', status: 'VERIFIED',
    branch: 'refactor/lean-native-playback-core', expected_tip: plan.source.revision,
    observed_tip: plan.source.revision, timeout_ms: 30000,
    started_utc: '2026-11-30T00:00:00.000Z', remote_query_started_utc: '2026-11-30T00:00:00.010Z',
    remote_query_completed_utc: '2026-11-30T00:00:00.020Z', completed_utc: '2026-11-30T00:00:00.030Z',
    failure: null,
  };
  const attempt = {
    schema: 1, contract: 'wp4b-observed-attempt-v1', row_id: row.row_id, row_index: 0,
    run_id: 'c'.repeat(32), plan_sha256: 'd'.repeat(64), manifest_sha256: 'e'.repeat(64),
    source_revision: plan.source.revision, source_tree: plan.source.tree,
    case_process_id: 100, case_process_start_filetime: '133000000000000000',
    campaign_token_sha256: 'f'.repeat(64), observer_started_utc: '2026-11-30T00:00:00.040Z',
    remote_proof: proof,
  };
  assert.equal(validateAttempt(attempt, row, 0, plan, manifest, attempt.plan_sha256, attempt.manifest_sha256), undefined);
  assert.throws(() => validateAttempt({ ...attempt, row_index: 1 }, row, 0, plan, manifest,
    attempt.plan_sha256, attempt.manifest_sha256), /attempt identity/);
  assert.throws(() => validateAttempt({ ...attempt, observer_started_utc: '2026-11-29T23:59:59.000Z' }, row, 0, plan, manifest,
    attempt.plan_sha256, attempt.manifest_sha256), /remote proof/);
  assert.throws(() => validateAttempt({ ...attempt, remote_proof: [false, false, proof] }, row, 0, plan, manifest,
    attempt.plan_sha256, attempt.manifest_sha256), /remote proof/);
});

test('PowerShell serialized Resume evidence is accepted by the same Node contract', { skip: !process.env.SKY_WP4B_RESUME_FIXTURE_PATH }, () => {
  const evidence = JSON.parse(fs.readFileSync(process.env.SKY_WP4B_RESUME_FIXTURE_PATH, 'utf8'));
  assert.equal(validateBackgroundResumeEvidence(evidence.details, evidence.probe_ready), true);
});

function loadSyntheticInputs() {
  const planFile = process.env.SKY_WP4B_SYNTHETIC_PLAN_PATH;
  const manifestFile = process.env.SKY_WP4B_SYNTHETIC_MANIFEST_PATH;
  const outputRoot = process.env.SKY_WP4B_SYNTHETIC_ROOT;
  const planSha = process.env.SKY_WP4B_SYNTHETIC_PLAN_SHA256;
  const manifestSha = process.env.SKY_WP4B_SYNTHETIC_MANIFEST_SHA256;
  assert.ok(planFile && manifestFile && outputRoot && planSha && manifestSha, 'synthetic regression inputs are incomplete');
  return { planFile, manifestFile, outputRoot, planSha, manifestSha,
    checked: validatePlanAndArtifacts(planFile, planSha, manifestFile, manifestSha, outputRoot),
    producers: JSON.parse(fs.readFileSync(process.env.SKY_WP4B_PRODUCER_FIXTURE_PATH, 'utf8')) };
}

function writeSyntheticTimingEvidence(directory, row, producer, plan, manifest, planSha, manifestSha) {
  const width = row.width;
  const qpcFrequency = Number(plan.machine_context.qpc_frequency_hz);
  const fixture = wp1Fixture(width, { qpcFreqHz: qpcFrequency });
  const { ready, capture } = fixture.wp1;
  const startFiletime = producer.start_filetime;
  Object.assign(ready, {
    run_id: producer.run_id, pid: producer.pid, hwnd: String(producer.hwnd),
    process_start_filetime: startFiletime, sender_sha256: manifest.binary_sha256,
    receiver_sha256: manifest.minimal_receiver_sha256, expected_count: 300 * width,
    qpc_frequency: String(qpcFrequency),
  });
  Object.assign(capture, ready);
  fixture.acceptanceReport.run_id = producer.run_id;
  fixture.acceptanceReport.synthetic_test_only = true;
  fixture.acceptanceReport.details.minimal_receiver_ready = { ...ready };
  fixture.acceptanceReport.details.lifecycle_measurement.native_session_identity.run_id = producer.run_id;
  fixture.invocation = JSON.parse(producer.invocation_json);
  fixture.wp1 = {
    qualificationProfile: 'PlaybackCoreLifecycleV4',
    row: { id: row.row_id, receiver: 'Minimal', width },
    planSha256: planSha, manifestSha256: manifestSha,
    receiverSha256: manifest.minimal_receiver_sha256, ready, capture,
  };
  fixture.receiverJsonlLines = [];
  fs.mkdirSync(path.join(directory, 'minimal'), { recursive: true });
  writeJson(path.join(directory, 'attempt.json'), producer.attempt);
  writeJson(path.join(directory, 'minimal', 'ready.json'), ready);
  writeJson(path.join(directory, 'minimal', 'capture.json'), capture);
  writeJson(path.join(directory, 'minimal-live-identity.json'), producer.receiver_identity);
  writeJson(path.join(directory, 'receiver-admission.json'), producer.admission);
  writeJsonLines(path.join(directory, 'rt-native-acceptance.jsonl'), [fixture.acceptanceReport]);
  fs.writeFileSync(path.join(directory, 'invocation.json'), `${producer.invocation_json}\n`, 'utf8');
  fs.writeFileSync(path.join(directory, 'harness-output.log'), 'synthetic test-only sender output\n', 'utf8');
}

test('full synthetic producer-to-analyzer replay accepts all 32 rows without launching a receiver or sender', {
  skip: process.env.SKY_WP4B_SYNTHETIC_MODE !== 'build',
}, () => {
  const { planFile, manifestFile, outputRoot, planSha, manifestSha, checked, producers } = loadSyntheticInputs();
  const { plan, manifest, rows } = checked;
  fs.mkdirSync(outputRoot, { recursive: true });
  assert.equal(producers.length, 32);
  assert.equal(rows.length, 32);
  for (let index = 0; index < rows.length; index++) {
    const row = rows[index];
    const producer = producers[index];
    assert.equal(producer.row_id, row.row_id);
    assert.equal(producer.attempt.synthetic_test_only, true);
    const directory = path.join(outputRoot, row.row_id);
    assert.equal(fs.existsSync(directory), false, `synthetic row root must be fresh: ${row.row_id}`);
    fs.mkdirSync(directory);
    if (row.row_kind === 'timing-characterization') {
      writeSyntheticTimingEvidence(directory, row, producer, plan, manifest, planSha, manifestSha);
    } else {
      const winforms = syntheticWinFormsEvidence(directory, row, producer, plan, manifest);
      fs.writeFileSync(path.join(directory, 'invocation.json'), `${producer.invocation_json}\n`, 'utf8');
      if (row.scenario === 'owner-process-termination') {
        assert.equal(fs.existsSync(path.join(directory, 'sink-observer-summary.json')), false,
          'owner termination has no impossible graceful observer summary');
        assert.equal(winforms.events.length, 1, 'owner termination retains the header-only event stream');
      }
    }
    const result = analyzeCase(directory, row, index, plan, manifest, planSha, manifestSha);
    assert.equal(result.status, 'PASS', `${row.row_id} analyzer result=${JSON.stringify(result)}`);
    assert.equal(result.valid, true, `${row.row_id} analyzer result=${JSON.stringify(result)}`);
    writeJson(path.join(directory, 'analysis.json'), result);
  }
  assert.equal(fs.readdirSync(outputRoot, { withFileTypes: true }).filter((entry) => entry.isDirectory()).length, 32);

  const firstRow = rows[0];
  const firstDirectory = path.join(outputRoot, firstRow.row_id);
  assert.throws(() => execFileSync(process.execPath, [
    path.resolve(path.dirname(fileURLToPath(import.meta.url)), 'report_lean_playback_wp4b.mjs'),
    'case', planFile, planSha, manifestFile, manifestSha, outputRoot, firstRow.row_id,
  ], { encoding: 'utf8', stdio: 'pipe' }), (error) => error.status === 1 &&
    String(error.stderr).includes('synthetic regression fixtures cannot enter native'));
  assert.equal(fs.existsSync(path.join(firstDirectory, 'analysis.json')), true,
    'native CLI rejection must leave direct test-only analysis output intact');
});

test('synthetic completion receipts replay all 32 analyzer outputs and raw evidence hashes', {
  skip: process.env.SKY_WP4B_SYNTHETIC_MODE !== 'verify',
}, () => {
  const { outputRoot, planSha, manifestSha, checked } = loadSyntheticInputs();
  const { plan, manifest, rows } = checked;
  for (let index = 0; index < rows.length; index++) {
    const row = rows[index];
    const directory = path.join(outputRoot, row.row_id);
    const completed = validateCompletedRow(directory, row, index, plan, manifest, planSha, manifestSha);
    assert.equal(completed.result.status, 'PASS', row.row_id);
    assert.equal(completed.result.valid, true, row.row_id);
    assert.ok(completed.raw_file_count >= 7, `${row.row_id} receipt must inventory the full producer output`);
  }
});

test('shared receiver admission rejects HKL, foreground, ownership, activation, and termination mismatches for both arms', {
  skip: process.env.SKY_WP4B_SYNTHETIC_MODE !== 'verify',
}, () => {
  const { outputRoot, planSha, manifestSha, checked, producers } = loadSyntheticInputs();
  const { plan, manifest, rows } = checked;
  for (const receiver of ['WinForms', 'Minimal']) {
    const index = producers.findIndex((item) => item.receiver === receiver);
    const row = rows[index];
    const producer = producers[index];
    const directory = path.join(outputRoot, row.row_id);
    const admission = JSON.parse(fs.readFileSync(path.join(directory, 'receiver-admission.json'), 'utf8'));
    const ready = JSON.parse(fs.readFileSync(path.join(directory,
      receiver === 'WinForms' ? 'sink-ready.json' : 'minimal/ready.json'), 'utf8'));
    const imagePath = receiver === 'WinForms' ? plan.build.artifacts.winforms_host_executable_path : manifest.minimal_receiver_path;
    const expectedSha = receiver === 'WinForms' ? plan.build.artifacts.winforms_sink_script_sha256 : manifest.minimal_receiver_sha256;
    assert.equal(validateReceiverAdmission(admission, receiver, producer.run_id, ready, admission.identity,
      imagePath, producer.start_filetime, expectedSha, plan.machine_context.session_id), true);
    for (const fieldMutation of [
      (bad) => { bad.before_sender_launch.hkl = '0409040c'; },
      (bad) => { bad.before_sender_launch.foreground_hwnd = Number(producer.hwnd) + 1; },
      (bad) => { bad.before_sender_launch.owner_pid = producer.pid + 1; },
      (bad) => { bad.before_sender_launch.ready_process_start_field = receiver === 'WinForms' ? 'process_start_filetime' : 'process_start_time_filetime'; },
      (bad) => { bad.before_sender_launch.ready_process_start_filetime = `${producer.start_filetime}1`; },
      (bad) => { bad.identity.process_image_path = `${imagePath}.other`; },
    ]) {
      const bad = structuredClone(admission);
      fieldMutation(bad);
      assert.throws(() => validateReceiverAdmission(bad, receiver, producer.run_id, ready, bad.identity,
        imagePath, producer.start_filetime, expectedSha, plan.machine_context.session_id), /WP4B/);
    }
    const expectedStartField = receiver === 'WinForms' ? 'process_start_time_filetime' : 'process_start_filetime';
    const otherStartField = receiver === 'WinForms' ? 'process_start_filetime' : 'process_start_time_filetime';
    const wrongReadySchema = { ...ready, [otherStartField]: producer.start_filetime };
    delete wrongReadySchema[expectedStartField];
    assert.throws(() => validateReceiverAdmission(admission, receiver, producer.run_id, wrongReadySchema,
      admission.identity, imagePath, producer.start_filetime, expectedSha, plan.machine_context.session_id),
    /receiver-specific process FILETIME field/);
    const invocationText = fs.readFileSync(path.join(directory, 'invocation.json'), 'utf8');
    const invocation = JSON.parse(invocationText);
    assert.throws(() => validateInvocationBinding({ ...invocation, operator_foreground_only: false }, row, index,
      plan, manifest, planSha, manifestSha, producer.run_id), /invocation source, run, row, receiver, admission/);
  }

  const ownerIndex = rows.findIndex((row) => row.scenario === 'owner-process-termination');
  const ownerRow = rows[ownerIndex];
  const ownerDirectory = path.join(outputRoot, ownerRow.row_id);
  const ownerReport = JSON.parse(fs.readFileSync(path.join(ownerDirectory, 'rt-native-acceptance.jsonl'), 'utf8').trim());
  const ownerInvocation = JSON.parse(fs.readFileSync(path.join(ownerDirectory, 'invocation.json'), 'utf8'));
  const ownerReadyText = fs.readFileSync(path.join(ownerDirectory, 'sink-ready.json'), 'utf8');
  const ownerReady = JSON.parse(ownerReadyText);
  const ownerEvidence = JSON.parse(fs.readFileSync(path.join(ownerDirectory, 'owner-process-termination.json'), 'utf8'));
  const ownerEvents = fs.readFileSync(path.join(ownerDirectory, 'sink-events.jsonl'), 'utf8').trim().split(/\r?\n/).map((line) => JSON.parse(line));
  const badTermination = structuredClone(ownerEvidence);
  badTermination.observed_exit_code = 0x123;
  assert.throws(() => validateOwnerProcessTerminationEvidence(badTermination, ownerReport, ownerReady,
    ownerInvocation, producerStart(ownerReadyText), producerStart(ownerReadyText), producerStart(JSON.stringify(badTermination)),
    plan.build.artifacts.winforms_host_executable_path, plan.build.artifacts.winforms_sink_script_sha256,
    plan.machine_context.session_id, ownerEvents, ownerDirectory), /observed exit or retained process identity/);

  const missingSummaryDirectory = path.join(outputRoot, 'negative-missing-normal-summary');
  fs.cpSync(path.join(outputRoot, rows[0].row_id), missingSummaryDirectory, { recursive: true });
  fs.rmSync(path.join(missingSummaryDirectory, 'sink-observer-summary.json'));
  const missingSummary = analyzeCase(missingSummaryDirectory, rows[0], 0, plan, manifest, planSha, manifestSha);
  assert.equal(missingSummary.valid, false);
  assert.equal(missingSummary.status, 'FAIL');

  const ambiguousIndex = rows.findIndex((row) => row.scenario === 'ambiguous-packet');
  const ambiguousDirectory = path.join(outputRoot, 'negative-ambiguous-not-reached');
  fs.cpSync(path.join(outputRoot, rows[ambiguousIndex].row_id), ambiguousDirectory, { recursive: true });
  const ambiguousReportPath = path.join(ambiguousDirectory, 'rt-native-acceptance.jsonl');
  const ambiguousReport = JSON.parse(fs.readFileSync(ambiguousReportPath, 'utf8').trim());
  ambiguousReport.status = 'INCONCLUSIVE';
  ambiguousReport.reason = 'ambiguous packet injection was never reached';
  ambiguousReport.details.sendinput_partial_events = 0;
  writeJsonLines(ambiguousReportPath, [ambiguousReport]);
  const notReached = analyzeCase(ambiguousDirectory, rows[ambiguousIndex], ambiguousIndex,
    plan, manifest, planSha, manifestSha);
  assert.equal(notReached.status, 'INCONCLUSIVE');
  assert.equal(notReached.valid, false);

  const unexpectedTerminationDirectory = path.join(outputRoot, 'negative-owner-exit');
  fs.cpSync(ownerDirectory, unexpectedTerminationDirectory, { recursive: true });
  const terminationPath = path.join(unexpectedTerminationDirectory, 'owner-process-termination.json');
  const termination = JSON.parse(fs.readFileSync(terminationPath, 'utf8'));
  termination.observed_exit_code = 0x123;
  writeJson(terminationPath, termination);
  const unexpectedExit = analyzeCase(unexpectedTerminationDirectory, ownerRow, ownerIndex,
    plan, manifest, planSha, manifestSha);
  assert.equal(unexpectedExit.valid, false);
  assert.equal(unexpectedExit.status, 'FAIL');
});

function producerStart(raw) {
  const match = raw.match(/"(?:process_start_time_filetime|owner_process_start_time_filetime)"\s*:\s*(?:"(\d+)"|(\d+))/);
  return match?.[1] ?? match?.[2] ?? null;
}

test('raw completion evidence hashes include nested files and exclude mutable analyzer receipts', () => {
  const directory = fs.mkdtempSync(path.join(process.env.TEMP ?? process.cwd(), 'wp4b-hash-'));
  try {
    fs.mkdirSync(path.join(directory, 'minimal'));
    fs.writeFileSync(path.join(directory, 'attempt.json'), '{"row_id":"test"}\n');
    fs.writeFileSync(path.join(directory, 'minimal', 'capture.json'), '{"complete":true}\n');
    fs.writeFileSync(path.join(directory, 'analysis.json'), '{}\n');
    fs.writeFileSync(path.join(directory, 'completion-receipt.json'), '{}\n');
    const hashes = rawEvidenceHashes(directory);
    assert.deepEqual(Object.keys(hashes).sort(), ['attempt.json', 'minimal/capture.json']);
  } finally {
    fs.rmSync(directory, { recursive: true, force: true });
  }
});
