import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { NetworkSnapshot } from '../../bridge/DesktopBridge';
import { createMockBridge } from '../../bridge/mockBridge';
import { NetworkInspectorSession } from './NetworkInspectorSession';
import { NetworkInspectorView } from './NetworkInspectorView';

function populatedNetworkFixture(
  count = 4,
): Partial<Omit<NetworkSnapshot, 'sessionId' | 'generation' | 'sequence'>> {
  return {
    status: 'available',
    endpointStatus: 'partial',
    endpointReason: null,
    tcpConnections: Array.from({ length: count }, (_, index) => ({
      remoteAddress: `2001:db8::${(index + 1).toString(16)}`,
      remotePort: 443 + index,
      state: 'Established',
      routeContext: {
        status: 'available',
        interfaceId: 'luid-10',
        interfaceName: 'Test Ethernet',
        sourceAddress: 'fe80::1%12',
        gatewayAddress: 'fe80::2%12',
        reason: null,
      },
    })),
  };
}

function measuredGatewayProbe(): NetworkSnapshot['gatewayProbe'] {
  return {
    state: 'running',
    targetAddress: 'fe80::2%12',
    reason: null,
    successfulCount: 5,
    eligibleAttemptCount: 6,
    timeoutCount: 1,
    p50Ms: 42.7,
    p95MinusP50Ms: 8.6,
    timeoutRatePercent: 16.67,
  };
}

function renderInspector(
  networkSnapshotFixture?: Partial<Omit<NetworkSnapshot, 'sessionId' | 'generation' | 'sequence'>>,
) {
  const bridge = createMockBridge(networkSnapshotFixture ? { networkSnapshotFixture } : undefined);
  const session = new NetworkInspectorSession(bridge);
  const view = render(<NetworkInspectorView session={session} active />);
  return { bridge, session, view };
}

afterEach(cleanup);

describe('Network Inspector compact product surface', () => {
  it('waits for an explicit inspection start and reports only observed state', async () => {
    const { bridge, session } = renderInspector();
    const networkStart = vi.spyOn(bridge, 'networkStart');

    expect(screen.getByText('Not checked')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Start inspection' })).toBeEnabled();
    expect(networkStart).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await waitFor(() => expect(networkStart).toHaveBeenCalledOnce());
    await screen.findByRole('button', { name: 'Stop inspection' });

    expect(screen.getByText('Observing')).toBeInTheDocument();
    expect(screen.getByText('Sky not detected')).toBeInTheDocument();
    expect(
      screen.getByText('Sky is not running or has no observed remote TCP peers.'),
    ).toBeInTheDocument();
    expect(session.getSnapshot().snapshotHistorical).toBe(false);
  });

  it('keeps two useful IPv6 peers visible and reveals all peers with route context', async () => {
    const { session, view } = renderInspector(populatedNetworkFixture(24));
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await screen.findByRole('button', { name: 'Stop inspection' });

    expect(screen.getByRole('heading', { name: 'Remote TCP peers' })).toBeInTheDocument();
    expect(screen.getByText('24')).toBeInTheDocument();
    expect(screen.getByText('[2001:db8::1]:443')).toBeVisible();
    expect(screen.getByText('[2001:db8::2]:444')).toBeVisible();
    const allPeers = screen.getByText('Show all observed TCP peers · 24');
    expect(allPeers).toBeInTheDocument();
    expect(screen.queryByText('[2001:db8::3]:445')).not.toBeInTheDocument();

    fireEvent.click(allPeers);
    expect(allPeers.closest('details')).toHaveAttribute('open');
    const thirdPeer = screen.getByText(/\[2001:db8::3\]:445/);
    expect(thirdPeer).toBeVisible();
    const thirdPeerRow = thirdPeer.closest('li');
    if (!thirdPeerRow) throw new Error('third peer row was not rendered');
    expect(
      within(thirdPeerRow).getByText(/Test Ethernet.*source fe80::1%12.*gateway \[fe80::2%12\]/),
    ).toBeVisible();
    expect(view.container.querySelectorAll('[data-network-inspector-viewport]')).toHaveLength(1);
    expect(view.container.querySelectorAll('[data-slot="scroll-area"]')).toHaveLength(1);
    expect(view.container.querySelectorAll('[data-slot="scroll-area-viewport"]')).toHaveLength(1);
    expect(view.container.querySelectorAll('[data-network-inspector-viewport] img')).toHaveLength(
      0,
    );
    expect(screen.getAllByText('Game server ping, loss and jitter unavailable.')).toHaveLength(1);
    expect(
      screen.queryByText(/UDP local bind|process ID|local port|interface index/i),
    ).not.toBeInTheDocument();
    expect(session.getSnapshot().snapshot?.tcpConnections).toHaveLength(24);
  });

  it('starts and stops only a gateway test bound to the current TCP source identity', async () => {
    const { bridge, session } = renderInspector(populatedNetworkFixture(1));
    const networkSnapshot = vi.spyOn(bridge, 'networkSnapshot');
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await screen.findByRole('button', { name: 'Stop inspection' });

    fireEvent.click(screen.getByRole('button', { name: 'Start test' }));
    await waitFor(() =>
      expect(networkSnapshot).toHaveBeenCalledWith({
        sessionId: session.getSnapshot().sessionId,
        action: {
          kind: 'start_gateway',
          adapterId: 'luid-10',
          targetAddress: 'fe80::2%12',
          sourceAddress: 'fe80::1%12',
          remoteAddress: '2001:db8::1',
          remotePort: 443,
        },
      }),
    );
    expect(screen.getByText('Measures the local gateway [fe80::2%12].')).toBeInTheDocument();
    await screen.findByRole('button', { name: 'Stop test' });

    fireEvent.click(screen.getByRole('button', { name: 'Stop test' }));
    await waitFor(() =>
      expect(networkSnapshot).toHaveBeenCalledWith({
        sessionId: session.getSnapshot().sessionId,
        action: { kind: 'stop_gateway' },
      }),
    );
  });

  it('does not offer a local test when the attributed gateway is ambiguous or unavailable', async () => {
    const fixture = populatedNetworkFixture(2);
    const second = fixture.tcpConnections?.[1];
    if (!second) throw new Error('missing second TCP fixture');
    second.routeContext.gatewayAddress = 'fe80::3%12';
    renderInspector(fixture);
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await screen.findByRole('button', { name: 'Stop inspection' });

    expect(
      screen.getByText('A single gateway tied to an observed source is unavailable.'),
    ).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Start test' })).not.toBeInTheDocument();
  });

  it('shows measured statistics without a chart and freezes a stopped snapshot without actions', async () => {
    const fixture = {
      ...populatedNetworkFixture(1),
      gatewayProbe: measuredGatewayProbe(),
    };
    const { session } = renderInspector(fixture);
    fireEvent.click(screen.getByRole('button', { name: 'Start inspection' }));
    await screen.findByRole('button', { name: 'Stop inspection' });

    expect(screen.getByText('42.7 ms')).toBeInTheDocument();
    expect(screen.getByText('17% · 1/6')).toBeInTheDocument();
    expect(screen.getByText('8.6 ms')).toBeInTheDocument();
    expect(screen.getByText('Last 60 seconds · 6 measured attempts')).toBeInTheDocument();
    expect(screen.queryByRole('img')).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Stop inspection' }));
    await waitFor(() => expect(session.getSnapshot().snapshotHistorical).toBe(true));
    expect(screen.getByText('Historical')).toBeInTheDocument();
    expect(screen.getByText('Stopped')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Stop test' })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Start test' })).not.toBeInTheDocument();
    expect(
      within(screen.getByRole('region', { name: 'Network Inspector' })).getByText('42.7 ms'),
    ).toBeInTheDocument();
  });
});
