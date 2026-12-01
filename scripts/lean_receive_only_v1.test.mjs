import assert from 'node:assert/strict';
import { test } from 'node:test';
import { pairedSessionOrder } from './lean_receive_only_v1.mjs';
import { getWp1CampaignCloseProof, runBoundedGit, summarizePairs } from './report_lean_playback_wp1.mjs';

test('canonical schedule has 36 unique rows and six balanced pairs per width', () => {
  const order = pairedSessionOrder();
  assert.equal(order.length, 36);
  assert.equal(new Set(order.map((row) => row.id)).size, 36);
  for (const width of [1, 5, 15]) {
    const sessions = order.filter((row) => row.width === width);
    for (let pair = 1; pair <= 6; pair++) {
      const arms = sessions.filter((row) => row.pair === pair).map((row) => row.receiver);
      assert.deepEqual(arms, pair % 2 ? ['WinForms', 'Minimal'] : ['Minimal', 'WinForms']);
    }
  }
});

test('reports every pair, uses matched sample populations and retains signed differences', () => {
  const rows = pairedSessionOrder();
  const summary = summarizePairs(rows.slice(0, 2).map((row, i) => ({
    row_id: row.id, valid: true,
    metrics: {
      r1_minus_c: { n: 150, ticks: { p50: String(-i), p95: String(-i), p99: String(-i), max: String(-i) } },
      mismatched: { n: i, ticks: { p50: '0', p95: '0', p99: '0', max: '0' } },
    },
  })), 1_000_000);
  assert.equal(summary.pairs.length, 18);
  assert.equal(summary.by_width[1].valid_pairs, 1);
  assert.equal(summary.by_width[5].valid_pairs, 0);
  assert.equal(summary.by_width[1].metrics.r1_minus_c.p99.ticks.min, '-1');
  assert.equal(summary.by_width[1].metrics.mismatched, undefined);
});

test('bounded Git drains both output streams and terminates only its timed out process', async () => {
  const output = await runBoundedGit(['-e', "process.stdout.write('o'.repeat(200000)); process.stderr.write('e'.repeat(200000));"], {
    executable: process.execPath, timeoutMs: 5000,
  });
  assert.equal(output.ok, true);
  assert.equal(output.stdout.length, 200000);
  assert.equal(output.stderr.length, 200000);

  const timeout = await runBoundedGit(['-e', 'setTimeout(() => {}, 5000)'], {
    executable: process.execPath, timeoutMs: 100,
  });
  assert.equal(timeout.ok, false);
  assert.equal(timeout.failure, 'git_timeout');
});

test('bounded Git completes when its exited parent leaves inherited pipes open', {
  skip: process.platform !== 'win32',
}, async () => {
  const script = `$info=[Diagnostics.ProcessStartInfo]::new($PSHOME + '\\pwsh.exe'); ` +
    `$info.UseShellExecute=$false; $info.CreateNoWindow=$true; ` +
    `foreach($argument in @('-NoProfile','-Command','Start-Sleep -Seconds 5')){$info.ArgumentList.Add($argument)}; ` +
    `$null=[Diagnostics.Process]::Start($info); ` +
    `[Console]::Out.WriteLine(('a'*40)+' refs/heads/refactor/lean-native-playback-core'); exit 0`;
  const started = Date.now();
  const result = await runBoundedGit(['-NoProfile', '-Command', script], {
    executable: process.env.PWSH ?? 'pwsh.exe', timeoutMs: 1000,
  });
  assert.equal(result.ok, false);
  assert.equal(result.failure, 'git_pipe_drain_timeout');
  assert.ok(Date.now() - started < 2000);
});

test('campaign close checks one live tip after exact local identity validation', async () => {
  const revision = 'a'.repeat(40);
  const tree = 'b'.repeat(40);
  const manifest = { source: { revision, tree } };
  const calls = [];
  const fakeGit = (args, options) => {
    calls.push({ args, options });
    const command = args.slice(2).join(' ');
    const outputs = {
      'rev-parse HEAD': revision,
      'rev-parse HEAD^{tree}': tree,
      'branch --show-current': 'refactor/lean-native-playback-core',
      'remote get-url origin': 'https://github.com/pumni/Sky-Auto-Player.git',
      'status --porcelain --untracked-files=all': '',
    };
    if (args.includes('ls-remote')) {
      return { ok: true, stdout: `${revision} refs/heads/refactor/lean-native-playback-core\n`, stderr: '' };
    }
    return { ok: Object.hasOwn(outputs, command), stdout: outputs[command] ?? '', stderr: '' };
  };
  const proof = await getWp1CampaignCloseProof(manifest, { runGit: fakeGit });
  assert.equal(proof.status, 'VERIFIED');
  assert.equal(proof.expected_tip, revision);
  assert.equal(proof.observed_tip, revision);
  assert.equal(calls.filter(({ args }) => args.includes('ls-remote')).length, 1);
  assert.equal(calls.find(({ args }) => args.includes('ls-remote')).options.timeoutMs, 30000);
});

test('campaign close preserves measurements but marks remote failure or local drift incomplete', async () => {
  const revision = 'a'.repeat(40);
  const tree = 'b'.repeat(40);
  const manifest = { source: { revision, tree } };
  const base = (args) => {
    const command = args.slice(2).join(' ');
    const outputs = {
      'rev-parse HEAD': revision,
      'rev-parse HEAD^{tree}': tree,
      'branch --show-current': 'refactor/lean-native-playback-core',
      'remote get-url origin': 'git@github.com:pumni/Sky-Auto-Player.git',
      'status --porcelain --untracked-files=all': '',
    };
    if (args.includes('ls-remote')) {
      return { ok: true, stdout: `${revision} refs/heads/refactor/lean-native-playback-core\n`, stderr: '' };
    }
    return { ok: Object.hasOwn(outputs, command), stdout: outputs[command] ?? '', stderr: '' };
  };
  let queried = 0;
  const unavailable = await getWp1CampaignCloseProof(manifest, { runGit: (args) => {
    if (args.includes('ls-remote')) { queried += 1; return { ok: false, failure: 'git_timeout', stdout: '', stderr: '' }; }
    return base(args);
  } });
  assert.equal(unavailable.status, 'INCOMPLETE');
  assert.equal(unavailable.failure, 'git_timeout');
  assert.equal(queried, 1);

  queried = 0;
  const drifted = await getWp1CampaignCloseProof(manifest, { runGit: (args) => {
    if (args.includes('ls-remote')) { queried += 1; }
    const result = base(args);
    if (args.slice(2).join(' ') === 'rev-parse HEAD') result.stdout = 'c'.repeat(40);
    return result;
  } });
  assert.equal(drifted.status, 'INCOMPLETE');
  assert.equal(drifted.failure, 'local_source_identity_or_cleanliness_mismatch');
  assert.equal(drifted.observed_tip, revision);
  assert.equal(queried, 1);
});
