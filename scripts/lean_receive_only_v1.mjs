const KIND = 'lean-receive-only-v1';
const CAPACITY = 8192;
const decimal = /^[1-9][0-9]{0,18}$/;
const vkByScan = new Map([
  [0x15, 0x59], [0x16, 0x55], [0x17, 0x49], [0x18, 0x4f], [0x19, 0x50],
  [0x23, 0x48], [0x24, 0x4a], [0x25, 0x4b], [0x26, 0x4c], [0x27, 0xba],
  [0x31, 0x4e], [0x32, 0x4d], [0x33, 0xbc], [0x34, 0xbe], [0x35, 0xbf],
]);

function requireCondition(condition, reason) {
  if (!condition) throw new Error(reason);
}

function tick(value) {
  requireCondition(typeof value === 'string' && decimal.test(value), 'invalid exact integer');
  const n = BigInt(value);
  requireCondition(n <= 0x7fff_ffff_ffff_ffffn, 'out-of-range exact integer');
  return n;
}

export function pairedSessionOrder() {
  return [1, 5, 15].flatMap((width) =>
    Array.from({ length: 6 }, (_, i) => {
      const arms = i % 2 === 0 ? ['WinForms', 'Minimal'] : ['Minimal', 'WinForms'];
      return arms.map((receiver, index) => ({
        id: 'w' + width + '-p' + (i + 1) + '-' + receiver, width, pair: i + 1,
        position: index + 1, receiver,
      }));
    }).flat()
  );
}

export function validateWp1Minimal({ ready, capture }, invocation, details, runId, senderFrequency, count) {
  const live = invocation?.minimal_live;
  const header = details?.minimal_receiver_ready;
  requireCondition(ready?.schema === 1 && ready.kind === KIND && /^[a-f0-9]{32}$/.test(runId) &&
    ready.run_id === runId && ready.expected_count === count, 'unsupported receiver schema, count or run identity');
  const identityFields = ['schema', 'kind', 'run_id', 'pid', 'hwnd', 'process_start_filetime', 'qpc_frequency', 'ready_ticks',
    'sender_sha256', 'receiver_sha256', 'expected_count'];
  requireCondition(capture && header && identityFields.every((key) =>
    Object.hasOwn(ready, key) && ready[key] === capture[key] && ready[key] === header[key]),
  'receiver header mismatch');
  requireCondition(live && live.pid === ready.pid && live.hwnd === ready.hwnd &&
    live.process_start_filetime === ready.process_start_filetime && live.exit_code === 0 &&
    live.receiver_sha256 === invocation.receiver_sha256 && ready.receiver_sha256 === invocation.receiver_sha256 &&
    ready.sender_sha256 === invocation.harness_binary_sha256 && invocation.ime_state === 'non-composition' &&
    invocation.hkl === '04090409', 'independent receiver observation mismatch');
  tick(ready.hwnd);
  tick(ready.process_start_filetime);
  const frequency = tick(ready.qpc_frequency);
  const lifecycle = details.lifecycle_measurement;
  requireCondition(Number.isSafeInteger(senderFrequency) && BigInt(senderFrequency) === frequency &&
    lifecycle?.qpc_frequency_hz === senderFrequency && lifecycle?.schema_version === 2 &&
    lifecycle?.native_session_identity?.run_id === runId &&
    lifecycle?.native_session_identity?.scenario === 'chord-width-pilot-v1', 'QPC domain or native identity mismatch');
  const start = tick(ready.ready_ticks);
  const joined = tick(capture.joined_ticks);
  const completed = tick(capture.completion_ticks);
  const end = tick(capture.end_ticks);
  requireCondition(Number.isSafeInteger(lifecycle.worker_joined_qpc_ticks) &&
    BigInt(lifecycle.worker_joined_qpc_ticks) === joined &&
    Number.isSafeInteger(lifecycle.playback_armed_qpc_ticks) &&
    BigInt(lifecycle.playback_armed_qpc_ticks) >= start &&
    lifecycle.playback_armed_qpc_ticks < lifecycle.worker_joined_qpc_ticks &&
    completed + 1n >= joined &&
    (end - completed) * 4n >= frequency && end - start <= 46n * frequency,
  'invalid join or settle QPC');
  requireCondition(capture.complete === true && capture.settled === true && capture.reason === 'settled' &&
    capture.capacity === CAPACITY && capture.invalid === 0 && capture.dropped === 0 &&
    Array.isArray(capture.events) && capture.count === count && capture.events.length === count,
  'incomplete capture or incorrect event count');
  let previous = start;
  return capture.events.map((event, i) => {
    const qpc = tick(event.ticks);
    requireCondition(event.sequence === i && typeof event.up === 'boolean' &&
      event.message === (event.up ? 0x101 : 0x100) && event.extended === false &&
      event.vk === vkByScan.get(event.scan) && event.vk !== undefined &&
      event.flags === (event.up ? 0xc000_0000 : 0) + (event.scan << 16) + 1,
    'invalid Win32 keyboard event');
    requireCondition(qpc >= previous && qpc <= end, 'invalid receiver time order');
    previous = qpc;
    return { sequence: i + 1, scan_code: event.scan, extended: event.extended,
      kind: event.up ? 'key_release' : 'key_press', qpc };
  });
}
