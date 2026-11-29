import {
  CANONICAL_SCAN_CODES, PILOT_ALLOWED_WIDTHS, PILOT_CADENCE_US, PILOT_FIRST_OFFSET_US,
  PILOT_HOLD_US, PILOT_ONSET_COUNT, pilotRotatingSlots, summarizeTicks,
} from './analyze_chord_reception.mjs';

const KIND = 'lean-receive-only-v1';
const CAPACITY = 8192;
const US_PER_SECOND = 1_000_000n;
const decimal = /^(0|[1-9][0-9]*)$/;

function requireCondition(condition, reason) {
  if (!condition) throw new Error(reason);
}

function tick(value) {
  requireCondition(typeof value === 'string' && value.length <= 19 && decimal.test(value), 'invalid exact integer');
  const n = BigInt(value);
  requireCondition(n > 0n && n <= 0x7fff_ffff_ffff_ffffn, 'out-of-range exact integer');
  return n;
}

export function pairedSessionOrder() {
  return PILOT_ALLOWED_WIDTHS.flatMap((width) =>
    Array.from({ length: 6 }, (_, i) => {
      const arms = ['WinForms', 'Minimal'];
      if (i % 2 === 1) arms.reverse();
      return arms.map((receiver, index) => ({ width, pair: i + 1, position: index + 1, receiver }));
    }).flat()
  );
}

// The caller must verify the runner's manifest and raw sender trace before supplying
// normalized boundaries. This function cannot authorize or qualify a physical run.
export function analyzeMinimalCapture({ ready, capture, sender, expectedIdentity, width }) {
  try {
    requireCondition(PILOT_ALLOWED_WIDTHS.includes(width), 'unexpected width');
    requireCondition(ready?.schema === 1 && ready.kind === KIND, 'unsupported ready schema');
    const identityFields = ['schema', 'kind', 'run_id', 'pid', 'hwnd', 'process_start_filetime', 'qpc_frequency', 'ready_ticks'];
    requireCondition(
      capture && expectedIdentity && identityFields.every((key) =>
        Object.hasOwn(ready, key) && ready[key] === capture[key] && ready[key] === expectedIdentity[key]),
      'receiver identity mismatch',
    );
    requireCondition(typeof ready.run_id === 'string' && /^[A-Za-z0-9-]{1,64}$/.test(ready.run_id) &&
      Number.isSafeInteger(ready.pid) && ready.pid > 0 && ready.pid <= 0xffff_ffff, 'invalid receiver identity');
    tick(ready.hwnd);
    tick(ready.process_start_filetime);
    const frequency = tick(ready.qpc_frequency);
    requireCondition(Number.isSafeInteger(Number(frequency)) && sender?.qpc_frequency === ready.qpc_frequency,
      'QPC domain mismatch');
    const firstTick = tick(ready.ready_ticks);
    const closeTick = tick(capture.close_ticks);
    const lastTick = tick(capture.end_ticks);
    requireCondition(closeTick >= firstTick && (lastTick - closeTick) * 4n >= frequency &&
      lastTick - firstTick <= 46n * frequency, 'invalid capture time bounds or settle interval');
    const { events } = capture;
    requireCondition(capture.complete === true && capture.settled === true && capture.capacity === CAPACITY &&
      capture.invalid === 0 && capture.dropped === 0 && Array.isArray(events) &&
      capture.count === events.length && events.length === 2 * PILOT_ONSET_COUNT * width,
    'incomplete capture or incorrect event count');
    requireCondition(sender.run_id === ready.run_id && Array.isArray(sender.packets) &&
      sender.packets.length === 2 * PILOT_ONSET_COUNT, 'sender identity or count mismatch');

    const ceilTicks = (us) => (BigInt(us) * frequency + US_PER_SECOND - 1n) / US_PER_SECOND;
    const samples = {
      c_minus_s: [], s_minus_d: [], s_minus_w: [], r1_minus_d: [], rn_minus_d: [],
      r1_minus_c: [], down_skew: [], up_skew: [], per_key_hold: [], common_hold: [],
    };
    let previousR = firstTick;
    let previousC = firstTick;
    let epoch;
    for (let onset = 0; onset < PILOT_ONSET_COUNT; onset++) {
      const slots = pilotRotatingSlots(onset, width);
      const packet = (up) => {
        const index = 2 * onset + Number(up);
        const record = sender.packets[index];
        const s = tick(record?.s);
        const c = tick(record?.c);
        requireCondition(s >= previousC && c >= s && c <= closeTick, 'invalid sender packet clock order');
        previousC = c;
        if (record.w != null) {
          const w = tick(record.w);
          requireCondition(w <= s, 'wake after pre-call');
          samples.s_minus_w.push(s - w);
        }
        const observed = slots.map((slot, i) => {
          const sequence = index * width + i;
          const event = events[sequence];
          const r = tick(event?.ticks);
          const scan = CANONICAL_SCAN_CODES[slot];
          const flags = event.flags;
          requireCondition(event.sequence === sequence && event.message === (up ? 0x101 : 0x100) &&
            event.up === up && event.scan === scan && event.extended === false &&
            Number.isInteger(flags) && flags === ((up ? 0xc000_0000 : 0) + (scan << 16) + 1) &&
            Number.isInteger(event.vk) && event.vk > 0 && event.vk <= 255 && event.vk !== 0xe5,
          'wrong event order, scan, direction or Win32 flags');
          requireCondition(r >= previousR && r <= lastTick && r + 1n >= s, 'invalid receiver clock order');
          previousR = r;
          return r;
        });
        const first = observed[0];
        const last = observed.at(-1);
        samples.c_minus_s.push(c - s);
        samples.r1_minus_c.push(first - c);
        samples[up ? 'up_skew' : 'down_skew'].push(last - first);
        if (!up) {
          const d = tick(record.d);
          const offset = ceilTicks(PILOT_FIRST_OFFSET_US + onset * PILOT_CADENCE_US);
          epoch ??= d - offset;
          requireCondition(epoch > 0n && d - offset === epoch && s >= d, 'invalid authored timeline');
          samples.s_minus_d.push(s - d);
          samples.r1_minus_d.push(first - d);
          samples.rn_minus_d.push(last - d);
        }
        return { s, c, observed, first, last };
      };
      const down = packet(false);
      const up = packet(true);
      requireCondition(up.s >= down.c + ceilTicks(PILOT_HOLD_US), 'early sender release');
      down.observed.forEach((r, i) => samples.per_key_hold.push(up.observed[i] - r));
      samples.common_hold.push(up.first - down.last);
    }
    return {
      valid: true,
      event_count: events.length,
      metrics: Object.fromEntries(Object.entries(samples).map(([name, values]) =>
        [name, summarizeTicks(values, Number(frequency))])),
    };
  } catch (error) {
    return { valid: false, metrics: null, error: error.message };
  }
}
