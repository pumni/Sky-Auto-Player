import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { readBunPin } from '../../../scripts/bun-pin.mjs';
import { readRustPin, verifyInstalledRust } from '../../../scripts/rust-pin.mjs';
import { assertCleanCommittedWorktree } from './profile-provenance.mjs';

const VALID_PROFILES = new Set(['debug', 'release', 'dist']);

export function buildAndWriteProfileReceipt({
  root,
  outputPath,
  profile = 'debug',
  runGit,
  runCommand = (cmd, args, cwd) => spawnSync(cmd, args, { cwd, stdio: 'inherit' }),
  computeExeSha256 = (path) => createHash('sha256').update(readFileSync(path)).digest('hex'),
  rustPin = readRustPin(root).channel,
  bunPin = readBunPin(root),
  skipRustCheck = false,
}) {
  if (!VALID_PROFILES.has(profile)) {
    throw new Error(`Unsupported build profile '${profile}'; expected debug, release, or dist.`);
  }
  const output = resolve(outputPath);
  if (existsSync(output)) {
    throw new Error(`Refusing to overwrite existing build receipt: ${output}`);
  }
  if (!skipRustCheck) {
    verifyInstalledRust(rustPin, process.env, root);
  }

  const before = assertCleanCommittedWorktree(root, runGit);

  const cargoArgs = [
    'build',
    '--manifest-path',
    'apps/desktop/src-tauri/Cargo.toml',
    '--locked',
    '--features',
    'packaged-assets',
    '--bin',
    'sky_desktop_shell',
    ...(profile === 'debug' ? [] : ['--profile', profile]),
  ];
  const buildCommand = `cargo ${cargoArgs.join(' ')}`;
  const buildResult = runCommand('cargo', cargoArgs, root);
  if (buildResult.error) {
    throw new Error(`Native build failed to start: ${buildResult.error.message}`);
  }
  if (buildResult.status !== 0) {
    throw new Error(`Native build failed with exit code ${buildResult.status}`);
  }

  // Recheck clean committed worktree after build (never silently restore dirty manifests).
  const after = assertCleanCommittedWorktree(root, runGit);
  if (after.sourceHead !== before.sourceHead || after.desktopTree !== before.desktopTree) {
    throw new Error('Source HEAD or desktop tree changed during build; refusing to issue receipt.');
  }

  const exe = resolve(join(root, 'target', profile, 'sky_desktop_shell.exe'));
  if (!existsSync(exe)) {
    throw new Error(`Expected built executable was not produced: ${exe}`);
  }
  const exeSha256 = computeExeSha256(exe);

  const receipt = {
    source_head: after.sourceHead,
    desktop_tree: after.desktopTree,
    source_branch: after.sourceBranch,
    source_worktree_clean: true,
    build_command: buildCommand,
    build_profile: profile,
    executable: exe,
    executable_sha256: exeSha256,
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
      'Usage: node scripts/build-profile-receipt.mjs --output=<path> [--profile=debug|release|dist]',
    );
  }
  const receipt = buildAndWriteProfileReceipt({
    root,
    outputPath: options.output,
    profile: options.profile ?? 'debug',
  });
  console.log(
    `Wrote verified build receipt to ${resolve(options.output)} (${receipt.executable_sha256})`,
  );
}
