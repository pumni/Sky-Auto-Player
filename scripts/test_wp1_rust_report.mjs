/* Invoked by the Rust acceptance serialization test. All transport/receiver
 * observations in this fixture are synthetic. No sender or receiver is run. */
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { CANONICAL_SCAN_CODES, extractExactIntegerField } from './analyze_chord_reception.mjs';
import { pairedSessionOrder } from './lean_receive_only_v1.mjs';
import { buildPairedReport } from './report_lean_playback_wp1.mjs';

const root = process.argv[2];
const reporter = fileURLToPath(new URL('./report_lean_playback_wp1.mjs', import.meta.url));
const read = (name) => fs.readFileSync(path.join(root, name), 'utf8');
const write = (name, data) => fs.writeFileSync(name, JSON.stringify(data) + '\n');
const sha = (name) => createHash('sha256').update(fs.readFileSync(name)).digest('hex');
const raw = JSON.parse(read('wp1-rust-report.jsonl'));
const oldInvocationText = read('invocation.json');
const invocation = JSON.parse(oldInvocationText);
const readyText = read('sink-ready.json');
const legacyReady = JSON.parse(readyText);
const oldSummary = JSON.parse(read('sink-observer-summary.json'));
const filetime = extractExactIntegerField(readyText, 'process_start_time_filetime');
const oldEvents = read('sink-events.jsonl').trim().split(/\r?\n/).map(JSON.parse);
const rows = pairedSessionOrder();
const width = raw.details.pilot_chord_width;
const selected = rows.filter((row) => row.width === width && row.pair === 1);
assert.equal(selected.length, 2);

const profile = 'LeanNativePlaybackWp1V1';
const evidence = path.join(root, 'wp1-fixture-outputs');
const manifestPath = path.join(root, 'wp1-fixture-manifest.json');
const planPath = path.join(root, 'wp1-fixture-plan.json');
const winformsSha = 'b'.repeat(64);
const minimalSha = 'c'.repeat(64);
write(manifestPath, {
  schema: 1, profile, build_provenance: 'fresh_pinned_dist_build', output_root: evidence,
  source: { revision: invocation.source_revision, tree: invocation.source_tree_sha },
  sender: { sha256: invocation.harness_binary_sha256 }, minimal: { sha256: minimalSha },
  files: { 'scripts/native_acceptance_sink.ps1': winformsSha }, machine: { qpc: legacyReady.observer_qpc_frequency_hz },
});
const manifestSha = sha(manifestPath);
write(planPath, { schema: 1, profile, manifest_sha256: manifestSha, rows });
const planSha = sha(planPath);

function run(mode, rowId) {
  if (mode === 'paired') {
    return buildPairedReport(evidence, planSha, manifestSha, JSON.parse(read('wp1-fixture-manifest.json')), {
      campaignCloseProof: {
        contract: 'wp1-campaign-close-proof-v1', status: 'VERIFIED',
        expected_tip: invocation.source_revision, observed_tip: invocation.source_revision,
        started_utc: '2026-11-29T00:00:00.000Z', completed_utc: '2026-11-29T00:00:01.000Z',
      },
    });
  }
  const command = [reporter, mode, planPath, planSha, manifestPath, manifestSha, evidence];
  if (rowId) command.push(rowId);
  const result = spawnSync(process.execPath, command, { encoding: 'utf8' });
  assert.equal(result.error, undefined);
  if (mode === 'case' && result.status === 0) assert.equal(result.stderr, '');
  return result;
}

function rawHashes(directory) {
  const hashes = {};
  const visit = (current, relative = '') => {
    for (const entry of fs.readdirSync(current, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
      const childRelative = relative ? `${relative}/${entry.name}` : entry.name;
      const child = path.join(current, entry.name);
      if (entry.isDirectory()) visit(child, childRelative);
      else if (entry.isFile() && !['analysis.json', 'completion-receipt.json'].includes(childRelative)) {
        hashes[childRelative] = sha(child);
      }
    }
  };
  visit(directory);
  return hashes;
}

function writeCompletionReceipt(directory, row, exitCode = 0, wrapperTimeout = false, wrapperTimeoutMs = 900000) {
  const attempt = JSON.parse(fs.readFileSync(path.join(directory, 'attempt.json'), 'utf8'));
  const analysisPath = path.join(directory, 'analysis.json');
  write(path.join(directory, 'completion-receipt.json'), {
    schema: 1, contract: 'wp1-observed-outer-case-exit-v1', row_id: row.id,
    run_id: attempt.run_id, plan_sha256: planSha, manifest_sha256: manifestSha,
    case_process_id: attempt.case_process_id,
    case_process_start_filetime: attempt.case_process_start_filetime,
    observer_started_utc: '2026-11-29T00:00:00.000Z',
    observed_exit_utc: '2026-11-29T00:00:01.000Z',
    wrapper_timeout: wrapperTimeout, wrapper_timeout_ms: wrapperTimeoutMs,
    case_exit_code: exitCode,
    analysis_sha256: fs.existsSync(analysisPath) ? sha(analysisPath) : null,
    raw_sha256: rawHashes(directory),
  });
}

const vk = [0x59, 0x55, 0x49, 0x4f, 0x50, 0x48, 0x4a, 0x4b, 0x4c, 0xba, 0x4e, 0x4d, 0xbc, 0xbe, 0xbf];
delete invocation.calibration_placement;
for (const row of selected) {
  const dir = path.join(evidence, row.id);
  fs.mkdirSync(dir, { recursive: true });
  const report = structuredClone(raw);
  const min = row.receiver === 'Minimal';
  const receiverSha = min ? minimalSha : winformsSha;
  const inv = { ...invocation, run_id: raw.run_id, row_id: row.id, receiver: row.receiver,
    receiver_sha256: receiverSha, qualification_profile: profile, manifest_sha256: manifestSha, plan_sha256: planSha,
    hkl: '04090409', ime_state: 'non-composition',
    target_identity: { ...invocation.target_identity, process_start_time_filetime: filetime } };
  if (min) {
    const kind = 'lean-receive-only-v1';
    const ready = {
      schema: 1, kind, run_id: raw.run_id, pid: legacyReady.pid, hwnd: String(legacyReady.hwnd),
      process_start_filetime: filetime, qpc_frequency: String(oldSummary.qpc_frequency_hz),
      ready_ticks: String(oldEvents[0].observed_qpc_ticks), expected_count: oldEvents.length - 1,
      sender_sha256: inv.harness_binary_sha256, receiver_sha256: minimalSha,
    };
    const events = oldEvents.slice(1).map((ev, sequence) => ({
      sequence, ticks: String(ev.observed_qpc_ticks), up: ev.kind === 'key_release', extended: ev.extended,
      message: ev.message, scan: ev.scan_code, vk: vk[CANONICAL_SCAN_CODES.indexOf(ev.scan_code)],
      flags: (ev.kind === 'key_release' ? 0xc000_0000 : 0) + (ev.scan_code << 16) + 1,
    }));
    const joined = report.details.lifecycle_measurement.worker_joined_qpc_ticks;
    const capture = { ...ready, events, count: events.length, complete: true, settled: true, reason: 'settled',
      capacity: 8192, dropped: 0, invalid: 0, joined_ticks: String(joined),
      completion_ticks: String(joined), end_ticks: String(joined + oldSummary.qpc_frequency_hz / 4) };
    report.details.minimal_receiver_ready = ready;
    inv.receiveonly_observer_mode = kind;
    inv.receiveonly_observer_version = kind;
    inv.minimal_live = { pid: ready.pid, hwnd: ready.hwnd, process_start_filetime: filetime,
      exit_code: 0, receiver_sha256: minimalSha };
    fs.mkdirSync(path.join(dir, 'minimal'));
    write(path.join(dir, 'minimal/ready.json'), ready);
    write(path.join(dir, 'minimal/capture.json'), capture);
  } else {
    write(path.join(dir, 'sink-ready.json'), { ...legacyReady, run_id: raw.run_id, process_start_time_filetime: filetime });
    write(path.join(dir, 'sink-observer-summary.json'), { ...oldSummary, run_id: raw.run_id });
    fs.writeFileSync(path.join(dir, 'sink-events.jsonl'),
      oldEvents.map((ev) => JSON.stringify({ ...ev, run_id: raw.run_id })).join('\n') + '\n');
  }
  write(path.join(dir, 'attempt.json'), {
    id: row.id, plan_sha256: planSha, manifest_sha256: manifestSha, run_id: raw.run_id,
    case_process_id: 12345, case_process_start_filetime: '133777777777777777',
    remote_proof: {
      contract: 'wp1-upstream-tip-proof-v1', status: 'VERIFIED',
      expected_tip: invocation.source_revision, observed_tip: invocation.source_revision,
      started_utc: '2026-11-29T00:00:00.000Z', completed_utc: '2026-11-29T00:00:01.000Z',
      timeout_ms: 30000,
    },
  });
  write(path.join(dir, 'invocation.json'), inv);
  const senderPath = path.join(dir, 'rt-native-acceptance.jsonl');
  write(senderPath, report);

  // Neither policy value is filled in here. Removing either from the Rust
  // snapshot serializer must fail both of these positive reporter cases.
  assert.equal(run('case', row.id).status, 0, row.id);
  const receipt = JSON.parse(fs.readFileSync(path.join(dir, 'analysis.json'), 'utf8'));
  assert.equal(receipt.valid, true);
  assert.equal(receipt.metrics.c_minus_s.n, 300);
  assert.equal(receipt.metrics.common_chord_hold.n, 150);
  writeCompletionReceipt(dir, row);
  assert.equal(run('continuation', row.id).status, 0, `${row.id} continuation gate`);
  for (const [field, value] of [
    ['effective_spin_threshold_us', undefined], ['effective_spin_threshold_us', 500],
    ['spin_threshold_source', undefined], ['spin_threshold_source', 'unknown'],
    ['spin_threshold_source', 'legacy_test_wide_spin'],
  ]) {
    const wrong = structuredClone(report);
    wrong.details[field] = value;
    write(senderPath, wrong);
    const rejected = run('diagnostic', row.id);
    assert.equal(rejected.status, 1);
    const result = JSON.parse(rejected.stdout);
    assert.equal(result.valid, false);
    assert.equal(result.metrics, null);
    assert.match(result.invalid_reasons.join('\n'), /WP1 fixed-spin evidence mismatch/);
  }
  write(senderPath, report);
  const before = sha(path.join(dir, 'analysis.json'));
  const failure = path.join(dir, 'failure.json');
  write(failure, { status: 'FAIL', reason: 'synthetic preserved failure' });
  assert.equal(run('continuation', row.id).status, 1);
  const diagnostic = run('diagnostic', row.id);
  assert.equal(diagnostic.status, 0);
  assert.equal(JSON.parse(diagnostic.stdout).accepted_for_aggregation, false);
  assert.equal(JSON.parse(diagnostic.stdout).historical_failure_record_present, true);
  assert.equal(sha(path.join(dir, 'analysis.json')), before);
  const failedCampaign = await run('paired');
  assert.equal(failedCampaign.per_run.find((entry) => entry.row_id === row.id).status, 'FAIL');
  fs.unlinkSync(failure);
  writeCompletionReceipt(dir, row);

  const runnerFailure = path.join(dir, 'runner-failure.json');
  write(runnerFailure, { status: 'FAIL', reason: 'synthetic runner failure after analysis' });
  writeCompletionReceipt(dir, row);
  assert.equal(run('continuation', row.id).status, 1);
  assert.equal((await run('paired')).per_run.find((entry) => entry.row_id === row.id).status, 'FAIL');
  fs.unlinkSync(runnerFailure);
  writeCompletionReceipt(dir, row);
}
const firstRow = selected[0];
const firstDirectory = path.join(evidence, firstRow.id);
const firstReceiptPath = path.join(firstDirectory, 'completion-receipt.json');
const originalReceipt = fs.readFileSync(firstReceiptPath, 'utf8');
const firstAttemptPath = path.join(firstDirectory, 'attempt.json');
const originalAttempt = fs.readFileSync(firstAttemptPath, 'utf8');
const badAdmission = JSON.parse(originalAttempt);
badAdmission.remote_proof.observed_tip = '0'.repeat(40);
write(firstAttemptPath, badAdmission);
const badProof = run('diagnostic', firstRow.id);
assert.equal(badProof.status, 1);
assert.match(badProof.stderr, /pre-launch upstream proof/);
fs.writeFileSync(firstAttemptPath, originalAttempt);

fs.unlinkSync(firstReceiptPath);
assert.equal((await run('paired')).per_run.find((entry) => entry.row_id === firstRow.id).status, 'INCOMPLETE');
assert.equal(run('continuation', firstRow.id).status, 1);
writeCompletionReceipt(firstDirectory, firstRow, 1);
assert.equal((await run('paired')).per_run.find((entry) => entry.row_id === firstRow.id).status, 'FAIL');
assert.equal(run('continuation', firstRow.id).status, 1);
writeCompletionReceipt(firstDirectory, firstRow);
writeCompletionReceipt(firstDirectory, firstRow, 0, true);
assert.equal((await run('paired')).per_run.find((entry) => entry.row_id === firstRow.id).status, 'INCOMPLETE');
assert.equal(run('continuation', firstRow.id).status, 1);
writeCompletionReceipt(firstDirectory, firstRow);

const firstAnalysisPath = path.join(firstDirectory, 'analysis.json');
const originalAnalysis = fs.readFileSync(firstAnalysisPath, 'utf8');
fs.unlinkSync(firstAnalysisPath);
writeCompletionReceipt(firstDirectory, firstRow, 137);
assert.equal((await run('paired')).per_run.find((entry) => entry.row_id === firstRow.id).status, 'INCOMPLETE');
fs.writeFileSync(firstAnalysisPath, originalAnalysis);
writeCompletionReceipt(firstDirectory, firstRow);

const tamperedReceipt = JSON.parse(originalReceipt);
tamperedReceipt.raw_sha256['attempt.json'] = '0'.repeat(64);
write(firstReceiptPath, tamperedReceipt);
const mismatched = await run('paired');
assert.equal(mismatched.per_run.find((entry) => entry.row_id === firstRow.id).status, 'INCOMPLETE');
fs.writeFileSync(firstReceiptPath, originalReceipt);

const staleAnalysis = JSON.parse(originalAnalysis);
staleAnalysis.stale_after_receipt = true;
write(firstAnalysisPath, staleAnalysis);
writeCompletionReceipt(firstDirectory, firstRow);
assert.equal(run('continuation', firstRow.id).status, 1);
fs.writeFileSync(firstAnalysisPath, originalAnalysis);
writeCompletionReceipt(firstDirectory, firstRow);

const campaign = await run('paired');
assert.equal(campaign.campaign_complete, false); // The remaining 34 rows were never run.
assert.equal(campaign.per_run.filter((row) => row.status === 'PASS').length, 2);
assert.equal(campaign.per_run.filter((row) => row.status === 'NOT RUN').length, 34);
assert.equal(campaign.pairs.length, 18);
assert.equal(campaign.pairs.filter((pair) => pair.valid).length, 1);
assert.equal(campaign.by_width[width].metrics.common_chord_hold.p99.n, 1);
const closeFailure = await buildPairedReport(evidence, planSha, manifestSha,
  JSON.parse(read('wp1-fixture-manifest.json')), {
    campaignCloseProof: {
      contract: 'wp1-campaign-close-proof-v1', status: 'INCOMPLETE',
      expected_tip: invocation.source_revision, observed_tip: null,
      started_utc: '2026-11-29T00:00:00.000Z', completed_utc: '2026-11-29T00:00:30.000Z',
      failure: 'git_timeout',
    },
  });
assert.equal(closeFailure.per_run.filter((row) => row.status === 'PASS').length, 2);
assert.equal(closeFailure.pairs.filter((pair) => pair.valid).length, 1);
assert.equal(closeFailure.campaign_status, 'INCOMPLETE');
assert.equal(closeFailure.campaign_close_proof.failure, 'git_timeout');
