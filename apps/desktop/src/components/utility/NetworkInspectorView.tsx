import { useEffect, useLayoutEffect, useReducer, useSyncExternalStore } from 'react';
import type {
  NetworkProbeDto,
  NetworkRouteContextDto,
  NetworkSnapshot,
} from '../../bridge/DesktopBridge';
import { Button } from '../ui/button';
import { Input } from '../ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '../ui/select';
import type { NetworkInspectorSession } from './NetworkInspectorSession';

interface NetworkInspectorViewProps {
  session: NetworkInspectorSession;
  onGuideOpen?: () => void;
  active: boolean;
}

interface InspectorForm {
  sessionId: string | null;
  generation: number | null;
  adapterId: string;
  adapterIdentity: string;
  gatewayAddress: string;
  externalAddress: string;
  authorizationKey: string | null;
}

type FormAction =
  | { type: 'adapter'; snapshot: NetworkSnapshot; adapterId: string; adapterIdentity: string }
  | { type: 'gateway'; snapshot: NetworkSnapshot; adapterIdentity: string; address: string }
  | { type: 'external'; snapshot: NetworkSnapshot; adapterIdentity: string; address: string }
  | { type: 'authorize'; key: string | null };

const EMPTY_FORM: InspectorForm = {
  sessionId: null,
  generation: null,
  adapterId: '',
  adapterIdentity: '',
  gatewayAddress: '',
  externalAddress: '',
  authorizationKey: null,
};

function formReducer(state: InspectorForm, action: FormAction): InspectorForm {
  switch (action.type) {
    case 'adapter':
      return {
        sessionId: action.snapshot.sessionId,
        generation: action.snapshot.generation,
        adapterId: action.adapterId,
        adapterIdentity: action.adapterIdentity,
        gatewayAddress: '',
        externalAddress: '',
        authorizationKey: null,
      };
    case 'gateway':
      return {
        ...state,
        sessionId: action.snapshot.sessionId,
        generation: action.snapshot.generation,
        adapterIdentity: action.adapterIdentity,
        gatewayAddress: action.address,
        externalAddress: '',
        authorizationKey: null,
      };
    case 'external':
      return {
        ...state,
        sessionId: action.snapshot.sessionId,
        generation: action.snapshot.generation,
        adapterIdentity: action.adapterIdentity,
        externalAddress: action.address,
        authorizationKey: null,
      };
    case 'authorize':
      return { ...state, authorizationKey: action.key };
  }
}

export function NetworkInspectorView({ session, onGuideOpen, active }: NetworkInspectorViewProps) {
  const state = useSyncExternalStore(session.subscribe, session.getSnapshot, session.getSnapshot);
  const [form, dispatch] = useReducer(formReducer, EMPTY_FORM);
  const snapshot = state.snapshot;
  const remoteConnections =
    snapshot?.tcpConnections.filter(
      (connection) => connection.remoteAddress !== null && connection.remotePort !== null,
    ) ?? [];
  const visibleRemoteConnections = remoteConnections.slice(0, 3);
  const additionalRemoteConnections = remoteConnections.slice(visibleRemoteConnections.length);
  const formBelongsToSnapshot =
    snapshot !== null &&
    form.sessionId === snapshot.sessionId &&
    form.generation === snapshot.generation;
  const adapterId = formBelongsToSnapshot ? form.adapterId : '';
  const selectedAdapter = snapshot?.adapters.find((adapter) => adapter.id === adapterId);
  const selectedAdapterIdentity = selectedAdapter ? adapterIdentity(selectedAdapter) : '';
  const formBelongsToAdapter =
    formBelongsToSnapshot && form.adapterIdentity === selectedAdapterIdentity;
  const gatewayAddress = formBelongsToAdapter ? form.gatewayAddress : '';
  const externalAddress = formBelongsToAdapter ? form.externalAddress : '';
  const authorizationKey =
    snapshot && selectedAdapter
      ? consentKey(snapshot, selectedAdapterIdentity, externalAddress)
      : null;
  const authorized = authorizationKey !== null && form.authorizationKey === authorizationKey;

  useLayoutEffect(() => {
    if (!snapshot || !formBelongsToSnapshot || form.adapterIdentity === selectedAdapterIdentity) {
      return;
    }

    if (probeNeedsStop(state.gatewayAction, snapshot.gatewayProbe.state)) {
      session.action({ kind: 'stop_gateway' });
    }
    if (probeNeedsStop(state.externalAction, snapshot.externalProbe.state)) {
      session.action({ kind: 'stop_external' });
    }
    dispatch({
      type: 'adapter',
      snapshot,
      adapterId: selectedAdapter ? adapterId : '',
      adapterIdentity: selectedAdapterIdentity,
    });
  }, [
    adapterId,
    form.adapterIdentity,
    formBelongsToSnapshot,
    selectedAdapter,
    selectedAdapterIdentity,
    session,
    snapshot,
    state.externalAction,
    state.gatewayAction,
  ]);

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

  const inspectionLabel = phaseLabel(state.phase, snapshot);
  const stopAvailable =
    state.phase === 'starting' ||
    state.phase === 'running' ||
    state.phase === 'retiring' ||
    state.phase === 'retirement_failed';

  return (
    <div
      className="flex min-h-0 min-w-0 flex-1 flex-col gap-3 overflow-y-auto px-3 pb-4 pt-3 text-xs text-text-secondary"
      data-slot="network-inspector-view"
      aria-labelledby="network-inspector-title"
    >
      <h3 id="network-inspector-title" className="sr-only">
        Network Inspector
      </h3>

      <section
        className="grid min-w-0 gap-2 border-b border-border pb-3"
        aria-labelledby="network-connection-title"
      >
        <div className="flex min-w-0 items-center justify-between gap-2">
          <h4 id="network-connection-title" className="m-0 text-sm font-semibold text-foreground">
            Connection
          </h4>
          <span
            className="max-w-[60%] rounded-full border border-border px-2 py-0.5 text-right text-[11px] text-foreground"
            role="status"
          >
            {inspectionLabel}
          </span>
        </div>
        <p className="m-0 leading-5">
          Adapter and endpoint details are observed locally when inspection is active. Game payloads
          and process memory are not read.
        </p>
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          {stopAvailable ? (
            <Button
              variant="outline"
              size="sm"
              disabled={state.phase === 'retiring'}
              onClick={() => void session.stop()}
            >
              {state.phase === 'starting' ? 'Cancel inspection start' : 'Stop inspection'}
            </Button>
          ) : (
            <Button
              variant="outline"
              size="sm"
              disabled={!active || state.phase === 'disposed'}
              onClick={() => session.start()}
            >
              Start inspection
            </Button>
          )}
        </div>
        {state.error && (
          <p
            className="m-0 break-words rounded-control border border-destructive/50 p-2 text-danger"
            role="alert"
          >
            {state.error}
          </p>
        )}
        {snapshot?.terminalReason && (
          <p className="m-0 break-words" role="status">
            Native inspection ended: {snapshot.terminalReason}
          </p>
        )}
        {state.snapshotHistorical && state.stoppedAtMs !== null && (
          <p className="m-0 leading-5" role="status">
            Historical snapshot · native stop acknowledged {formatClock(state.stoppedAtMs)}. Probe
            states and sample ages are frozen at the last snapshot.
          </p>
        )}
      </section>

      <section
        className="grid min-w-0 gap-2 border-b border-border pb-3"
        aria-labelledby="network-sky-title"
      >
        <div className="flex min-w-0 items-center justify-between gap-2">
          <h4 id="network-sky-title" className="m-0 text-sm font-semibold text-foreground">
            Sky connections
          </h4>
          <span className="rounded-full border border-border px-2 py-0.5 text-[11px] text-foreground">
            {endpointStatus(snapshot?.endpointStatus ?? 'not_observed')}
          </span>
        </div>
        <p className="m-0 leading-5">
          Standard-user scope: observed TCP peers, local UDP binds, and read-only OS route
          predictions. Remote UDP peers, per-peer activity, Sky room-server identity, game RTT,
          loss, and jitter are unavailable. Process attribution uses the executable name and
          incarnation; it does not authenticate the publisher. Payloads and process memory are not
          read.
        </p>
        <SourceFreshness
          title="Sky endpoint observations"
          status={snapshot?.endpointStatus ?? 'not_observed'}
          capturedAtMs={snapshot?.endpointCapturedAtMs ?? null}
          ageMs={snapshot?.endpointAgeMs ?? null}
          reason={snapshot?.endpointReason ?? null}
          historical={state.snapshotHistorical}
        />
        <div className="grid min-w-0 gap-2">
          {visibleRemoteConnections.length > 0 ? (
            <>
              <p className="m-0">
                {remoteConnections.length} observed TCP{' '}
                {remoteConnections.length === 1 ? 'peer' : 'peers'}
                {additionalRemoteConnections.length > 0
                  ? ` · showing ${visibleRemoteConnections.length}; expand for the remaining ${additionalRemoteConnections.length}`
                  : ''}
              </p>
              {visibleRemoteConnections.map((connection) => (
                <article
                  className="grid min-w-0 gap-1 rounded-control border border-border bg-background p-2"
                  key={`${connection.processPid}-${connection.localAddress}:${connection.localPort}-${connection.remoteAddress}:${connection.remotePort}-${connection.state}`}
                >
                  <p className="m-0 break-words font-medium text-foreground">
                    {processName(snapshot, connection.processPid)} · PID {connection.processPid} ·
                    TCP {connection.state}
                  </p>
                  <p className="m-0 min-w-0 break-words">
                    Remote endpoint{' '}
                    {formatEndpoint(connection.remoteAddress!, connection.remotePort!)}
                  </p>
                  <EndpointRouteContext
                    context={connection.routeContext}
                    historical={state.snapshotHistorical}
                  />
                </article>
              ))}
              {additionalRemoteConnections.length > 0 && (
                <details className="min-w-0 rounded-control border border-border px-2 py-1.5">
                  <summary className="cursor-pointer py-1 font-medium text-foreground">
                    Additional observed TCP peers · {additionalRemoteConnections.length}
                  </summary>
                  <ul className="m-0 grid min-w-0 gap-2 py-2 pl-5">
                    {additionalRemoteConnections.map((connection) => (
                      <li
                        className="grid min-w-0 gap-1 break-words"
                        key={`${connection.processPid}-${connection.localAddress}:${connection.localPort}-${connection.remoteAddress}:${connection.remotePort}-${connection.state}`}
                      >
                        <span>
                          PID {connection.processPid} · TCP {connection.state} ·{' '}
                          {formatEndpoint(connection.remoteAddress!, connection.remotePort!)}
                        </span>
                        <EndpointRouteContext
                          context={connection.routeContext}
                          historical={state.snapshotHistorical}
                        />
                      </li>
                    ))}
                  </ul>
                </details>
              )}
            </>
          ) : snapshot?.endpointStatus === 'ambiguous' ||
            snapshot?.endpointStatus === 'unverified' ? (
            <p className="m-0">
              Process identity is ambiguous or unverified; TCP endpoints are not attributed.
            </p>
          ) : snapshot?.endpointStatus === 'not_observed' ? (
            <p className="m-0">
              No Sky.exe process and remote TCP endpoint have been observed yet.
            </p>
          ) : snapshot?.tcpConnections.length ? (
            <p className="m-0">
              TCP rows were observed, but no remote TCP endpoint is currently available; these rows
              may be listeners or other local state.
            </p>
          ) : snapshot?.endpointStatus === 'partial' ? (
            <p className="m-0">
              This endpoint observation is partial and returned no attributed remote TCP peers.
            </p>
          ) : (
            <p className="m-0">
              No attributed remote TCP endpoint was returned in this observation.
            </p>
          )}
        </div>
        <p className="m-0 leading-5">
          Route results are predictions tied to the observed local TCP source address. They do not
          confirm the path used by an existing connection.
        </p>
        <details className="min-w-0 rounded-control border border-border px-2 py-1.5">
          <summary className="cursor-pointer py-1 font-medium text-foreground">
            Local TCP and UDP details · {endpointSummary(snapshot)}
          </summary>
          <div className="grid min-w-0 gap-2 py-2">
            {snapshot?.skyProcesses.map((process) => (
              <p className="m-0 break-words" key={`${process.pid}-${process.executableName}`}>
                {process.executableName} process candidate · PID {process.pid}
              </p>
            ))}
            {snapshot?.tcpConnections.map((connection) => (
              <div
                className="grid min-w-0 gap-1 rounded-control border border-border bg-background p-2"
                key={`local-${connection.processPid}-${connection.localAddress}:${connection.localPort}-${connection.remoteAddress ?? 'unknown'}:${connection.remotePort ?? 'unknown'}-${connection.state}`}
              >
                <p className="m-0 font-medium text-foreground">TCP · {connection.state}</p>
                <AddressLine
                  label="Local endpoint"
                  address={connection.localAddress}
                  port={connection.localPort}
                />
              </div>
            ))}
            {snapshot?.udpLocalBindings.map((binding) => (
              <p
                className="m-0 min-w-0 break-words rounded-control border border-border bg-background p-2"
                key={`${binding.processPid}-${binding.localAddress}:${binding.localPort}`}
              >
                UDP local bind · {formatEndpoint(binding.localAddress, binding.localPort)} · PID{' '}
                {binding.processPid}
              </p>
            ))}
            {!snapshot?.tcpConnections.length && !snapshot?.udpLocalBindings.length && (
              <p className="m-0">
                {snapshot?.endpointStatus === 'not_observed'
                  ? 'No local TCP or UDP rows have been observed yet.'
                  : 'No local TCP state or UDP binds were returned in this observation.'}
              </p>
            )}
            <p className="m-0">UDP owner-table entries are local binds, not remote peers.</p>
            {snapshot?.endpointsTruncated && <p className="m-0">Endpoint list reached 128 rows.</p>}
          </div>
        </details>
      </section>

      <section
        className="grid min-w-0 gap-2 border-b border-border pb-3"
        aria-labelledby="network-quality-title"
      >
        <h4 id="network-quality-title" className="m-0 text-sm font-semibold text-foreground">
          Optional diagnostics
        </h4>
        <p className="m-0 leading-5">
          Probes are user started. Results describe only the selected target and do not measure Sky
          music transport.
        </p>
        <label className="grid min-w-0 gap-1" htmlFor="network-adapter">
          <span>Network adapter</span>
          <Select
            value={adapterId || null}
            onValueChange={(value) => {
              if (!snapshot) return;
              const nextAdapterId = value ?? '';
              if (probeNeedsStop(state.gatewayAction, snapshot.gatewayProbe.state))
                session.action({ kind: 'stop_gateway' });
              if (probeNeedsStop(state.externalAction, snapshot.externalProbe.state))
                session.action({ kind: 'stop_external' });
              const next = snapshot.adapters.find((adapter) => adapter.id === nextAdapterId);
              dispatch({
                type: 'adapter',
                snapshot,
                adapterId: nextAdapterId,
                adapterIdentity: next ? adapterIdentity(next) : '',
              });
            }}
          >
            <SelectTrigger id="network-adapter" disabled={!snapshot || state.phase !== 'running'}>
              <SelectValue>
                {(value: string | null) =>
                  snapshot?.adapters.find((adapter) => adapter.id === value)?.name ??
                  'Select an adapter'
                }
              </SelectValue>
            </SelectTrigger>
            <SelectContent>
              {snapshot?.adapters.map((adapter) => (
                <SelectItem key={adapter.id} value={adapter.id}>
                  {adapter.name} · {interfaceStatus(adapter.status)}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </label>
        <label className="grid min-w-0 gap-1" htmlFor="network-gateway">
          <span>Active default route gateway</span>
          <Select
            value={gatewayAddress || null}
            onValueChange={(value) => {
              if (!snapshot || !selectedAdapter) return;
              const nextAddress = value ?? '';
              if (
                probeNeedsStop(state.gatewayAction, snapshot.gatewayProbe.state) &&
                nextAddress !== snapshot.gatewayProbe.targetAddress
              ) {
                session.action({ kind: 'stop_gateway' });
              }
              if (
                nextAddress !== gatewayAddress &&
                probeNeedsStop(state.externalAction, snapshot.externalProbe.state)
              ) {
                session.action({ kind: 'stop_external' });
              }
              dispatch({
                type: 'gateway',
                snapshot,
                adapterIdentity: selectedAdapterIdentity,
                address: nextAddress,
              });
            }}
          >
            <SelectTrigger
              id="network-gateway"
              disabled={!selectedAdapter || state.phase !== 'running'}
            >
              <SelectValue>{(value: string | null) => value ?? 'Select a gateway'}</SelectValue>
            </SelectTrigger>
            <SelectContent>
              {selectedAdapter?.defaultGateways.map((gateway) => (
                <SelectItem key={gateway.address} value={gateway.address}>
                  {formatAddress(gateway.address)}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </label>
        <ProbeControls
          title="Gateway probe"
          probe={snapshot?.gatewayProbe}
          pending={state.gatewayAction}
          interactive={state.phase === 'running' && !state.snapshotHistorical}
          historical={state.snapshotHistorical}
          canStart={Boolean(
            snapshot && selectedAdapter && gatewayAddress && state.phase === 'running',
          )}
          onStart={() => {
            if (selectedAdapter && gatewayAddress) {
              session.action({ kind: 'start_gateway', adapterId, targetAddress: gatewayAddress });
            }
          }}
          onStop={() => session.action({ kind: 'stop_gateway' })}
        />

        <label className="grid min-w-0 gap-1" htmlFor="network-external-target">
          <span>Optional diagnostic target (literal IP only)</span>
          <Input
            id="network-external-target"
            value={externalAddress}
            onChange={(event) => {
              if (!snapshot || !selectedAdapter) return;
              const value = event.currentTarget.value;
              if (
                probeNeedsStop(state.externalAction, snapshot.externalProbe.state) &&
                value !== snapshot.externalProbe.targetAddress
              ) {
                session.action({ kind: 'stop_external' });
              }
              dispatch({
                type: 'external',
                snapshot,
                adapterIdentity: selectedAdapterIdentity,
                address: value,
              });
            }}
            autoComplete="off"
            spellCheck={false}
            inputMode="text"
            maxLength={45}
            placeholder="IPv4 or IPv6 address"
            disabled={!selectedAdapter || state.phase !== 'running'}
          />
        </label>
        <div className="flex min-w-0 items-start gap-2 leading-5">
          <input
            id="network-probe-authorization"
            className="mt-1 size-4 shrink-0 accent-current"
            type="checkbox"
            checked={authorized}
            onChange={(event) => {
              const checked = event.currentTarget.checked;
              if (
                !checked &&
                snapshot &&
                probeNeedsStop(state.externalAction, snapshot.externalProbe.state)
              ) {
                session.action({ kind: 'stop_external' });
              }
              dispatch({ type: 'authorize', key: checked ? authorizationKey : null });
            }}
            disabled={!selectedAdapter || !externalAddress || state.phase !== 'running'}
          />
          <label htmlFor="network-probe-authorization" className="min-w-0 cursor-pointer">
            I confirm I’m authorized to probe this exact IP from this adapter for this session.
          </label>
        </div>
        <ProbeControls
          title="Diagnostic probe"
          probe={snapshot?.externalProbe}
          pending={state.externalAction}
          interactive={state.phase === 'running' && !state.snapshotHistorical}
          historical={state.snapshotHistorical}
          canStart={Boolean(
            snapshot &&
              selectedAdapter &&
              externalAddress &&
              authorized &&
              state.phase === 'running',
          )}
          onStart={() => {
            if (selectedAdapter && externalAddress && authorized) {
              session.action({
                kind: 'start_external',
                adapterId,
                targetAddress: externalAddress,
                authorized,
              });
            }
          }}
          onStop={() => session.action({ kind: 'stop_external' })}
        />
        <p className="m-0 text-[11px] leading-5 text-text-tertiary">
          Timeout rate counts replies and timeouts only. API errors, unreachable responses, and
          canceled attempts are excluded. P95 − P50 is RTT spread, not protocol jitter. Quantiles
          need 5 replies; timeout rate needs 5 eligible attempts.
        </p>
        {onGuideOpen && (
          <Button
            variant="ghost"
            size="sm"
            className="w-fit px-0 text-accent-ink"
            onClick={onGuideOpen}
          >
            Open Playback Guide
          </Button>
        )}
      </section>

      <details className="min-w-0 rounded-control border border-border px-2 py-1.5">
        <summary className="cursor-pointer py-1 font-medium text-foreground">
          Adapter details
          {snapshot
            ? ` · ${snapshot.adapters.length} adapter${snapshot.adapters.length === 1 ? '' : 's'}`
            : ''}
        </summary>
        <div className="grid min-w-0 gap-2 py-2">
          <SourceFreshness
            title="Adapter observations"
            status={snapshot?.adapterStatus ?? 'idle'}
            capturedAtMs={snapshot?.adapterCapturedAtMs ?? null}
            ageMs={snapshot?.adapterAgeMs ?? null}
            reason={snapshot?.adapterReason ?? null}
            historical={state.snapshotHistorical}
          />
          {selectedAdapter && (
            <p className="m-0 break-words font-medium text-foreground">
              Selected for optional diagnostics: {selectedAdapter.name} ·{' '}
              {interfaceStatus(selectedAdapter.status)}
            </p>
          )}
          {snapshot?.adapters.length ? (
            snapshot.adapters.map((adapter) => (
              <div
                key={adapter.id}
                className="grid min-w-0 gap-1 rounded-control border border-border bg-background p-2"
              >
                <p className="m-0 break-words font-medium text-foreground">
                  {adapter.name} · {interfaceStatus(adapter.status)}
                  {adapter.linkSpeedBps == null
                    ? ''
                    : ` · ${formatLinkSpeed(adapter.linkSpeedBps)}`}
                </p>
                <AddressList
                  title="Addresses"
                  addresses={adapter.addresses.map((item) => item.address)}
                  empty="None observed"
                />
                <AddressList
                  title="Configured gateways"
                  addresses={adapter.gateways.map((item) => item.address)}
                  empty="None observed"
                />
                <AddressList
                  title="Active default route gateways"
                  addresses={adapter.defaultGateways.map((item) => item.address)}
                  empty="None resolved"
                />
              </div>
            ))
          ) : snapshot?.adapterStatus === 'available' ? (
            <p className="m-0">Adapter collection succeeded and returned no adapters.</p>
          ) : (
            <p className="m-0">Adapter details have not been observed yet.</p>
          )}
          {snapshot?.adaptersTruncated && (
            <p className="m-0">Adapter list reached its safety limit.</p>
          )}
          <p className="m-0 leading-5">
            Observed endpoint route context appears beside each Sky TCP destination above. Adapter
            information and route predictions are read-only local OS metadata.
          </p>
        </div>
      </details>
    </div>
  );
}

function ProbeControls({
  title,
  probe,
  pending,
  interactive,
  historical,
  canStart,
  onStart,
  onStop,
}: {
  title: string;
  probe: NetworkProbeDto | undefined;
  pending: { intent: 'start' | 'stop'; requestId: number } | null;
  interactive: boolean;
  historical: boolean;
  canStart: boolean;
  onStart: () => void;
  onStop: () => void;
}) {
  if (!probe) return null;
  const active =
    probe.state === 'starting' || probe.state === 'running' || probe.state === 'stopping';
  const busy = pending !== null || probe.state === 'starting' || probe.state === 'stopping';
  const displayedStatus = historical
    ? `Historical · last observed ${probeStatus(probe.state, null)}`
    : interactive
      ? probeStatus(probe.state, pending?.intent ?? null)
      : `Probe controls unavailable · last observed ${probeStatus(probe.state, null)}`;
  return (
    <div
      className="grid min-w-0 gap-2 rounded-control border border-border bg-background p-2"
      aria-label={title}
    >
      <div className="flex min-w-0 flex-wrap items-center justify-between gap-2">
        <p className="m-0 min-w-0 break-words font-medium text-foreground">
          {title} · {displayedStatus}
        </p>
        {interactive && active ? (
          <Button
            variant="outline"
            size="sm"
            disabled={probe.state === 'stopping' || pending?.intent === 'stop'}
            onClick={onStop}
          >
            Stop
          </Button>
        ) : interactive ? (
          <Button variant="outline" size="sm" disabled={!canStart || busy} onClick={onStart}>
            Start
          </Button>
        ) : null}
      </div>
      {historical && (
        <p className="m-0">Probe state and sample ages are frozen at the last snapshot.</p>
      )}
      {probe.targetAddress && (
        <p className="m-0 min-w-0 break-words">
          Target {formatAddress(probe.targetAddress)} · source{' '}
          {probe.sourceAddress ? formatAddress(probe.sourceAddress) : 'route not resolved'}
        </p>
      )}
      {probe.routeGatewayAddress && (
        <p className="m-0 min-w-0 break-words">
          Observed route gateway {formatAddress(probe.routeGatewayAddress)}
        </p>
      )}
      {probe.reason && <p className="m-0 min-w-0 break-words">{probe.reason}</p>}
      <p className="m-0">
        {probe.latestSuccessMs === null
          ? 'Latest successful RTT unavailable'
          : `Latest successful RTT ${probe.latestSuccessMs.toFixed(2)} ms`}
        {probe.latestSuccessAtMs === null ? '' : ` · ${formatClock(probe.latestSuccessAtMs)}`}
      </p>
      <p className="m-0 leading-5">
        Replies {probe.successfulCount} · eligible {probe.eligibleAttemptCount} · timeouts{' '}
        {probe.timeoutCount} · unreachable {probe.unreachableCount} · errors {probe.errorCount} ·
        canceled {probe.canceledCount}
      </p>
      <p className="m-0 leading-5">
        P50 {formatMs(probe.p50Ms)} · P95 {formatMs(probe.p95Ms)} · P95 − P50{' '}
        {formatMs(probe.p95MinusP50Ms)} · timeout rate{' '}
        {probe.timeoutRatePercent === null
          ? 'unavailable'
          : `${probe.timeoutRatePercent.toFixed(1)}%`}
      </p>
      <ProbeTimeline samples={probe.samples} title={title} />
    </div>
  );
}

function ProbeTimeline({ samples, title }: { samples: NetworkProbeDto['samples']; title: string }) {
  const chronological = [...samples].sort((left, right) => right.ageMs - left.ageMs);
  const replies = chronological.filter(
    (sample) => sample.outcome === 'reply' && sample.roundTripMs !== null,
  );
  const max = Math.max(10, ...replies.map((sample) => sample.roundTripMs ?? 0));
  const point = (sample: (typeof replies)[number]) => ({
    x: 48 + (1 - Math.min(sample.ageMs, 60_000) / 60_000) * 292,
    y: 84 - ((sample.roundTripMs ?? 0) / max) * 68,
  });
  let path = '';
  let openSegment = false;
  for (const sample of chronological) {
    if (sample.outcome !== 'reply' || sample.roundTripMs === null || sample.ageMs > 60_000) {
      openSegment = false;
      continue;
    }
    const { x, y } = point(sample);
    path += `${openSegment ? ' L' : ' M'} ${x.toFixed(1)} ${y.toFixed(1)}`;
    openSegment = true;
  }
  const visibleSamples = [...samples].sort((left, right) => left.ageMs - right.ageMs).slice(0, 5);
  return (
    <div className="grid min-w-0 gap-1">
      <svg
        viewBox="0 0 360 112"
        className="h-24 w-full overflow-visible text-text-secondary [forced-color-adjust:auto]"
        role="img"
        aria-labelledby={`${titleId(title)}-chart-title ${titleId(title)}-chart-description`}
      >
        <title id={`${titleId(title)}-chart-title`}>{title} RTT for the last 60 seconds</title>
        <desc id={`${titleId(title)}-chart-description`}>
          Round trip time in milliseconds. Failed attempts create gaps. A single reply is shown as a
          point.
        </desc>
        {[16, 50, 84].map((y, index) => (
          <g key={y}>
            <line
              x1="48"
              x2="350"
              y1={y}
              y2={y}
              stroke="currentColor"
              strokeOpacity="0.25"
              strokeWidth="1"
            />
            <text x="42" y={y + 3} textAnchor="end" fill="currentColor" fontSize="8">
              {index === 0 ? `${max.toFixed(0)}` : index === 1 ? `${(max / 2).toFixed(0)}` : '0'}
            </text>
          </g>
        ))}
        <text
          x="8"
          y="54"
          textAnchor="middle"
          fill="currentColor"
          fontSize="8"
          transform="rotate(-90 8 54)"
        >
          RTT (ms)
        </text>
        <path
          d={path}
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
          vectorEffect="non-scaling-stroke"
        />
        {replies
          .filter((sample) => sample.ageMs <= 60_000)
          .map((sample) => {
            const { x, y } = point(sample);
            return (
              <circle
                key={`${sample.ageMs}-${sample.outcome}`}
                cx={x}
                cy={y}
                r="2.7"
                fill="Canvas"
                stroke="currentColor"
                strokeWidth="1.5"
                vectorEffect="non-scaling-stroke"
              />
            );
          })}
        <text x="48" y="105" fill="currentColor" fontSize="8">
          60 seconds ago
        </text>
        <text x="350" y="105" textAnchor="end" fill="currentColor" fontSize="8">
          Now
        </text>
      </svg>
      <p className="m-0 text-[10px] text-text-tertiary">
        {samples.length === 0
          ? 'No samples yet.'
          : `Text summary of ${samples.length} recent samples:`}
      </p>
      {visibleSamples.length > 0 && (
        <ol className="m-0 grid list-inside list-disc gap-0.5 break-words pl-1 text-[10px] leading-4 text-text-secondary">
          {visibleSamples.map((sample) => (
            <li key={`${sample.ageMs}-${sample.outcome}`}>
              {formatAge(sample.ageMs)} ago ·{' '}
              {sample.outcome === 'reply'
                ? `${sample.roundTripMs?.toFixed(2) ?? 'unknown'} ms`
                : outcomeLabel(sample.outcome)}
            </li>
          ))}
        </ol>
      )}
    </div>
  );
}

function SourceFreshness({
  title,
  status,
  capturedAtMs,
  ageMs,
  reason,
  historical,
}: {
  title: string;
  status: string;
  capturedAtMs: number | null;
  ageMs: number | null;
  reason: string | null;
  historical: boolean;
}) {
  return (
    <div className="grid min-w-0 gap-0.5 rounded-control bg-surface px-2 py-1.5">
      <p className="m-0 break-words font-medium text-foreground">
        {title}: {historical ? `Historical · ${sourceStatus(status)}` : sourceStatus(status)}
      </p>
      <p className="m-0 break-words text-[11px]">
        {capturedAtMs === null
          ? 'No successful observation yet'
          : `Captured ${formatClock(capturedAtMs)} · age ${ageMs === null ? 'unknown' : formatAge(ageMs)}${historical ? ' at the last observation' : ''}`}
      </p>
      {reason && <p className="m-0 break-words text-[11px]">{reason}</p>}
    </div>
  );
}

function EndpointRouteContext({
  context,
  historical,
}: {
  context: NetworkRouteContextDto;
  historical: boolean;
}) {
  const status = routeStatus(context.status);
  return (
    <div className="grid min-w-0 gap-0.5 rounded-control bg-surface px-2 py-1.5">
      <p className="m-0 break-words font-medium text-foreground">
        {historical ? 'Historical · ' : ''}OS route prediction · {status}
      </p>
      {context.capturedAtMs !== null && (
        <p className="m-0 break-words text-[11px]">
          Captured {formatClock(context.capturedAtMs)} · age{' '}
          {context.ageMs === null ? 'unknown' : formatAge(context.ageMs)}
          {historical ? ' at the last observation' : ''}
        </p>
      )}
      {context.interfaceName && (
        <p className="m-0 min-w-0 break-words">
          Interface {context.interfaceName}
          {context.interfaceIndex === null ? '' : ` · index ${context.interfaceIndex}`}
        </p>
      )}
      {context.sourceAddress && (
        <p className="m-0 min-w-0 break-words">Source {formatAddress(context.sourceAddress)}</p>
      )}
      {context.gatewayAddress && (
        <p className="m-0 min-w-0 break-words">Gateway {formatAddress(context.gatewayAddress)}</p>
      )}
      {context.reason && <p className="m-0 min-w-0 break-words text-[11px]">{context.reason}</p>}
    </div>
  );
}

function AddressList({
  title,
  addresses,
  empty,
}: {
  title: string;
  addresses: string[];
  empty: string;
}) {
  return (
    <p className="m-0 min-w-0 break-words">
      {title}: {addresses.length ? addresses.map(formatAddress).join(', ') : empty}
    </p>
  );
}

function AddressLine({
  label,
  address,
  port,
}: {
  label: string;
  address: string | null;
  port: number | null;
}) {
  return (
    <p className="m-0 min-w-0 break-words">
      {label} {address === null ? 'Unknown' : formatEndpoint(address, port)}
    </p>
  );
}

function phaseLabel(phase: string, snapshot: NetworkSnapshot | null): string {
  if (snapshot?.terminalReason && phase === 'terminal') return 'Ended';
  switch (phase) {
    case 'starting':
      return 'Starting inspection';
    case 'running':
      return 'Inspection active';
    case 'retiring':
      return 'Stopping inspection';
    case 'retirement_failed':
      return 'Stop needs retry';
    case 'terminal':
      return 'Inspection ended';
    case 'disposed':
      return 'Inspection closed';
    default:
      return snapshot ? 'Last inspection stopped' : 'Ready';
  }
}

function sourceStatus(status: string): string {
  switch (status) {
    case 'idle':
    case 'not_observed':
      return 'Not observed yet';
    case 'collecting':
      return 'Starting collection';
    case 'available':
    case 'observed':
      return 'Current observation';
    case 'partial':
      return 'Partial observation';
    case 'stale':
      return 'Stale observation';
    case 'permission_denied':
      return 'Permission denied';
    case 'unavailable':
      return 'Unavailable';
    case 'ambiguous':
      return 'Identity ambiguous';
    case 'unverified':
      return 'Identity unverified';
    case 'error':
      return 'Collection failed';
    case 'stopped':
      return 'Collection stopped';
    default:
      return 'Status unknown';
  }
}

function endpointStatus(status: string): string {
  switch (status) {
    case 'observed':
      return 'Observed';
    case 'partial':
      return 'Partial';
    case 'permission_denied':
      return 'Permission denied';
    case 'unavailable':
      return 'Unavailable';
    case 'stale':
      return 'Stale';
    case 'ambiguous':
      return 'Ambiguous identity';
    case 'unverified':
      return 'Unverified identity';
    case 'error':
      return 'Collection error';
    default:
      return 'Not observed yet';
  }
}

function routeStatus(status: NetworkRouteContextDto['status']): string {
  switch (status) {
    case 'not_observed':
      return 'not observed';
    case 'not_applicable':
      return 'not applicable';
    case 'lookup_limit':
      return 'lookup limit reached';
    case 'invalidated':
      return 'invalidated by route change';
    case 'available':
      return 'available';
    case 'stale':
      return 'stale';
    case 'no_route':
      return 'no route';
    case 'permission_denied':
      return 'permission denied';
    case 'unavailable':
      return 'unavailable';
    case 'error':
      return 'lookup error';
    default:
      return 'route status unknown';
  }
}

function processName(snapshot: NetworkSnapshot | null, processPid: number): string {
  return (
    snapshot?.skyProcesses.find((process) => process.pid === processPid)?.executableName ??
    'Sky.exe process candidate'
  );
}

function interfaceStatus(status: string): string {
  switch (status) {
    case 'up':
      return 'Up';
    case 'down':
      return 'Down';
    default:
      return 'Unknown';
  }
}

function probeStatus(state: NetworkProbeDto['state'], intent: 'start' | 'stop' | null): string {
  if (intent === 'start' && state === 'starting')
    return 'Start accepted · waiting for native result';
  if (intent === 'stop' && state === 'stopping') return 'Stop accepted · waiting for native result';
  switch (state) {
    case 'idle':
      return 'Not started';
    case 'starting':
      return 'Starting';
    case 'running':
      return 'Running';
    case 'stopping':
      return 'Stopping';
    case 'stopped':
      return 'Stopped';
    case 'unavailable':
      return 'Unavailable';
    case 'error':
      return 'Failed';
  }
}

function outcomeLabel(outcome: string): string {
  switch (outcome) {
    case 'timeout':
      return 'timeout';
    case 'unreachable':
      return 'unreachable';
    case 'canceled':
      return 'canceled';
    case 'error':
      return 'error';
    default:
      return 'no reply';
  }
}

function endpointSummary(snapshot: NetworkSnapshot | null): string {
  if (!snapshot || snapshot.endpointStatus === 'not_observed') return 'not observed';
  if (
    snapshot.endpointStatus === 'ambiguous' ||
    snapshot.endpointStatus === 'unverified' ||
    snapshot.endpointStatus === 'permission_denied' ||
    snapshot.endpointStatus === 'unavailable' ||
    snapshot.endpointStatus === 'error'
  ) {
    return endpointStatus(snapshot.endpointStatus);
  }
  return `${snapshot.tcpConnections.length} TCP · ${snapshot.udpLocalBindings.length} UDP local binds`;
}

function probeNeedsStop(
  action: { intent: 'start' | 'stop'; requestId: number } | null,
  state: NetworkProbeDto['state'],
): boolean {
  return action !== null || state === 'starting' || state === 'running' || state === 'stopping';
}

function adapterIdentity(adapter: NetworkSnapshot['adapters'][number]): string {
  const addresses = adapter.addresses
    .map((item) => item.address)
    .sort()
    .join('\u001f');
  const gateways = adapter.gateways
    .map((item) => item.address)
    .sort()
    .join('\u001f');
  const defaults = adapter.defaultGateways
    .map((item) => item.address)
    .sort()
    .join('\u001f');
  return [adapter.id, adapter.interfaceIndex, adapter.status, addresses, gateways, defaults].join(
    '\u001e',
  );
}

function consentKey(snapshot: NetworkSnapshot, adapter: string, target: string): string {
  return [snapshot.sessionId, snapshot.generation, adapter, target.trim()].join('\u001d');
}

function titleId(title: string): string {
  return title.toLowerCase().replace(/[^a-z0-9]+/g, '-');
}

function formatAddress(address: string): string {
  return address.includes(':') && !(address.startsWith('[') && address.endsWith(']'))
    ? `[${address}]`
    : address;
}

function formatEndpoint(address: string, port: number | null): string {
  const formatted = formatAddress(address);
  return port === null ? formatted : `${formatted}:${port}`;
}

function formatMs(value: number | null): string {
  return value === null ? 'unavailable' : `${value.toFixed(2)} ms`;
}

function formatAge(value: number): string {
  return value < 1_000 ? `${value} ms` : `${(value / 1_000).toFixed(1)} s`;
}

function formatClock(value: number): string {
  return new Date(value).toLocaleTimeString();
}

function formatLinkSpeed(value: number): string {
  if (!Number.isFinite(value) || value < 0) return 'Unknown link speed';
  if (value >= 1_000_000_000) return `${(value / 1_000_000_000).toFixed(1)} Gbit/s`;
  return `${(value / 1_000_000).toFixed(0)} Mbit/s`;
}
