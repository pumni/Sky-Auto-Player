import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { analyzePilotRun, extractExactIntegerField } from './analyze_chord_reception.mjs';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const expectedWidths = '1,5,15,5,15,1,15,1,5';
const hashFile = (file) => createHash('sha256').update(fs.readFileSync(file)).digest('hex');
const readText = (file) => fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, '');
const readJson = (file) => JSON.parse(readText(file));

function assert(condition, reason) {
  if (!condition) throw new Error(reason);
}

function stableHashMap(value) {
  return Object.fromEntries(Object.entries(value ?? {}).sort(([a], [b]) => a.localeCompare(b, 'en')));
}

export function validateMatrix(rows, approvedOrder) {
  assert(Array.isArray(rows) && rows.length === 32 && Array.isArray(approvedOrder) && approvedOrder.length === 32,
    'WP4B finite scenario matrix must contain exactly 32 approved rows');
  const ids = rows.map((row) => row.row_id);
  assert(new Set(ids).size === 32 && ids[0] === 'safety-canonical-single' && ids.join('|') === approvedOrder.join('|'),
    'WP4B approved row order or canonical integration checkpoint mismatch');
  const safety = rows.filter((row) => row.row_kind === 'lifecycle-safety');
  const timing = rows.filter((row) => row.row_kind === 'timing-characterization');
  assert(safety.length === 23 && timing.length === 9 && rows.slice(0, 23).every((row) => row.row_kind === 'lifecycle-safety') &&
    rows.slice(23).every((row) => row.row_kind === 'timing-characterization'), 'WP4B safety rows must precede all timing rows');
  assert(timing.every((row) => row.receiver === 'lean-receive-only-v1') &&
    safety.every((row) => row.receiver === 'WinForms') && timing.map((row) => row.width).join(',') === expectedWidths,
  'WP4B receiver allocation or counterbalanced width order mismatch');
  return true;
}

export function validateBackgroundResumeEvidence(details, probeReady) {
  const request = details?.background_resume_request;
  const actions = details?.control_actions;
  const orderedTicks = [request?.request_qpc_ticks, request?.call_completed_qpc_ticks, request?.worker_commit_qpc_ticks];
  assert(details?.focus_gate_observed === true && actions?.pause_observed === true &&
    request?.resume_requested === true && actions.resume_requested === true &&
    request.expected_probe_hwnd === probeReady?.hwnd &&
    request.observed_foreground_hwnd === probeReady?.hwnd &&
    actions.background_resume_request_foreground_hwnd === probeReady?.hwnd &&
    orderedTicks.every(Number.isSafeInteger) && orderedTicks[0] > 0 &&
    orderedTicks[0] <= orderedTicks[1] && orderedTicks[1] <= orderedTicks[2] &&
    actions.resume_requested_qpc_ticks === orderedTicks[0] &&
    actions.resume_call_completed_qpc_ticks === orderedTicks[1] &&
    actions.resume_worker_commit_qpc_ticks === orderedTicks[2],
  'WP4B explicit background Resume lacks exact probe-foreground and ordered request/call/worker-commit evidence');
  return true;
}

export function validateOperatorFocusContract(invocation) {
  assert(invocation?.wp4b?.operator_foreground_contract ===
    'sampled-20ms-exact-sink-probe-third-party-fail-closed-transient-edges-may-be-unobserved',
  'WP4B operator focus polling limitations are not recorded');
  return true;
}

export function validateOperatorFocusEvidence(details, report) {
  const transition = details?.operator_focus_transition;
  if (transition === undefined || transition === null) return true;
  assert(Array.isArray(transition.allowed_hwnds) && transition.allowed_hwnds.length === 2 &&
    Number.isSafeInteger(transition.target_hwnd) && transition.allowed_hwnds.includes(transition.target_hwnd) &&
    transition.poll_interval_ms === 20 && transition.transient_edges_may_be_unobserved === true,
  'WP4B operator focus transition must preserve its exact project-window allowlist and sampling limitation');
  if (Number.isSafeInteger(transition.unexpected_foreground_hwnd)) {
    assert(!transition.allowed_hwnds.includes(transition.unexpected_foreground_hwnd) && report?.status === 'INCONCLUSIVE',
      'WP4B third-party foreground observation must fail closed as INCONCLUSIVE');
  } else if (Number.isSafeInteger(transition.last_sampled_foreground_hwnd)) {
    assert(transition.last_sampled_foreground_hwnd !== transition.target_hwnd && report?.status === 'INCONCLUSIVE',
      'WP4B bounded operator focus timeout must remain INCONCLUSIVE');
  } else {
    throw new Error('WP4B operator focus transition omits unexpected HWND or last sampled foreground evidence');
  }
  return true;
}

export function validateReceiverAdmission(admission, receiver, runId, ready, identity, expectedImagePath,
  expectedProcessStartFiletime, expectedReceiverSha256, expectedSessionId) {
  const phases = [admission?.operator_wait, admission?.before_sender_launch];
  const readyStartField = receiver === 'Minimal' ? 'process_start_filetime' : 'process_start_time_filetime';
  const otherReadyStartField = receiver === 'Minimal' ? 'process_start_time_filetime' : 'process_start_filetime';
  const readyStartValue = ready?.[readyStartField];
  const readyValueHasSchemaType = receiver === 'Minimal'
    ? typeof readyStartValue === 'string' && /^\d+$/.test(readyStartValue)
    : typeof readyStartValue === 'number' && Number.isInteger(readyStartValue);
  assert(Object.hasOwn(ready ?? {}, readyStartField) && !Object.hasOwn(ready ?? {}, otherReadyStartField) &&
    readyValueHasSchemaType && /^\d+$/.test(String(expectedProcessStartFiletime)),
  `WP4B ${receiver} ready record lacks its exact receiver-specific process FILETIME field`);
  assert(admission?.schema === 1 && admission.contract === 'wp4b-structured-receiver-admission-v1' &&
    admission.receiver === receiver && admission.run_id === runId && admission.ime_state === 'non-composition',
  `WP4B ${receiver} structured receiver admission header or independent IME confirmation mismatch`);
  assert(identity?.run_id === runId && identity?.receiver === receiver &&
    identity.pid === ready?.pid && String(identity.hwnd) === String(ready?.hwnd) &&
    String(identity.process_start_filetime) === String(expectedProcessStartFiletime) &&
    path.resolve(identity.process_image_path).toLowerCase() === path.resolve(expectedImagePath).toLowerCase() &&
    identity.session_id === expectedSessionId && identity.receiver_sha256 === expectedReceiverSha256 &&
    typeof identity.window_class === 'string',
  `WP4B ${receiver} structured admission process incarnation, image, session or artifact identity mismatch`);
  if (receiver === 'WinForms') {
    assert(identity.role === 'ReceiveOnly' && identity.sink_kind === 'SkyAutoPlayer.NativeAcceptanceSink' &&
      identity.target_class === 'project-owned-non-game-receive-only' && identity.game_target === false &&
      identity.event_log_id === ready?.event_log_id && identity.window_class.startsWith('WindowsForms10.Window.'),
    'WP4B WinForms structured admission lacks exact project-owned non-game receiver identity');
  } else {
    assert(receiver === 'Minimal' && identity.kind === 'lean-receive-only-v1' && identity.schema === 1 &&
      identity.window_class === 'Sky Auto Player Minimal ReceiveOnly V1',
    'WP4B minimal structured admission lacks exact minimal receiver identity');
  }
  assert(phases[0]?.phase === 'operator_wait' && phases[1]?.phase === 'before_sender_launch' &&
    phases.every((phase) => phase.receiver === receiver && phase.run_id === runId &&
      Array.isArray(phase.failures) && phase.failures.length === 0 &&
      String(phase.expected_hwnd) === String(ready?.hwnd) && phase.expected_pid === ready?.pid &&
      String(phase.foreground_hwnd) === String(ready?.hwnd) && phase.owner_pid === ready?.pid &&
      Number.isInteger(phase.thread_id) && phase.thread_id > 0 &&
      phase.window_class === identity.window_class && phase.hkl === '04090409' &&
      phase.expected_hkl === '04090409' && phase.ime_state === 'non-composition' &&
      phase.process_exited === false && phase.session_id === expectedSessionId &&
      String(phase.process_start_filetime) === String(expectedProcessStartFiletime) &&
      phase.ready_process_start_field === readyStartField && phase.ready_process_start_field_present === true &&
      /^\d+$/.test(String(phase.ready_process_start_filetime)) &&
      String(phase.ready_process_start_filetime) === String(expectedProcessStartFiletime) &&
      String(phase.expected_process_start_filetime) === String(expectedProcessStartFiletime) &&
      path.resolve(phase.process_image_path).toLowerCase() === path.resolve(expectedImagePath).toLowerCase() &&
      phase.receiver_sha256 === expectedReceiverSha256),
  `WP4B ${receiver} admission lacks exact foreground, owner, thread HKL, process or ENG-US evidence`);
  return true;
}

export function validateMinimalAdmissionEvidence(identity, admission, ready, invocation, row, plan, manifest) {
  const live = invocation?.minimal_live;
  assert(identity?.kind === 'lean-receive-only-v1' && identity.schema === 1 &&
    identity.run_id === invocation?.run_id && identity.pid === ready?.pid &&
    String(identity.hwnd) === String(ready?.hwnd) &&
    String(identity.process_start_filetime) === String(ready?.process_start_filetime) &&
    identity.receiver_sha256 === manifest?.minimal_receiver_sha256 &&
    identity.sender_sha256 === manifest?.binary_sha256 &&
    identity.expected_count === 300 * row?.width &&
    typeof identity.qpc_frequency === 'string' &&
    String(identity.qpc_frequency) === String(ready?.qpc_frequency) &&
    path.resolve(identity.process_image_path) === path.resolve(manifest?.minimal_receiver_path),
  'WP4B minimal receiver live identity does not match its exact receiver, sender, row and ready evidence');
  assert(live?.pid === identity.pid && String(live.hwnd) === String(identity.hwnd) &&
    String(live.process_start_filetime) === String(identity.process_start_filetime) &&
    live.receiver_sha256 === identity.receiver_sha256 && live.exit_code === 0,
  'WP4B observed minimal receiver process exit or incarnation does not match the launch receipt');
  validateReceiverAdmission(admission, 'Minimal', invocation.run_id, ready, identity,
    manifest.minimal_receiver_path, identity.process_start_filetime, manifest.minimal_receiver_sha256,
    plan?.machine_context?.session_id);
  return true;
}

export function validateCompletionReceipt(receipt, attempt, result, planSha, manifestSha) {
  assert(receipt?.schema === 1 && receipt.contract === 'wp4b-observed-case-exit-v1' &&
    receipt.row_id === result?.row_id && receipt.row_id === attempt?.row_id &&
    receipt.run_id === attempt?.run_id && result?.run_id === attempt?.run_id &&
    receipt.plan_sha256 === planSha && attempt?.plan_sha256 === planSha &&
    receipt.manifest_sha256 === manifestSha && attempt?.manifest_sha256 === manifestSha &&
    receipt.case_process_id === attempt?.case_process_id &&
    String(receipt.case_process_start_filetime) === String(attempt?.case_process_start_filetime) &&
    receipt.wrapper_timeout === false && receipt.wrapper_timeout_ms === 900000 && receipt.case_exit_code === 0,
  'WP4B observed case exit receipt identity or process result mismatch');
  assert(Number.isFinite(Date.parse(receipt.observer_started_utc)) && Number.isFinite(Date.parse(receipt.observed_exit_utc)) &&
    Date.parse(receipt.observer_started_utc) <= Date.parse(receipt.observed_exit_utc) &&
    receipt.analysis_sha256 === result.analysis_sha256,
  'WP4B observed completion timestamps or analysis hash mismatch');
  return true;
}

function rawEvidenceHashes(directory) {
  const entries = {};
  const visit = (current, relative = '') => {
    for (const entry of fs.readdirSync(current, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name, 'en'))) {
      const child = path.join(current, entry.name);
      const childRelative = relative ? `${relative}/${entry.name}` : entry.name;
      const info = fs.lstatSync(child);
      assert(!info.isSymbolicLink() && !entry.isSymbolicLink(), `reparse/symbolic link in WP4B evidence: ${childRelative}`);
      if (entry.isDirectory()) visit(child, childRelative);
      else if (entry.isFile() && !['analysis.json', 'completion-receipt.json'].includes(childRelative)) {
        entries[childRelative] = hashFile(child);
      } else if (!entry.isFile()) {
        throw new Error(`unsupported WP4B evidence filesystem entry: ${childRelative}`);
      }
    }
  };
  visit(directory);
  return stableHashMap(entries);
}

function validatePlanAndArtifacts(planFile, planSha, manifestFile, manifestSha, outputRoot) {
  assert(/^[0-9a-f]{64}$/.test(planSha) && hashFile(planFile) === planSha, 'WP4B exact approved plan hash mismatch');
  assert(/^[0-9a-f]{64}$/.test(manifestSha) && hashFile(manifestFile) === manifestSha, 'WP4B exact immutable manifest hash mismatch');
  const plan = readJson(planFile);
  const manifest = readJson(manifestFile);
  assert(plan.schema_version === 2 && plan.execution_contract === 'lean-native-playback-wp4b-execution-v1' &&
    plan.status === 'PREPARED_NOT_AUTHORIZED' && plan.physical_execution === 'NOT_AUTHORIZED' &&
    plan.profile === 'PlaybackCoreLifecycleV4' && plan.mode === 'PreflightOnly', 'unsupported WP4B immutable plan contract');
  assert(plan.source?.clean === true && plan.source.revision === manifest.source_revision &&
    plan.source.tree === manifest.source_tree_sha && plan.source.cargo_lock_sha256 === manifest.cargo_lock_sha256 &&
    manifest.qualification_profile === 'PlaybackCoreLifecycleV4' && manifest.source_role === 'Candidate' &&
    manifest.source_tree_clean === true && manifest.binary_sha256 === plan.build.sender_binary_sha256 &&
    manifest.minimal_receiver_sha256 === plan.build.minimal_receiver_sha256 &&
    manifest.schema_version === 5 && manifest.cargo_profile === 'dist' && manifest.cargo_build_exit_code === 0 &&
    manifest.minimal_receiver_build_exit_code === 0 && manifest.minimal_receiver_feature === 'test-support' &&
    manifest.cargo_features?.join(',') === 'real-input-acceptance,playback-core-lifecycle-v4-entry' &&
    manifest.binary_path === plan.build.sender_binary_path && manifest.minimal_receiver_path === plan.build.minimal_receiver_path,
  'WP4B source, role, lock or executable binding mismatch');
  assert(path.resolve(plan.build.manifest_path) === path.resolve(manifestFile) &&
    path.resolve(plan.execution_root) === path.resolve(outputRoot), 'WP4B plan, manifest or external execution root path mismatch');
  assert(plan.owner_authorization?.status === 'NOT_AUTHORIZED_IN_WP4B_PREPARATION' &&
    plan.independent_approval_hashes?.status?.startsWith('NOT_PROVIDED'), 'WP4B preparation was incorrectly promoted to owner authorization');

  const rows = plan.scheduled_rows;
  assert(Array.isArray(rows) && rows.length === 32 && plan.approved_row_order?.length === 32 &&
    plan.preflights?.planned_rows === 32 && plan.preflights?.passed_rows === 32 && plan.preflights?.results?.length === 32,
  'WP4B finite scenario/preflight matrix is incomplete');
  const ids = rows.map((row) => row.row_id);
  validateMatrix(rows, plan.approved_row_order);
  assert(plan.integration_checkpoint === 'safety-canonical-single', 'WP4B canonical in-campaign integration checkpoint is invalid');
  for (let i = 0; i < rows.length; i++) {
    const preflight = plan.preflights.results[i];
    assert(preflight.row_id === ids[i] && preflight.status === 'CASE_PREFLIGHT_ONLY PASS' &&
      preflight.output_created === false && preflight.receiver_started === false && preflight.harness_started === false,
    `WP4B preflight evidence missing for ${ids[i]}`);
    assert(fs.existsSync(preflight.case_output_log) && hashFile(preflight.case_output_log) === preflight.case_output_log_sha256,
      `WP4B preflight log hash mismatch for ${ids[i]}`);
  }
  assert(plan.build.wp4b_runner_provenance?.length >= 15 &&
    plan.build.wp4b_runner_provenance_sha256 === plan.build.artifacts.wp4b_provenance_sha256,
  'WP4B canonical runner-provenance bundle is incomplete');
  const provenanceLines = [...plan.build.wp4b_runner_provenance]
    .sort((a, b) => a.path < b.path ? -1 : a.path > b.path ? 1 : 0)
    .map((item) => {
      const full = path.resolve(repoRoot, item.path);
      assert(full.startsWith(repoRoot + path.sep), `WP4B provenance path escapes checkout: ${item.path}`);
      assert(fs.existsSync(full) && hashFile(full) === item.sha256, `WP4B provenance source hash mismatch: ${item.path}`);
      return `${item.path}=${item.sha256}`;
    }).join('\n') + '\n';
  assert(createHash('sha256').update(provenanceLines).digest('hex') === plan.build.wp4b_runner_provenance_sha256,
    'WP4B canonical runner-provenance digest mismatch');
  const planSidecar = path.join(path.dirname(planFile), 'plan.sha256');
  if (fs.existsSync(planSidecar)) assert(readText(planSidecar).trim() === `${planSha}  plan.json`, 'WP4B plan SHA sidecar mismatch');
  return { plan, manifest, rows };
}

function parseJsonLines(file) {
  const lines = readText(file).split(/\r?\n/).filter((line) => line.trim().length > 0);
  return lines.map((line) => JSON.parse(line));
}

function extractNestedExactIntegerField(rawJson, objectName, fieldName) {
  const escaped = objectName.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const match = new RegExp(`"${escaped}"\\s*:\\s*\\{([^{}]*)\\}`, 's').exec(rawJson);
  return match ? extractExactIntegerField(`{${match[1]}}`, fieldName) : null;
}

function validateAttempt(attempt, row, index, plan, manifest, planSha, manifestSha) {
  assert(attempt?.schema === 1 && attempt.contract === 'wp4b-observed-attempt-v1' &&
    attempt.row_id === row.row_id && attempt.row_index === index && typeof attempt.run_id === 'string' && /^[a-f0-9]{32}$/.test(attempt.run_id) &&
    attempt.plan_sha256 === planSha && attempt.manifest_sha256 === manifestSha &&
    attempt.source_revision === plan.source.revision && attempt.source_tree === plan.source.tree,
  'WP4B attempt identity does not match exact approved row and artifacts');
  assert(Number.isInteger(attempt.case_process_id) && attempt.case_process_id > 0 &&
    /^\d+$/.test(String(attempt.case_process_start_filetime)) && /^[0-9a-f]{64}$/.test(attempt.campaign_token_sha256),
  'WP4B observed case process or campaign identity is invalid');
  const proof = attempt.remote_proof;
  assert(proof?.contract === 'playback-core-lifecycle-v4-remote-tip-proof-v1' && proof.status === 'VERIFIED' &&
    proof.branch === 'refactor/lean-native-playback-core' && proof.expected_tip === manifest.source_revision &&
    proof.observed_tip === manifest.source_revision && proof.timeout_ms === 30000 &&
    Number.isFinite(Date.parse(proof.started_utc)) && Number.isFinite(Date.parse(proof.completed_utc)) &&
    Date.parse(proof.started_utc) <= Date.parse(proof.remote_query_started_utc) &&
    Date.parse(proof.remote_query_started_utc) <= Date.parse(proof.remote_query_completed_utc) &&
    Date.parse(proof.remote_query_completed_utc) <= Date.parse(proof.completed_utc) &&
    Date.parse(proof.completed_utc) <= Date.parse(attempt.observer_started_utc),
  'WP4B exact bounded per-row remote proof is absent, late or inconsistent');
}

export function validateInvocationBinding(invocation, row, index, plan, manifest, planSha, manifestSha, expectedRunId) {
  assert(invocation?.wp4b?.contract === plan.execution_contract && invocation.wp4b.row_id === row.row_id &&
    invocation.wp4b.row_index === index && invocation.wp4b.receiver === row.receiver &&
    invocation.wp4b.plan_sha256 === planSha &&
    invocation.wp4b.manifest_sha256 === manifestSha &&
    invocation.wp4b.fixture_sha256 === plan.build.artifacts.fixture_sha256 &&
    invocation.wp4b.runner_provenance_sha256 === plan.build.wp4b_runner_provenance_sha256 &&
    invocation.wp4b.machine_context_sha256 === plan.machine_context_sha256,
  'WP4B invocation row or exact artifact bindings mismatch');
  assert(invocation.run_id === expectedRunId && invocation.qualification_profile === 'PlaybackCoreLifecycleV4' &&
    invocation.row_id === row.row_id && invocation.receiver === (row.receiver === 'WinForms' ? 'WinForms' : 'Minimal') &&
    invocation.plan_sha256 === planSha && invocation.manifest_sha256 === manifestSha &&
    invocation.receiver_sha256 === (row.receiver === 'WinForms' ? plan.build.artifacts.winforms_sink_script_sha256 : manifest.minimal_receiver_sha256) &&
    invocation.hkl === '04090409' && invocation.ime_state === 'non-composition' &&
    invocation.operator_foreground_only === true &&
    invocation.foreground_activation_policy === 'operator-only-fail-closed' &&
    invocation.receiver_admission_path === 'receiver-admission.json' &&
    invocation.wp4b.operator_foreground_only === true &&
    invocation.wp4b.foreground_activation_policy === 'operator-only-fail-closed' &&
    invocation.owner_approved_receive_only_run === true && invocation.status === 'PASS' && invocation.exit_code === 0 &&
    invocation.source_revision === plan.source.revision && invocation.source_tree_sha === plan.source.tree &&
    invocation.harness_source_revision === plan.source.revision && invocation.harness_source_tree_sha === plan.source.tree &&
    invocation.harness_source_role === 'Candidate' && invocation.harness_binary_sha256 === manifest.binary_sha256 &&
    invocation.source_tree_clean === true && invocation.cpu_contention === false,
  'WP4B invocation source, run, row, receiver, admission or execution identity mismatch');
  return true;
}

function analyzeTimingRow(directory, row, index, plan, manifest, planSha, manifestSha) {
  const reportFile = path.join(directory, 'rt-native-acceptance.jsonl');
  const invocationFile = path.join(directory, 'invocation.json');
  const attempt = readJson(path.join(directory, 'attempt.json'));
  const readyFile = path.join(directory, 'minimal', 'ready.json');
  const captureFile = path.join(directory, 'minimal', 'capture.json');
  const reportLines = parseJsonLines(reportFile);
  assert(reportLines.length === 1, 'WP4B timing row must contain exactly one native sender report');
  const report = reportLines[0];
  const invocation = readJson(invocationFile);
  const readyText = readText(readyFile);
  const ready = JSON.parse(readyText);
  const capture = readJson(captureFile);
  const liveIdentity = readJson(path.join(directory, 'minimal-live-identity.json'));
  const admission = readJson(path.join(directory, 'receiver-admission.json'));
  validateAttempt(attempt, row, index, plan, manifest, planSha, manifestSha);
  validateInvocationBinding(invocation, row, index, plan, manifest, planSha, manifestSha, attempt.run_id);
  assert(report.run_id === attempt.run_id && report.scenario === row.scenario && report.status === row.expected_report_status &&
    invocation.run_id === attempt.run_id && invocation.row_id === row.row_id && invocation.receiver === 'Minimal' &&
    invocation.receiver_sha256 === manifest.minimal_receiver_sha256 && invocation.report_window_match === true &&
    invocation.workload === row.workload && invocation.workload_version === row.workload && invocation.scenario === row.scenario &&
    invocation.timing_margin_us === 500 && invocation.game_fps === 60 && invocation.sample_seconds === 15 &&
    invocation.configured_H_us === 17167 && invocation.ime_state === 'non-composition' && invocation.hkl === '04090409',
  'WP4B timing row workload, native report or minimal receiver identity mismatch');
  assert(fs.existsSync(path.join(directory, 'harness-output.log')), 'WP4B minimal timing row omitted sender output evidence');
  validateMinimalAdmissionEvidence(liveIdentity, admission, ready, invocation, row, plan, manifest);
  const rowForAnalyzer = { id: row.row_id, receiver: 'Minimal', width: row.width };
  const analysis = analyzePilotRun({
    acceptanceReport: report,
    invocation,
    wp1: {
      qualificationProfile: 'PlaybackCoreLifecycleV4', row: rowForAnalyzer,
      planSha256: planSha, manifestSha256: manifestSha, receiverSha256: manifest.minimal_receiver_sha256,
      ready, capture,
    },
    expectedWidth: row.width,
    expectedSourceSha: plan.source.revision,
    expectedSourceTreeSha: plan.source.tree,
    expectedBinarySha256: manifest.binary_sha256,
    sinkReady: null,
    sinkReadyStartFiletimeExact: extractExactIntegerField(readyText, 'process_start_filetime'),
    receiverJsonlLines: [],
    observerSummary: null,
  });
  return {
    row_id: row.row_id, row_index: index, row_kind: row.row_kind, receiver: row.receiver,
    width: row.width, status: analysis.valid ? 'PASS' : report.status === 'INCONCLUSIVE' ? 'INCONCLUSIVE' : 'FAIL',
    valid: analysis.valid, plan_sha256: planSha, manifest_sha256: manifestSha,
    run_id: attempt.run_id, report_status: report.status, analysis,
    evidence: Object.fromEntries([
      'attempt.json', 'rt-native-acceptance.jsonl', 'invocation.json', 'minimal/ready.json',
      'minimal/capture.json', 'minimal-live-identity.json', 'receiver-admission.json', 'harness-output.log',
    ].map((relative) => [relative, hashFile(path.join(directory, relative))])),
  };
}

function validateProbeEvidence(directory, invocation, report, runId) {
  const ready = readJson(path.join(directory, 'focus-probe-ready.json'));
  const eventRecords = parseJsonLines(path.join(directory, 'focus-probe-events.jsonl'));
  assert(ready.schema_version === 3 && ready.run_id === runId && ready.role === 'InertFocusProbe' &&
    ready.game_target === false && ready.pid === invocation.focus_probe_identity?.pid &&
    ready.hwnd === invocation.focus_probe_identity?.hwnd &&
    String(ready.process_start_time_filetime) === String(invocation.focus_probe_identity?.process_start_time_filetime),
  'WP4B focus probe identity differs from the exact invocation');
  assert(eventRecords.length === 1 && eventRecords[0].kind === 'stream_start' && eventRecords[0].sequence === 0 &&
    eventRecords[0].run_id === runId && eventRecords[0].role === 'InertFocusProbe' &&
    eventRecords[0].event_log_id === ready.event_log_id,
  'WP4B inert focus probe must have a single exact zero-input stream header');
  return ready;
}

export function validateOwnerProcessTerminationEvidence(evidence, report, ready, invocation,
  exactStartFiletime, exactFixtureStartFiletime, exactTerminationStartFiletime,
  expectedImagePath, expectedReceiverSha256, expectedSessionId, events, directory) {
  const details = report?.details;
  const fixture = details?.owner_process_termination_fixture;
  const lifecycle = details?.lifecycle_measurement;
  const release = details?.release_outcome;
  const identity = evidence?.identity;
  const header = events?.[0];
  assert(evidence?.schema === 1 && evidence.contract === 'wp4b-owner-process-termination-evidence-v1' &&
    evidence.run_id === report?.run_id && evidence.receiver === 'WinForms' &&
    evidence.expected_exit_code === 0x646 && evidence.observed_exit_code === 0x646 &&
    evidence.process_exited === true && evidence.process_termination_verified === true &&
    invocation?.owner_process_termination_verified === true &&
    identity?.pid === ready?.pid && String(identity.hwnd) === String(ready?.hwnd) &&
    String(identity.process_start_filetime) === String(exactStartFiletime) &&
    path.resolve(identity.process_image_path).toLowerCase() === path.resolve(expectedImagePath).toLowerCase() &&
    identity.process_image_basename?.toLowerCase() === path.basename(expectedImagePath).toLowerCase() &&
    identity.session_id === expectedSessionId && identity.event_log_id === ready?.event_log_id &&
    identity.receiver_sha256 === expectedReceiverSha256,
  'WP4B owner-process-termination observed exit or retained process identity mismatch');
  assert(fixture?.method === 'TerminateProcess on the identity-verified ReceiveOnly sink at FirstDownAdmission' &&
    fixture.os_process_terminated === true && fixture.owner_pid === ready?.pid &&
    String(fixture.owner_hwnd) === String(ready?.hwnd) &&
    String(exactFixtureStartFiletime) === String(exactStartFiletime) &&
    String(exactTerminationStartFiletime) === String(exactStartFiletime) &&
    fixture.owner_process_image_basename?.toLowerCase() === path.basename(expectedImagePath).toLowerCase() &&
    fixture.exit_code === 0x646 && evidence.native_report?.status === 'PASS' &&
    evidence.native_report.owner_identity_failure_case === true && evidence.native_report.down_sender_attempt_count === 0 &&
    evidence.native_report.owner_process_terminated_at_first_down_checkpoint === true &&
    details?.owner_identity_failure_case === true && details?.down_sender_attempt_count === 0 &&
    details?.control_actions?.owner_process_terminated_at_first_down_checkpoint === true,
  'WP4B owner-process-termination fixture or zero-Down admission evidence mismatch');
  assert(evidence.receiver_stream?.path === 'sink-events.jsonl' && events?.length === 1 &&
    evidence.receiver_stream.record_count === 1 && evidence.receiver_stream.header_only === true &&
    evidence.receiver_stream.events_after_header === 0 && header?.kind === 'stream_start' && header.sequence === 0 &&
    header.run_id === report.run_id && header.event_log_id === ready.event_log_id &&
    evidence.observer_summary?.path === 'sink-observer-summary.json' &&
    evidence.observer_summary.intentionally_absent_after_owner_termination === true &&
    invocation.owner_process_termination_path === 'owner-process-termination.json' &&
    !fs.existsSync(path.join(directory, 'sink-observer-summary.json')),
  'WP4B owner-process-termination must use its verified header-only stream and intentional summary absence');
  const terminalError = details?.terminal_error;
  assert(report.status === 'PASS' && details?.outcome === 'error' &&
    typeof terminalError === 'string' &&
    (/prepared_down_owner_process_terminated/.test(terminalError) || /focus_lost_during_preroll/.test(terminalError)) &&
    ['owner_authority_invalidated_during_preparation', 'focus_authority_invalidated_during_preparation'].includes(details?.terminal_trigger_reason) &&
    evidence.native_report.outcome === details.outcome && evidence.native_report.terminal_error === terminalError &&
    evidence.native_report.terminal_trigger_reason === details.terminal_trigger_reason &&
    details.active_count === 0 && details.possibly_active_count === 0 && details.failed_release_count === 0 &&
    details.final_release_obligation_mask === 0 && details.sendinput_partial_events === 0 &&
    details.sendinput_zero_progress_failures === 0 && details.release_attempts_total === 0 &&
    release?.attempted_mask === 0 && release?.attempts === 0 && release?.released_successfully === true &&
    release?.stuck_mask === 0 && release?.verification_inconclusive === false && release?.transport_anomaly === false &&
    lifecycle?.schema_version === 2 && lifecycle?.native_session_identity?.run_id === report.run_id &&
    lifecycle?.native_session_identity?.scenario === 'owner-process-termination' &&
    Number.isSafeInteger(lifecycle?.playback_armed_qpc_ticks) && lifecycle.playback_armed_qpc_ticks > 0 &&
    Number.isSafeInteger(lifecycle?.worker_joined_qpc_ticks) && lifecycle.worker_joined_qpc_ticks >= lifecycle.playback_armed_qpc_ticks &&
    Number.isSafeInteger(lifecycle?.worker_release_verified_qpc_ticks) && lifecycle.worker_release_verified_qpc_ticks > 0 &&
    lifecycle.worker_release_verified_qpc_ticks <= lifecycle.worker_joined_qpc_ticks &&
    lifecycle.raw_up_syscall_count === 0 &&
    lifecycle.raw_up_syscall_count_source === 'sum of worker TerminalSendAttemptEvidence.raw_calls' &&
    evidence.native_report.active_count === 0 && evidence.native_report.possibly_active_count === 0 &&
    evidence.native_report.failed_release_count === 0 && evidence.native_report.final_release_obligation_mask === 0 &&
    evidence.native_report.sendinput_partial_events === 0 && evidence.native_report.sendinput_zero_progress_failures === 0 &&
    evidence.native_report.release_attempts_total === 0 && evidence.native_report.release_outcome?.attempted_mask === 0 &&
    evidence.native_report.release_outcome?.attempts === 0 && evidence.native_report.release_outcome?.released_successfully === true &&
    evidence.native_report.lifecycle_measurement?.worker_joined_qpc_ticks === lifecycle.worker_joined_qpc_ticks &&
    evidence.native_report.lifecycle_measurement?.worker_release_verified_qpc_ticks === lifecycle.worker_release_verified_qpc_ticks &&
    evidence.native_report.lifecycle_measurement?.raw_up_syscall_count === 0 &&
    evidence.native_report.sink_event_log_id === ready.event_log_id &&
    evidence.native_report.sink_cursor_sequence_before_arm === 0 &&
    evidence.native_report.expected_sink_event_count === 0 && evidence.native_report.observed_sink_event_count === 0 &&
    evidence.native_report.sink_event_count === 0 && evidence.window_report_match === true &&
    invocation.report_window_match === true,
  'WP4B owner-process-termination terminal, retirement, release or sender-journal evidence mismatch');
  return true;
}

function analyzeSafetyRow(directory, row, index, plan, manifest, planSha, manifestSha) {
  const reportFile = path.join(directory, 'rt-native-acceptance.jsonl');
  const invocationFile = path.join(directory, 'invocation.json');
  const reportText = readText(reportFile);
  const reportLines = reportText.split(/\r?\n/).filter((line) => line.trim().length > 0).map((line) => JSON.parse(line));
  assert(reportLines.length === 1, 'WP4B safety row must contain exactly one native sender report');
  const report = reportLines[0];
  const invocationText = readText(invocationFile);
  const invocation = JSON.parse(invocationText);
  const attempt = readJson(path.join(directory, 'attempt.json'));
  const readyText = readText(path.join(directory, 'sink-ready.json'));
  const ready = JSON.parse(readyText);
  const admission = readJson(path.join(directory, 'receiver-admission.json'));
  const terminationEvidencePath = path.join(directory, 'owner-process-termination.json');
  const isOwnerTermination = row.scenario === 'owner-process-termination';
  const terminationEvidenceText = isOwnerTermination ? readText(terminationEvidencePath) : null;
  const terminationEvidence = isOwnerTermination ? JSON.parse(terminationEvidenceText) : null;
  const summary = isOwnerTermination ? null : readJson(path.join(directory, 'sink-observer-summary.json'));
  const events = parseJsonLines(path.join(directory, 'sink-events.jsonl'));
  const readyStartFiletime = extractExactIntegerField(readyText, 'process_start_time_filetime');
  const invocationStartFiletime = extractNestedExactIntegerField(invocationText, 'target_identity', 'process_start_time_filetime');
  validateAttempt(attempt, row, index, plan, manifest, planSha, manifestSha);
  validateInvocationBinding(invocation, row, index, plan, manifest, planSha, manifestSha, attempt.run_id);
  assert(report.run_id === attempt.run_id && report.scenario === row.scenario &&
    invocation.run_id === attempt.run_id && invocation.row_id === row.row_id && invocation.wp4b.receiver === 'WinForms' &&
    invocation.wp4b.receiver_sha256 === plan.build.artifacts.winforms_sink_script_sha256 &&
    invocation.workload === row.workload && invocation.workload_version === manifest.workload_version &&
    invocation.scenario === row.scenario && invocation.timing_margin_us === 500 && invocation.game_fps === 60 &&
    invocation.sample_seconds === null && invocation.report_window_match === true &&
    invocation.target_identity?.game_target === false && invocation.target_identity?.role === 'ReceiveOnly' &&
    invocation.receiveonly_observer_mode === 'SchedulerQueuedV3Compat3' &&
    invocation.receiveonly_observer_version === 'scheduler-receiveonly-queue-v3-compat3',
  'WP4B WinForms correctness-observer invocation identity mismatch');
  assert(ready.schema_version === 3 && ready.event_schema_version === 3 && ready.role === 'ReceiveOnly' &&
    ready.sink_kind === 'SkyAutoPlayer.NativeAcceptanceSink' && ready.target_class === 'project-owned-non-game-receive-only' &&
    ready.run_id === attempt.run_id && ready.game_target === false && ready.observer_mode === 'SchedulerQueuedV3Compat3' &&
    ready.observer_version === 'scheduler-receiveonly-queue-v3-compat3' && ready.event_log_id === invocation.event_log_id &&
    ready.pid === invocation.target_identity?.pid && ready.hwnd === invocation.target_identity?.hwnd &&
    String(ready.process_start_time_filetime) === String(invocation.target_identity?.process_start_time_filetime),
  'WP4B WinForms ReceiveOnly ready/live target binding mismatch');
  assert(readyStartFiletime !== null && invocationStartFiletime === readyStartFiletime,
  'WP4B WinForms invocation and ready exact FILETIME binding mismatch');
  validateReceiverAdmission(admission, 'WinForms', attempt.run_id, ready, admission.identity,
    plan.build.artifacts.winforms_host_executable_path, readyStartFiletime,
    plan.build.artifacts.winforms_sink_script_sha256, plan.machine_context.session_id);
  assert(invocation.hkl === '04090409' && invocation.ime_state === 'non-composition' &&
    admission.ime_state === invocation.ime_state && invocation.receiver === 'WinForms' &&
    invocation.receiver_sha256 === plan.build.artifacts.winforms_sink_script_sha256,
  'WP4B WinForms invocation HKL, IME, receiver or sink artifact mismatch');
  assert(events.length >= 1 && events[0].kind === 'stream_start' && events[0].sequence === 0 &&
    events.every((event, eventIndex) => event.schema_version === 3 && event.run_id === attempt.run_id &&
      event.role === 'ReceiveOnly' && event.event_log_id === ready.event_log_id && event.sequence === eventIndex &&
      (eventIndex === 0 ? event.kind === 'stream_start' : event.kind !== 'stream_start')),
  'WP4B WinForms event stream has a header, identity or contiguous-sequence fault');
  const details = report.details;
  const cursor = details?.sink_cursor_sequence_before_arm;
  const expectedCount = details?.expected_sink_event_count;
  const expectedStatus = row.scenario === 'ambiguous-packet' ? ['PASS', 'INCONCLUSIVE'].includes(report.status) : report.status === row.expected_report_status;
  assert(expectedStatus && details && cursor === 0 &&
    Number.isSafeInteger(expectedCount) && expectedCount === details.observed_sink_event_count &&
    expectedCount === details.sink_event_count && events.length - 1 === expectedCount &&
    details.sink_event_log_id === ready.event_log_id,
  'WP4B WinForms event window does not match the sender journal and exact expected count');
  if (isOwnerTermination) {
    assert(expectedCount === 0 && events.length === 1 &&
      validateOwnerProcessTerminationEvidence(terminationEvidence, report, ready, invocation,
        readyStartFiletime,
        extractExactIntegerField(reportText, 'owner_process_start_time_filetime'),
        extractExactIntegerField(terminationEvidenceText, 'owner_process_start_time_filetime'),
        plan.build.artifacts.winforms_host_executable_path,
        plan.build.artifacts.winforms_sink_script_sha256, plan.machine_context.session_id, events, directory),
    'WP4B owner-process-termination did not finalize with the expected verified header-only outcome');
  } else {
  assert(summary.schema_version === 1 && summary.run_id === attempt.run_id && summary.role === 'ReceiveOnly' &&
    summary.event_log_id === ready.event_log_id && summary.target_hwnd === ready.hwnd && summary.target_pid === ready.pid &&
    summary.observer_mode === 'SchedulerQueuedV3Compat3' && summary.observer_version === 'scheduler-receiveonly-queue-v3-compat3' &&
    summary.stream_header_flushed === true && summary.events_flushed === true && summary.consumer_stopped === true &&
    summary.queue_drained === true && summary.observer_startup_failures === 0 && summary.writer_failures === 0 &&
    summary.observer_internal_failures === 0 && summary.queue_dropped === 0 && summary.queue_overflow === false &&
    summary.events_seen === expectedCount && summary.events_enqueued === expectedCount && summary.events_written === expectedCount,
  'WP4B WinForms observer finalized counts, flush, drain or overflow evidence mismatch');
  }

  let probeReady = null;
  if (row.scenario === 'focus-return-no-resume' || row.scenario === 'focus-loss-background-resume') {
    probeReady = validateProbeEvidence(directory, invocation, report, attempt.run_id);
    validateOperatorFocusContract(invocation);
    validateOperatorFocusEvidence(details, report);
  }
  if (row.scenario === 'focus-return-no-resume') {
    const actions = details.control_actions;
    assert(details.focus_gate_observed === true && actions?.pause_observed === true &&
      actions.resume_requested === false && actions.stop_requested === true && expectedCount === 2,
    'WP4B focus-return-without-Resume row lacks explicit pause/no-Resume/stop and first-pair-only evidence');
  }
  if (row.scenario === 'focus-loss-background-resume') {
    validateBackgroundResumeEvidence(details, probeReady);
  }
  if (row.scenario === 'preflight-user-held') {
    assert(details.preflight_user_held_injection_requested === true && expectedCount === 0 &&
      details.sendinput_partial_events === 0 && details.sendinput_zero_progress_failures === 0,
    'WP4B preflight-held case must use its synthetic test-support seam and prove zero sent events');
  }
  let status = report.status;
  if (row.scenario === 'ambiguous-packet') {
    assert(details.ambiguous_packet_outcome_injection_requested === true,
      'WP4B ambiguous-packet row did not request the registered test fault');
    const reached = details.sendinput_partial_events > 0;
    if (!reached) {
      assert(report.status === 'INCONCLUSIVE' && /never reached/i.test(report.reason ?? ''),
        'WP4B ambiguous-packet non-reachability must remain explicitly INCONCLUSIVE');
      status = 'INCONCLUSIVE';
    } else {
      assert(report.status === 'PASS', 'WP4B reached ambiguous-packet injection must pass exact cleanup and event reconciliation');
      status = 'PASS';
    }
  }
  const valid = status === 'PASS';
  return {
    row_id: row.row_id, row_index: index, row_kind: row.row_kind, receiver: row.receiver,
    status, valid, plan_sha256: planSha, manifest_sha256: manifestSha,
    run_id: attempt.run_id, report_status: report.status, expected_report_status: row.expected_report_status,
    report_reason: report.reason, observed_event_count: expectedCount,
    explicit_background_resume: row.scenario === 'focus-loss-background-resume' ? details.background_resume_request : null,
    evidence: Object.fromEntries([
      'attempt.json', 'rt-native-acceptance.jsonl', 'invocation.json', 'sink-ready.json',
      'sink-events.jsonl', ...(isOwnerTermination ? ['owner-process-termination.json'] : ['sink-observer-summary.json']),
      'receiver-admission.json',
      ...(probeReady ? ['focus-probe-ready.json', 'focus-probe-events.jsonl'] : []),
    ].map((relative) => [relative, hashFile(path.join(directory, relative))])),
  };
}

function analyzeCase(directory, row, index, plan, manifest, planSha, manifestSha) {
  try {
    return row.row_kind === 'timing-characterization'
      ? analyzeTimingRow(directory, row, index, plan, manifest, planSha, manifestSha)
      : analyzeSafetyRow(directory, row, index, plan, manifest, planSha, manifestSha);
  } catch (error) {
    let reportStatus = 'MISSING';
    try { reportStatus = parseJsonLines(path.join(directory, 'rt-native-acceptance.jsonl'))[0]?.status ?? 'MISSING'; } catch { /* preserved as failure reason */ }
    return {
      row_id: row.row_id, row_index: index, row_kind: row.row_kind, receiver: row.receiver,
      status: reportStatus === 'INCONCLUSIVE' ? 'INCONCLUSIVE' : 'FAIL', valid: false,
      plan_sha256: planSha, manifest_sha256: manifestSha, report_status: reportStatus,
      reason: error.message,
    };
  }
}

function validateCompletedRow(directory, row, index, plan, manifest, planSha, manifestSha) {
  assert(!fs.existsSync(path.join(directory, 'failure.json')) && !fs.existsSync(path.join(directory, 'runner-failure.json')),
    'WP4B row has a failure or runner-failure record');
  const result = analyzeCase(directory, row, index, plan, manifest, planSha, manifestSha);
  assert(result.valid === true && result.status === 'PASS', `WP4B previous row ${row.row_id} is not a strict PASS`);
  const receiptPath = path.join(directory, 'completion-receipt.json');
  const analysisPath = path.join(directory, 'analysis.json');
  assert(fs.existsSync(receiptPath) && fs.existsSync(analysisPath), 'WP4B observed process completion receipt or analysis is missing');
  const receipt = readJson(receiptPath);
  const attempt = readJson(path.join(directory, 'attempt.json'));
  const receiptResult = { ...result, analysis_sha256: hashFile(analysisPath) };
  validateCompletionReceipt(receipt, attempt, receiptResult, planSha, manifestSha);
  const persisted = readJson(analysisPath);
  assert(JSON.stringify(persisted) === JSON.stringify(result), 'WP4B persisted analysis differs from current raw evidence replay');
  const raw = rawEvidenceHashes(directory);
  assert(JSON.stringify(stableHashMap(receipt.raw_sha256)) === JSON.stringify(raw), 'WP4B completion receipt raw-file hash inventory mismatch');
  return { result, receipt, raw_file_count: Object.keys(raw).length };
}

function main(argv) {
  const [mode, planFile, planSha, manifestFile, manifestSha, outputRoot, rowId] = argv;
  assert(['case', 'continuation'].includes(mode) && argv.length === 7, 'invalid WP4B report command');
  const { plan, manifest, rows } = validatePlanAndArtifacts(planFile, planSha, manifestFile, manifestSha, outputRoot);
  const index = plan.approved_row_order.indexOf(rowId);
  assert(index >= 0 && plan.scheduled_rows[index]?.row_id === rowId, 'unknown WP4B approved row identity');
  const row = rows[index];
  const directory = path.join(outputRoot, rowId);
  assert(path.resolve(directory).startsWith(path.resolve(outputRoot) + path.sep), 'WP4B row path escapes approved execution root');
  assert(fs.existsSync(directory) && fs.statSync(directory).isDirectory(), 'WP4B row evidence directory is missing');
  const attempt = readJson(path.join(directory, 'attempt.json'));
  assert(attempt.synthetic_test_only !== true, 'WP4B synthetic regression fixtures cannot enter native case or continuation commands');
  if (mode === 'case') {
    assert(!fs.existsSync(path.join(directory, 'analysis.json')) && !fs.existsSync(path.join(directory, 'completion-receipt.json')),
      'WP4B row has already been analyzed or finalized; retry is forbidden');
    const result = analyzeCase(directory, row, index, plan, manifest, planSha, manifestSha);
    fs.writeFileSync(path.join(directory, 'analysis.json'), `${JSON.stringify(result, null, 2)}\n`, { flag: 'wx' });
    process.stdout.write(`WP4B_ROW_ANALYSIS ${rowId} status=${result.status} valid=${result.valid}\n`);
    process.exitCode = result.valid ? 0 : 1;
    return;
  }
  const completion = validateCompletedRow(directory, row, index, plan, manifest, planSha, manifestSha);
  process.stdout.write(JSON.stringify({ row_id: rowId, continuation_valid: true,
    case_exit_code: completion.receipt.case_exit_code, raw_file_count: completion.raw_file_count,
    receipt_sha256: hashFile(path.join(directory, 'completion-receipt.json')) }) + '\n');
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try { main(process.argv.slice(2)); }
  catch (error) {
    process.stderr.write(`WP4B_ANALYZER_REJECTED ${error.message}\n`);
    process.exitCode = 1;
  }
}

export { analyzeCase, rawEvidenceHashes, validateAttempt, validatePlanAndArtifacts, validateCompletedRow };
