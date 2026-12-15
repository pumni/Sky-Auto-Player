import { waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { createMockBridge } from '../../bridge/mockBridge';
import type { NetworkStart, NetworkStop } from '../../bridge/DesktopBridge';
import { NetworkInspectorSession } from './NetworkInspectorSession';

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((resolvePromise, rejectPromise) => {
    resolve = resolvePromise;
    reject = rejectPromise;
  });
  return { promise, resolve, reject };
}

describe('NetworkInspectorSession command ownership', () => {
  it('retires a native session that starts after unmount and keeps stop busy until acknowledgement', async () => {
    const bridge = createMockBridge();
    const resultBridge = createMockBridge();
    const nativeStart = await resultBridge.networkStart();
    const start = deferred<NetworkStart>();
    const stop = deferred<NetworkStop>();
    const networkStart = vi.spyOn(bridge, 'networkStart').mockReturnValue(start.promise);
    const networkStop = vi.spyOn(bridge, 'networkStop').mockReturnValue(stop.promise);
    const session = new NetworkInspectorSession(bridge);
    const detach = session.attach(() => undefined);

    session.setAvailable(true);
    session.start();
    detach();
    start.resolve(nativeStart);
    await waitFor(() =>
      expect(networkStop).toHaveBeenCalledWith({ sessionId: nativeStart.sessionId }),
    );
    expect(networkStart).toHaveBeenCalledOnce();
    stop.resolve({ sessionId: nativeStart.sessionId, stopped: true });
    await stop.promise;
    expect(networkStop).toHaveBeenCalledOnce();
  });

  it('queues session stop behind an in-flight poll instead of dropping it', async () => {
    const bridge = createMockBridge();
    const session = new NetworkInspectorSession(bridge);
    session.attach(() => undefined);
    session.setAvailable(true);
    session.start();
    await waitFor(() => expect(session.getState().sessionId).not.toBeNull());
    const id = session.getState().sessionId!;
    const result = deferred<Awaited<ReturnType<typeof bridge.networkSnapshot>>>();
    const networkSnapshot = vi.spyOn(bridge, 'networkSnapshot').mockReturnValue(result.promise);
    const networkStop = vi.spyOn(bridge, 'networkStop');

    session.poll();
    await waitFor(() => expect(networkSnapshot).toHaveBeenCalledOnce());
    const stopping = session.stop(false);
    expect(networkStop).not.toHaveBeenCalled();
    result.resolve(session.getState().snapshot!);
    await stopping;
    expect(networkStop).toHaveBeenCalledWith({ sessionId: id });
    expect(session.getState().sessionId).toBeNull();
  });

  it('queues a user probe Stop behind an in-flight poll', async () => {
    const bridge = createMockBridge();
    const session = new NetworkInspectorSession(bridge);
    session.attach(() => undefined);
    session.setAvailable(true);
    session.start();
    await waitFor(() => expect(session.getState().sessionId).not.toBeNull());
    session.action({
      kind: 'start_gateway',
      adapterId: 'luid-10',
      targetAddress: '192.0.2.1',
    });
    await waitFor(() => expect(session.getState().snapshot?.gatewayProbe.state).toBe('running'));

    const currentId = session.getState().sessionId!;
    const originalSnapshot = bridge.networkSnapshot.bind(bridge);
    const pollResult = deferred<Awaited<ReturnType<typeof bridge.networkSnapshot>>>();
    const calls: Array<{ sessionId: string; action?: { kind: string } }> = [];
    vi.spyOn(bridge, 'networkSnapshot').mockImplementation((request) => {
      calls.push(request);
      if (calls.length === 1) return pollResult.promise;
      return originalSnapshot(request);
    });

    session.poll();
    await waitFor(() => expect(calls).toHaveLength(1));
    session.action({ kind: 'stop_gateway' });
    expect(calls).toHaveLength(1);
    pollResult.resolve(session.getState().snapshot!);

    await waitFor(() => expect(calls).toHaveLength(2));
    await waitFor(() => expect(session.getState().snapshot?.gatewayProbe.state).toBe('stopped'));
    expect(calls[1]).toEqual({ sessionId: currentId, action: { kind: 'stop_gateway' } });
  });

  it('does not let a stale start finally clear a newer stop operation', async () => {
    const bridge = createMockBridge();
    const resultBridge = createMockBridge();
    const nativeStart = await resultBridge.networkStart();
    const start = deferred<NetworkStart>();
    const stop = deferred<NetworkStop>();
    vi.spyOn(bridge, 'networkStart').mockReturnValue(start.promise);
    vi.spyOn(bridge, 'networkStop').mockReturnValue(stop.promise);
    const session = new NetworkInspectorSession(bridge);
    session.attach(() => undefined);
    session.setAvailable(true);
    session.start();

    const stopping = session.stop(false);
    start.resolve(nativeStart);
    await waitFor(() => expect(bridge.networkStop).toHaveBeenCalledOnce());
    expect(session.getState().busy).toBe(true);
    stop.resolve({ sessionId: nativeStart.sessionId, stopped: true });
    await stopping;
    expect(session.getState().busy).toBe(false);
  });

  it('does not dispatch a queued probe start after inspection stop intent', async () => {
    const bridge = createMockBridge();
    const session = new NetworkInspectorSession(bridge);
    session.attach(() => undefined);
    session.setAvailable(true);
    session.start();
    await waitFor(() => expect(session.getState().sessionId).not.toBeNull());

    const pollResult = deferred<Awaited<ReturnType<typeof bridge.networkSnapshot>>>();
    const networkSnapshot = vi.spyOn(bridge, 'networkSnapshot').mockReturnValue(pollResult.promise);
    const networkStop = vi.spyOn(bridge, 'networkStop');
    session.poll();
    await waitFor(() => expect(networkSnapshot).toHaveBeenCalledOnce());
    session.action({
      kind: 'start_gateway',
      adapterId: 'luid-10',
      targetAddress: '192.0.2.1',
    });
    const stopping = session.stop(false);

    pollResult.resolve(session.getState().snapshot!);
    await stopping;
    expect(networkSnapshot).toHaveBeenCalledOnce();
    expect(networkStop).toHaveBeenCalledOnce();
    expect(session.getState().busy).toBe(false);
  });

  it('blocks restart until native stop acknowledges and allows it afterward', async () => {
    const bridge = createMockBridge();
    const nativeStop = bridge.networkStop.bind(bridge);
    const stopGate = deferred<NetworkStop>();
    const networkStart = vi.spyOn(bridge, 'networkStart');
    const networkStop = vi.spyOn(bridge, 'networkStop').mockImplementation(async (request) => {
      await stopGate.promise;
      return nativeStop(request);
    });
    const session = new NetworkInspectorSession(bridge);
    session.attach(() => undefined);
    session.setAvailable(true);
    session.start();
    await waitFor(() => expect(session.getState().sessionId).not.toBeNull());
    const firstId = session.getState().sessionId;

    const stopping = session.stop(false);
    session.start();
    expect(networkStart).toHaveBeenCalledOnce();
    expect(session.getState().busy).toBe(true);

    stopGate.resolve({ sessionId: firstId!, stopped: true });
    await stopping;
    session.start();
    await waitFor(() => expect(networkStart).toHaveBeenCalledTimes(2));
    expect(networkStop).toHaveBeenCalledOnce();
    await waitFor(() => expect(session.getState().sessionId).not.toBe(firstId));
  });

  it('ignores a late start failure after cancellation and remains restartable', async () => {
    const bridge = createMockBridge();
    const startGate = deferred<NetworkStart>();
    const networkStart = vi.spyOn(bridge, 'networkStart').mockReturnValueOnce(startGate.promise);
    const session = new NetworkInspectorSession(bridge);
    session.attach(() => undefined);
    session.setAvailable(true);
    session.start();
    const stopping = session.stop(false);

    startGate.reject(new Error('late start failure'));
    await stopping;
    expect(session.getState()).toMatchObject({
      sessionId: null,
      busy: false,
      error: null,
    });

    session.start();
    await waitFor(() => expect(networkStart).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(session.getState().sessionId).not.toBeNull());
  });

  it('retains a failed stop for user retry and clears ownership only after acknowledgement', async () => {
    const bridge = createMockBridge();
    const networkStop = vi.spyOn(bridge, 'networkStop').mockRejectedValueOnce(new Error('busy'));
    const session = new NetworkInspectorSession(bridge);
    session.attach(() => undefined);
    session.setAvailable(true);
    session.start();
    await waitFor(() => expect(session.getState().sessionId).not.toBeNull());
    const id = session.getState().sessionId;

    await session.stop(true);
    expect(session.getState()).toMatchObject({ sessionId: id, busy: false, error: 'busy' });
    session.start();
    expect(networkStop).toHaveBeenCalledOnce();
    expect(session.getState().sessionId).toBe(id);

    await session.stop(true);
    expect(networkStop).toHaveBeenCalledTimes(2);
    expect(session.getState()).toMatchObject({ sessionId: null, busy: false, error: null });
  });

  it('keeps the native expiry reason visible after retiring a failed polling session', async () => {
    const bridge = createMockBridge();
    const networkStop = vi.spyOn(bridge, 'networkStop');
    const session = new NetworkInspectorSession(bridge);
    session.attach(() => undefined);
    session.setAvailable(true);
    session.start();
    await waitFor(() => expect(session.getState().sessionId).not.toBeNull());
    vi.spyOn(bridge, 'networkSnapshot').mockRejectedValueOnce(
      new Error('Network Inspector session expired after its heartbeat timed out.'),
    );

    session.poll();
    await waitFor(() => expect(session.getState().sessionId).toBeNull());
    expect(session.getState().error).toBe(
      'Network Inspector session expired after its heartbeat timed out.',
    );
    expect(networkStop).toHaveBeenCalledOnce();
  });

  it('does not let a stale poll response replace a successor session snapshot', async () => {
    const bridge = createMockBridge();
    const session = new NetworkInspectorSession(bridge);
    session.attach(() => undefined);
    session.setAvailable(true);
    session.start();
    await waitFor(() => expect(session.getState().sessionId).not.toBeNull());
    const staleId = session.getState().sessionId;
    const oldSnapshot = session.getState().snapshot!;
    const stalePoll = deferred<Awaited<ReturnType<typeof bridge.networkSnapshot>>>();
    vi.spyOn(bridge, 'networkSnapshot').mockReturnValueOnce(stalePoll.promise);

    session.poll();
    const stopping = session.stop(false);
    stalePoll.resolve({ ...oldSnapshot, sequence: oldSnapshot.sequence + 1 });
    await stopping;
    session.start();
    await waitFor(() => expect(session.getState().sessionId).not.toBe(staleId));

    expect(session.getState().snapshot?.sessionId).toBe(session.getState().sessionId);
  });
});
