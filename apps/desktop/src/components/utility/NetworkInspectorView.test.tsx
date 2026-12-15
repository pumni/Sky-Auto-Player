import { StrictMode } from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createMockBridge } from '../../bridge/mockBridge';
import type { NetworkStart, NetworkSnapshot } from '../../bridge/DesktopBridge';
import { NetworkInspectorSession } from './NetworkInspectorSession';
import { NetworkInspectorView } from './NetworkInspectorView';

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((resolvePromise) => {
    resolve = resolvePromise;
  });
  return { promise, resolve };
}

function populatedNetworkFixture(): Partial<
  Omit<NetworkSnapshot, 'sessionId' | 'generation' | 'sequence'>
> {
  return {
    status: 'available',
    adapterStatus: 'stale',
    adapterCapturedAtMs: 1_700_000_000_000,
    adapterAgeMs: 17_240,
    adapters: [
      {
        id: 'luid-10',
        interfaceIndex: 3,
        name: 'Test adapter with a long name for narrow layouts',
        status: 'up',
        linkSpeedBps: 1_000_000,
        addresses: [{ address: 'fe80::1%12', family: 'IPv6', prefixLength: 64 }],
        gateways: [{ address: 'fe80::2%12', family: 'IPv6', prefixLength: null }],
        defaultGateways: [{ address: 'fe80::2%12', family: 'IPv6', prefixLength: null }],
      },
    ],
    endpointStatus: 'partial',
    endpointReason: 'One source is unavailable.',
    endpointCapturedAtMs: 1_700_000_000_500,
    endpointAgeMs: 3_200,
    skyProcesses: [{ pid: 42, executableName: 'SkyClient.exe' }],
    tcpConnections: [
      {
        processPid: 42,
        localAddress: 'fe80::1%12',
        localPort: 4567,
        remoteAddress: '2001:db8::42',
        remotePort: 443,
        state: 'established',
      },
    ],
    udpLocalBindings: [{ processPid: 42, localAddress: '::', localPort: 4568 }],
    gatewayProbe: {
      state: 'idle',
      targetAddress: null,
      sourceAddress: null,
      routeGatewayAddress: null,
      reason: null,
      successfulCount: 0,
      eligibleAttemptCount: 0,
      timeoutCount: 0,
      unreachableCount: 0,
      errorCount: 0,
      canceledCount: 0,
      latestSuccessMs: null,
      latestSuccessAtMs: null,
      p50Ms: null,
      p95Ms: null,
      p95MinusP50Ms: null,
      timeoutRatePercent: null,
      samples: [
        { ageMs: 6_000, outcome: 'reply', roundTripMs: 12.5 },
        { ageMs: 3_000, outcome: 'timeout', roundTripMs: null },
        { ageMs: 1_000, outcome: 'reply', roundTripMs: 10.25 },
      ],
    },
  };
}

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe('NetworkInspectorView', () => {
  it('opens the offline Playback Guide from the quality section', () => {
    const onGuideOpen = vi.fn();
    const session = new NetworkInspectorSession(createMockBridge());
    render(<NetworkInspectorView session={session} onGuideOpen={onGuideOpen} active />);

    fireEvent.click(screen.getByRole('button', { name: 'Open Playback Guide' }));
    expect(onGuideOpen).toHaveBeenCalledOnce();
  });

  it('starts only after a request and retires the session when the view becomes inactive', async () => {
    const bridge = createMockBridge();
    const networkStart = vi.spyOn(bridge, 'networkStart');
    const networkSnapshot = vi.spyOn(bridge, 'networkSnapshot');
    const networkStop = vi.spyOn(bridge, 'networkStop');
    const session = new NetworkInspectorSession(bridge);
    const view = render(<NetworkInspectorView session={session} active />);

    expect(networkStart).not.toHaveBeenCalled();
    expect(networkSnapshot).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await waitFor(() => expect(networkStart).toHaveBeenCalledOnce());
    expect(await screen.findByRole('button', { name: 'Stop inspection' })).toBeInTheDocument();
    expect(networkSnapshot).not.toHaveBeenCalled();

    view.rerender(<NetworkInspectorView session={session} active={false} />);
    await waitFor(() =>
      expect(networkStop).toHaveBeenCalledWith({ sessionId: expect.any(String) }),
    );
    expect(session.getSnapshot().sessionId).toBeNull();
  });

  it('retains the same application controller across tab unmount and reopen', async () => {
    const bridge = createMockBridge();
    const session = new NetworkInspectorSession(bridge);
    const networkStart = vi.spyOn(bridge, 'networkStart');
    const networkStop = vi.spyOn(bridge, 'networkStop');
    const first = render(<NetworkInspectorView session={session} active />);
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await waitFor(() => expect(session.getSnapshot().phase).toBe('running'));
    first.unmount();
    await waitFor(() => expect(session.getSnapshot().phase).toBe('idle'));
    expect(networkStop).toHaveBeenCalledOnce();

    render(<NetworkInspectorView session={session} active />);
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await waitFor(() => expect(networkStart).toHaveBeenCalledTimes(2));
    expect(session.getSnapshot().phase).toBe('running');
  });

  it('blocks a reopened tab from starting until its prior stop is acknowledged', async () => {
    const bridge = createMockBridge();
    const session = new NetworkInspectorSession(bridge);
    const networkStart = vi.spyOn(bridge, 'networkStart');
    const stopGate = deferred<void>();
    const nativeStop = bridge.networkStop.bind(bridge);
    const networkStop = vi.spyOn(bridge, 'networkStop').mockImplementation(async (request) => {
      await stopGate.promise;
      return nativeStop(request);
    });
    const first = render(<NetworkInspectorView session={session} active />);
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await waitFor(() => expect(session.getSnapshot().phase).toBe('running'));
    const retiredSessionId = session.getSnapshot().sessionId;

    first.unmount();
    await waitFor(() => expect(networkStop).toHaveBeenCalledWith({ sessionId: retiredSessionId }));
    expect(session.getSnapshot()).toMatchObject({
      phase: 'retiring',
      sessionId: retiredSessionId,
    });

    render(<NetworkInspectorView session={session} active />);
    expect(screen.getByRole('status').textContent).toBe('Stopping inspection');
    expect(screen.getByRole('button', { name: 'Stop inspection' })).toBeDisabled();
    expect(screen.queryByRole('button', { name: 'Start inspection' })).not.toBeInTheDocument();
    expect(networkStart).toHaveBeenCalledOnce();

    await act(async () => {
      stopGate.resolve();
      await stopGate.promise;
    });
    await waitFor(() =>
      expect(session.getSnapshot()).toMatchObject({ phase: 'idle', sessionId: null }),
    );
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await waitFor(() => expect(networkStart).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(session.getSnapshot().phase).toBe('running'));
    expect(session.getSnapshot().sessionId).not.toBe(retiredSessionId);
  });

  it('does not create duplicate native starts during StrictMode effect replay', async () => {
    const bridge = createMockBridge();
    const session = new NetworkInspectorSession(bridge);
    const networkStart = vi.spyOn(bridge, 'networkStart');
    const networkStop = vi.spyOn(bridge, 'networkStop');
    const view = render(
      <StrictMode>
        <NetworkInspectorView session={session} active />
      </StrictMode>,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await waitFor(() => expect(session.getSnapshot().phase).toBe('running'));
    expect(networkStart).toHaveBeenCalledOnce();
    view.unmount();
    await waitFor(() => expect(networkStop).toHaveBeenCalledOnce());
  });

  it('cancels a late native start after the view deactivates', async () => {
    const bridge = createMockBridge();
    const resultBridge = createMockBridge();
    const nativeStart = await resultBridge.networkStart();
    const startGate = deferred<NetworkStart>();
    vi.spyOn(bridge, 'networkStart').mockReturnValue(startGate.promise);
    const networkStop = vi.spyOn(bridge, 'networkStop');
    const session = new NetworkInspectorSession(bridge);
    const view = render(<NetworkInspectorView session={session} active />);
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await waitFor(() => expect(bridge.networkStart).toHaveBeenCalledOnce());
    view.rerender(<NetworkInspectorView session={session} active={false} />);
    startGate.resolve(nativeStart);
    await waitFor(() =>
      expect(networkStop).toHaveBeenCalledWith({ sessionId: nativeStart.sessionId }),
    );
    expect(networkStop).toHaveBeenCalledOnce();
  });

  it('shows independent partial and stale source freshness and readable IPv6 endpoints', async () => {
    const bridge = createMockBridge({ networkSnapshotFixture: populatedNetworkFixture() });
    const session = new NetworkInspectorSession(bridge);
    render(<NetworkInspectorView session={session} active />);
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));

    expect(
      await screen.findByText(/Endpoint observations: Partial observation/),
    ).toBeInTheDocument();
    expect(screen.getByText(/Adapter observations: Stale observation/)).toBeInTheDocument();
    expect(screen.getByText(/age 3\.2 s/)).toBeInTheDocument();
    expect(screen.getByText(/age 17\.2 s/)).toBeInTheDocument();
    expect(screen.getByText(/Local \[fe80::1%12\]:4567/)).toBeInTheDocument();
    expect(screen.getByText(/Remote \[2001:db8::42\]:443/)).toBeInTheDocument();
    expect(screen.getByText(/UDP local bind · \[::\]:4568/)).toBeInTheDocument();
    expect(screen.getByText(/One source is unavailable/)).toBeInTheDocument();
    const chart = screen.getByRole('img', { name: /Gateway probe RTT for the last 60 seconds/ });
    expect(chart.querySelector('path')?.getAttribute('d')?.match(/M/g)).toHaveLength(2);
  });

  it('keys diagnostic consent to this session, adapter identity, and exact target', async () => {
    const bridge = createMockBridge({ networkSnapshotFixture: populatedNetworkFixture() });
    const session = new NetworkInspectorSession(bridge);
    render(<NetworkInspectorView session={session} active />);
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await screen.findByRole('button', { name: 'Stop inspection' });

    const adapter = screen.getByRole('combobox', { name: 'Network adapter' });
    fireEvent.click(adapter);
    fireEvent.click(await screen.findByRole('option', { name: /Test adapter/ }));
    const target = screen.getByLabelText('Optional diagnostic target (literal IP only)');
    const consent = screen.getByRole('checkbox', { name: /I confirm I’m authorized/ });
    fireEvent.change(target, { target: { value: '2001:db8::123' } });
    fireEvent.click(consent);
    expect(consent).toBeChecked();

    fireEvent.change(target, { target: { value: '2001:db8::124' } });
    expect(consent).not.toBeChecked();
    fireEvent.change(target, { target: { value: '2001:db8::123' } });
    expect(consent).not.toBeChecked();
  });

  it('gives a single reply a visible chart point and includes failed samples in its text equivalent', async () => {
    const fixture = populatedNetworkFixture();
    if (fixture.gatewayProbe) {
      fixture.gatewayProbe.samples = [{ ageMs: 1_000, outcome: 'reply', roundTripMs: 10.25 }];
    }
    const bridge = createMockBridge({ networkSnapshotFixture: fixture });
    const session = new NetworkInspectorSession(bridge);
    render(<NetworkInspectorView session={session} active />);
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await screen.findByRole('button', { name: 'Stop inspection' });

    const charts = screen.getAllByRole('img', { name: /RTT for the last 60 seconds/ });
    expect(charts.length).toBeGreaterThan(0);
    expect(charts[0]?.querySelectorAll('circle')).toHaveLength(1);
    expect(charts[1]?.querySelectorAll('circle')).toHaveLength(0);
    expect(screen.getByText('No samples yet.')).toBeInTheDocument();
    expect(screen.getByText(/1\.0 s ago · 10\.25 ms/)).toBeInTheDocument();
    expect(screen.getAllByText(/60 seconds ago/).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/^Now$/).length).toBeGreaterThan(0);
  });

  it('stops polling and disables probes after terminal state', async () => {
    const bridge = createMockBridge({ networkTerminalAfterPolls: 1 });
    const networkSnapshot = vi.spyOn(bridge, 'networkSnapshot');
    const session = new NetworkInspectorSession(bridge);
    render(<NetworkInspectorView session={session} active />);
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await waitFor(() => expect(session.getSnapshot().phase).toBe('running'));

    act(() => session.poll());
    await waitFor(() => expect(session.getSnapshot().phase).toBe('terminal'));
    expect(screen.getByText(/Native inspection ended/)).toBeInTheDocument();
    expect(screen.getByRole('combobox', { name: 'Network adapter' })).toBeDisabled();
    const callsAtTerminal = networkSnapshot.mock.calls.length;
    act(() => session.poll());
    await Promise.resolve();
    expect(networkSnapshot).toHaveBeenCalledTimes(callsAtTerminal);
  });
});
