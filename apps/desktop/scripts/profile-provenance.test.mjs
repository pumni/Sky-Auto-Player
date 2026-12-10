import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { buildAndWriteProfileReceipt } from './build-profile-receipt.mjs';
import { verifyProfileProvenance } from './profile-provenance.mjs';

const HEAD_SHA = '4ecbf4d56ea50995bbab3aa00a9f040adfa291a8';
const TREE_SHA = '9b9f055a39e719fb30cadca59ca055da696992e2';
const DIST_DIGEST = 'd'.repeat(64);
const EXE_DIGEST = 'a'.repeat(64);

function makeTempFixture() {
  const dir = mkdtempSync(join(tmpdir(), 'sky-provenance-test-'));
  const exe = join(dir, 'sky_desktop_shell.exe');
  writeFileSync(exe, 'mock-exe-bytes');
  const receiptPath = join(dir, 'receipt.json');
  const validReceipt = {
    source_head: HEAD_SHA,
    desktop_tree: TREE_SHA,
    source_worktree_clean: true,
    frontend_install_command: 'bun install --frozen-lockfile',
    frontend_build_command: 'bun run build',
    frontend_dist_sha256: DIST_DIGEST,
    frontend_dist_file_count: 2,
    executable_sha256: EXE_DIGEST,
    build_command:
      'cargo build --manifest-path apps/desktop/src-tauri/Cargo.toml --locked --features packaged-assets --bin sky_desktop_shell --message-format=json-render-diagnostics',
    build_profile: 'debug',
    actual_bun_version: '1.4.5',
    native_build_commit: HEAD_SHA,
    native_rustc_version: 'rustc 1.99.1 (test compiler)',
    rust_pin: '1.99.1',
    bun_pin: '1.4.5',
  };
  writeFileSync(receiptPath, JSON.stringify(validReceipt));
  return { dir, exe, receiptPath, validReceipt };
}

function makeGitStub({
  head = HEAD_SHA,
  tree = TREE_SHA,
  branch = 'ui/modern-workbench',
  status = '',
  failCommand = null,
} = {}) {
  return (_root, args) => {
    const key = args.join(' ');
    if (failCommand === key) {
      return { status: 128, stdout: '', stderr: `forced failure for ${key}` };
    }
    if (key === 'rev-parse HEAD') return { status: 0, stdout: `${head}\n`, stderr: '' };
    if (key === 'rev-parse HEAD:apps/desktop')
      return { status: 0, stdout: `${tree}\n`, stderr: '' };
    if (key === 'branch --show-current') return { status: 0, stdout: `${branch}\n`, stderr: '' };
    if (key === 'status --porcelain=v1') return { status: 0, stdout: status, stderr: '' };
    throw new Error(`Unexpected git command: ${key}`);
  };
}

test('rejects stale or arbitrary binary with current clean HEAD and expectedSourceSha when build receipt is absent', () => {
  const { dir, exe } = makeTempFixture();
  try {
    assert.throws(
      () =>
        verifyProfileProvenance({
          root: dir,
          exe,
          expectedSourceSha: HEAD_SHA,
          runGit: makeGitStub({ branch: 'ui/modern-workbench' }),
          computeExeSha256: () => EXE_DIGEST,
          rustPin: '1.99.1',
          bunPin: '1.4.5',
        }),
      /require --build-receipt/,
    );
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('accepts any clean committed branch or detached HEAD with matching receipt including frontend dist digest', () => {
  const { dir, exe, receiptPath } = makeTempFixture();
  try {
    const result = verifyProfileProvenance({
      root: dir,
      exe,
      buildReceiptPath: receiptPath,
      expectedSourceSha: HEAD_SHA,
      runGit: makeGitStub({ branch: 'ui/modern-workbench' }),
      computeExeSha256: () => EXE_DIGEST,
      rustPin: '1.99.1',
      bunPin: '1.4.5',
    });
    assert.equal(result.source_head, HEAD_SHA);
    assert.equal(result.desktop_tree, TREE_SHA);
    assert.equal(result.source_branch, 'ui/modern-workbench');
    assert.equal(result.build_receipt.frontend_dist_sha256, DIST_DIGEST);

    const detached = verifyProfileProvenance({
      root: dir,
      exe,
      buildReceiptPath: receiptPath,
      runGit: makeGitStub({ branch: '' }),
      computeExeSha256: () => EXE_DIGEST,
      rustPin: '1.99.1',
      bunPin: '1.4.5',
    });
    assert.equal(detached.source_branch, 'DETACHED');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('fails closed on non-zero git exit codes and dirty or untracked worktree', () => {
  const { dir, exe, receiptPath } = makeTempFixture();
  try {
    for (const cmd of [
      'rev-parse HEAD',
      'rev-parse HEAD:apps/desktop',
      'branch --show-current',
      'status --porcelain=v1',
    ]) {
      assert.throws(
        () =>
          verifyProfileProvenance({
            root: dir,
            exe,
            buildReceiptPath: receiptPath,
            runGit: makeGitStub({ failCommand: cmd }),
            computeExeSha256: () => EXE_DIGEST,
            rustPin: '1.99.1',
            bunPin: '1.4.5',
          }),
        /Cannot verify/,
      );
    }

    for (const dirtyStatus of [
      ' M apps/desktop/src/app/App.tsx\n',
      '?? apps/desktop/untracked.tmp\n',
    ]) {
      assert.throws(
        () =>
          verifyProfileProvenance({
            root: dir,
            exe,
            buildReceiptPath: receiptPath,
            runGit: makeGitStub({ status: dirtyStatus }),
            computeExeSha256: () => EXE_DIGEST,
            rustPin: '1.99.1',
            bunPin: '1.4.5',
          }),
        /clean committed worktree/,
      );
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('rejects mismatched receipt fields including missing frontend_dist_sha256, wrong digest, or pins', () => {
  const { dir, exe, receiptPath, validReceipt } = makeTempFixture();
  try {
    const invalidCases = [
      [{ ...validReceipt, source_head: '0'.repeat(40) }, /source_head/],
      [{ ...validReceipt, desktop_tree: 'c'.repeat(40) }, /desktop_tree/],
      [{ ...validReceipt, source_worktree_clean: false }, /source_worktree_clean/],
      [{ ...validReceipt, frontend_install_command: '' }, /frontend_install_command/],
      [{ ...validReceipt, frontend_dist_sha256: '' }, /frontend_dist_sha256/],
      [{ ...validReceipt, frontend_dist_file_count: 0 }, /frontend_dist_file_count/],
      [{ ...validReceipt, frontend_build_command: '' }, /frontend_build_command/],
      [{ ...validReceipt, executable_sha256: 'b'.repeat(64) }, /executable_sha256/],
      [{ ...validReceipt, actual_bun_version: '1.4.4' }, /actual_bun_version/],
      [{ ...validReceipt, rust_pin: '1.98.0' }, /rust_pin/],
      [{ ...validReceipt, bun_pin: '1.4.4' }, /bun_pin/],
      [{ ...validReceipt, build_command: '' }, /build_command/],
      [{ ...validReceipt, build_profile: '' }, /build_profile/],
      [{ ...validReceipt, build_profile: 'unknown' }, /build_profile/],
      [{ ...validReceipt, native_build_commit: '0'.repeat(40) }, /native_build_commit/],
      [{ ...validReceipt, native_rustc_version: 'rustc 1.98.0' }, /native_rustc_version/],
    ];
    for (const [badReceipt, pattern] of invalidCases) {
      writeFileSync(receiptPath, JSON.stringify(badReceipt));
      assert.throws(
        () =>
          verifyProfileProvenance({
            root: dir,
            exe,
            buildReceiptPath: receiptPath,
            runGit: makeGitStub(),
            computeExeSha256: () => EXE_DIGEST,
            rustPin: '1.99.1',
            bunPin: '1.4.5',
          }),
        pattern,
      );
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('buildAndWriteProfileReceipt purges stale dist, fails on bad frontend/Cargo/env, and binds Cargo-reported exe', () => {
  const dir = mkdtempSync(join(tmpdir(), 'sky-receipt-build-test-'));
  try {
    const distDir = join(dir, 'apps', 'desktop', 'dist');
    const targetDebug = join(dir, 'target', 'debug');
    mkdirSync(distDir, { recursive: true });
    mkdirSync(targetDebug, { recursive: true });
    const staleFile = join(distDir, 'stale.js');
    writeFileSync(staleFile, 'stale-content');
    const exe = join(targetDebug, 'sky_desktop_shell.exe');
    const receiptOut = join(dir, 'out', 'receipt.json');

    // Rejects inherited provenance & compiler env overrides
    for (const overrideEnv of [
      { CARGO_TARGET_DIR: 'C:/elsewhere' },
      { SKY_NATIVE_BUILD_COMMIT: '0'.repeat(40) },
      { GITHUB_SHA: '0'.repeat(40) },
      { SKY_NATIVE_DIRTY_WORKTREE: 'true' },
      { SKY_NATIVE_SOURCE_FINGERPRINT: 'spoofed' },
      { RUSTUP_TOOLCHAIN: 'nightly' },
      { cargo_build_rustc: 'other-compiler' },
      { SKY_DESKTOP_RESTART_SELFTEST: '' },
    ]) {
      assert.throws(
        () =>
          buildAndWriteProfileReceipt({
            root: dir,
            outputPath: receiptOut,
            env: overrideEnv,
            runGit: makeGitStub(),
            rustPin: '1.99.1',
            bunPin: '1.4.5',
            skipRustCheck: true,
          }),
        /inherited environment override/,
      );
    }

    // Rejects failed frozen install
    assert.throws(
      () =>
        buildAndWriteProfileReceipt({
          root: dir,
          outputPath: receiptOut,
          env: {},
          runGit: makeGitStub(),
          runCommand: (_cmd, args) => {
            if (args[0] === '--version') return { status: 0, stdout: '1.4.5\n', stderr: '' };
            if (args[0] === 'install')
              return { status: 1, stdout: '', stderr: 'lockfile mismatch' };
            return { status: 0, stdout: '', stderr: '' };
          },
          rustPin: '1.99.1',
          bunPin: '1.4.5',
          skipRustCheck: true,
        }),
      /Frontend frozen install failed/,
    );

    // Rejects failed frontend build (and purges stale dist)
    assert.throws(
      () =>
        buildAndWriteProfileReceipt({
          root: dir,
          outputPath: receiptOut,
          env: {},
          runGit: makeGitStub(),
          runCommand: (_cmd, args) => {
            if (args[0] === '--version') return { status: 0, stdout: '1.4.5\n', stderr: '' };
            if (args[0] === 'install') return { status: 0, stdout: '', stderr: '' };
            if (args[0] === 'run') return { status: 1, stdout: '', stderr: 'vite failed' };
            return { status: 0, stdout: '', stderr: '' };
          },
          rustPin: '1.99.1',
          bunPin: '1.4.5',
          skipRustCheck: true,
        }),
      /Frontend build failed/,
    );
    assert.equal(existsSync(staleFile), false);

    // Rejects post-native dist asset mutation
    assert.throws(
      () =>
        buildAndWriteProfileReceipt({
          root: dir,
          outputPath: receiptOut,
          env: {},
          runGit: makeGitStub(),
          runCommand: (_cmd, args) => {
            if (args[0] === '--version') return { status: 0, stdout: '1.4.5\n', stderr: '' };
            if (args[0] === 'install') return { status: 0, stdout: '', stderr: '' };
            if (args[0] === 'run') {
              mkdirSync(distDir, { recursive: true });
              writeFileSync(join(distDir, 'index.html'), '<html>fresh</html>');
              return { status: 0, stdout: '', stderr: '' };
            }
            writeFileSync(exe, 'fresh-exe');
            writeFileSync(join(distDir, 'index.html'), '<html>mutated-after-cargo</html>');
            return {
              status: 0,
              stdout: `${JSON.stringify({ reason: 'compiler-artifact', target: { name: 'sky_desktop_shell' }, executable: exe })}\n`,
              stderr: '',
            };
          },
          rustPin: '1.99.1',
          bunPin: '1.4.5',
          skipRustCheck: true,
        }),
      /mutated during native build/,
    );

    // Rejects Cargo output missing sky_desktop_shell artifact
    assert.throws(
      () =>
        buildAndWriteProfileReceipt({
          root: dir,
          outputPath: receiptOut,
          env: {},
          runGit: makeGitStub(),
          runCommand: (_cmd, args) => {
            if (args[0] === '--version') return { status: 0, stdout: '1.4.5\n', stderr: '' };
            if (args[0] === 'install') return { status: 0, stdout: '', stderr: '' };
            if (args[0] === 'run') {
              mkdirSync(distDir, { recursive: true });
              writeFileSync(join(distDir, 'index.html'), '<html>fresh</html>');
              return { status: 0, stdout: '', stderr: '' };
            }
            return {
              status: 0,
              stdout: '{"reason":"build-finished","success":true}\n',
              stderr: '',
            };
          },
          rustPin: '1.99.1',
          bunPin: '1.4.5',
          skipRustCheck: true,
        }),
      /did not report a built sky_desktop_shell executable/,
    );

    // The same reported artifact must fail if its actual embedded metadata is stale.
    let capturedCargoEnv = null;
    let nativeCommit = '0'.repeat(40);
    const buildReceipt = () =>
      buildAndWriteProfileReceipt({
        root: dir,
        outputPath: receiptOut,
        env: {},
        runGit: makeGitStub(),
        runCommand: (cmd, args, _cwd, _capture, commandEnv) => {
          if (args[0] === '--version') return { status: 0, stdout: '1.4.5\n', stderr: '' };
          if (args[0] === 'install') return { status: 0, stdout: '', stderr: '' };
          if (args[0] === 'run') {
            mkdirSync(distDir, { recursive: true });
            writeFileSync(join(distDir, 'index.html'), '<html>fresh</html>');
            return { status: 0, stdout: '', stderr: '' };
          }
          if (args[0] === '--selftest-build-info') {
            assert.equal(cmd, exe);
            return {
              status: 0,
              stdout: JSON.stringify({
                schema_version: 1,
                native_build_commit: nativeCommit,
                rustc_version: 'rustc 1.99.1 (test compiler)',
              }),
              stderr: '',
            };
          }
          if (cmd === 'cargo') capturedCargoEnv = commandEnv;
          writeFileSync(exe, 'fresh-exe');
          return {
            status: 0,
            stdout: `${JSON.stringify({ reason: 'compiler-artifact', target: { name: 'sky_desktop_shell' }, executable: exe })}\n`,
            stderr: '',
          };
        },
        computeExeSha256: () => EXE_DIGEST,
        rustPin: '1.99.1',
        bunPin: '1.4.5',
        skipRustCheck: true,
      });
    assert.throws(buildReceipt, /Native build-info selftest does not match/);
    assert.equal(existsSync(receiptOut), false);
    nativeCommit = HEAD_SHA;
    const receipt = buildReceipt();
    assert.equal(receipt.source_head, HEAD_SHA);
    assert.equal(receipt.executable_sha256, EXE_DIGEST);
    assert.equal(receipt.frontend_dist_file_count, 1);
    assert.equal(receipt.actual_bun_version, '1.4.5');
    assert.match(receipt.frontend_install_command, /install --frozen-lockfile/);
    assert.match(receipt.frontend_dist_sha256, /^[0-9a-f]{64}$/);
    assert.equal(capturedCargoEnv?.SKY_NATIVE_BUILD_COMMIT, HEAD_SHA);
    assert.equal(capturedCargoEnv?.SKY_NATIVE_DIRTY_WORKTREE, 'false');
    assert.equal(capturedCargoEnv?.SKY_NATIVE_SOURCE_FINGERPRINT, undefined);
    assert.equal(receipt.native_build_commit, HEAD_SHA);
    assert.equal(receipt.native_rustc_version, 'rustc 1.99.1 (test compiler)');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
