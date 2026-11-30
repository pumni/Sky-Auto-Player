import { createHash } from 'node:crypto';
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { performance } from 'node:perf_hooks';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { analyzePilotRun, extractExactIntegerField, summarizeTicks } from './analyze_chord_reception.mjs';
import { pairedSessionOrder } from './lean_receive_only_v1.mjs';

const read = (file) => fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, '');
const json = (file) => JSON.parse(read(file));
const hash = (file) => createHash('sha256').update(fs.readFileSync(file)).digest('hex');
const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const wp1Branch = 'refactor/lean-native-playback-core';
const wp1OriginPattern = /^(https:\/\/github\.com\/|git@github\.com:)pumni\/Sky-Auto-Player(?:\.git)?$/;

function assert(condition, reason) {
  if (!condition) throw new Error(reason);
}

export function runBoundedGit(args, { executable = 'git', timeoutMs = 30_000 } = {}) {
  assert(Number.isInteger(timeoutMs) && timeoutMs > 0 && timeoutMs <= 30_000, 'invalid bounded Git timeout');
  const env = {
    ...process.env,
    GIT_TERMINAL_PROMPT: '0',
    GCM_INTERACTIVE: 'Never',
    SSH_ASKPASS_REQUIRE: 'never',
    GIT_SSH_COMMAND: 'ssh -o BatchMode=yes',
  };
  delete env.GIT_ASKPASS;
  delete env.SSH_ASKPASS;
  return new Promise((resolve) => {
    const deadline = performance.now() + timeoutMs;
    let child;
    let stdout = '';
    let stderr = '';
    let exitCode = null;
    let exited = false;
    let stdoutEnded = false;
    let stderrEnded = false;
    let settled = false;
    let timeoutTimer;
    const settle = (failure = null) => {
      if (settled) return;
      settled = true;
      clearTimeout(timeoutTimer);
      if (failure && child && !exited) child.kill('SIGKILL');
      if (failure) {
        child?.stdout?.destroy();
        child?.stderr?.destroy();
        resolve({ ok: false, failure, stdout, stderr, exitCode });
      } else {
        resolve({
          ok: exitCode === 0,
          failure: exitCode === 0 ? null : 'git_exit_nonzero',
          stdout,
          stderr,
          exitCode,
        });
      }
    };
    const maybeComplete = () => {
      if (exited && stdoutEnded && stderrEnded) settle();
    };
    const armDeadline = () => {
      const remaining = deadline - performance.now();
      if (remaining <= 0) {
        settle(exited ? 'git_pipe_drain_timeout' : 'git_timeout');
      } else {
        timeoutTimer = setTimeout(() => {
          settle(exited ? 'git_pipe_drain_timeout' : 'git_timeout');
        }, remaining);
      }
    };
    try {
      child = spawn(executable, args, {
        windowsHide: true,
        stdio: ['ignore', 'pipe', 'pipe'],
        env,
      });
      const append = (name, chunk) => {
        const current = name === 'stdout' ? stdout : stderr;
        if (current.length + chunk.length > 1024 * 1024) {
          settle('git_output_limit_exceeded');
        } else if (name === 'stdout') {
          stdout += chunk;
        } else {
          stderr += chunk;
        }
      };
      child.stdout.setEncoding('utf8');
      child.stderr.setEncoding('utf8');
      child.stdout.on('data', (chunk) => append('stdout', chunk));
      child.stderr.on('data', (chunk) => append('stderr', chunk));
      child.stdout.on('end', () => { stdoutEnded = true; maybeComplete(); });
      child.stderr.on('end', () => { stderrEnded = true; maybeComplete(); });
      child.stdout.on('error', () => settle('git_pipe_read_failed'));
      child.stderr.on('error', () => settle('git_pipe_read_failed'));
      child.once('error', () => settle('git_spawn_or_io_error'));
      child.once('exit', (code) => {
        exited = true;
        exitCode = code;
        maybeComplete();
      });
      armDeadline();
    } catch {
      settle('git_spawn_or_io_error');
    }
  });
}

export async function getWp1CampaignCloseProof(manifest, { runGit = runBoundedGit, now = () => new Date() } = {}) {
  const expectedTip = manifest.source?.revision;
  const proof = {
    contract: 'wp1-campaign-close-proof-v1',
    expected_tip: expectedTip ?? null,
    observed_tip: null,
    started_utc: now().toISOString(),
    completed_utc: null,
    status: 'INCOMPLETE',
    failure: null,
  };
  if (typeof expectedTip !== 'string' || !/^[0-9a-f]{40,64}$/.test(expectedTip)) {
    proof.failure = 'manifest_source_revision_invalid';
    proof.completed_utc = now().toISOString();
    return proof;
  }
  const localCommands = [
    ['rev-parse', 'HEAD'],
    ['rev-parse', 'HEAD^{tree}'],
    ['branch', '--show-current'],
    ['remote', 'get-url', 'origin'],
    ['status', '--porcelain', '--untracked-files=all'],
  ];
  const local = await Promise.all(localCommands.map((args) =>
    runGit(['-C', repoRoot, ...args], { timeoutMs: 5_000 })));
  if (local.some((result) => !result.ok)) {
    proof.failure = 'local_identity_query_failed';
    proof.completed_utc = now().toISOString();
    return proof;
  }
  const [revision, tree, branch, origin, status] = local.map((result) => result.stdout.trim());
  proof.local_revision = revision;
  proof.local_tree = tree;
  const localSourceMismatch = revision !== expectedTip || tree !== manifest.source.tree || branch !== wp1Branch || status !== '';
  if (!wp1OriginPattern.test(origin)) {
    proof.failure = 'local_origin_identity_mismatch';
    proof.completed_utc = now().toISOString();
    return proof;
  }
  proof.local_source_valid = !localSourceMismatch;

  proof.remote_query_started_utc = now().toISOString();
  const remote = await runGit(['-C', repoRoot, '-c', 'core.askpass=', '-c', 'credential.helper=',
    '-c', 'credential.interactive=never', '-c', 'core.sshCommand=ssh -o BatchMode=yes',
    'ls-remote', '--exit-code', 'origin', `refs/heads/${wp1Branch}`], {
    timeoutMs: 30_000,
  });
  proof.remote_query_completed_utc = now().toISOString();
  const rows = remote.stdout.trim().split(/\r?\n/).filter(Boolean);
  const parsed = rows.length === 1 ? /^([0-9a-f]{40,64})\s+refs\/heads\/refactor\/lean-native-playback-core$/.exec(rows[0]) : null;
  proof.observed_tip = parsed?.[1] ?? null;
  if (!remote.ok) proof.failure = remote.failure;
  else if (!parsed) proof.failure = 'git_response_invalid';
  else if (proof.observed_tip !== expectedTip) proof.failure = 'remote_tip_mismatch';
  else if (localSourceMismatch) proof.failure = 'local_source_identity_or_cleanliness_mismatch';
  else proof.status = 'VERIFIED';
  proof.completed_utc = now().toISOString();
  return proof;
}

function caseRawHashes(directory) {
  const hashes = {};
  const visit = (current, relative = '') => {
    for (const entry of fs.readdirSync(current, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
      const childRelative = relative ? `${relative}/${entry.name}` : entry.name;
      const child = path.join(current, entry.name);
      if (entry.isSymbolicLink()) throw new Error(`symbolic link in case evidence: ${childRelative}`);
      if (entry.isDirectory()) visit(child, childRelative);
      else if (entry.isFile() && !['analysis.json', 'completion-receipt.json'].includes(childRelative)) {
        hashes[childRelative] = hash(child);
      } else if (!entry.isFile()) {
        throw new Error(`unsupported case evidence entry: ${childRelative}`);
      }
    }
  };
  visit(directory);
  return hashes;
}

function sameHashMap(left, right) {
  if (!left || typeof left !== 'object' || Array.isArray(left)) return false;
  const leftKeys = Object.keys(left).sort();
  const rightKeys = Object.keys(right).sort();
  return leftKeys.length === rightKeys.length && leftKeys.every((key, index) =>
    key === rightKeys[index] && left[key] === right[key]);
}

function validateCompletionReceipt(outputRoot, row, planSha256, manifestSha256, result) {
  const directory = path.join(outputRoot, row.id);
  const receiptPath = path.join(directory, 'completion-receipt.json');
  const analysisPath = path.join(directory, 'analysis.json');
  assert(fs.existsSync(receiptPath), 'missing observed case completion receipt');
  assert(fs.existsSync(analysisPath), 'missing persisted analysis');
  const receipt = json(receiptPath);
  const attempt = json(path.join(directory, 'attempt.json'));
  const persistedAnalysis = json(analysisPath);
  assert(receipt.schema === 1 && receipt.contract === 'wp1-observed-outer-case-exit-v1',
    'unsupported completion receipt contract');
  assert(receipt.row_id === row.id && receipt.run_id === attempt.run_id && receipt.run_id === result.run_id &&
    receipt.plan_sha256 === planSha256 && receipt.manifest_sha256 === manifestSha256 &&
    attempt.id === row.id && attempt.plan_sha256 === planSha256 && attempt.manifest_sha256 === manifestSha256,
  'completion receipt identity mismatch');
  assert(Number.isInteger(receipt.case_process_id) && receipt.case_process_id > 0 &&
    String(receipt.case_process_start_filetime) === String(attempt.case_process_start_filetime) &&
    receipt.case_process_id === attempt.case_process_id,
  'completion receipt process identity mismatch');
  assert(typeof receipt.wrapper_timeout === 'boolean' && receipt.wrapper_timeout_ms === 900_000 &&
    Number.isInteger(receipt.case_exit_code), 'completion receipt lacks distinct wrapper and process outcomes');
  assert(Number.isFinite(Date.parse(receipt.observer_started_utc)) &&
    Number.isFinite(Date.parse(receipt.observed_exit_utc)) &&
    Date.parse(receipt.observer_started_utc) <= Date.parse(receipt.observed_exit_utc),
  'completion receipt timestamps are invalid');
  assert(receipt.analysis_sha256 === hash(analysisPath), 'completion receipt analysis hash mismatch');
  assert(JSON.stringify(persistedAnalysis) === JSON.stringify(result), 'persisted analysis differs from raw evidence');
  const actualRawHashes = caseRawHashes(directory);
  assert(sameHashMap(receipt.raw_sha256, actualRawHashes),
    'completion receipt raw evidence hashes mismatch');
  return { ...receipt, raw_file_count: Object.keys(actualRawHashes).length };
}

export function validateCompletedPriorCase(
  outputRoot, row, planSha256, manifestSha256, manifest, { requireSuccessfulExit = true } = {}) {
  const directory = path.join(outputRoot, row.id);
  assert(!fs.existsSync(path.join(directory, 'failure.json')),
    'prior row has a failure record');
  assert(!fs.existsSync(path.join(directory, 'runner-failure.json')),
    'prior row has a runner failure record');
  const result = readCase(outputRoot, row, planSha256, manifestSha256, manifest);
  assert(result.valid === true, 'prior row analysis is invalid');
  const completion = validateCompletionReceipt(
    outputRoot, row, planSha256, manifestSha256, result);
  if (requireSuccessfulExit) {
    assert(completion.wrapper_timeout === false,
      'prior row outer wrapper exceeded its wait ceiling');
    assert(completion.case_exit_code === 0,
      'prior row observed outer process did not exit successfully');
  }
  return { result, completion };
}

function readCase(outputRoot, row, planSha256, manifestSha256, manifest) {
  const directory = path.join(outputRoot, row.id);
  const minimal = row.receiver === 'Minimal';
  const reportFile = path.join(directory, 'rt-native-acceptance.jsonl');
  const invocationFile = path.join(directory, 'invocation.json');
  const attemptFile = path.join(directory, 'attempt.json');
  const readyFile = path.join(directory, minimal ? 'minimal/ready.json' : 'sink-ready.json');
  const eventsFile = path.join(directory, minimal ? 'minimal/capture.json' : 'sink-events.jsonl');
  const summaryFile = path.join(directory, 'sink-observer-summary.json');
  const readyText = read(readyFile);
  const ready = JSON.parse(readyText);
  const invocationText = read(invocationFile);
  const invocation = JSON.parse(invocationText);
  const report = json(reportFile);
  const attempt = json(attemptFile);
  const lifecycle = report.details?.lifecycle_measurement;
  const records = report.details?.native_timing_telemetry?.records;
  const remoteProof = attempt.remote_proof;
  assert(attempt.id === row.id && attempt.plan_sha256 === planSha256 && attempt.run_id === report.run_id,
    'attempt record is not bound to approved row and report');
  assert(attempt.manifest_sha256 === manifestSha256 &&
    remoteProof?.contract === 'wp1-upstream-tip-proof-v1' && remoteProof.status === 'VERIFIED' &&
    remoteProof.expected_tip === manifest.source.revision && remoteProof.observed_tip === manifest.source.revision &&
    remoteProof.timeout_ms === 30000 && Number.isFinite(Date.parse(remoteProof.started_utc)) &&
    Number.isFinite(Date.parse(remoteProof.completed_utc)) &&
    Date.parse(remoteProof.started_utc) <= Date.parse(remoteProof.completed_utc),
  'missing or inconsistent pre-launch upstream proof');
  assert(lifecycle?.schema_version === 2 && lifecycle.native_session_identity?.run_id === report.run_id &&
    lifecycle.native_session_identity?.scenario === 'chord-width-pilot-v1' &&
    lifecycle.qpc_frequency_hz === manifest.machine.qpc && Number.isSafeInteger(lifecycle.worker_joined_qpc_ticks) &&
    Number.isSafeInteger(lifecycle.playback_armed_qpc_ticks) &&
    lifecycle.playback_armed_qpc_ticks < lifecycle.worker_joined_qpc_ticks &&
    Number.isSafeInteger(records?.at(-1)?.sendinput_completion_qpc_ticks) &&
    records.at(-1).sendinput_completion_qpc_ticks <= lifecycle.worker_joined_qpc_ticks &&
    invocation.hkl === '04090409' && invocation.ime_state === 'non-composition',
  'missing or inconsistent sender lifecycle, QPC or layout evidence');
  const wp1 = {
    row, planSha256, manifestSha256,
    receiverSha256: minimal ? manifest.minimal.sha256 : manifest.files['scripts/native_acceptance_sink.ps1'],
    ready, capture: minimal ? json(eventsFile) : undefined,
  };
  const observerSummary = minimal ? null : json(summaryFile);
  const analysis = analyzePilotRun({
    acceptanceReport: report, invocation, wp1,
    expectedWidth: row.width, expectedSourceSha: manifest.source.revision,
    expectedSourceTreeSha: manifest.source.tree, expectedBinarySha256: manifest.sender.sha256,
    sinkReady: minimal ? null : ready,
    sinkReadyStartFiletimeExact: minimal ? null : extractExactIntegerField(readyText, 'process_start_time_filetime'),
    invocationStartFiletimeExact: minimal ? null : extractExactIntegerField(invocationText, 'process_start_time_filetime'),
    receiverJsonlLines: minimal ? [] : read(eventsFile).trim().split(/\r?\n/),
    observerSummary,
  });
  const files = [attemptFile, reportFile, invocationFile, readyFile, eventsFile];
  if (!minimal) files.push(summaryFile);
  return { row_id: row.id, receiver: row.receiver, plan_sha256: planSha256,
    ...analysis, evidence: Object.fromEntries(files.map((file) => [path.relative(directory, file), hash(file)])),
    event_count: report.details?.sink_event_count ?? null,
    receiver_handler: observerSummary && ['p50', 'p95', 'p99', 'max'].every((q) =>
      Number.isFinite(observerSummary['handler_latency_' + q + '_us']))
      ? { status: 'MEASURED', us: Object.fromEntries(['p50', 'p95', 'p99', 'max'].map((q) =>
        [q, observerSummary['handler_latency_' + q + '_us']])) }
      : { status: 'NOT_MEASURABLE' },
    worker_cpu: Number.isSafeInteger(report.details?.worker_cpu_time_us) && report.details.worker_cpu_time_us >= 0
      ? { status: 'MEASURED', us: report.details.worker_cpu_time_us }
      : { status: 'NOT_MEASURABLE' } };
}

export function summarizePairs(perRun, freq) {
  const byId = new Map(perRun.map((result) => [result.row_id, result]));
  const pairs = [];
  const rows = pairedSessionOrder();
  for (let index = 0; index < rows.length; index += 2) {
    const [first, second] = rows.slice(index, index + 2);
    const a = byId.get(first.id);
    const b = byId.get(second.id);
    const [minimal, winforms] = first.receiver === 'Minimal' ? [a, b] : [b, a];
    const delta = {};
    if (minimal?.valid && winforms?.valid) {
      for (const [name, metric] of Object.entries(minimal.metrics)) {
        const control = winforms.metrics[name];
        if (metric.ticks && control?.ticks && metric.n === control.n) {
          delta[name] = Object.fromEntries(['p50', 'p95', 'p99', 'max'].map((q) =>
            [q, (BigInt(metric.ticks[q]) - BigInt(control.ticks[q])).toString()]));
        }
      }
    }
    pairs.push({ width: first.width, pair: first.pair, rows: [first.id, second.id],
      valid: Boolean(minimal?.valid && winforms?.valid), delta_ticks_minimal_minus_winforms: delta });
  }
  const byWidth = {};
  for (const width of [1, 5, 15]) {
    const selection = pairs.filter((pair) => pair.width === width && pair.valid);
    const names = new Set(selection.flatMap((pair) => Object.keys(pair.delta_ticks_minimal_minus_winforms)));
    byWidth[width] = { valid_pairs: selection.length, expected_pairs: 6,
      metrics: Object.fromEntries([...names].map((name) => [
        name, Object.fromEntries(['p50', 'p95', 'p99', 'max'].map((q) =>
          [q, summarizeTicks(selection.flatMap((pair) => {
            const value = pair.delta_ticks_minimal_minus_winforms[name]?.[q];
            return value === undefined ? [] : [BigInt(value)];
          }), freq)])),
      ])) };
  }
  return { pairs, by_width: byWidth };
}

export async function buildPairedReport(output, planSha, manifestSha, manifest, { campaignCloseProof = null } = {}) {
  const rows = pairedSessionOrder();
  const perRun = rows.map((row) => {
    let status = 'NOT RUN';
    try {
      const directory = path.join(output, row.id);
      if (!fs.existsSync(directory)) return { row_id: row.id, status, valid: false };
      status = 'INCOMPLETE';
      const failurePath = path.join(directory, 'failure.json');
      if (fs.existsSync(failurePath)) return {
        row_id: row.id, status: 'FAIL', valid: false, failure: json(failurePath),
      };
      const runnerFailurePath = path.join(directory, 'runner-failure.json');
      if (fs.existsSync(runnerFailurePath)) return {
        row_id: row.id, status: 'FAIL', valid: false, failure: json(runnerFailurePath),
      };
      const { result, completion } = validateCompletedPriorCase(
        output, row, planSha, manifestSha, manifest, { requireSuccessfulExit: false });
      if (completion.wrapper_timeout) {
        return {
          ...result, status: 'INCOMPLETE', valid: false,
          reason: `outer wrapper wait exceeded ${completion.wrapper_timeout_ms} ms`,
          completion: { wrapper_timeout: true, case_exit_code: completion.case_exit_code },
        };
      }
      if (completion.case_exit_code !== 0) {
        return {
          ...result, status: 'FAIL', valid: false,
          reason: `observed outer case exit was ${completion.case_exit_code}`,
          completion: { wrapper_timeout: false, case_exit_code: completion.case_exit_code, raw_file_count: completion.raw_file_count },
        };
      }
      return {
        ...result, status: 'PASS', valid: true,
        completion: {
          wrapper_timeout: false,
          case_exit_code: completion.case_exit_code,
          observed_exit_utc: completion.observed_exit_utc,
          raw_file_count: completion.raw_file_count,
          receipt_sha256: hash(path.join(directory, 'completion-receipt.json')),
        },
      };
    } catch (error) {
      return { row_id: row.id, status, valid: false, reason: error.message };
    }
  });
  const closeProof = campaignCloseProof ?? await getWp1CampaignCloseProof(manifest);
  const report = {
    schema: 2,
    finalization_contract: 'wp1-observed-outer-case-exit-v1',
    plan_sha256: planSha,
    manifest_sha256: manifestSha,
    per_run: perRun,
    ...summarizePairs(perRun, manifest.machine.qpc),
    campaign_close_proof: closeProof,
  };
  report.campaign_complete = perRun.length === 36 && perRun.every((run) => run.valid) &&
    report.pairs.length === 18 && report.pairs.every((pair) => pair.valid) && closeProof.status === 'VERIFIED';
  report.campaign_status = report.campaign_complete ? 'PASS' : 'INCOMPLETE';
  return report;
}

async function main(argv) {
  const [mode, planFile, planSha, manifestFile, manifestSha, output, rowId] = argv;
  assert((['case', 'diagnostic', 'continuation'].includes(mode) && argv.length === 7) ||
    (mode === 'paired' && argv.length === 6), 'invalid reporting command');
  assert(/^[0-9a-f]{64}$/.test(planSha) && /^[0-9a-f]{64}$/.test(manifestSha) &&
    hash(planFile) === planSha && hash(manifestFile) === manifestSha, 'approved plan or manifest hash mismatch');
  const plan = json(planFile);
  const manifest = json(manifestFile);
  const rows = pairedSessionOrder();
  assert(plan.profile === 'LeanNativePlaybackWp1V1' && plan.schema === 1 && plan.manifest_sha256 === manifestSha &&
    JSON.stringify(plan.rows) === JSON.stringify(rows) && manifest.profile === plan.profile &&
    manifest.schema === 1 && manifest.build_provenance === 'fresh_pinned_dist_build' &&
    path.resolve(output) === path.resolve(manifest.output_root), 'invalid approved plan/manifest bindings');
  if (mode === 'case' || mode === 'diagnostic' || mode === 'continuation') {
    const row = rows.find((candidate) => candidate.id === rowId);
    assert(row, 'unknown approved row');
    if (mode === 'continuation') {
      const { completion } = validateCompletedPriorCase(output, row, planSha, manifestSha, manifest);
      process.stdout.write(JSON.stringify({ row_id: row.id, continuation_valid: true,
        case_exit_code: completion.case_exit_code }) + '\n');
      return;
    }
    const result = readCase(output, row, planSha, manifestSha, manifest);
    if (mode === 'diagnostic') {
      // Read-only replay never contributes to campaign aggregation.
      process.stdout.write(JSON.stringify({ ...result, diagnostic_only: true, accepted_for_aggregation: false,
        historical_failure_record_present: fs.existsSync(path.join(output, row.id, 'failure.json')),
        historical_runner_failure_record_present: fs.existsSync(path.join(output, row.id, 'runner-failure.json')) }, null, 2) + '\n');
    } else {
      fs.writeFileSync(path.join(output, row.id, 'analysis.json'), JSON.stringify(result, null, 2) + '\n', { flag: 'wx' });
    }
    process.exitCode = result.valid ? 0 : 1;
    return;
  }
  const report = await buildPairedReport(output, planSha, manifestSha, manifest);
  process.stdout.write(JSON.stringify(report, null, 2) + '\n');
  process.exitCode = report.campaign_complete ? 0 : 1;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main(process.argv.slice(2)).catch((error) => {
    process.stderr.write(error.message + '\n');
    process.exitCode = 1;
  });
}
