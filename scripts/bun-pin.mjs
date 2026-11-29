import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

// The repository-root .bun-version is the canonical Bun pin; the
// apps/website/package.json packageManager value is a checked mirror. This
// module only reads and compares those values. Bun installation and workflow
// structure remain owned by `bun scripts/verify-bun-pin.mjs` and
// `cargo xtask check static` (xtask/src/checks/bun_pin.rs).

const repositoryRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const exactVersion = /^(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)$/;
const bunVersionPath = '.bun-version';
const bunManifestPath = 'apps/website/package.json';

function invalid(message) {
  throw new Error(message);
}

export function parseBunPackageManager(source) {
  if ([...source.matchAll(/"packageManager"\s*:/g)].length !== 1) {
    invalid('apps/website/package.json must contain exactly one packageManager field');
  }
  const manifest = JSON.parse(source);
  if (!manifest || Array.isArray(manifest) || typeof manifest !== 'object') {
    invalid('apps/website/package.json must contain a JSON object');
  }
  const packageManager = manifest.packageManager;
  if (typeof packageManager !== 'string' || !packageManager.startsWith('bun@')) {
    invalid('apps/website/package.json packageManager must use bun@<exact-version>');
  }
  const version = packageManager.slice('bun@'.length);
  if (!exactVersion.test(version)) invalid('apps/website/package.json packageManager must be an exact numeric version');
  return version;
}

export function parseBunVersionFile(source) {
  const match = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:\r?\n)?$/.exec(source);
  if (!match) invalid('.bun-version must contain one exact numeric Bun version');
  return `${match[1]}.${match[2]}.${match[3]}`;
}

export function readBunPin(root = repositoryRoot) {
  const version = parseBunVersionFile(readFileSync(resolve(root, bunVersionPath), 'utf8'));
  const mirror = parseBunPackageManager(readFileSync(resolve(root, bunManifestPath), 'utf8'));
  if (mirror !== version) {
    invalid(`apps/website/package.json packageManager must mirror .bun-version (${version})`);
  }
  return version;
}

export function assertBunVersion(actual, expected) {
  if (actual !== expected) {
    invalid(`Installed Bun version mismatch: expected ${expected} from .bun-version, got ${actual}`);
  }
  return actual;
}
