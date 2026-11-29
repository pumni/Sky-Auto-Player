import { existsSync, readFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

// rust-toolchain.toml is the only Rust toolchain authority. Rustup discovers it
// natively from the current directory upward, so commands need no wrapper.
// This module exists for CI bootstrap (install the exact pin) and for the
// fail-closed verification that a job really runs the source-selected compiler.

const repositoryRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const exactVersion = /^(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)$/;
const rustToolchainPath = 'rust-toolchain.toml';
const legacyToolchainPaths = ['rust-toolchain'];
const shadowingToolchainPaths = ['rust/rust-toolchain.toml', 'rust/rust-toolchain'];
const cargoConfigPaths = ['.cargo/config.toml', '.cargo/config'];

function invalid(message) {
  throw new Error(message);
}

function tomlValue(line, key) {
  const match = new RegExp(`^${key}\\s*=\\s*(.*?)\\s*$`).exec(line);
  if (!match) invalid(`Malformed Rust toolchain setting: ${key}`);
  return match[1];
}

function quotedString(raw, key) {
  const match = /^"([^"\\]*)"$/.exec(raw);
  if (!match) invalid(`Rust toolchain ${key} must be a plain quoted string`);
  return match[1];
}

function stringArray(raw, key) {
  if (!/^\[\s*(?:"[^"\\]*"\s*(?:,\s*"[^"\\]*"\s*)*)?\]$/.test(raw)) {
    invalid(`Rust toolchain ${key} must be a simple string array`);
  }
  const values = [...raw.matchAll(/"([^"\\]*)"/g)].map((match) => match[1]);
  if (values.some((value) => !value) || new Set(values).size !== values.length) {
    invalid(`Rust toolchain ${key} contains an empty or duplicate value`);
  }
  return values;
}

export function parseRustToolchain(source) {
  const settings = new Map();
  let inToolchain = false;
  let toolchainTables = 0;
  for (const [index, rawLine] of source.replace(/^\uFEFF/, '').split(/\r?\n/).entries()) {
    const line = rawLine.split('#', 1)[0].trim();
    if (!line) continue;
    if (line.startsWith('[')) {
      if (line !== '[toolchain]') invalid(`Unsupported Rust toolchain table at line ${index + 1}`);
      if (++toolchainTables !== 1) invalid('rust-toolchain.toml has duplicate [toolchain] tables');
      inToolchain = true;
      continue;
    }
    if (!inToolchain) invalid(`Rust toolchain setting appears outside [toolchain] at line ${index + 1}`);
    const key = /^([A-Za-z0-9_-]+)\s*=/.exec(line)?.[1];
    if (!key) invalid(`Unsupported Rust toolchain syntax at line ${index + 1}`);
    if (settings.has(key)) invalid(`rust-toolchain.toml has duplicate ${key} settings`);
    if (!['channel', 'profile', 'targets', 'components'].includes(key)) {
      invalid(`Unsupported Rust toolchain setting: ${key}`);
    }
    settings.set(key, tomlValue(line, key));
  }
  if (toolchainTables !== 1 || settings.size !== 4) {
    invalid('rust-toolchain.toml must define one complete [toolchain] table');
  }
  const channel = quotedString(settings.get('channel'), 'channel');
  if (!exactVersion.test(channel)) invalid('[toolchain].channel must be an exact stable numeric version');
  const profile = quotedString(settings.get('profile'), 'profile');
  if (profile !== 'minimal') invalid('[toolchain].profile must remain minimal');
  const targets = stringArray(settings.get('targets'), 'targets');
  const components = stringArray(settings.get('components'), 'components');
  if (targets.length === 0 || components.length === 0) {
    invalid('Rust toolchain targets and components must not be empty');
  }
  return { channel, profile, targets, components };
}

function assertNoShadowingSelection(root) {
  for (const path of legacyToolchainPaths) {
    if (existsSync(resolve(root, path))) invalid(`Conflicting root Rust toolchain file: ${path}`);
  }
  for (const path of shadowingToolchainPaths) {
    if (existsSync(resolve(root, path))) {
      invalid(`Conflicting nested legacy Rust toolchain file can shadow ${rustToolchainPath}: ${path}`);
    }
  }
  for (const configPath of cargoConfigPaths) {
    const absolute = resolve(root, configPath);
    if (!existsSync(absolute)) continue;
    const source = readFileSync(absolute, 'utf8');
    if (/^\s*(?:rustc|RUSTUP_TOOLCHAIN)\s*=/m.test(source)) {
      invalid(`${configPath} contains a conflicting Rust compiler override`);
    }
  }
}

export function readRustPin(root = repositoryRoot) {
  assertNoShadowingSelection(root);
  return parseRustToolchain(readFileSync(resolve(root, rustToolchainPath), 'utf8'));
}

function toolOutput(command, args, cwd) {
  const result = spawnSync(command, args, { cwd, encoding: 'utf8', windowsHide: true });
  if (result.error) throw result.error;
  if (result.status !== 0) invalid(`${command} ${args.join(' ')} failed with exit code ${result.status}`);
  return (result.stdout ?? '').trim();
}

// Rustup and Cargo propagate the resolved toolchain as a fully qualified name such
// as `1.99.1-x86_64-pc-windows-msvc` when a `rust-toolchain.toml` override is
// active, so exact string equality against the bare pin would reject the compiler
// the build actually selected. Only toolchain names may carry a host suffix;
// version output may not. Both reject floating channel names such as `stable`.
function toolchainNamePattern(version) {
  const escaped = version.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return new RegExp(`^${escaped}(?:-|\\s|$)`);
}

function versionLinePattern(prefix, version) {
  const escaped = version.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return new RegExp(`^${prefix}${escaped}(?:\\s|$)`);
}

export function selectsPinnedVersion(value, version) {
  return typeof value === 'string' && toolchainNamePattern(version).test(value);
}

function assertNoConflictingCompilerSelection(version, environment) {
  const rustupKeys = Object.keys(environment).filter((key) => key.toUpperCase() === 'RUSTUP_TOOLCHAIN');
  if (rustupKeys.length > 1) invalid('Inherited RUSTUP_TOOLCHAIN override is ambiguous');
  if (rustupKeys.length === 1 && !toolchainNamePattern(version).test(environment[rustupKeys[0]])) {
    invalid(`RUSTUP_TOOLCHAIN conflicts with ${rustToolchainPath} (${environment[rustupKeys[0]]})`);
  }
  for (const key of Object.keys(environment)) {
    if (['RUSTC', 'CARGO_BUILD_RUSTC'].includes(key.toUpperCase())) {
      invalid(`${key} overrides are not supported with the canonical Rust toolchain`);
    }
  }
}

export function verifyInstalledRust(version, environment = process.env, cwd) {
  assertNoConflictingCompilerSelection(version, environment);
  const active = toolOutput('rustup', ['show', 'active-toolchain'], cwd);
  const rustup = toolOutput('rustup', ['--version'], cwd);
  const rustc = toolOutput('rustc', ['--version'], cwd);
  const cargo = toolOutput('cargo', ['--version'], cwd);
  if (!toolchainNamePattern(version).test(active)) invalid(`Active Rustup toolchain mismatch: ${active}`);
  if (!versionLinePattern('rustc ', version).test(rustc)) invalid(`rustc version mismatch: ${rustc}`);
  if (!versionLinePattern('cargo ', version).test(cargo)) invalid(`Cargo version mismatch: ${cargo}`);
  console.log(`rustup: ${rustup}`);
  console.log(`active toolchain: ${active}`);
  console.log(rustc);
  console.log(cargo);
  return version;
}

function main(args) {
  if (args[0] === 'read' && args.length === 1) {
    console.log(readRustPin().channel);
    return;
  }
  if (args[0] === 'verify' && args.length === 1) {
    verifyInstalledRust(readRustPin().channel);
    return;
  }
  invalid('Usage: node scripts/rust-pin.mjs read | verify');
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  try {
    main(process.argv.slice(2));
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
