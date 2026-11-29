import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { assertBunVersion, parseBunPackageManager, parseBunVersionFile, readBunPin } from './bun-pin.mjs';

const validBun = '{"name":"fixture","packageManager":"bun@7.8.9"}';

function fixtureRoot() {
  const root = mkdtempSync(join(tmpdir(), 'bun pin fixture with spaces-'));
  mkdirSync(join(root, 'apps/website'), { recursive: true });
  writeFileSync(join(root, '.bun-version'), '7.8.9\n');
  writeFileSync(join(root, 'apps/website/package.json'), validBun);
  return root;
}

test('reads only exact Bun version files and package-manager pins', () => {
  assert.equal(parseBunVersionFile('7.8.9\n'), '7.8.9');
  assert.equal(parseBunVersionFile('7.8.9'), '7.8.9');
  assert.equal(parseBunPackageManager(validBun), '7.8.9');
  assert.equal(assertBunVersion('7.8.9', '7.8.9'), '7.8.9');
  assert.throws(() => assertBunVersion('7.8.8', '7.8.9'), /Installed Bun version mismatch/);
  assert.throws(() => parseBunPackageManager('{"packageManager":"bun@2.3.4","packageManager":"bun@2.3.5"}'), /exactly one/);
});

test('rejects malformed canonical Bun pin files and stale site mirrors', () => {
  for (const source of ['stable\n', '7.8\n', '07.8.9\n', '7.8.9\n\n', ' 7.8.9\n']) {
    assert.throws(() => parseBunVersionFile(source), /\.bun-version/);
  }

  const root = fixtureRoot();
  try {
    assert.equal(readBunPin(root), '7.8.9');
    writeFileSync(join(root, 'apps/website/package.json'), '{"packageManager":"bun@7.8.8"}');
    assert.throws(() => readBunPin(root), /must mirror \.bun-version/);
    writeFileSync(join(root, 'apps/website/package.json'), '{"packageManager":"bun@latest"}');
    assert.throws(() => readBunPin(root), /exact numeric version/);
    writeFileSync(join(root, '.bun-version'), '7.8.8\n');
    writeFileSync(join(root, 'apps/website/package.json'), validBun);
    assert.throws(() => readBunPin(root), /must mirror \.bun-version/);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test('rejects malformed Bun package manifests', () => {
  for (const source of [
    '{"name":"fixture"}',
    '{"name":"fixture","packageManager":"bun@latest"}',
    '{"name":"fixture","packageManager":"bun@2.3"}',
    '{"nested":{"packageManager":"bun@2.3.4"},"packageManager":"bun@2.3.4"}',
  ]) assert.throws(() => parseBunPackageManager(source), source);
});
