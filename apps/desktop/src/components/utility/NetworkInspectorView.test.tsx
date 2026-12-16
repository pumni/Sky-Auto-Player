import { StrictMode } from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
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
        defaultGateways: [
          { address: 'fe80::2%12', family: 'IPv6', prefixLength: null },
          { address: 'fe80::3%12', family: 'IPv6', prefixLength: null },
        ],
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
        routeContext: {
          status: 'available',
          interfaceName: 'Test adapter with a long name for narrow layouts',
          interfaceIndex: 3,
          sourceAddress: 'fe80::1%12',
          gatewayAddress: 'fe80::2%12',
          capturedAtMs: 1_700_000_000_250,
          ageMs: 250,
          reason: null,
        },
      },
      ...Array.from({ length: 23 }, (_, index): NetworkSnapshot['tcpConnections'][number] => ({
        processPid: 42,
        localAddress: 'fe80::1%12',
        localPort: 4_569 + index,
        remoteAddress: `2001:db8::${index + 3}`,
        remotePort: 447,
        state: 'established',
        routeContext: {
          status: 'not_observed',
          interfaceName: null,
          interfaceIndex: null,
          sourceAddress: null,
          gatewayAddress: null,
          capturedAtMs: null,
          ageMs: null,
          reason: null,
        },
      })),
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

async function startInspectorWithAdapter(session: NetworkInspectorSession) {
  fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
  await screen.findByRole('button', { name: 'Stop inspection' });
  fireEvent.click(screen.getByRole('combobox', { name: 'Network adapter' }));
  fireEvent.click(await screen.findByRole('option', { name: /Test adapter/ }));
  expect(session.getSnapshot().phase).toBe('running');
}

function enterAuthorizedExternalTarget(target: string) {
  fireEvent.change(screen.getByLabelText('Optional diagnostic target (literal IP only)'), {
    target: { value: target },
  });
  const consent = screen.getByRole('checkbox', { name: /I confirm/ });
  fireEvent.click(consent);
  return consent;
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
    const view = render(<NetworkInspectorView session={session} active />);
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));

    const headingOrder = Array.from(view.container.querySelectorAll('h4')).map((heading) =>
      heading.textContent?.trim(),
    );
    expect(headingOrder.indexOf('Sky connections')).toBeLessThan(
      headingOrder.indexOf('Optional diagnostics'),
    );
    expect(
      await screen.findByText(/Sky endpoint observations: Partial observation/),
    ).toBeInTheDocument();
    expect(screen.getByText(/Adapter observations: Stale observation/)).toBeInTheDocument();
    expect(screen.getByText(/age 3\.2 s/)).toBeInTheDocument();
    expect(screen.getByText(/age 17\.2 s/)).toBeInTheDocument();
    expect(screen.getByText(/Local endpoint \[fe80::1%12\]:4567/)).toBeInTheDocument();
    expect(screen.getByText(/Remote endpoint \[2001:db8::42\]:443/)).toBeInTheDocument();
    expect(screen.getByText('OS route prediction · available')).toBeInTheDocument();
    expect(screen.getAllByText(/Captured .* · age 250 ms/)).toHaveLength(1);
    expect(screen.getByText(/Interface Test adapter with a long name/)).toBeInTheDocument();
    expect(
      screen.getByText(/Remote UDP peers, per-peer activity, Sky room-server identity/),
    ).toBeInTheDocument();
    expect(screen.getByText(/UDP local bind · \[::\]:4568/)).toBeInTheDocument();
    expect(screen.getByText(/One source is unavailable/)).toBeInTheDocument();
    const chart = screen.getByRole('img', { name: /Gateway probe RTT for the last 60 seconds/ });
    expect(chart.querySelector('path')?.getAttribute('d')?.match(/M/g)).toHaveLength(2);
  });

  it('keeps a short Sky peer list primary and expands only the remaining rows', async () => {
    const bridge = createMockBridge({ networkSnapshotFixture: populatedNetworkFixture() });
    const session = new NetworkInspectorSession(bridge);
    const view = render(<NetworkInspectorView session={session} active />);
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await screen.findByRole('button', { name: 'Stop inspection' });

    const skySection = view.container.querySelector<HTMLElement>(
      'section[aria-labelledby="network-sky-title"]',
    );
    expect(skySection).not.toBeNull();
    if (!skySection) throw new Error('Sky connection section is missing');
    expect(skySection.querySelectorAll('article')).toHaveLength(3);
    const additional = within(skySection).getByText('Additional observed TCP peers · 21');
    const fourthPeer = within(skySection).getByText(/\[2001:db8::5\]:447/);
    expect(additional).toBeInTheDocument();
    expect(fourthPeer).not.toBeVisible();

    fireEvent.click(additional);
    expect(fourthPeer).toBeVisible();
    expect(skySection.querySelectorAll('article')).toHaveLength(3);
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

  it.each([
    ['revoking external authorization', 'revoke' as const],
    ['changing the authorized target', 'change-target' as const],
  ])('stops a pending external start when %s', async (_label, revokeAction) => {
    const bridge = createMockBridge({ networkSnapshotFixture: populatedNetworkFixture() });
    const nativeSnapshot = bridge.networkSnapshot.bind(bridge);
    const startGate = deferred<void>();
    const networkSnapshot = vi
      .spyOn(bridge, 'networkSnapshot')
      .mockImplementation(async (request) => {
        const snapshot = await nativeSnapshot(request);
        if (request.action?.kind === 'start_external') await startGate.promise;
        return snapshot;
      });
    const session = new NetworkInspectorSession(bridge);
    render(<NetworkInspectorView session={session} active />);
    await startInspectorWithAdapter(session);

    const consent = enterAuthorizedExternalTarget('198.51.100.20');
    fireEvent.click(
      within(screen.getByLabelText('Diagnostic probe')).getByRole('button', { name: 'Start' }),
    );
    await waitFor(() =>
      expect(networkSnapshot).toHaveBeenCalledWith({
        sessionId: session.getSnapshot().sessionId,
        action: {
          kind: 'start_external',
          adapterId: 'luid-10',
          targetAddress: '198.51.100.20',
          authorized: true,
        },
      }),
    );

    if (revokeAction === 'revoke') {
      fireEvent.click(consent);
      expect(consent).not.toBeChecked();
    } else {
      fireEvent.change(screen.getByLabelText('Optional diagnostic target (literal IP only)'), {
        target: { value: '198.51.100.21' },
      });
      expect(consent).not.toBeChecked();
    }
    await waitFor(() => expect(session.getSnapshot().externalAction?.intent).toBe('stop'));
    expect(networkSnapshot).toHaveBeenCalledTimes(1);

    startGate.resolve();
    await waitFor(() =>
      expect(networkSnapshot).toHaveBeenCalledWith({
        sessionId: session.getSnapshot().sessionId,
        action: { kind: 'stop_external' },
      }),
    );
    expect(networkSnapshot).toHaveBeenCalledTimes(2);
  });

  it('stops a pending external start when changing the selected gateway', async () => {
    const bridge = createMockBridge({ networkSnapshotFixture: populatedNetworkFixture() });
    const nativeSnapshot = bridge.networkSnapshot.bind(bridge);
    const startGate = deferred<void>();
    const networkSnapshot = vi
      .spyOn(bridge, 'networkSnapshot')
      .mockImplementation(async (request) => {
        const snapshot = await nativeSnapshot(request);
        if (request.action?.kind === 'start_external') await startGate.promise;
        return snapshot;
      });
    const session = new NetworkInspectorSession(bridge);
    render(<NetworkInspectorView session={session} active />);
    await startInspectorWithAdapter(session);

    enterAuthorizedExternalTarget('198.51.100.30');
    fireEvent.click(
      within(screen.getByLabelText('Diagnostic probe')).getByRole('button', { name: 'Start' }),
    );
    await waitFor(() =>
      expect(networkSnapshot).toHaveBeenCalledWith(
        expect.objectContaining({ action: expect.objectContaining({ kind: 'start_external' }) }),
      ),
    );

    fireEvent.click(screen.getByRole('combobox', { name: 'Active default route gateway' }));
    fireEvent.keyDown(await screen.findByRole('option', { name: /fe80::3%12/ }), { key: 'Enter' });
    await waitFor(() => {
      expect(
        screen.getByRole('combobox', { name: 'Active default route gateway' }),
      ).toHaveTextContent('fe80::3%12');
      expect(session.getSnapshot().externalAction?.intent).toBe('stop');
      expect(screen.getByLabelText('Optional diagnostic target (literal IP only)')).toHaveValue('');
      expect(screen.getByRole('checkbox', { name: /I confirm/ })).not.toBeChecked();
    });

    startGate.resolve();
    await waitFor(() =>
      expect(networkSnapshot).toHaveBeenCalledWith({
        sessionId: session.getSnapshot().sessionId,
        action: { kind: 'stop_external' },
      }),
    );
  });

  it('monotonically revokes external consent when adapter identity changes away and back', async () => {
    const bridge = createMockBridge({ networkSnapshotFixture: populatedNetworkFixture() });
    const nativeSnapshot = bridge.networkSnapshot.bind(bridge);
    const session = new NetworkInspectorSession(bridge);
    render(<NetworkInspectorView session={session} active />);
    await startInspectorWithAdapter(session);

    const consent = enterAuthorizedExternalTarget('198.51.100.40');
    expect(consent).toBeChecked();
    let adapterStatus: 'up' | 'down' | null = null;
    const networkSnapshot = vi
      .spyOn(bridge, 'networkSnapshot')
      .mockImplementation(async (request) => {
        const snapshot = await nativeSnapshot(request);
        const status = adapterStatus;
        if (!request.action && status !== null) {
          return {
            ...snapshot,
            adapters: snapshot.adapters.map((adapter) => ({ ...adapter, status })),
          };
        }
        return snapshot;
      });

    fireEvent.click(
      within(screen.getByLabelText('Diagnostic probe')).getByRole('button', { name: 'Start' }),
    );
    await waitFor(() =>
      expect(networkSnapshot).toHaveBeenCalledWith(
        expect.objectContaining({ action: expect.objectContaining({ kind: 'start_external' }) }),
      ),
    );
    act(() => session.poll());
    await waitFor(() =>
      expect(session.getSnapshot().snapshot?.externalProbe.state).toBe('running'),
    );

    adapterStatus = 'down';
    act(() => session.poll());
    await waitFor(() => expect(consent).not.toBeChecked());
    expect(screen.getByLabelText('Optional diagnostic target (literal IP only)')).toHaveValue('');
    await waitFor(() =>
      expect(networkSnapshot).toHaveBeenCalledWith({
        sessionId: session.getSnapshot().sessionId,
        action: { kind: 'stop_external' },
      }),
    );

    adapterStatus = 'up';
    act(() => session.poll());
    await waitFor(() => expect(session.getSnapshot().snapshot?.adapters[0]?.status).toBe('up'));
    expect(consent).not.toBeChecked();
    expect(screen.getByLabelText('Optional diagnostic target (literal IP only)')).toHaveValue('');
    await waitFor(() =>
      expect(session.getSnapshot().snapshot?.externalProbe.state).toBe('stopped'),
    );
  });

  it('freezes stopped probe presentation and removes actions after native stop acknowledgement', async () => {
    const fixture = populatedNetworkFixture();
    fixture.gatewayProbe = {
      state: 'running',
      targetAddress: 'fe80::2%12',
      sourceAddress: 'fe80::1%12',
      routeGatewayAddress: null,
      reason: null,
      successfulCount: 1,
      eligibleAttemptCount: 0,
      timeoutCount: 0,
      unreachableCount: 0,
      errorCount: 0,
      canceledCount: 0,
      latestSuccessMs: 1.25,
      latestSuccessAtMs: 1_700_000_000_000,
      p50Ms: null,
      p95Ms: null,
      p95MinusP50Ms: null,
      timeoutRatePercent: null,
      samples: [{ ageMs: 2_000, outcome: 'reply', roundTripMs: 1.25 }],
    };
    const bridge = createMockBridge({ networkSnapshotFixture: fixture });
    const session = new NetworkInspectorSession(bridge);
    render(<NetworkInspectorView session={session} active />);
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await waitFor(() => expect(session.getSnapshot().phase).toBe('running'));

    fireEvent.click(screen.getByRole('button', { name: 'Stop inspection' }));
    await waitFor(() => expect(session.getSnapshot().snapshotHistorical).toBe(true));

    const gatewayControls = screen.getByLabelText('Gateway probe');
    expect(
      within(gatewayControls).getByText(/Historical · last observed Running/),
    ).toBeInTheDocument();
    expect(within(gatewayControls).queryByRole('button', { name: 'Stop' })).not.toBeInTheDocument();
    expect(screen.getByText(/Historical snapshot · native stop acknowledged/)).toBeInTheDocument();
    expect(
      screen.getByText(/Adapter observations: Historical · Stale observation/),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/Sky endpoint observations: Historical · Partial observation/),
    ).toBeInTheDocument();
    expect(screen.getAllByText(/Historical · OS route prediction · available/).length).toBe(1);
    expect(session.getSnapshot().stoppedAtMs).not.toBeNull();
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
