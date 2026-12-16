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

export function NetworkInspectorView({ session, active }: NetworkInspectorViewProps) {
  const state = useSyncExternalStore(session.subscribe, session.getSnapshot, session.getSnapshot);
  const snapshot = state.snapshot;
  const remoteConnections =
    snapshot?.tcpConnections.filter(
      (connection) => connection.remoteAddress !== null && connection.remotePort !== null,
    ) ?? [];
  const peersByAddress = new Map<string, (typeof remoteConnections)[number]>();
  for (const connection of remoteConnections) {
    const key = `${connection.remoteAddress}|${connection.remotePort}`;
    const previous = peersByAddress.get(key);
    if (!previous || (previous.state !== 'Established' && connection.state === 'Established')) {
      peersByAddress.set(key, connection);
    }
  }
  const remotePeers = [...peersByAddress.values()];
  const representativePeers = remotePeers.slice(0, 2);
  const sharedInterface = sharedInterfaceName(remotePeers);
  const probe = snapshot?.gatewayProbe ?? null;
  const probeActive = probe !== null && ['starting', 'running', 'stopping'].includes(probe.state);
  const hasEndpointObservation = snapshot?.endpointObserved ?? false;
  const showLocalTest =
    !state.snapshotHistorical && snapshot !== null && (hasEndpointObservation || probeActive);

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

  const inspectionActive = ['starting', 'running', 'retiring', 'retirement_failed'].includes(
    state.phase,
  );
  const isObserving = state.phase === 'running' && !state.snapshotHistorical;
  const skyState = describeSkyState(
    snapshot,
    state.phase,
    state.snapshotHistorical,
    hasEndpointObservation,
  );
  const statusTone: StatusBadgeTone =
    skyState === 'Unavailable' || skyState === 'Identity unavailable' || skyState === 'Stale'
      ? 'warning'
      : 'neutral';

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
                {inspectionLabel(state.phase, isObserving, state.snapshotHistorical, snapshot)}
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
            </div>
            {!snapshot && (
              <p className="m-0 text-text-tertiary">
                Start inspection to check current Sky connections.
              </p>
            )}
            {state.error && (
              <p className="m-0 break-words text-danger" role="alert">
                {state.error}
              </p>
            )}
          </header>

          {snapshot && (
            <section className="grid min-w-0 gap-2" aria-labelledby="network-peers-title">
              <div className="flex min-w-0 items-baseline justify-between gap-2">
                <h3 id="network-peers-title" className="m-0 text-sm font-semibold text-foreground">
                  Remote TCP peers
                </h3>
                <span className="shrink-0 tabular-nums" aria-live="polite">
                  {peerCountLabel(snapshot, hasEndpointObservation, remotePeers.length)}
                </span>
              </div>
              {sharedInterface && (
                <p className="m-0 text-text-tertiary">Interface: {sharedInterface}</p>
              )}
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
                    </li>
                  ))}
                </ul>
              ) : (
                <p className="m-0 text-text-tertiary">
                  {peerEmptyMessage(snapshot, hasEndpointObservation, state.snapshotHistorical)}
                </p>
              )}
              {snapshot.endpointStatus === 'partial' && snapshot.endpointReason && (
                <p className="m-0 text-text-tertiary" role="status">
                  {snapshot.endpointReason}
                </p>
              )}
              {snapshot.endpointTruncated && (
                <p className="m-0 text-text-tertiary" role="status">
                  The native endpoint limit was reached; this peer list is incomplete.
                </p>
              )}
              {remotePeers.length > representativePeers.length && (
                <details className="min-w-0 rounded-control border border-border px-2 py-1.5">
                  <summary className="cursor-pointer font-medium text-foreground">
                    Show remaining TCP peers · {remotePeers.length - representativePeers.length}
                  </summary>
                  <ul className="m-0 grid min-w-0 gap-2 py-2 pl-4">
                    {remotePeers.slice(representativePeers.length).map((connection) => (
                      <li className="grid min-w-0 gap-1 break-all" key={peerKey(connection)}>
                        <span className="font-medium text-foreground">
                          {formatEndpoint(connection.remoteAddress!, connection.remotePort!)} ·{' '}
                          {connection.state}
                        </span>
                        <RouteContext
                          connection={connection}
                          includeInterface={sharedInterface === null}
                        />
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
              <p className="m-0 text-text-tertiary">
                Game server ping, loss and jitter unavailable.
              </p>
            </section>
          )}

          {snapshot && showLocalTest && (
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
                {isObserving && probeActive ? (
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={state.probeAction?.intent === 'stop'}
                    onClick={() => session.action({ kind: 'stop_gateway' })}
                  >
                    Stop test
                  </Button>
                ) : isObserving && snapshot.gatewayEligibility.available ? (
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={
                      state.probeAction?.intent === 'start' ||
                      snapshot.gatewayEligibility.eligibilityId === null
                    }
                    onClick={() => {
                      const eligibilityId = snapshot.gatewayEligibility.eligibilityId;
                      if (eligibilityId !== null) {
                        session.action({ kind: 'start_gateway', eligibilityId });
                      }
                    }}
                  >
                    Start test
                  </Button>
                ) : null}
              </div>
              {snapshot.gatewayEligibility.available && snapshot.gatewayEligibility.targetLabel ? (
                <p className="m-0 break-all text-text-tertiary">
                  Measures the local gateway{' '}
                  {formatEndpoint(snapshot.gatewayEligibility.targetLabel, null)}.
                </p>
              ) : snapshot.gatewayEligibility.reason ? (
                <p className="m-0 text-text-tertiary">{snapshot.gatewayEligibility.reason}</p>
              ) : null}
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
                  ) : probe.state === 'running' ? (
                    <p className="m-0">Collecting samples…</p>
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
          )}
        </ScrollAreaContent>
      </ScrollAreaViewport>
      <ScrollAreaScrollbar orientation="vertical">
        <ScrollAreaThumb />
      </ScrollAreaScrollbar>
    </ScrollAreaRoot>
  );
}

function peerKey(connection: NetworkSnapshot['tcpConnections'][number]): string {
  return `${connection.remoteAddress}|${connection.remotePort}`;
}

function peerCountLabel(
  snapshot: NetworkSnapshot,
  hasObservation: boolean,
  peerCount: number,
): string | number {
  if (!hasObservation || snapshot.endpointTruncated) return '—';
  if (
    snapshot.endpointStatus === 'not_observed' ||
    snapshot.endpointStatus === 'observed' ||
    snapshot.endpointStatus === 'partial'
  ) {
    return peerCount;
  }
  return '—';
}

function sharedInterfaceName(connections: NetworkSnapshot['tcpConnections']): string | null {
  if (connections.length === 0) return null;
  const routes = connections.map((connection) => connection.routeContext);
  if (
    routes.some(
      (route) => route.status !== 'available' || !route.interfaceId || !route.interfaceName,
    )
  ) {
    return null;
  }
  const identities = new Set(routes.map((route) => `${route.interfaceId}|${route.interfaceName}`));
  return identities.size === 1 ? (routes[0]?.interfaceName ?? null) : null;
}

function RouteContext({
  connection,
  includeInterface,
}: {
  connection: NetworkSnapshot['tcpConnections'][number];
  includeInterface: boolean;
}) {
  const route = connection.routeContext;
  if (
    route.status !== 'available' ||
    !route.sourceAddress ||
    (includeInterface && !route.interfaceName)
  ) {
    return null;
  }
  const details = [
    ...(includeInterface && route.interfaceName ? [route.interfaceName] : []),
    `source ${route.sourceAddress}`,
    ...(route.gatewayAddress ? [`gateway ${formatEndpoint(route.gatewayAddress, null)}`] : []),
  ];
  return <span className="text-text-tertiary">{details.join(' · ')}</span>;
}

function describeSkyState(
  snapshot: NetworkSnapshot | null,
  phase: string,
  historical: boolean,
  hasObservation: boolean,
): string {
  if (historical) return snapshot && hasObservation ? 'Last observed' : 'Not checked';
  if (!snapshot) {
    if (phase === 'starting' || phase === 'running') return 'Waiting for observation';
    if (phase === 'terminal' || phase === 'retirement_failed') return 'Unavailable';
    return 'Not checked';
  }
  if (!hasObservation) return 'Waiting for observation';
  switch (snapshot.endpointStatus) {
    case 'observed':
    case 'partial':
      return 'Sky detected';
    case 'not_observed':
      return 'Not observed';
    case 'ambiguous':
    case 'unverified':
      return 'Identity unavailable';
    case 'stale':
      return 'Stale';
    case 'permission_denied':
    case 'unavailable':
    case 'error':
      return 'Unavailable';
  }
}

function peerEmptyMessage(
  snapshot: NetworkSnapshot,
  hasObservation: boolean,
  historical: boolean,
): string {
  if (!hasObservation) {
    return historical
      ? 'No network observation was captured before inspection stopped.'
      : 'Waiting for the first network observation.';
  }
  if (snapshot.endpointStatus === 'not_observed') {
    return historical
      ? 'No Sky process was observed before inspection stopped.'
      : 'No Sky process was observed.';
  }
  if (snapshot.endpointStatus === 'ambiguous' || snapshot.endpointStatus === 'unverified') {
    return 'Sky process identity could not be verified.';
  }
  if (snapshot.endpointStatus === 'stale') return 'Connection observations are stale.';
  if (snapshot.endpointStatus === 'permission_denied') {
    return 'Connection observations are unavailable.';
  }
  if (snapshot.endpointStatus === 'unavailable' || snapshot.endpointStatus === 'error') {
    return 'Connection observations are unavailable.';
  }
  return 'Sky detected, but no remote TCP peers were observed.';
}

function inspectionLabel(
  phase: string,
  observing: boolean,
  historical: boolean,
  snapshot: NetworkSnapshot | null,
): string {
  if (historical) return 'Stopped';
  if (phase === 'running' && snapshot?.status === 'collecting') return 'Collecting';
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
  return 'Local test unavailable';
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
