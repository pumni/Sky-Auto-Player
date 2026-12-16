import { useEffect, useSyncExternalStore } from 'react';
import type { NetworkSnapshot } from '../../bridge/DesktopBridge';
import { Button } from '../ui/button';
import {
  ScrollAreaContent,
  ScrollAreaRoot,
  ScrollAreaScrollbar,
  ScrollAreaThumb,
  ScrollAreaViewport,
} from '../ui/scroll-area';
import { StatusBadge, type StatusBadgeTone } from '../ui/StatusBadge';
import type { NetworkInspectorSession } from './NetworkInspectorSession';

interface NetworkInspectorViewProps {
  session: NetworkInspectorSession;
  active: boolean;
}

interface GatewayCandidate {
  adapterId: string;
  gatewayAddress: string;
  sourceAddress: string;
  remoteAddress: string;
  remotePort: number;
}

export function NetworkInspectorView({ session, active }: NetworkInspectorViewProps) {
  const state = useSyncExternalStore(session.subscribe, session.getSnapshot, session.getSnapshot);
  const snapshot = state.snapshot;
  const remoteConnections =
    snapshot?.tcpConnections.filter(
      (connection) => connection.remoteAddress !== null && connection.remotePort !== null,
    ) ?? [];
  const remotePeers = [
    ...new Map(remoteConnections.map((connection) => [peerKey(connection), connection])).values(),
  ];
  const representativePeers = remotePeers.slice(0, 2);
  const gatewayCandidate = resolveGatewayCandidate(
    remotePeers.filter((connection) => connection.state.toLowerCase() === 'established'),
  );
  const probe = snapshot?.gatewayProbe ?? null;
  const probeActive = probe !== null && ['starting', 'running', 'stopping'].includes(probe.state);

  useEffect(() => {
    const updateAvailability = () => {
      session.setAvailable(active && document.visibilityState === 'visible');
    };
    updateAvailability();
    document.addEventListener('visibilitychange', updateAvailability);
    return () => {
      document.removeEventListener('visibilitychange', updateAvailability);
      session.setAvailable(false);
    };
  }, [active, session]);

  useEffect(() => {
    if (
      !active ||
      document.visibilityState !== 'visible' ||
      state.phase !== 'running' ||
      !state.sessionId
    ) {
      return undefined;
    }
    const timer = window.setInterval(() => session.poll(), 1_000);
    return () => window.clearInterval(timer);
  }, [active, session, state.phase, state.sessionId]);

  useEffect(() => {
    if (!probeActive || !probe || !state.probeIdentity) return;
    const current = gatewayCandidate
      ? [
          gatewayCandidate.adapterId,
          gatewayCandidate.gatewayAddress,
          gatewayCandidate.sourceAddress,
          gatewayCandidate.remoteAddress,
          gatewayCandidate.remotePort,
        ].join('|')
      : null;
    const running = [
      state.probeIdentity?.adapterId,
      state.probeIdentity?.targetAddress,
      state.probeIdentity?.sourceAddress,
      state.probeIdentity?.remoteAddress,
      state.probeIdentity?.remotePort,
    ].join('|');
    if (current === null || current !== running) {
      session.action({ kind: 'stop_gateway' });
    }
  }, [gatewayCandidate, probe, probeActive, session, state.probeIdentity]);

  const inspectionActive = ['starting', 'running', 'retiring', 'retirement_failed'].includes(
    state.phase,
  );
  const isObserving = state.phase === 'running' && !state.snapshotHistorical;
  const skyState = describeSkyState(snapshot, state.phase);
  const statusTone: StatusBadgeTone =
    skyState === 'Sky connected' ? 'success' : skyState === 'Unavailable' ? 'warning' : 'neutral';

  return (
    <ScrollAreaRoot className="min-h-0 min-w-0 flex-1">
      <ScrollAreaViewport
        className="size-full"
        tabIndex={0}
        role="region"
        aria-label="Network Inspector"
        data-network-inspector-viewport
      >
        <ScrollAreaContent className="grid min-w-0 content-start gap-3 px-3 pb-4 pt-3 text-xs text-text-secondary">
          <header className="grid min-w-0 gap-2 border-b border-border pb-3">
            <div className="flex min-w-0 items-center justify-between gap-2">
              <h2 className="m-0 text-sm font-semibold text-foreground">Sky connection</h2>
              <StatusBadge
                tone={inspectionTone(state.phase, state.snapshotHistorical)}
                role="status"
              >
                {inspectionLabel(state.phase, isObserving, state.snapshotHistorical)}
              </StatusBadge>
            </div>
            <div className="flex min-w-0 flex-wrap items-center gap-2">
              <Button
                variant="outline"
                size="sm"
                disabled={!active || state.phase === 'disposed' || state.phase === 'retiring'}
                onClick={() => (inspectionActive ? void session.stop() : session.start())}
              >
                {inspectionActive ? 'Stop inspection' : 'Start inspection'}
              </Button>
              <StatusBadge tone={statusTone} appearance="plain">
                {skyState}
              </StatusBadge>
              {state.snapshotHistorical && <span className="text-text-tertiary">Historical</span>}
            </div>
            {state.error && (
              <p className="m-0 break-words text-danger" role="alert">
                {state.error}
              </p>
            )}
          </header>

          <section className="grid min-w-0 gap-2" aria-labelledby="network-peers-title">
            <div className="flex min-w-0 items-baseline justify-between gap-2">
              <h3 id="network-peers-title" className="m-0 text-sm font-semibold text-foreground">
                Remote TCP peers
              </h3>
              <span className="shrink-0 tabular-nums" aria-live="polite">
                {remotePeers.length}
              </span>
            </div>
            {representativePeers.length > 0 ? (
              <ul className="m-0 grid min-w-0 gap-1.5 p-0">
                {representativePeers.map((connection) => (
                  <li
                    className="grid min-w-0 gap-1 rounded-control border border-border bg-background px-2 py-1.5"
                    key={peerKey(connection)}
                  >
                    <div className="flex min-w-0 items-start justify-between gap-2">
                      <span className="min-w-0 break-all font-medium text-foreground">
                        {formatEndpoint(connection.remoteAddress!, connection.remotePort!)}
                      </span>
                      <span className="shrink-0 text-text-tertiary">{connection.state}</span>
                    </div>
                    <RouteContext connection={connection} />
                  </li>
                ))}
              </ul>
            ) : (
              <p className="m-0 text-text-tertiary">
                {snapshot
                  ? peerEmptyMessage(snapshot.endpointStatus, state.snapshotHistorical)
                  : 'Start inspection to check for Sky connections.'}
              </p>
            )}
            {remotePeers.length > representativePeers.length && (
              <details className="min-w-0 rounded-control border border-border px-2 py-1.5">
                <summary className="cursor-pointer font-medium text-foreground">
                  Show all observed TCP peers · {remotePeers.length}
                </summary>
                <ul className="m-0 grid min-w-0 gap-2 py-2 pl-4">
                  {remotePeers.map((connection) => (
                    <li className="grid min-w-0 gap-1 break-all" key={peerKey(connection)}>
                      <span className="font-medium text-foreground">
                        {formatEndpoint(connection.remoteAddress!, connection.remotePort!)} ·{' '}
                        {connection.state}
                      </span>
                      <RouteContext connection={connection} />
                    </li>
                  ))}
                </ul>
              </details>
            )}
            <details className="min-w-0">
              <summary className="w-fit cursor-pointer text-text-tertiary underline decoration-dotted underline-offset-2">
                About these connections
              </summary>
              <p className="mb-0 mt-1 leading-5">
                TCP peers are observed while the room/UDP peer is not identified.
              </p>
            </details>
            <p className="m-0 text-text-tertiary">Game server ping, loss and jitter unavailable.</p>
          </section>

          <section
            className="grid min-w-0 gap-2 border-t border-border pt-3"
            aria-labelledby="network-local-test-title"
          >
            <div className="flex min-w-0 items-center justify-between gap-2">
              <h3
                id="network-local-test-title"
                className="m-0 text-sm font-semibold text-foreground"
              >
                Local connection test
              </h3>
              {isObserving && gatewayCandidate && probe && probeActive ? (
                <Button
                  variant="outline"
                  size="sm"
                  disabled={state.probeAction?.intent === 'stop'}
                  onClick={() => session.action({ kind: 'stop_gateway' })}
                >
                  Stop test
                </Button>
              ) : isObserving && gatewayCandidate ? (
                <Button
                  variant="outline"
                  size="sm"
                  disabled={state.probeAction?.intent === 'start'}
                  onClick={() =>
                    session.action({
                      kind: 'start_gateway',
                      adapterId: gatewayCandidate.adapterId,
                      targetAddress: gatewayCandidate.gatewayAddress,
                      sourceAddress: gatewayCandidate.sourceAddress,
                      remoteAddress: gatewayCandidate.remoteAddress,
                      remotePort: gatewayCandidate.remotePort,
                    })
                  }
                >
                  Start test
                </Button>
              ) : null}
            </div>
            {gatewayCandidate ? (
              <p className="m-0 break-all text-text-tertiary">
                Measures the local gateway {formatEndpoint(gatewayCandidate.gatewayAddress, null)}.
              </p>
            ) : (
              <p className="m-0 text-text-tertiary">
                A single gateway tied to an observed source is unavailable.
              </p>
            )}
            {probe && probe.state !== 'idle' && (
              <>
                {probe.state === 'running' && probe.eligibleAttemptCount > 0 ? (
                  <dl className="m-0 grid grid-cols-[1fr_auto] gap-x-3 gap-y-1">
                    <dt>Median RTT</dt>
                    <dd className="m-0 tabular-nums text-foreground">{formatMs(probe.p50Ms)}</dd>
                    <dt>Timeouts</dt>
                    <dd className="m-0 tabular-nums text-foreground">
                      {formatPercent(probe.timeoutRatePercent)} · {probe.timeoutCount}/
                      {probe.eligibleAttemptCount}
                    </dd>
                    <dt>RTT spread</dt>
                    <dd className="m-0 tabular-nums text-foreground">
                      {formatMs(probe.p95MinusP50Ms)}
                    </dd>
                  </dl>
                ) : (
                  <p className="m-0">{probeLabel(probe.state)}</p>
                )}
                {probe.reason && (
                  <p className="m-0 break-words text-text-tertiary" role="status">
                    {probe.reason}
                  </p>
                )}
                {probe.state === 'running' && probe.eligibleAttemptCount > 0 && (
                  <p className="m-0 text-[11px] text-text-tertiary">
                    Last 60 seconds · {probe.eligibleAttemptCount} measured attempts
                  </p>
                )}
              </>
            )}
          </section>
        </ScrollAreaContent>
      </ScrollAreaViewport>
      <ScrollAreaScrollbar orientation="vertical">
        <ScrollAreaThumb />
      </ScrollAreaScrollbar>
    </ScrollAreaRoot>
  );
}

function resolveGatewayCandidate(
  connections: NetworkSnapshot['tcpConnections'],
): GatewayCandidate | null {
  if (connections.length === 0) return null;
  const candidates = connections.map((connection) => {
    const route = connection.routeContext;
    if (
      route.status !== 'available' ||
      !route.interfaceId ||
      !route.gatewayAddress ||
      !route.sourceAddress ||
      !connection.remoteAddress ||
      connection.remotePort === null
    ) {
      return null;
    }
    return {
      adapterId: route.interfaceId,
      gatewayAddress: route.gatewayAddress,
      sourceAddress: route.sourceAddress,
      remoteAddress: connection.remoteAddress,
      remotePort: connection.remotePort,
    };
  });
  if (candidates.some((candidate) => candidate === null)) return null;
  const resolved = candidates as GatewayCandidate[];
  const identity = new Set(
    resolved.map((candidate) => `${candidate.adapterId}|${candidate.gatewayAddress}`),
  );
  return identity.size === 1 ? resolved[0]! : null;
}

function peerKey(connection: NetworkSnapshot['tcpConnections'][number]): string {
  return [
    connection.remoteAddress,
    connection.remotePort,
    connection.state,
    connection.routeContext.interfaceId,
    connection.routeContext.sourceAddress,
    connection.routeContext.gatewayAddress,
  ].join('|');
}

function RouteContext({ connection }: { connection: NetworkSnapshot['tcpConnections'][number] }) {
  const route = connection.routeContext;
  if (route.status !== 'available' || !route.interfaceName || !route.sourceAddress) return null;
  return (
    <span className="text-text-tertiary">
      {route.interfaceName} · source {route.sourceAddress}
      {route.gatewayAddress ? ` · gateway ${formatEndpoint(route.gatewayAddress, null)}` : ''}
    </span>
  );
}

function describeSkyState(snapshot: NetworkSnapshot | null, phase: string): string {
  if (!snapshot) {
    if (phase === 'starting' || phase === 'running') return 'Waiting for observation';
    if (phase === 'terminal' || phase === 'retirement_failed') return 'Unavailable';
    return 'Not checked';
  }
  switch (snapshot.endpointStatus) {
    case 'observed':
    case 'partial':
      return 'Sky connected';
    case 'not_observed':
      return 'Sky not detected';
    case 'ambiguous':
    case 'unverified':
      return 'Unavailable';
    case 'permission_denied':
    case 'unavailable':
    case 'error':
    case 'stale':
      return 'Unavailable';
  }
}

function peerEmptyMessage(status: NetworkSnapshot['endpointStatus'], historical: boolean): string {
  if (status === 'not_observed') {
    return historical
      ? 'No remote TCP peers were observed before inspection stopped.'
      : 'Sky is not running or has no observed remote TCP peers.';
  }
  if (status === 'ambiguous' || status === 'unverified')
    return 'Sky process could not be attributed.';
  if (status === 'stale') return 'Connection observations are stale.';
  if (status === 'permission_denied') return 'Connection observations are unavailable.';
  if (status === 'unavailable' || status === 'error') return 'Connection observations unavailable.';
  return 'No remote TCP peers observed.';
}

function inspectionLabel(phase: string, observing: boolean, historical: boolean): string {
  if (historical) return 'Stopped';
  if (phase === 'running' && observing) return 'Observing';
  if (phase === 'starting') return 'Starting';
  if (phase === 'retiring') return 'Stopping';
  if (phase === 'retirement_failed') return 'Stop unconfirmed';
  if (phase === 'terminal') return 'Stopped';
  if (phase === 'disposed') return 'Unavailable';
  return 'Idle';
}

function inspectionTone(phase: string, historical: boolean): StatusBadgeTone {
  if (historical) return 'neutral';
  if (phase === 'running') return 'success';
  if (phase === 'retirement_failed') return 'danger';
  if (phase === 'starting' || phase === 'retiring' || phase === 'terminal') return 'warning';
  return 'neutral';
}

function probeLabel(state: string): string {
  if (state === 'starting') return 'Starting local test…';
  if (state === 'stopping') return 'Stopping local test…';
  if (state === 'stopped') return 'Local test stopped';
  if (state === 'unavailable') return 'Local test unavailable';
  if (state === 'error') return 'Local test failed';
  return 'Local test idle';
}

function formatAddress(address: string): string {
  return address.includes(':') ? `[${address}]` : address;
}

function formatEndpoint(address: string, port: number | null): string {
  const formatted = formatAddress(address);
  return port === null ? formatted : `${formatted}:${port}`;
}

function formatMs(value: number | null): string {
  return value === null ? '—' : `${value.toFixed(1)} ms`;
}

function formatPercent(value: number | null): string {
  return value === null ? '—' : `${value.toFixed(0)}%`;
}
