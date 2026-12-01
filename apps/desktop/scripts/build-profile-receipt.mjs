import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, delimiter, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { assertBunVersion, readBunPin } from '../../../scripts/bun-pin.mjs';
import { readRustPin, verifyInstalledRust } from '../../../scripts/rust-pin.mjs';
import { assertCleanCommittedWorktree, computeDirectoryDigest } from './profile-provenance.mjs';

const VALID_PROFILES = new Set(['debug', 'release', 'dist']);
const FORBIDDEN_ENV_OVERRIDES = [
  'CARGO_TARGET_DIR',
  'TAURI_CONFIG',
  'SKY_CI_SOURCE_SHA',
  'GITHUB_SHA',
  'SKY_NATIVE_BUILD_COMMIT',
  'SKY_NATIVE_DIRTY_WORKTREE',
  'SKY_NATIVE_SOURCE_FINGERPRINT',
  'RUSTC',
  'RUSTC_WRAPPER',
  'RUSTC_WORKSPACE_WRAPPER',
  'CARGO_BUILD_RUSTC',
  'CARGO_BUILD_RUSTC_WRAPPER',
  'CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER',
  'RUSTUP_TOOLCHAIN',
  'SKY_DESKTOP_RESTART_SELFTEST',
];

function buildControlledEnv(baseEnv, bunExe) {
  const nextEnv = { ...baseEnv };
  if (bunExe.includes('/') || bunExe.includes('\\')) {
    const bunDir = dirname(resolve(bunExe));
    const currentPath = nextEnv.PATH ?? nextEnv.Path ?? '';
    const mergedPath = currentPath ? `${bunDir}${delimiter}${currentPath}` : bunDir;
    nextEnv.PATH = mergedPath;
    if ('Path' in nextEnv) nextEnv.Path = mergedPath;
  }
  return nextEnv;
}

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
  runCommand = (cmd, args, cwd, capture = false, commandEnv = env) =>
    spawnSync(cmd, args, {
      cwd,
      env: commandEnv,
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024,
      windowsHide: true,
      ...(args[0] === '--selftest-build-info' ? { timeout: 30_000 } : {}),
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
  const presentOverrides = Object.keys(env).filter((key) =>
    FORBIDDEN_ENV_OVERRIDES.includes(key.toUpperCase()),
  );
  if (presentOverrides.length > 0) {
    throw new Error(
      `Refusing receipt build with inherited environment override(s): ${presentOverrides.join(', ')}`,
    );
  }
  const output = resolve(outputPath);
  if (existsSync(output)) {
    throw new Error(`Refusing to overwrite existing build receipt: ${output}`);
  }

  const childEnv = buildControlledEnv(env, bunExe);

  // Verify actual invoked Bun binary version against repository pin.
  const bunVersionResult = runCommand(bunExe, ['--version'], root, true, childEnv);
  if (bunVersionResult.error || bunVersionResult.status !== 0) {
    throw new Error(
      `Failed to verify invoked Bun binary (${bunExe}): ${bunVersionResult.error?.message ?? bunVersionResult.stderr ?? ''}`,
    );
  }
  const actualBunVersion = (bunVersionResult.stdout ?? '').trim();
  assertBunVersion(actualBunVersion, bunPin);

  if (!skipRustCheck) {
    verifyInstalledRust(rustPin, childEnv, root);
  }

  const before = assertCleanCommittedWorktree(root, runGit);

  // Install frozen frontend dependencies with pinned Bun before building web assets.
  const desktopDir = join(root, 'apps', 'desktop');
  const frontendInstallCommand = `${bunExe} install --frozen-lockfile`;
  const installResult = runCommand(
    bunExe,
    ['install', '--frozen-lockfile'],
    desktopDir,
    false,
    childEnv,
  );
  if (installResult.error) {
    throw new Error(`Frontend frozen install failed to start: ${installResult.error.message}`);
  }
  if (installResult.status !== 0) {
    throw new Error(`Frontend frozen install failed with exit code ${installResult.status}`);
  }

  // Clean any stale ignored dist/ assets before rebuilding frontend from exact checkout.
  const distDir = join(desktopDir, 'dist');
  if (existsSync(distDir)) {
    rmSync(distDir, { recursive: true, force: true });
  }

  const frontendBuildCommand = `${bunExe} run build`;
  const frontendResult = runCommand(bunExe, ['run', 'build'], desktopDir, false, childEnv);
  if (frontendResult.error) {
    throw new Error(`Frontend build failed to start: ${frontendResult.error.message}`);
  }
  if (frontendResult.status !== 0) {
    throw new Error(`Frontend build failed with exit code ${frontendResult.status}`);
  }
  const distDigestBeforeNative = computeDirectoryDigest(distDir);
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
  const nativeEnv = {
    ...childEnv,
    SKY_NATIVE_BUILD_COMMIT: before.sourceHead,
    SKY_NATIVE_DIRTY_WORKTREE: 'false',
  };
  const buildResult = runCommand('cargo', cargoArgs, root, true, nativeEnv);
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

  // Re-verify dist/ digest after native build so post-build asset mutation cannot qualify.
  const distDigestAfterNative = computeDirectoryDigest(distDir);
  if (
    distDigestAfterNative.sha256 !== distDigestBeforeNative.sha256 ||
    distDigestAfterNative.fileCount !== distDigestBeforeNative.fileCount
  ) {
    throw new Error(
      `Frontend dist/ assets mutated during native build (before=${distDigestBeforeNative.sha256}, after=${distDigestAfterNative.sha256}).`,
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
  // The existing metadata-only selftest exits before opening the desktop or starting playback.
  // Check the actual artifact, rather than treating injected build environment as proof.
  const metadataResult = runCommand(exe, ['--selftest-build-info'], root, true, childEnv);
  if (metadataResult.error || metadataResult.status !== 0) {
    throw new Error(
      `Native build-info selftest failed: ${metadataResult.error?.message ?? metadataResult.stderr ?? metadataResult.status}`,
    );
  }
  let metadata;
  try {
    metadata = JSON.parse((metadataResult.stdout ?? '').trim());
  } catch (error) {
    throw new Error('Native build-info selftest returned invalid JSON.', { cause: error });
  }
  if (
    metadata?.schema_version !== 1 ||
    metadata.native_build_commit !== before.sourceHead ||
    typeof metadata.rustc_version !== 'string' ||
    metadata.rustc_version.split(/\s+/)[0] !== 'rustc' ||
    metadata.rustc_version.split(/\s+/)[1] !== rustPin
  ) {
    throw new Error('Native build-info selftest does not match committed source or Rust pin.');
  }
  if (computeExeSha256(exe) !== exeSha256) {
    throw new Error('Native executable changed during build-info verification.');
  }
  const verified = assertCleanCommittedWorktree(root, runGit);
  if (verified.sourceHead !== before.sourceHead || verified.desktopTree !== before.desktopTree) {
    throw new Error('Source changed during native build-info verification.');
  }

  const receipt = {
    source_head: after.sourceHead,
    desktop_tree: after.desktopTree,
    source_branch: after.sourceBranch,
    source_worktree_clean: true,
    frontend_install_command: frontendInstallCommand,
    frontend_build_command: frontendBuildCommand,
    frontend_dist_sha256: distDigestAfterNative.sha256,
    frontend_dist_file_count: distDigestAfterNative.fileCount,
    native_build_commit: metadata.native_build_commit,
    native_rustc_version: metadata.rustc_version,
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
