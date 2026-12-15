import { useCallback, useEffect, useRef, useState } from 'react';
import type {
  DesktopBridge,
  NetworkProbeAction,
  NetworkProbeDto,
  NetworkSnapshot,
} from '../../bridge/DesktopBridge';
import { Button } from '../ui/button';
import { Input } from '../ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '../ui/select';

interface NetworkInspectorViewProps {
  bridge: DesktopBridge;
  onGuideOpen?: () => void;
  active: boolean;
}

const STATUS_LABELS: Record<NetworkSnapshot['status'], string> = {
  idle: 'Idle',
  collecting: 'Starting',
  available: 'Collecting local network information',
  unavailable: 'Unavailable',
  permission_denied: 'Permission denied',
  stale: 'Stale',
  error: 'Error',
  stopped: 'Stopped',
};

export function NetworkInspectorView({ bridge, onGuideOpen, active }: NetworkInspectorViewProps) {
  const [sessionId, setSessionId] = useState<string | null>(null);
  const [snapshot, setSnapshot] = useState<NetworkSnapshot | null>(null);
  const [adapterId, setAdapterId] = useState('');
  const [gatewayAddress, setGatewayAddress] = useState('');
  const [externalAddress, setExternalAddress] = useState('');
  const [authorized, setAuthorized] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const sessionRef = useRef<string | null>(null);
  const generationRef = useRef(0);
  const inFlightRef = useRef(false);

  const stopSession = useCallback(
    async (showError: boolean) => {
      const id = sessionRef.current;
      if (!id) return;
      generationRef.current += 1;
      sessionRef.current = null;
      setSessionId(null);
      setSnapshot(null);
      setGatewayAddress('');
      setBusy(false);
      inFlightRef.current = true;
      try {
        await bridge.networkStop({ sessionId: id });
      } catch (stopError) {
        if (showError) {
          setError(stopError instanceof Error ? stopError.message : String(stopError));
        }
      } finally {
        inFlightRef.current = false;
      }
    },
    [bridge],
  );

  const stopRef = useRef(stopSession);
  useEffect(() => {
    stopRef.current = stopSession;
  }, [stopSession]);

  useEffect(() => {
    if (active) return;
    void stopRef.current(false);
  }, [active]);

  useEffect(() => {
    const stopWhenHidden = () => {
      if (document.visibilityState === 'hidden') void stopRef.current(false);
    };
    document.addEventListener('visibilitychange', stopWhenHidden);
    window.addEventListener('pagehide', stopWhenHidden);
    return () => {
      document.removeEventListener('visibilitychange', stopWhenHidden);
      window.removeEventListener('pagehide', stopWhenHidden);
      void stopRef.current(false);
    };
  }, []);

  useEffect(() => {
    if (!active || !sessionId) return undefined;
    const requestSnapshot = async () => {
      if (inFlightRef.current || document.visibilityState === 'hidden') return;
      inFlightRef.current = true;
      const generation = generationRef.current;
      try {
        const result = await bridge.networkSnapshot({ sessionId });
        if (generationRef.current === generation && sessionRef.current === sessionId) {
          setSnapshot(result);
          setError(null);
        }
      } catch (pollError) {
        if (generationRef.current === generation && sessionRef.current === sessionId) {
          setError(pollError instanceof Error ? pollError.message : String(pollError));
          void stopRef.current(false);
        }
      } finally {
        inFlightRef.current = false;
      }
    };
    const timer = window.setInterval(() => void requestSnapshot(), 1_000);
    return () => window.clearInterval(timer);
  }, [active, bridge, sessionId]);

  const startSession = async () => {
    if (busy || sessionRef.current) return;
    setBusy(true);
    setError(null);
    const generation = ++generationRef.current;
    try {
      const result = await bridge.networkStart();
      if (generationRef.current !== generation) {
        await bridge.networkStop({ sessionId: result.sessionId });
        return;
      }
      sessionRef.current = result.sessionId;
      setSessionId(result.sessionId);
      setSnapshot(result.snapshot);
    } catch (startError) {
      setError(startError instanceof Error ? startError.message : String(startError));
    } finally {
      setBusy(false);
    }
  };

  const sendAction = async (action: NetworkProbeAction) => {
    const id = sessionRef.current;
    if (!id || inFlightRef.current) return;
    inFlightRef.current = true;
    setBusy(true);
    setError(null);
    const generation = generationRef.current;
    try {
      const result = await bridge.networkSnapshot({ sessionId: id, action });
      if (generationRef.current === generation && sessionRef.current === id) {
        setSnapshot(result);
      }
    } catch (actionError) {
      if (generationRef.current === generation) {
        setError(actionError instanceof Error ? actionError.message : String(actionError));
      }
    } finally {
      inFlightRef.current = false;
      setBusy(false);
    }
  };

  const selectedAdapter = snapshot?.adapters.find((adapter) => adapter.id === adapterId);
  const status = snapshot ? STATUS_LABELS[snapshot.status] : 'Not started';

  return (
    <div
      className="flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto px-3 pb-4 pt-3 text-xs text-text-secondary"
      data-slot="network-inspector-view"
      aria-labelledby="network-inspector-title"
    >
      <h3 id="network-inspector-title" className="sr-only">
        Network Inspector
      </h3>
      <section
        className="grid gap-2 border-b border-border pb-3"
        aria-labelledby="network-session-title"
      >
        <div className="flex items-center justify-between gap-2">
          <h4 id="network-session-title" className="m-0 text-sm font-semibold text-foreground">
            Connection
          </h4>
          <span className="rounded-full border border-border px-2 py-0.5 text-[11px]" role="status">
            {status}
          </span>
        </div>
        <p className="m-0 leading-5">
          Local adapter and Sky endpoint observations start only when requested. No game payloads or
          process memory are read.
        </p>
        {sessionId ? (
          <Button
            variant="outline"
            size="sm"
            disabled={busy}
            onClick={() => void stopSession(true)}
          >
            Stop inspection
          </Button>
        ) : (
          <Button
            variant="outline"
            size="sm"
            disabled={busy || !active}
            onClick={() => void startSession()}
          >
            Start inspection
          </Button>
        )}
        {snapshot && (
          <p className="m-0 text-[11px] text-text-tertiary">
            Sample age {formatAge(snapshot.sampleAgeMs)} · observed{' '}
            {formatClock(snapshot.capturedAtMs)}
          </p>
        )}
        {error && (
          <p className="m-0 break-words text-danger" role="alert">
            {error}
          </p>
        )}
        {snapshot?.adapterReason && <p className="m-0 break-words">{snapshot.adapterReason}</p>}
        {snapshot && snapshot.adapters.length === 0 && (
          <p className="m-0">No adapter data is available for this session.</p>
        )}
        {snapshot?.adapters.map((adapter) => (
          <div
            key={adapter.id}
            className="grid gap-1 rounded-control border border-border bg-background p-2"
          >
            <p className="m-0 break-words font-medium text-foreground">
              {adapter.name} ·{' '}
              {adapter.status === 'up' ? 'Up' : adapter.status === 'down' ? 'Down' : 'Unknown'}
              {adapter.linkSpeedBps !== null && adapter.linkSpeedBps !== undefined
                ? ` · ${formatLinkSpeed(adapter.linkSpeedBps)}`
                : ''}
            </p>
            <p className="m-0 break-words">
              Addresses: {adapter.addresses.map((item) => item.address).join(', ') || 'Unknown'}
            </p>
            <p className="m-0 break-words">
              Configured gateways:{' '}
              {adapter.gateways.map((item) => item.address).join(', ') || 'None observed'}
            </p>
          </div>
        ))}
        {snapshot?.adaptersTruncated && (
          <p className="m-0">Adapter list was truncated at the safety limit.</p>
        )}
      </section>

      <section
        className="grid gap-2 border-b border-border py-3"
        aria-labelledby="network-quality-title"
      >
        <h4 id="network-quality-title" className="m-0 text-sm font-semibold text-foreground">
          Quality
        </h4>
        <p className="m-0 leading-5">
          ICMP probes are user-started. Results describe only these targets and do not measure Sky
          music transport.
        </p>
        <label className="grid gap-1">
          <span>Choose a network adapter</span>
          <Select
            value={adapterId || null}
            onValueChange={(value) => {
              setAdapterId(value ?? '');
              setGatewayAddress('');
            }}
          >
            <SelectTrigger aria-label="Choose a network adapter" disabled={!sessionId || busy}>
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
                  {adapter.name} · {adapter.status}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </label>
        <label className="grid gap-1">
          <span>Choose a configured gateway</span>
          <Select
            value={gatewayAddress || null}
            onValueChange={(value) => setGatewayAddress(value ?? '')}
          >
            <SelectTrigger
              aria-label="Choose a configured gateway"
              disabled={!sessionId || !selectedAdapter || busy}
            >
              <SelectValue>{(value: string | null) => value ?? 'Select a gateway'}</SelectValue>
            </SelectTrigger>
            <SelectContent>
              {selectedAdapter?.gateways.map((gateway) => (
                <SelectItem key={gateway.address} value={gateway.address}>
                  {gateway.address}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </label>
        {snapshot?.gatewayProbe.state === 'running' ? (
          <Button
            variant="outline"
            size="sm"
            disabled={busy}
            onClick={() => void sendAction({ kind: 'stop_gateway' })}
          >
            Stop gateway probe
          </Button>
        ) : (
          <Button
            variant="outline"
            size="sm"
            disabled={!sessionId || !adapterId || !gatewayAddress || busy}
            onClick={() =>
              void sendAction({ kind: 'start_gateway', adapterId, targetAddress: gatewayAddress })
            }
          >
            Start gateway probe
          </Button>
        )}
        <ProbeSummary title="Gateway probe" probe={snapshot?.gatewayProbe} />

        <label className="grid gap-1" htmlFor="network-external-target">
          <span>Optional diagnostic target (literal IP only)</span>
          <Input
            id="network-external-target"
            value={externalAddress}
            onChange={(event) => setExternalAddress(event.currentTarget.value)}
            autoComplete="off"
            spellCheck={false}
            inputMode="decimal"
            maxLength={45}
            placeholder=""
            disabled={!sessionId || busy}
          />
        </label>
        <label className="flex items-start gap-2 leading-5">
          <input
            className="mt-1 accent-current"
            type="checkbox"
            checked={authorized}
            onChange={(event) => setAuthorized(event.currentTarget.checked)}
            disabled={!sessionId || busy}
          />
          <span>I confirm I’m authorized to probe this IP.</span>
        </label>
        {snapshot?.externalProbe.state === 'running' ? (
          <Button
            variant="outline"
            size="sm"
            disabled={busy}
            onClick={() => void sendAction({ kind: 'stop_external' })}
          >
            Stop diagnostic probe
          </Button>
        ) : (
          <Button
            variant="outline"
            size="sm"
            disabled={!sessionId || !adapterId || !externalAddress || !authorized || busy}
            onClick={() =>
              void sendAction({
                kind: 'start_external',
                adapterId,
                targetAddress: externalAddress,
                authorized,
              })
            }
          >
            Start diagnostic probe
          </Button>
        )}
        <ProbeSummary title="Diagnostic probe" probe={snapshot?.externalProbe} />
        <p className="m-0 text-[11px] leading-5 text-text-tertiary">
          Timeout rate counts replies and timeouts only. API errors, unreachable responses and
          canceled attempts are excluded. P95 − P50 is an RTT spread, not protocol jitter. Quantiles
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

      <section className="grid gap-2 pt-3" aria-labelledby="network-sky-title">
        <h4 id="network-sky-title" className="m-0 text-sm font-semibold text-foreground">
          Sky connection
        </h4>
        <p className="m-0 leading-5">
          Game transport RTT and loss are unavailable. UDP entries below are local binds, not remote
          peers. Endpoint roles are unknown.
        </p>
        {snapshot?.endpointReason && <p className="m-0 break-words">{snapshot.endpointReason}</p>}
        {snapshot?.endpointStatus === 'ambiguous' || snapshot?.endpointStatus === 'unverified' ? (
          <p className="m-0">
            Sky process identity could not be verified, so endpoints are not attributed.
          </p>
        ) : snapshot &&
          snapshot.tcpConnections.length === 0 &&
          snapshot.udpLocalBindings.length === 0 ? (
          <p className="m-0">
            No verified Sky TCP connections or UDP local binds were observed in this sample.
          </p>
        ) : null}
        {snapshot?.skyProcesses.map((process) => (
          <p className="m-0" key={`${process.pid}-${process.executableName}`}>
            Verified {process.executableName} process · PID {process.pid}
          </p>
        ))}
        {snapshot?.tcpConnections.map((connection) => (
          <div
            className="grid gap-1 rounded-control border border-border bg-background p-2"
            key={`${connection.processPid}-${connection.localAddress}:${connection.localPort}-${connection.remoteAddress ?? 'unknown'}:${connection.remotePort ?? 'unknown'}-${connection.state}`}
          >
            <p className="m-0 font-medium text-foreground">TCP · {connection.state}</p>
            <p className="m-0 break-all">
              Local {connection.localAddress}:{connection.localPort}
            </p>
            <p className="m-0 break-all">
              Remote {connection.remoteAddress ?? 'Unknown'}
              {connection.remotePort === null ? '' : `:${connection.remotePort}`}
            </p>
          </div>
        ))}
        {snapshot?.udpLocalBindings.map((binding) => (
          <div
            className="rounded-control border border-border bg-background p-2"
            key={`${binding.processPid}-${binding.localAddress}:${binding.localPort}`}
          >
            UDP local bind · {binding.localAddress}:{binding.localPort} · PID {binding.processPid}
          </div>
        ))}
        {snapshot?.endpointsTruncated && (
          <p className="m-0">Endpoint list was truncated at 128 rows.</p>
        )}
      </section>
    </div>
  );
}

function ProbeSummary({ title, probe }: { title: string; probe: NetworkProbeDto | undefined }) {
  if (!probe) return null;
  return (
    <div
      className="grid gap-1 rounded-control border border-border bg-background p-2"
      aria-label={title}
    >
      <p className="m-0 font-medium text-foreground">
        {title} · {probe.state}
      </p>
      {probe.targetAddress && (
        <p className="m-0 break-all">
          Target {probe.targetAddress} · source {probe.sourceAddress ?? 'route not resolved'}
        </p>
      )}
      {probe.routeGatewayAddress && (
        <p className="m-0 break-all">
          Observed destination route gateway {probe.routeGatewayAddress}
        </p>
      )}
      {probe.reason && <p className="m-0 break-words">{probe.reason}</p>}
      <p className="m-0">
        {probe.latestSuccessMs === null
          ? 'Latest successful RTT unavailable'
          : `Latest successful RTT ${probe.latestSuccessMs.toFixed(2)} ms`}
        {probe.latestSuccessAtMs === null ? '' : ` · ${formatClock(probe.latestSuccessAtMs)}`}
      </p>
      <p className="m-0">
        Replies {probe.successfulCount} · eligible {probe.eligibleAttemptCount} · timeouts{' '}
        {probe.timeoutCount} · unreachable {probe.unreachableCount} · errors {probe.errorCount} ·
        canceled {probe.canceledCount}
      </p>
      <p className="m-0">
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
  const replies = samples.filter((sample) => sample.roundTripMs !== null);
  const max = Math.max(10, ...replies.map((sample) => sample.roundTripMs ?? 0));
  let path = '';
  let openSegment = false;
  for (const sample of [...samples].reverse()) {
    const x = 4 + ((60_000 - Math.min(sample.ageMs, 60_000)) / 60_000) * 312;
    if (sample.outcome !== 'reply' || sample.roundTripMs === null) {
      openSegment = false;
      continue;
    }
    const y = 72 - (sample.roundTripMs / max) * 64;
    path += `${openSegment ? ' L' : ' M'} ${x.toFixed(1)} ${y.toFixed(1)}`;
    openSegment = true;
  }
  const textEquivalent =
    samples.length === 0
      ? 'No probe samples yet.'
      : samples
          .map((sample) =>
            sample.outcome === 'reply'
              ? `${formatAge(sample.ageMs)} ago: ${sample.roundTripMs?.toFixed(2)} milliseconds`
              : `${formatAge(sample.ageMs)} ago: ${sample.outcome}`,
          )
          .join('; ');
  return (
    <div>
      <svg
        viewBox="0 0 320 80"
        className="h-16 w-full"
        role="img"
        aria-label={`${title} RTT over the last 60 seconds`}
      >
        <path
          d="M4 8H316 M4 40H316 M4 72H316"
          stroke="currentColor"
          strokeOpacity="0.18"
          strokeWidth="1"
        />
        <path
          d={path}
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
          vectorEffect="non-scaling-stroke"
        />
      </svg>
      <p className="sr-only">Text equivalent: {textEquivalent}</p>
      <p className="m-0 text-[10px] text-text-tertiary">60 seconds · failures leave gaps</p>
    </div>
  );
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
