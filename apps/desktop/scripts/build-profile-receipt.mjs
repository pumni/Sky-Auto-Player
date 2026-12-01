import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { assertBunVersion, readBunPin } from '../../../scripts/bun-pin.mjs';
import { readRustPin, verifyInstalledRust } from '../../../scripts/rust-pin.mjs';
import { assertCleanCommittedWorktree, computeDirectoryDigest } from './profile-provenance.mjs';

const VALID_PROFILES = new Set(['debug', 'release', 'dist']);

function extractCargoExecutable(stdout) {
  let executable = null;
  for (const line of (stdout ?? '').split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed.startsWith('{')) continue;
    try {
      const msg = JSON.parse(trimmed);
      if (
        msg.reason === 'compiler-artifact' &&
        msg.target?.name === 'sky_desktop_shell' &&
        typeof msg.executable === 'string' &&
        msg.executable.length > 0
      ) {
        executable = msg.executable;
      }
    } catch {
      // Ignore non-JSON lines.
    }
  }
  return executable;
}

export function buildAndWriteProfileReceipt({
  root,
  outputPath,
  profile = 'debug',
  bunExe = 'bun',
  env = process.env,
  runGit,
  runCommand = (cmd, args, cwd, capture = false) =>
    spawnSync(cmd, args, {
      cwd,
      env,
      encoding: 'utf8',
      stdio: capture ? ['ignore', 'pipe', 'pipe'] : 'inherit',
    }),
  computeExeSha256 = (path) => createHash('sha256').update(readFileSync(path)).digest('hex'),
  rustPin = readRustPin(root).channel,
  bunPin = readBunPin(root),
  skipRustCheck = false,
}) {
  if (!VALID_PROFILES.has(profile)) {
    throw new Error(`Unsupported build profile '${profile}'; expected debug, release, or dist.`);
  }
  if (env.CARGO_TARGET_DIR || env.TAURI_CONFIG) {
    throw new Error(
      'Refusing receipt build with inherited CARGO_TARGET_DIR or TAURI_CONFIG environment override.',
    );
  }
  const output = resolve(outputPath);
  if (existsSync(output)) {
    throw new Error(`Refusing to overwrite existing build receipt: ${output}`);
  }

  // Verify actual invoked Bun binary version against repository pin.
  const bunVersionResult = runCommand(bunExe, ['--version'], root, true);
  if (bunVersionResult.error || bunVersionResult.status !== 0) {
    throw new Error(
      `Failed to verify invoked Bun binary (${bunExe}): ${bunVersionResult.error?.message ?? bunVersionResult.stderr ?? ''}`,
    );
  }
  const actualBunVersion = (bunVersionResult.stdout ?? '').trim();
  assertBunVersion(actualBunVersion, bunPin);

  if (!skipRustCheck) {
    verifyInstalledRust(rustPin, env, root);
  }

  const before = assertCleanCommittedWorktree(root, runGit);

  // Clean any stale ignored dist/ assets before rebuilding frontend from exact checkout.
  const desktopDir = join(root, 'apps', 'desktop');
  const distDir = join(desktopDir, 'dist');
  if (existsSync(distDir)) {
    rmSync(distDir, { recursive: true, force: true });
  }

  const frontendBuildCommand = `${bunExe} run build`;
  const frontendResult = runCommand(bunExe, ['run', 'build'], desktopDir, false);
  if (frontendResult.error) {
    throw new Error(`Frontend build failed to start: ${frontendResult.error.message}`);
  }
  if (frontendResult.status !== 0) {
    throw new Error(`Frontend build failed with exit code ${frontendResult.status}`);
  }
  const distDigest = computeDirectoryDigest(distDir);
  const afterFrontend = assertCleanCommittedWorktree(root, runGit);
  if (
    afterFrontend.sourceHead !== before.sourceHead ||
    afterFrontend.desktopTree !== before.desktopTree
  ) {
    throw new Error('Source HEAD or desktop tree changed during frontend build.');
  }

  const cargoArgs = [
    'build',
    '--manifest-path',
    'apps/desktop/src-tauri/Cargo.toml',
    '--locked',
    '--features',
    'packaged-assets',
    '--bin',
    'sky_desktop_shell',
    '--message-format=json-render-diagnostics',
    ...(profile === 'debug' ? [] : ['--profile', profile]),
  ];
  const buildCommand = `cargo ${cargoArgs.join(' ')}`;
  const buildResult = runCommand('cargo', cargoArgs, root, true);
  if (buildResult.error) {
    throw new Error(`Native build failed to start: ${buildResult.error.message}`);
  }
  if (buildResult.status !== 0) {
    throw new Error(
      `Native build failed with exit code ${buildResult.status}: ${(buildResult.stderr ?? '').slice(-2000)}`,
    );
  }

  const reportedExe = extractCargoExecutable(buildResult.stdout);
  if (!reportedExe) {
    throw new Error(
      'Cargo JSON output did not report a built sky_desktop_shell executable artifact; refusing to guess an executable path.',
    );
  }

  // Recheck clean committed worktree after build (never silently restore dirty manifests).
  const after = assertCleanCommittedWorktree(root, runGit);
  if (after.sourceHead !== before.sourceHead || after.desktopTree !== before.desktopTree) {
    throw new Error('Source HEAD or desktop tree changed during build; refusing to issue receipt.');
  }

  const exe = resolve(reportedExe);
  if (!existsSync(exe)) {
    throw new Error(`Cargo-reported executable does not exist: ${exe}`);
  }
  const exeSha256 = computeExeSha256(exe);

  const receipt = {
    source_head: after.sourceHead,
    desktop_tree: after.desktopTree,
    source_branch: after.sourceBranch,
    source_worktree_clean: true,
    frontend_build_command: frontendBuildCommand,
    frontend_dist_sha256: distDigest.sha256,
    frontend_dist_file_count: distDigest.fileCount,
    build_command: buildCommand,
    build_profile: profile,
    executable: exe,
    executable_sha256: exeSha256,
    actual_bun_version: actualBunVersion,
    rust_pin: rustPin,
    bun_pin: bunPin,
    built_at_utc: new Date().toISOString(),
  };

  mkdirSync(dirname(output), { recursive: true });
  writeFileSync(output, `${JSON.stringify(receipt, null, 2)}\n`, { flag: 'wx' });
  return receipt;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const root = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');
  const options = Object.fromEntries(
    process.argv.slice(2).map((arg) => arg.replace(/^--/, '').split('=')),
  );
  if (!options.output) {
    throw new Error(
      'Usage: node scripts/build-profile-receipt.mjs --output=<path> [--profile=debug|release|dist] [--bun-exe=<path>]',
    );
  }
  const receipt = buildAndWriteProfileReceipt({
    root,
    outputPath: options.output,
    profile: options.profile ?? 'debug',
    bunExe: options['bun-exe'] ?? 'bun',
  });
  console.log(
    `Wrote verified build receipt to ${resolve(options.output)} (dist=${receipt.frontend_dist_sha256.slice(0, 12)}, exe=${receipt.executable_sha256.slice(0, 12)})`,
  );
}
