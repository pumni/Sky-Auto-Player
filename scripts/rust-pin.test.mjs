import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { parseRustToolchain, readRustPin, selectsPinnedVersion } from './rust-pin.mjs';

const validRust = `[toolchain]\nchannel = "7.8.9"\nprofile = "minimal"\ntargets = ["x86_64-pc-windows-msvc"]\ncomponents = ["rustfmt", "clippy"]\n`;

function fixtureRoot() {
  const root = mkdtempSync(join(tmpdir(), 'rust pin fixture with spaces-'));
  mkdirSync(join(root, 'rust'));
  writeFileSync(join(root, 'rust-toolchain.toml'), validRust);
  return root;
}

test('reads only the exact root Rust toolchain pin', () => {
  assert.equal(parseRustToolchain(validRust).channel, '7.8.9');
  assert.deepEqual(parseRustToolchain(validRust).components, ['rustfmt', 'clippy']);
  const root = fixtureRoot();
  try {
    assert.equal(readRustPin(root).channel, '7.8.9');
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test('rejects malformed, duplicate, floating, and incomplete Rust pin sources', () => {
  for (const source of [
    '',
    validRust.replace('channel = "7.8.9"\n', ''),
    validRust.replace('channel = "7.8.9"', 'channel = "stable"'),
    validRust.replace('channel = "7.8.9"', 'channel = "7.8"'),
    validRust.replace('channel = "7.8.9"', 'channel = "07.8.9"'),
    validRust.replace('channel = "7.8.9"\n', 'channel = "7.8.9"\nchannel = "7.8.10"\n'),
    validRust.replace('[toolchain]\n', '[toolchain]\n\n[toolchain]\n'),
    validRust.replace('profile = "minimal"', 'profile = "complete"'),
    validRust.replace('targets = ["x86_64-pc-windows-msvc"]', 'targets = []'),
    validRust.replace('targets = ["x86_64-pc-windows-msvc"]', 'targets = ["x86_64-pc-windows-msvc", "x86_64-pc-windows-msvc"]'),
  ]) assert.throws(() => parseRustToolchain(source), source);
});

test('rejects legacy root and nested toolchain files that could shadow the pin', () => {
  const root = fixtureRoot();
  try {
    assert.equal(readRustPin(root).channel, '7.8.9');
    writeFileSync(join(root, 'rust-toolchain'), '7.8.10\n');
    assert.throws(() => readRustPin(root), /Conflicting root Rust toolchain file/);
    rmSync(join(root, 'rust-toolchain'));
    for (const path of ['rust/rust-toolchain.toml', 'rust/rust-toolchain']) {
      writeFileSync(join(root, path), '7.8.10\n');
      assert.throws(() => readRustPin(root), /nested legacy Rust toolchain file can shadow/);
      rmSync(join(root, path));
    }
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test('rejects root Cargo compiler overrides', () => {
  const root = fixtureRoot();
  try {
    mkdirSync(join(root, '.cargo'));
    writeFileSync(join(root, '.cargo/config.toml'), '[build]\nrustc = "other-rustc"\n');
    assert.throws(() => readRustPin(root), /conflicting Rust compiler override/);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
  const alternateConfigRoot = fixtureRoot();
  try {
    mkdirSync(join(alternateConfigRoot, '.cargo'));
    writeFileSync(join(alternateConfigRoot, '.cargo/config'), '[env]\nRUSTUP_TOOLCHAIN = "stable"\n');
    assert.throws(() => readRustPin(alternateConfigRoot), /conflicting Rust compiler override/);
  } finally {
    rmSync(alternateConfigRoot, { recursive: true, force: true });
  }
});

const environmentKeys = ['RUSTC', 'CARGO_BUILD_RUSTC', 'RUSTUP_TOOLCHAIN'];

function isolatedEnvironment(overrides) {
  const environment = { ...process.env };
  for (const key of environmentKeys) delete environment[key];
  return { ...environment, ...overrides };
}

test('verifyInstalledRust rejects conflicting inherited compiler selection', async () => {
  const { verifyInstalledRust } = await import('./rust-pin.mjs');
  assert.throws(
    () => verifyInstalledRust('7.8.9', isolatedEnvironment({ RUSTUP_TOOLCHAIN: 'stable' })),
    /conflicts/,
  );
  assert.throws(
    () => verifyInstalledRust('7.8.9', isolatedEnvironment({ rustup_toolchain: 'stable' })),
    /conflicts/,
  );
  assert.throws(
    () => verifyInstalledRust('7.8.9', isolatedEnvironment({ RUSTUP_TOOLCHAIN: '7.8.10' })),
    /conflicts/,
  );
  assert.throws(
    () => verifyInstalledRust('7.8.9', isolatedEnvironment({ RUSTUP_TOOLCHAIN: 'stable-7.8.9' })),
    /conflicts/,
  );
  assert.throws(
    () => verifyInstalledRust('7.8.9', isolatedEnvironment({ RUSTUP_TOOLCHAIN: '7.8.90' })),
    /conflicts/,
  );
  assert.throws(
    () => verifyInstalledRust('7.8.9', isolatedEnvironment({ RUSTUP_TOOLCHAIN: '7.8.9', rustup_toolchain: '7.8.9' })),
    /ambiguous/,
  );
  assert.throws(() => verifyInstalledRust('7.8.9', isolatedEnvironment({ RUSTC: 'rustc.exe' })), /RUSTC overrides/);
  assert.throws(
    () => verifyInstalledRust('7.8.9', isolatedEnvironment({ CARGO_BUILD_RUSTC: 'rustc.exe' })),
    /CARGO_BUILD_RUSTC/,
  );
});

test('verifyInstalledRust accepts legitimate fully qualified pinned toolchain selection', () => {
  // Cargo and Rustup export the resolved host-qualified name to child processes. A
  // canonical check must accept that value while still rejecting a real conflict.
  for (const accepted of ['7.8.9', '7.8.9-x86_64-pc-windows-msvc', '7.8.9-x86_64-unknown-linux-gnu']) {
    assert.ok(selectsPinnedVersion(accepted, '7.8.9'), accepted);
  }
  for (const rejected of [
    'stable',
    'stable-x86_64-pc-windows-msvc',
    'stable-7.8.9',
    '7.8.10',
    '7.8.10-x86_64-pc-windows-msvc',
    '7.8.90',
    '',
    undefined,
  ]) {
    assert.equal(selectsPinnedVersion(rejected, '7.8.9'), false, String(rejected));
  }
  // A decoy alias sharing the pinned prefix only passes this fast pre-filter; the
  // authoritative `rustc --version` and `cargo --version` checks still reject it,
  // so the pre-filter is never treated as proof of the selected compiler.
  assert.ok(selectsPinnedVersion('7.8.9-linked-alias', '7.8.9'));
});
