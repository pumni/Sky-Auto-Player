import assert from 'node:assert/strict';
import { test } from 'node:test';
import { pairedSessionOrder } from './lean_receive_only_v1.mjs';
import { summarizePairs } from './report_lean_playback_wp1.mjs';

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
