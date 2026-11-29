import assert from 'node:assert/strict';
import { test } from 'node:test';
import { CANONICAL_SCAN_CODES, pilotRotatingSlots } from './analyze_chord_reception.mjs';
import { analyzeMinimalCapture, pairedSessionOrder } from './lean_receive_only_v1.mjs';

function fixture(width = 5) {
  const ready = {
    schema: 1, kind: 'lean-receive-only-v1', run_id: 'test-1', pid: 42, hwnd: '123456',
    process_start_filetime: '134431124002000001', qpc_frequency: '1000000', ready_ticks: '1',
  };
  const capture = {
    ...ready, capacity: 8192, complete: true, settled: true, dropped: 0, invalid: 0,
    count: 300 * width, close_ticks: '15750000', end_ticks: '16000000', events: [],
  };
  const sender = { run_id: ready.run_id, qpc_frequency: ready.qpc_frequency, packets: [] };
  for (let onset = 0; onset < 150; onset++) {
    const d = 51000 + onset * 100000;
    for (const up of [false, true]) {
      const s = d + (up ? 17177 : 0);
      sender.packets.push({ s: String(s), c: String(s + 10), d: up ? undefined : String(d) });
      for (const [i, slot] of pilotRotatingSlots(onset, width).entries()) {
        const scan = CANONICAL_SCAN_CODES[slot];
        capture.events.push({
          sequence: capture.events.length, ticks: String(s - 1 + i), message: up ? 257 : 256,
          vk: 0x59, flags: (up ? 0xc000_0000 : 0) + (scan << 16) + 1, scan, extended: false, up,
        });
      }
    }
  }
  return { ready, capture, sender, expectedIdentity: { ...ready }, width };
}

test('six balanced pairs per width', () => {
  const order = pairedSessionOrder();
  assert.equal(order.length, 36);
  for (const width of [1, 5, 15]) {
    const sessions = order.filter((row) => row.width === width);
    for (let pair = 1; pair <= 6; pair++) {
      const arms = sessions.filter((row) => row.pair === pair).map((row) => row.receiver);
      assert.deepEqual(arms, pair % 2 ? ['WinForms', 'Minimal'] : ['Minimal', 'WinForms']);
    }
  }
});

test('accepts R<C and one-tick QPC uncertainty and computes common hold', () => {
  for (const width of [1, 5, 15]) {
    const result = analyzeMinimalCapture(fixture(width));
    assert.equal(result.valid, true, result.error);
    assert.equal(result.event_count, width * 300);
    assert.equal(result.metrics.r1_minus_c.ticks.min, '-11');
    assert.equal(result.metrics.common_hold.ticks.p99, String(17177 - width + 1));
    assert.equal(result.metrics.per_key_hold.ticks.p99, '17177');
  }
});

const corruptions = [
  ['missing event', (f) => f.capture.events.pop()],
  ['extra event', (f) => f.capture.events.push(f.capture.events[0])],
  ['wrong scan', (f) => { f.capture.events[0].scan = 0; }],
  ['wrong order', (f) => f.capture.events.reverse()],
  ['IME event', (f) => { f.capture.events[0].vk = 0xe5; }],
  ['wrong release flag', (f) => { f.capture.events[5].flags = 1; }],
  ['capture overflow', (f) => { f.capture.dropped = 1; }],
  ['unfinished settle', (f) => { f.capture.settled = false; }],
  ['short settle interval', (f) => { f.capture.close_ticks = '15750001'; }],
  ['invalid QPC read', (f) => { f.capture.invalid = 1; }],
  ['early receive', (f) => { f.capture.events[0].ticks = '50998'; }],
  ['early release', (f) => { f.sender.packets[1].s = '68176'; }],
  ['wrong receiver process incarnation', (f) => { f.expectedIdentity.process_start_filetime = '134431124002000002'; }],
  ['wrong clock', (f) => { f.sender.qpc_frequency = '10000000'; }],
  ['unknown schema', (f) => { f.ready.schema = 2; }],
  ['rounded FILETIME', (f) => { f.ready.process_start_filetime = Number(f.ready.process_start_filetime); }],
  ['mismatched run ID', (f) => { f.sender.run_id = 'wrong'; }],
];
for (const [name, corrupt] of corruptions) {
  test('rejects ' + name, () => {
    const specimen = fixture();
    corrupt(specimen);
    const result = analyzeMinimalCapture(specimen);
    assert.equal(result.valid, false);
    assert.equal(result.metrics, null);
  });
}
