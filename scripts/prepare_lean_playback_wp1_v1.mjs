// This versioned PlanOnly generator has no receiver or sender launch path.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { pairedSessionOrder } from './lean_receive_only_v1.mjs';

const root = fileURLToPath(new URL('../', import.meta.url));
const baseline = '0efe856d28e624853a96b83b4f0fb2b9bbc60027';
const branch = 'refactor/lean-native-playback-core';
const git = (...args) => execFileSync('git', args, { cwd: root, encoding: 'utf8' }).trim();
const sha256 = (path) => createHash('sha256').update(readFileSync(path)).digest('hex');

try {
  const args = process.argv.slice(2);
  if (args.length !== 3 || args[0] !== 'PlanOnly') {
    throw new Error('usage: node scripts/prepare_lean_playback_wp1_v1.mjs PlanOnly <dist-sender> <dist-minimal-receiver>');
  }
  const sourceRevision = git('rev-parse', 'HEAD');
  const sourceTree = git('rev-parse', 'HEAD^{tree}');
  const assertClean = () => {
    if (git('branch', '--show-current') !== branch || git('rev-parse', 'HEAD') !== sourceRevision ||
        git('status', '--porcelain=v1', '--untracked-files=all') !== '') {
      throw new Error('PlanOnly requires a stable clean checkout of the shared WP1 branch');
    }
  };
  assertClean();
  git('merge-base', '--is-ancestor', baseline, sourceRevision);
  git('diff', '--exit-code', baseline, sourceRevision, '--', 'Cargo.lock', 'rust-toolchain.toml');
  const files = [
    'Cargo.lock', 'rust-toolchain.toml', 'scripts/native_acceptance_sink.ps1',
    'scripts/run_native_acceptance_case.ps1', 'scripts/analyze_chord_reception.mjs',
    'scripts/lean_receive_only_v1.mjs', 'scripts/prepare_lean_playback_wp1_v1.mjs',
  ];
  const [sender, minimal] = args.slice(1).map((path) => {
    const bytes = readFileSync(path);
    if (bytes.length < 2 || bytes[0] !== 0x4d || bytes[1] !== 0x5a) {
      throw new Error('expected a Windows PE artifact');
    }
    return createHash('sha256').update(bytes).digest('hex');
  });
  const plan = {
    schema: 1,
    profile: 'LeanNativePlaybackWp1V1',
    mode: 'PlanOnly',
    execution_authorized: false,
    native_status: 'NOT RUN',
    build_provenance: 'supplied_artifacts_hash_only',
    baseline,
    branch,
    source_revision: sourceRevision,
    source_tree: sourceTree,
    sender_sha256: sender,
    minimal_receiver_sha256: minimal,
    file_sha256: Object.fromEntries(files.map((path) => [path, sha256(new URL('../' + path, import.meta.url))])),
    workload: { fps: 60, margin_us: 500, hold_us: 17167, cadence_us: 100000, onsets: 150, observer: true },
    controls: { host: 'same machine and boot', layout: 'ENG US', ime: 'non-composition, record independently of HKL', load: 'quiet', ac: 'same state' },
    sessions: pairedSessionOrder(),
  };
  assertClean();
  process.stdout.write(JSON.stringify(plan, null, 2) + '\n');
} catch (error) {
  process.stderr.write(error.message + '\n');
  process.exitCode = 1;
}
