import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { verifyProfileProvenance } from './profile-provenance.mjs';

const HEAD_SHA = '4ecbf4d56ea50995bbab3aa00a9f040adfa291a8';
const TREE_SHA = '9b9f055a39e719fb30cadca59ca055da696992e2';
const EXE_DIGEST = 'a'.repeat(64);

function makeTempFixture() {
  const dir = mkdtempSync(join(tmpdir(), 'sky-provenance-test-'));
  const exe = join(dir, 'sky_desktop_shell.exe');
  writeFileSync(exe, 'mock-exe-bytes');
  return { dir, exe };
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

test('accepts any clean committed branch with explicit expected source SHA and records branch as metadata only', () => {
  const { dir, exe } = makeTempFixture();
  try {
    const result = verifyProfileProvenance({
      root: dir,
      exe,
      expectedSourceSha: HEAD_SHA,
      runGit: makeGitStub({ branch: 'ui/modern-workbench' }),
      computeExeSha256: () => EXE_DIGEST,
      rustPin: '1.99.1',
      bunPin: '1.4.4',
    });
    assert.equal(result.source_head, HEAD_SHA);
    assert.equal(result.desktop_tree, TREE_SHA);
    assert.equal(result.source_branch, 'ui/modern-workbench');
    assert.equal(result.source_worktree_clean, true);
    assert.equal(result.executable_sha256, EXE_DIGEST);

    const detached = verifyProfileProvenance({
      root: dir,
      exe,
      expectedSourceSha: HEAD_SHA,
      runGit: makeGitStub({ branch: '' }),
      computeExeSha256: () => EXE_DIGEST,
      rustPin: '1.99.1',
      bunPin: '1.4.4',
    });
    assert.equal(detached.source_branch, 'DETACHED');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('fails closed on non-zero git exit codes', () => {
  const { dir, exe } = makeTempFixture();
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
            expectedSourceSha: HEAD_SHA,
            runGit: makeGitStub({ failCommand: cmd }),
            computeExeSha256: () => EXE_DIGEST,
            rustPin: '1.99.1',
            bunPin: '1.4.4',
          }),
        /Cannot verify/,
      );
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('fails closed on dirty worktree, missing expected SHA/receipt, or mismatched source SHA', () => {
  const { dir, exe } = makeTempFixture();
  try {
    assert.throws(
      () =>
        verifyProfileProvenance({
          root: dir,
          exe,
          expectedSourceSha: HEAD_SHA,
          runGit: makeGitStub({ status: ' M apps/desktop/src/app/App.tsx\n' }),
          computeExeSha256: () => EXE_DIGEST,
          rustPin: '1.99.1',
          bunPin: '1.4.4',
        }),
      /clean committed worktree/,
    );

    assert.throws(
      () =>
        verifyProfileProvenance({
          root: dir,
          exe,
          runGit: makeGitStub(),
          computeExeSha256: () => EXE_DIGEST,
          rustPin: '1.99.1',
          bunPin: '1.4.4',
        }),
      /Explicit --expected-source-sha/,
    );

    assert.throws(
      () =>
        verifyProfileProvenance({
          root: dir,
          exe,
          expectedSourceSha: '0'.repeat(40),
          runGit: makeGitStub(),
          computeExeSha256: () => EXE_DIGEST,
          rustPin: '1.99.1',
          bunPin: '1.4.4',
        }),
      /does not match --expected-source-sha/,
    );
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('validates build receipt bindings and rejects mismatched exe digest, tree, or pins', () => {
  const { dir, exe } = makeTempFixture();
  try {
    const receiptPath = join(dir, 'receipt.json');
    const validReceipt = {
      source_head: HEAD_SHA,
      desktop_tree: TREE_SHA,
      executable_sha256: EXE_DIGEST,
      build_command:
        'cargo build --manifest-path apps/desktop/src-tauri/Cargo.toml --locked --features packaged-assets --bin sky_desktop_shell',
      build_profile: 'debug',
      rust_pin: '1.99.1',
      bun_pin: '1.4.4',
    };
    writeFileSync(receiptPath, JSON.stringify(validReceipt));

    const verified = verifyProfileProvenance({
      root: dir,
      exe,
      buildReceiptPath: receiptPath,
      runGit: makeGitStub(),
      computeExeSha256: () => EXE_DIGEST,
      rustPin: '1.99.1',
      bunPin: '1.4.4',
    });
    assert.equal(verified.build_receipt.executable_sha256, EXE_DIGEST);

    // Mismatched executable digest must fail closed
    writeFileSync(
      receiptPath,
      JSON.stringify({ ...validReceipt, executable_sha256: 'b'.repeat(64) }),
    );
    assert.throws(
      () =>
        verifyProfileProvenance({
          root: dir,
          exe,
          buildReceiptPath: receiptPath,
          runGit: makeGitStub(),
          computeExeSha256: () => EXE_DIGEST,
          rustPin: '1.99.1',
          bunPin: '1.4.4',
        }),
      /executable_sha256/,
    );

    // Mismatched desktop tree must fail closed
    writeFileSync(receiptPath, JSON.stringify({ ...validReceipt, desktop_tree: 'c'.repeat(40) }));
    assert.throws(
      () =>
        verifyProfileProvenance({
          root: dir,
          exe,
          buildReceiptPath: receiptPath,
          runGit: makeGitStub(),
          computeExeSha256: () => EXE_DIGEST,
          rustPin: '1.99.1',
          bunPin: '1.4.4',
        }),
      /desktop_tree/,
    );
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
