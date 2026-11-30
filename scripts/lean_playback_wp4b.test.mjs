import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  rawEvidenceHashes,
  validateAttempt,
  validateBackgroundResumeEvidence,
  validateCompletionReceipt,
  validateInvocationBinding,
  validateMinimalAdmissionEvidence,
  validateMatrix,
  validateOperatorFocusEvidence,
  validateOperatorFocusContract,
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
  const invocation = { run_id: ready.run_id, minimal_live: { pid: ready.pid, hwnd: ready.hwnd,
    process_start_filetime: ready.process_start_filetime, receiver_sha256: ready.receiver_sha256, exit_code: 0 } };
  const identity = { ...ready, process_image_path: manifest.minimal_receiver_path };
  const phase = (name) => ({ phase: name, expected_hwnd: Number(ready.hwnd), expected_pid: ready.pid,
    foreground_hwnd: Number(ready.hwnd), owner_pid: ready.pid, window_class: 'Sky Auto Player Minimal ReceiveOnly V1',
    hkl: '04090409', expected_hkl: '04090409', process_exited: false, session_id: 1, failures: [] });
  const admission = { operator_wait: phase('operator_wait'), before_sender_launch: phase('before_sender_launch') };
  assert.equal(validateMinimalAdmissionEvidence(identity, admission, ready, invocation, row, plan, manifest), true);
  const wrongLayout = structuredClone(admission);
  wrongLayout.before_sender_launch.hkl = '0409040c';
  assert.throws(() => validateMinimalAdmissionEvidence(identity, wrongLayout, ready, invocation, row, plan, manifest), /ENG-US admission/);
  const wrongForeground = structuredClone(admission);
  wrongForeground.before_sender_launch.foreground_hwnd++;
  assert.throws(() => validateMinimalAdmissionEvidence(identity, wrongForeground, ready, invocation, row, plan, manifest), /ENG-US admission/);
  const wrongImage = { ...identity, process_image_path: 'C:/evidence/other.exe' };
  assert.throws(() => validateMinimalAdmissionEvidence(wrongImage, admission, ready, invocation, row, plan, manifest), /live identity/);
});

test('invocation and observed completion receipts reject row, artifact, exit, and timeout substitutions', () => {
  const plan = { execution_contract: 'lean-native-playback-wp4b-execution-v1', source: { revision: 'a'.repeat(40), tree: 'b'.repeat(40) },
    build: { artifacts: { fixture_sha256: 'c'.repeat(64) }, wp4b_runner_provenance_sha256: 'd'.repeat(64) }, machine_context_sha256: 'e'.repeat(64) };
  const manifest = { source_revision: plan.source.revision, source_tree_sha: plan.source.tree, binary_sha256: 'f'.repeat(64) };
  const row = { row_id: 'safety-canonical-single', receiver: 'WinForms' };
  const invocation = { wp4b: { contract: plan.execution_contract, row_id: row.row_id, row_index: 0, receiver: row.receiver,
    plan_sha256: '1'.repeat(64), manifest_sha256: '2'.repeat(64), fixture_sha256: 'c'.repeat(64),
    runner_provenance_sha256: 'd'.repeat(64), machine_context_sha256: 'e'.repeat(64) },
    run_id: '3'.repeat(32), qualification_profile: 'PlaybackCoreLifecycleV4', owner_approved_receive_only_run: true,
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
});

test('PowerShell serialized Resume evidence is accepted by the same Node contract', { skip: !process.env.SKY_WP4B_RESUME_FIXTURE_PATH }, () => {
  const evidence = JSON.parse(fs.readFileSync(process.env.SKY_WP4B_RESUME_FIXTURE_PATH, 'utf8'));
  assert.equal(validateBackgroundResumeEvidence(evidence.details, evidence.probe_ready), true);
});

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
