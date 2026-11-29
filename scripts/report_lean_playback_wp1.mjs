import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { analyzePilotRun, extractExactIntegerField, summarizeTicks } from './analyze_chord_reception.mjs';
import { pairedSessionOrder } from './lean_receive_only_v1.mjs';

const read = (file) => fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, '');
const json = (file) => JSON.parse(read(file));
const hash = (file) => createHash('sha256').update(fs.readFileSync(file)).digest('hex');

function assert(condition, reason) {
  if (!condition) throw new Error(reason);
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
  assert(attempt.id === row.id && attempt.plan_sha256 === planSha256 && attempt.run_id === report.run_id,
    'attempt record is not bound to approved row and report');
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

function main(argv) {
  const [mode, planFile, planSha, manifestFile, manifestSha, output, rowId] = argv;
  assert((['case', 'diagnostic'].includes(mode) && argv.length === 7) ||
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
  if (mode === 'case' || mode === 'diagnostic') {
    const row = rows.find((candidate) => candidate.id === rowId);
    assert(row, 'unknown approved row');
    const result = readCase(output, row, planSha, manifestSha, manifest);
    if (mode === 'diagnostic') {
      // Read-only replay never contributes to campaign aggregation.
      process.stdout.write(JSON.stringify({ ...result, diagnostic_only: true, accepted_for_aggregation: false,
        historical_failure_record_present: fs.existsSync(path.join(output, row.id, 'failure.json')) }, null, 2) + '\n');
    } else {
      fs.writeFileSync(path.join(output, row.id, 'analysis.json'), JSON.stringify(result, null, 2) + '\n', { flag: 'wx' });
    }
    process.exitCode = result.valid ? 0 : 1;
    return;
  }
  const perRun = rows.map((row) => {
    let status = 'NOT RUN';
    try {
      const directory = path.join(output, row.id);
      if (!fs.existsSync(directory)) return { row_id: row.id, status, valid: false };
      status = 'INCOMPLETE';
      if (fs.existsSync(path.join(directory, 'failure.json'))) return {
        row_id: row.id, status: 'FAIL', valid: false, failure: json(path.join(directory, 'failure.json')),
      };
      const result = readCase(output, row, planSha, manifestSha, manifest);
      return { ...result, status: result.valid ? 'PASS' : 'FAIL' };
    } catch (error) {
      return { row_id: row.id, status, valid: false, reason: error.message };
    }
  });
  process.stdout.write(JSON.stringify({ schema: 1, plan_sha256: planSha, manifest_sha256: manifestSha,
    per_run: perRun, ...summarizePairs(perRun, manifest.machine.qpc) }, null, 2) + '\n');
  process.exitCode = perRun.every((run) => run.valid) ? 0 : 1;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try { main(process.argv.slice(2)); } catch (error) {
    process.stderr.write(error.message + '\n');
    process.exitCode = 1;
  }
}
