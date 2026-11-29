import { existsSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { dirname, join, resolve } from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const desktopRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const repoRoot = resolve(desktopRoot, '../..');
const fallbackExecutable = join(repoRoot, 'target', 'debug', 'sky_desktop_shell.exe');

// The Cargo workspace lives at the repository root, so the desktop shell lands in
// the root `target/` directory. Resolve the layout through `cargo metadata` rather
// than hardcoding a workspace path. A failed probe yields the static fallback and
// is reported as a fallback, never as a discovered layout.
function workspaceTargetDirectory() {
  const metadata = spawnSync(
    'cargo',
    [
      'metadata',
      '--locked',
      '--no-deps',
      '--format-version',
      '1',
      '--manifest-path',
      join(repoRoot, 'Cargo.toml'),
    ],
    { cwd: repoRoot, encoding: 'utf8', windowsHide: true, timeout: 60_000 },
  );
  if (metadata.error || metadata.status !== 0) return null;
  try {
    const targetDirectory = JSON.parse(metadata.stdout).target_directory;
    return typeof targetDirectory === 'string' && targetDirectory ? targetDirectory : null;
  } catch {
    return null;
  }
}

function run(program, args, options = {}) {
  const result = spawnSync(program, args, {
    cwd: repoRoot,
    encoding: 'utf8',
    windowsHide: true,
    ...options,
  });
  return {
    ...result,
    stdout: result.stdout?.trim() ?? '',
    stderr: result.stderr?.trim() ?? '',
  };
}

function commandText(program, args, { allowEmpty = false } = {}) {
  const result = run(program, args);
  if (result.error || result.status !== 0 || (!allowEmpty && !result.stdout)) {
    const detail = result.error?.message ?? result.stderr ?? `exit code ${result.status}`;
    throw new Error(`${program} ${args.join(' ')} failed: ${detail}`);
  }
  return result.stdout;
}

function parseArgs(argv) {
  let explicitExecutable = null;
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index];
    if (arg === '--exe') {
      index += 1;
      if (!argv[index]) throw new Error('Missing value for --exe');
      explicitExecutable = resolve(desktopRoot, argv[index]);
    } else if (arg === '--help') {
      console.log('Usage: bun run dev:build-info [-- --exe <path>]');
      process.exit(0);
    } else {
      throw new Error(`Unknown argument: ${arg}`);
    }
  }
  if (explicitExecutable) {
    return {
      executable: explicitExecutable,
      explicitExecutable: true,
      expected: 'not-resolved (explicit --exe supplied)',
    };
  }
  const targetDirectory = workspaceTargetDirectory();
  if (targetDirectory) {
    const executable = join(targetDirectory, 'debug', 'sky_desktop_shell.exe');
    return { executable, explicitExecutable: false, expected: `${executable} (discovered)` };
  }
  return {
    executable: fallbackExecutable,
    explicitExecutable: false,
    expected: `${fallbackExecutable} (static fallback: cargo metadata unavailable)`,
  };
}

function normalizedCommit(value) {
  return value.toLowerCase().replace(/-dirty$/, '');
}

try {
  const parsedArgs = parseArgs(process.argv.slice(2));
  const { executable } = parsedArgs;
  const head = commandText('git', ['rev-parse', '--verify', 'HEAD']).toLowerCase();
  const dirty = commandText('git', ['status', '--porcelain'], { allowEmpty: true }).length > 0;
  const rustc = commandText('rustc', ['--version']);

  console.log(`repository_head: ${head}`);
  console.log(`worktree: ${dirty ? 'dirty' : 'clean'}`);
  console.log(`expected_debug_executable: ${parsedArgs.expected}`);
  console.log(`executable_checked: ${executable}`);
  console.log(`rustc: ${rustc}`);

  let failed = false;
  let incomplete = false;
  if (!existsSync(executable)) {
    const state = parsedArgs.explicitExecutable ? 'FAIL' : 'INCOMPLETE';
    console.log(`embedded_build_info: ${state} (executable does not exist)`);
    failed = parsedArgs.explicitExecutable;
    incomplete = !parsedArgs.explicitExecutable;
  } else {
    const result = run(executable, ['--selftest-build-info'], { timeout: 30_000 });
    if (result.error || result.status !== 0) {
      const detail = result.error?.message ?? result.stderr ?? `exit code ${result.status}`;
      console.log(`embedded_build_info: FAIL (${detail})`);
      failed = true;
    } else {
      try {
        const metadata = JSON.parse(result.stdout);
        const embedded = String(metadata.native_build_commit ?? '');
        console.log(`embedded_native_build_commit: ${embedded || 'missing'}`);
        if (normalizedCommit(embedded) !== head) {
          console.log(`freshness: FAIL (embedded commit does not match HEAD ${head})`);
          failed = true;
        } else {
          console.log('freshness: PASS (embedded commit matches HEAD)');
        }
      } catch (error) {
        console.log(`embedded_build_info: FAIL (invalid JSON: ${error.message})`);
        failed = true;
      }
    }
  }

  const result = failed ? 'FAIL' : incomplete ? 'INCOMPLETE' : 'PASS';
  console.log(`result: ${result}`);
  process.exitCode = failed ? 1 : incomplete ? 2 : 0;
} catch (error) {
  console.error(`build freshness diagnostic failed: ${error.message}`);
  process.exitCode = 1;
}
