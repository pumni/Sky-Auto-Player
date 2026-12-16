import { afterEach, describe, expect, it, vi } from 'vitest';
import { createMockBridge } from '../../bridge/mockBridge';
import type { NetworkStart } from '../../bridge/DesktopBridge';
import { NetworkInspectorSession } from './NetworkInspectorSession';

const gatewayAction = {
  kind: 'start_gateway',
  adapterId: 'luid-10',
  targetAddress: '192.0.2.1',
  sourceAddress: '192.0.2.2',
  remoteAddress: '198.51.100.42',
  remotePort: 443,
} as const;

function createGatewayBridge() {
  return createMockBridge({
    networkSnapshotFixture: {
      status: 'available',
      endpointStatus: 'observed',
      tcpConnections: [
        {
          remoteAddress: gatewayAction.remoteAddress,
          remotePort: gatewayAction.remotePort,
          state: 'Established',
          routeContext: {
            status: 'available',
            interfaceId: gatewayAction.adapterId,
            interfaceName: 'Test Ethernet',
            sourceAddress: gatewayAction.sourceAddress,
            gatewayAddress: gatewayAction.targetAddress,
            reason: null,
          },
        },
      ],
    },
  });
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((resolvePromise) => {
    resolve = resolvePromise;
  });
  return { promise, resolve };
}

afterEach(() => vi.restoreAllMocks());

describe('NetworkInspectorSession app-owned lifecycle', () => {
  it('keeps native state when React subscribers detach and reconnect', async () => {
    const bridge = createGatewayBridge();
    const session = new NetworkInspectorSession(bridge);
    const networkStop = vi.spyOn(bridge, 'networkStop');
    session.setAvailable(true);
    const unsubscribe = session.subscribe(() => undefined);
    session.start();
    await vi.waitFor(() => expect(session.getSnapshot().phase).toBe('running'));
    const snapshot = session.getSnapshot();

    unsubscribe();
    expect(session.getSnapshot()).toBe(snapshot);
    expect(session.getSnapshot().sessionId).toBe(snapshot.sessionId);
    expect(networkStop).not.toHaveBeenCalled();

    const listener = vi.fn();
    const detachAgain = session.subscribe(listener);
    expect(session.getSnapshot()).toBe(snapshot);
    detachAgain();
    await session.stop();
    expect(session.getSnapshot().phase).toBe('idle');
    expect(networkStop).toHaveBeenCalledOnce();
  });

  it('retains an unacknowledged native ID and retries explicit retirement', async () => {
    const bridge = createMockBridge();
    const session = new NetworkInspectorSession(bridge);
    const nativeStop = bridge.networkStop.bind(bridge);
    const networkStop = vi
      .spyOn(bridge, 'networkStop')
      .mockRejectedValueOnce(new Error('native stop unavailable'))
      .mockImplementation(nativeStop);
    session.setAvailable(true);
    session.start();
    await vi.waitFor(() => expect(session.getSnapshot().phase).toBe('running'));
    const id = session.getSnapshot().sessionId;

    expect(await session.stop()).toBe(false);
    expect(session.getSnapshot()).toMatchObject({ phase: 'retirement_failed', sessionId: id });
    session.start();
    expect(session.getSnapshot().sessionId).toBe(id);
    expect(await session.stop()).toBe(true);
    expect(networkStop).toHaveBeenNthCalledWith(2, { sessionId: id });
    expect(session.getSnapshot()).toMatchObject({ phase: 'idle', sessionId: null });
  });

  it('cancels a queued start before making a native call', async () => {
    const bridge = createMockBridge();
    const session = new NetworkInspectorSession(bridge);
    const networkStart = vi.spyOn(bridge, 'networkStart');
    session.setAvailable(true);

    session.start();
    expect(await session.stop()).toBe(true);
    await Promise.resolve();
    expect(networkStart).not.toHaveBeenCalled();
    expect(session.getSnapshot()).toMatchObject({ phase: 'idle', sessionId: null });
  });

  it('retires a late native start after cancellation without losing its ID', async () => {
    const bridge = createMockBridge();
    const resultBridge = createMockBridge();
    const nativeStart = await resultBridge.networkStart();
    const startGate = deferred<NetworkStart>();
    vi.spyOn(bridge, 'networkStart').mockReturnValue(startGate.promise);
    const networkStop = vi
      .spyOn(bridge, 'networkStop')
      .mockResolvedValue({ sessionId: nativeStart.sessionId, stopped: true });
    const session = new NetworkInspectorSession(bridge);
    session.setAvailable(true);
    session.start();
    await vi.waitFor(() => expect(bridge.networkStart).toHaveBeenCalledOnce());

    const stopped = session.stop();
    expect(session.getSnapshot().phase).toBe('retiring');
    startGate.resolve(nativeStart);
    expect(await stopped).toBe(true);
    expect(networkStop).toHaveBeenCalledWith({ sessionId: nativeStart.sessionId });
    expect(networkStop).toHaveBeenCalledOnce();
    expect(session.getSnapshot()).toMatchObject({ phase: 'idle', sessionId: null });
  });

  it('retains a late native ID when cancellation retirement fails and retries it', async () => {
    const bridge = createMockBridge();
    const resultBridge = createMockBridge();
    const nativeStart = await resultBridge.networkStart();
    const startGate = deferred<NetworkStart>();
    vi.spyOn(bridge, 'networkStart').mockReturnValue(startGate.promise);
    const networkStop = vi
      .spyOn(bridge, 'networkStop')
      .mockRejectedValueOnce(new Error('late native stop unavailable'))
      .mockResolvedValue({ sessionId: nativeStart.sessionId, stopped: true });
    const session = new NetworkInspectorSession(bridge);
    session.setAvailable(true);
    session.start();
    await vi.waitFor(() => expect(bridge.networkStart).toHaveBeenCalledOnce());

    const stopped = session.stop();
    startGate.resolve(nativeStart);
    expect(await stopped).toBe(false);
    expect(session.getSnapshot()).toMatchObject({
      phase: 'retirement_failed',
      sessionId: nativeStart.sessionId,
    });

    expect(await session.stop()).toBe(true);
    expect(networkStop).toHaveBeenNthCalledWith(1, { sessionId: nativeStart.sessionId });
    expect(networkStop).toHaveBeenNthCalledWith(2, { sessionId: nativeStart.sessionId });
    expect(session.getSnapshot()).toMatchObject({ phase: 'idle', sessionId: null });
  });

  it('replaces the bridge only after the old native session acknowledges stop', async () => {
    const oldBridge = createMockBridge();
    const nextBridge = createMockBridge();
    const session = new NetworkInspectorSession(oldBridge);
    const oldStop = vi.spyOn(oldBridge, 'networkStop');
    const nextStart = vi.spyOn(nextBridge, 'networkStart');
    const stopGate = deferred<{ sessionId: string; stopped: boolean }>();
    oldStop.mockReturnValue(stopGate.promise);
    session.setAvailable(true);
    session.start();
    await vi.waitFor(() => expect(session.getSnapshot().phase).toBe('running'));

    const oldSessionId = session.getSnapshot().sessionId;
    const replaced = session.replaceBridge(nextBridge);
    expect(session.getSnapshot()).toMatchObject({ phase: 'retiring', sessionId: oldSessionId });
    await vi.waitFor(() => expect(oldStop).toHaveBeenCalledOnce());
    expect(nextStart).not.toHaveBeenCalled();
    stopGate.resolve({ sessionId: oldSessionId!, stopped: true });
    expect(await replaced).toBe(true);
    expect(session.getSnapshot()).toMatchObject({ phase: 'idle', sessionId: null });

    session.start();
    await vi.waitFor(() => expect(nextStart).toHaveBeenCalledOnce());
    expect(session.getSnapshot().phase).toBe('running');
    await session.dispose();
  });

  it('keeps app disposal retiring until acknowledged and rejects later starts', async () => {
    const bridge = createMockBridge();
    const networkStart = vi.spyOn(bridge, 'networkStart');
    const networkStop = vi.spyOn(bridge, 'networkStop');
    const session = new NetworkInspectorSession(bridge);
    session.setAvailable(true);
    session.start();
    await vi.waitFor(() => expect(session.getSnapshot().phase).toBe('running'));
    const sessionId = session.getSnapshot().sessionId;
    const stopGate = deferred<{ sessionId: string; stopped: boolean }>();
    networkStop.mockReturnValue(stopGate.promise);

    const disposed = session.dispose();
    expect(session.getSnapshot()).toMatchObject({ phase: 'retiring', sessionId });
    session.start();
    expect(networkStart).toHaveBeenCalledOnce();

    stopGate.resolve({ sessionId: sessionId!, stopped: true });
    expect(await disposed).toBe(true);
    expect(session.getSnapshot()).toMatchObject({ phase: 'disposed', sessionId: null });
    session.setAvailable(true);
    session.start();
    await Promise.resolve();
    expect(networkStart).toHaveBeenCalledOnce();
  });

  it('supersedes queued starts with one bounded stop intent per probe', async () => {
    const bridge = createGatewayBridge();
    const networkSnapshot = vi.spyOn(bridge, 'networkSnapshot');
    const session = new NetworkInspectorSession(bridge);
    session.setAvailable(true);
    session.start();
    await vi.waitFor(() => expect(session.getSnapshot().phase).toBe('running'));

    for (let index = 0; index < 100; index += 1) {
      session.action(gatewayAction);
    }
    session.action({ kind: 'stop_gateway' });
    await vi.waitFor(() => expect(networkSnapshot).toHaveBeenCalledOnce());
    expect(networkSnapshot).toHaveBeenCalledWith({
      sessionId: session.getSnapshot().sessionId,
      action: { kind: 'stop_gateway' },
    });
    expect(session.getSnapshot().probeAction).toBeNull();
    expect(session.getSnapshot().snapshot?.gatewayProbe.state).toBe('idle');
    await session.dispose();
  });

  it.each(['start', 'stop'] as const)(
    'retires the owned session when a probe %s acknowledgement is uncertain and retries failed retirement',
    async (intent) => {
      const bridge = createGatewayBridge();
      const session = new NetworkInspectorSession(bridge);
      const networkSnapshot = vi.spyOn(bridge, 'networkSnapshot');
      const originalStop = bridge.networkStop.bind(bridge);
      const networkStop = vi
        .spyOn(bridge, 'networkStop')
        .mockRejectedValueOnce(new Error('native stop acknowledgement was lost'))
        .mockImplementation(originalStop);
      session.setAvailable(true);
      session.start();
      await vi.waitFor(() => expect(session.getSnapshot().phase).toBe('running'));
      const sessionId = session.getSnapshot().sessionId;

      if (intent === 'stop') {
        session.action(gatewayAction);
        await vi.waitFor(() => expect(session.getSnapshot().snapshot?.sequence).toBeGreaterThan(0));
        session.poll();
        await vi.waitFor(() =>
          expect(session.getSnapshot().snapshot?.gatewayProbe.state).toBe('running'),
        );
      }

      networkSnapshot.mockRejectedValueOnce(
        new Error(`native probe ${intent} acknowledgement was lost`),
      );
      session.action(intent === 'start' ? gatewayAction : { kind: 'stop_gateway' });

      await vi.waitFor(() => expect(session.getSnapshot().phase).toBe('retirement_failed'));
      expect(session.getSnapshot()).toMatchObject({ sessionId, phase: 'retirement_failed' });
      expect(session.getSnapshot().error).toContain(`probe ${intent} acknowledgement was lost`);
      expect(session.getSnapshot().error).toContain('native stop acknowledgement was lost');
      expect(networkStop).toHaveBeenCalledTimes(1);

      const snapshotCallCount = networkSnapshot.mock.calls.length;
      session.poll();
      await Promise.resolve();
      expect(networkSnapshot).toHaveBeenCalledTimes(snapshotCallCount);

      expect(await session.stop()).toBe(true);
      expect(networkStop).toHaveBeenCalledTimes(2);
      expect(session.getSnapshot()).toMatchObject({
        phase: 'idle',
        sessionId: null,
        snapshotHistorical: true,
      });
      expect(session.getSnapshot().error).toContain(`probe ${intent} acknowledgement was lost`);
    },
  );

  it('does not poll or send probe actions after terminal state and explicit retirement', async () => {
    const bridge = createMockBridge({
      networkTerminalAfterPolls: 1,
      networkTerminalStatus: 'error',
    });
    const networkSnapshot = vi.spyOn(bridge, 'networkSnapshot');
    const networkStop = vi.spyOn(bridge, 'networkStop');
    const session = new NetworkInspectorSession(bridge);
    session.setAvailable(true);
    session.start();
    await vi.waitFor(() => expect(session.getSnapshot().phase).toBe('running'));

    session.poll();
    await vi.waitFor(() => expect(session.getSnapshot().phase).toBe('terminal'));
    const terminalSnapshot = session.getSnapshot().snapshot;
    expect(terminalSnapshot?.terminalReason).toMatch(/terminal error/);
    expect(networkStop).toHaveBeenCalledWith({ sessionId: terminalSnapshot?.sessionId });
    const snapshotCalls = networkSnapshot.mock.calls.length;
    session.poll();
    session.action(gatewayAction);
    await Promise.resolve();
    expect(networkSnapshot).toHaveBeenCalledTimes(snapshotCalls);
    expect(session.getSnapshot().snapshot).toBe(terminalSnapshot);
  });
});
