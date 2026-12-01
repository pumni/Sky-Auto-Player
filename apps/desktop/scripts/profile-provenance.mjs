import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { readBunPin } from '../../../scripts/bun-pin.mjs';
import { readRustPin } from '../../../scripts/rust-pin.mjs';

const SHA_40_PATTERN = /^[0-9a-f]{40}$/i;
const SHA_256_PATTERN = /^[0-9a-f]{64}$/i;

function defaultRunGit(root, args) {
  return spawnSync('git', args, { cwd: root, encoding: 'utf8' });
}

export function requireGitSuccess(runGit, root, args, label) {
  const result = runGit(root, args);
  if (result.error) {
    throw new Error(`Cannot verify ${label} (git ${args.join(' ')}): ${result.error.message}`);
  }
  if (result.status !== 0) {
    throw new Error(
      `Cannot verify ${label} (git ${args.join(' ')} exited ${result.status}): ${(result.stderr ?? '').trim()}`,
    );
  }
  return (result.stdout ?? '').trim();
}

export function assertCleanCommittedWorktree(root, runGit = defaultRunGit) {
  const sourceHead = requireGitSuccess(runGit, root, ['rev-parse', 'HEAD'], 'source HEAD');
  if (!SHA_40_PATTERN.test(sourceHead)) {
    throw new Error(`Invalid committed HEAD SHA: ${sourceHead}`);
  }
  const desktopTree = requireGitSuccess(
    runGit,
    root,
    ['rev-parse', 'HEAD:apps/desktop'],
    'desktop tree SHA',
  );
  if (!SHA_40_PATTERN.test(desktopTree)) {
    throw new Error(`Invalid desktop tree SHA: ${desktopTree}`);
  }
  const rawBranch = requireGitSuccess(
    runGit,
    root,
    ['branch', '--show-current'],
    'source branch metadata',
  );
  const sourceBranch = rawBranch || 'DETACHED';
  const statusOutput = requireGitSuccess(
    runGit,
    root,
    ['status', '--porcelain=v1'],
    'source worktree status',
  );
  if (statusOutput !== '') {
    throw new Error(
      `Profile requires a clean committed worktree with no tracked or untracked changes; branch=${sourceBranch} status=${statusOutput}`,
    );
  }
  return { sourceHead, desktopTree, sourceBranch };
}

export function computeDirectoryDigest(dirPath) {
  const resolvedRoot = resolve(dirPath);
  if (!existsSync(resolvedRoot)) {
    throw new Error(`Directory does not exist for digest: ${resolvedRoot}`);
  }
  const files = [];
  const walk = (current) => {
    for (const entry of readdirSync(current).sort()) {
      const full = join(current, entry);
      const stats = statSync(full);
      if (stats.isDirectory()) {
        walk(full);
      } else if (stats.isFile()) {
        files.push(full);
      }
    }
  };
  walk(resolvedRoot);
  if (files.length === 0) {
    throw new Error(`Frontend dist directory is empty: ${resolvedRoot}`);
  }
  const hash = createHash('sha256');
  for (const file of files) {
    const rel = relative(resolvedRoot, file).replace(/\\/g, '/');
    const fileDigest = createHash('sha256').update(readFileSync(file)).digest('hex');
    hash.update(`${rel}:${fileDigest}\n`);
  }
  return {
    fileCount: files.length,
    sha256: hash.digest('hex'),
  };
}

function readAndValidateBuildReceipt(receiptPath, actual) {
  const resolved = resolve(receiptPath);
  if (!existsSync(resolved)) {
    throw new Error(`Build receipt does not exist: ${resolved}`);
  }
  let parsed;
  try {
    parsed = JSON.parse(readFileSync(resolved, 'utf8'));
  } catch (error) {
    throw new Error(
      `Build receipt is not valid JSON (${resolved}): ${error instanceof Error ? error.message : String(error)}`,
      { cause: error },
    );
  }
  if (!parsed || typeof parsed !== 'object') {
    throw new Error(`Build receipt must be a JSON object: ${resolved}`);
  }
  const requiredFields = [
    'source_head',
    'desktop_tree',
    'frontend_install_command',
    'frontend_build_command',
    'frontend_dist_sha256',
    'executable_sha256',
    'build_command',
    'build_profile',
    'actual_bun_version',
    'native_build_commit',
    'native_rustc_version',
    'rust_pin',
    'bun_pin',
  ];
  for (const field of requiredFields) {
    if (typeof parsed[field] !== 'string' || parsed[field].trim() === '') {
      throw new Error(`Build receipt is missing required field '${field}': ${resolved}`);
    }
  }
  if (parsed.source_worktree_clean !== true) {
    throw new Error(`Build receipt source_worktree_clean must be true: ${resolved}`);
  }
  if (
    typeof parsed.frontend_dist_file_count !== 'number' ||
    !Number.isInteger(parsed.frontend_dist_file_count) ||
    parsed.frontend_dist_file_count <= 0
  ) {
    throw new Error(
      `Build receipt frontend_dist_file_count must be a positive integer: ${resolved}`,
    );
  }
  if (!SHA_40_PATTERN.test(parsed.source_head)) {
    throw new Error(`Build receipt source_head is not a valid 40-hex SHA: ${parsed.source_head}`);
  }
  if (!SHA_40_PATTERN.test(parsed.desktop_tree)) {
    throw new Error(`Build receipt desktop_tree is not a valid 40-hex SHA: ${parsed.desktop_tree}`);
  }
  if (!SHA_256_PATTERN.test(parsed.frontend_dist_sha256)) {
    throw new Error(
      `Build receipt frontend_dist_sha256 is not a valid 64-hex digest: ${parsed.frontend_dist_sha256}`,
    );
  }
  if (!SHA_256_PATTERN.test(parsed.executable_sha256)) {
    throw new Error(
      `Build receipt executable_sha256 is not a valid 64-hex digest: ${parsed.executable_sha256}`,
    );
  }
  if (parsed.source_head.toLowerCase() !== actual.sourceHead.toLowerCase()) {
    throw new Error(
      `Build receipt source_head (${parsed.source_head}) does not match committed HEAD (${actual.sourceHead})`,
    );
  }
  if (parsed.desktop_tree.toLowerCase() !== actual.desktopTree.toLowerCase()) {
    throw new Error(
      `Build receipt desktop_tree (${parsed.desktop_tree}) does not match HEAD:apps/desktop (${actual.desktopTree})`,
    );
  }
  if (parsed.executable_sha256.toLowerCase() !== actual.exeSha256.toLowerCase()) {
    throw new Error(
      `Build receipt executable_sha256 (${parsed.executable_sha256}) does not match executable digest (${actual.exeSha256})`,
    );
  }
  if (parsed.rust_pin !== actual.rustPin) {
    throw new Error(
      `Build receipt rust_pin (${parsed.rust_pin}) does not match repository pin (${actual.rustPin})`,
    );
  }
  if (!['debug', 'release', 'dist'].includes(parsed.build_profile)) {
    throw new Error(`Build receipt build_profile is unsupported: ${parsed.build_profile}`);
  }
  if (parsed.native_build_commit !== actual.sourceHead) {
    throw new Error('Build receipt native_build_commit does not match committed HEAD.');
  }
  if (
    parsed.native_rustc_version.split(/\s+/)[0] !== 'rustc' ||
    parsed.native_rustc_version.split(/\s+/)[1] !== actual.rustPin
  ) {
    throw new Error('Build receipt native_rustc_version does not match repository Rust pin.');
  }
  if (parsed.bun_pin !== actual.bunPin) {
    throw new Error(
      `Build receipt bun_pin (${parsed.bun_pin}) does not match repository pin (${actual.bunPin})`,
    );
  }
  if (parsed.actual_bun_version !== actual.bunPin) {
    throw new Error(
      `Build receipt actual_bun_version (${parsed.actual_bun_version}) does not match repository pin (${actual.bunPin})`,
    );
  }
  return {
    path: resolved,
    ...parsed,
  };
}

/**
 * Fail-closed provenance verification for qualifying desktop profiling runs.
 * Requires a build receipt binding freshly built frontend assets and exact executable digest
 * to committed source HEAD, desktop tree, build commands/profile, and tool pins.
 */
export function verifyProfileProvenance({
  root,
  exe,
  buildReceiptPath,
  expectedSourceSha,
  runGit = defaultRunGit,
  computeExeSha256 = (path) => createHash('sha256').update(readFileSync(path)).digest('hex'),
  rustPin = readRustPin(root).channel,
  bunPin = readBunPin(root),
}) {
  if (!exe || !existsSync(exe)) {
    throw new Error(`Tauri shell is missing: ${exe}`);
  }

  const { sourceHead, desktopTree, sourceBranch } = assertCleanCommittedWorktree(root, runGit);

  const exeSha256 = computeExeSha256(exe);
  if (!SHA_256_PATTERN.test(exeSha256)) {
    throw new Error(`Invalid executable SHA-256 digest: ${exeSha256}`);
  }

  const hasReceipt = typeof buildReceiptPath === 'string' && buildReceiptPath.trim() !== '';
  if (!hasReceipt) {
    throw new Error(
      'Qualifying profile runs require --build-receipt=<path> binding freshly built frontend assets and executable digest to committed source; --expected-source-sha alone is not a substitute.',
    );
  }

  const buildReceipt = readAndValidateBuildReceipt(buildReceiptPath, {
    sourceHead,
    desktopTree,
    exeSha256,
    rustPin,
    bunPin,
  });

  const trimmedExpectedSha =
    typeof expectedSourceSha === 'string' && expectedSourceSha.trim() !== ''
      ? expectedSourceSha.trim()
      : null;
  if (trimmedExpectedSha) {
    if (!SHA_40_PATTERN.test(trimmedExpectedSha)) {
      throw new Error(
        `--expected-source-sha must be a full 40-character git SHA: ${trimmedExpectedSha}`,
      );
    }
    if (trimmedExpectedSha.toLowerCase() !== sourceHead.toLowerCase()) {
      throw new Error(
        `Committed HEAD (${sourceHead}) does not match --expected-source-sha (${trimmedExpectedSha})`,
      );
    }
  }

  return {
    source_head: sourceHead,
    desktop_tree: desktopTree,
    source_branch: sourceBranch,
    source_worktree_clean: true,
    expected_source_sha: trimmedExpectedSha ?? buildReceipt.source_head,
    executable: resolve(exe),
    executable_sha256: exeSha256,
    rust_pin: rustPin,
    bun_pin: bunPin,
    build_receipt: buildReceipt,
  };
}
