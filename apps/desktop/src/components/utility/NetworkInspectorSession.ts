import type {
  DesktopBridge,
  NetworkProbeAction,
  NetworkSnapshot,
} from '../../bridge/DesktopBridge';

export type NetworkInspectorPhase =
  | 'idle'
  | 'starting'
  | 'running'
  | 'retiring'
  | 'retirement_failed'
  | 'terminal'
  | 'disposed';

export interface PendingNetworkProbeAction {
  intent: 'start' | 'stop';
  requestId: number;
}

export type NetworkProbeIdentity = Omit<
  Extract<NetworkProbeAction, { kind: 'start_gateway' }>,
  'kind'
>;

export interface NetworkInspectorSessionState {
  phase: NetworkInspectorPhase;
  sessionId: string | null;
  snapshot: NetworkSnapshot | null;
  snapshotHistorical: boolean;
  stoppedAtMs: number | null;
  probeAction: PendingNetworkProbeAction | null;
  probeIdentity: NetworkProbeIdentity | null;
  error: string | null;
}

const initialState: NetworkInspectorSessionState = {
  phase: 'idle',
  sessionId: null,
  snapshot: null,
  snapshotHistorical: false,
  stoppedAtMs: null,
  probeAction: null,
  probeIdentity: null,
  error: null,
};

/** Application-owned native session state; React subscribers may come and go independently. */
export class NetworkInspectorSession {
  private state: NetworkInspectorSessionState = initialState;
  private bridge: DesktopBridge;
  private pendingBridge: DesktopBridge | null = null;
  private readonly listeners = new Set<() => void>();
  private available = false;
  private disposed = false;
  private generation = 0;
  private actionSequence = 0;
  private pollQueued = false;
  private actionRequestInFlight = false;
  private terminalRetirement = false;
  private retirementContextError: string | null = null;
  private commandTail: Promise<void> = Promise.resolve();
  private pendingStop: Promise<boolean> | null = null;
  private retirementPromise: Promise<boolean> | null = null;

  constructor(bridge: DesktopBridge) {
    this.bridge = bridge;
  }

  getSnapshot = (): NetworkInspectorSessionState => this.state;

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  setAvailable(available: boolean): void {
    const becameUnavailable = this.available && !available;
    this.available = available;
    if (becameUnavailable) void this.stop();
  }

  start(): void {
    if (
      !this.available ||
      this.disposed ||
      this.pendingBridge ||
      (this.state.phase !== 'idle' && this.state.phase !== 'terminal')
    ) {
      return;
    }

    const generation = ++this.generation;
    this.terminalRetirement = false;
    this.retirementContextError = null;
    this.publish({
      phase: 'starting',
      sessionId: null,
      snapshot: null,
      snapshotHistorical: false,
      stoppedAtMs: null,
      probeAction: null,
      probeIdentity: null,
      error: null,
    });

    void this.enqueue(async () => {
      if (!this.isCurrentStart(generation)) {
        this.finishEmptyRetirement();
        return;
      }

      try {
        const started = await this.bridge.networkStart();
        const current = this.isCurrentStart(generation);
        this.publish({
          phase: current ? 'running' : 'retiring',
          sessionId: started.sessionId,
          snapshot: started.snapshot,
          error: null,
        });
        if (!current && this.state.phase !== 'retiring') {
          this.publish({ phase: 'retiring' });
        }
        if (this.isTerminalSnapshot(started.snapshot)) {
          this.beginTerminalRetirement(started.sessionId, generation, started.snapshot);
        }
      } catch (error) {
        if (this.isCurrentStart(generation)) {
          this.publish({ phase: 'idle', error: errorMessage(error) });
        } else if (this.state.phase === 'retiring' && this.state.sessionId === null) {
          this.finishEmptyRetirement();
        }
      }
    });
  }

  stop(reason?: string): Promise<boolean> {
    if (reason) this.retirementContextError = reason;
    if (this.retirementPromise) return this.retirementPromise;
    if (this.pendingStop) {
      if (this.retirementContextError) this.publish({ error: this.retirementContextError });
      return this.pendingStop;
    }

    const phase = this.state.phase;
    const needsRetirement =
      this.state.sessionId !== null ||
      phase === 'starting' ||
      phase === 'retiring' ||
      phase === 'retirement_failed';
    if (!needsRetirement) {
      if (this.retirementContextError) this.publish({ error: this.retirementContextError });
      return Promise.resolve(true);
    }

    ++this.generation;
    this.terminalRetirement =
      this.terminalRetirement || this.isTerminalSnapshot(this.state.snapshot);
    this.publish({
      phase: 'retiring',
      probeAction: null,
      probeIdentity: null,
      error: this.retirementContextError,
    });

    const request = this.enqueue(async () => {
      const id = this.state.sessionId;
      if (!id) {
        this.finishEmptyRetirement();
        return true;
      }
      return this.retireOwnedSession(id, this.retirementContextError ?? undefined);
    });
    const pending = request.finally(() => {
      if (this.pendingStop === pending) this.pendingStop = null;
    });
    this.pendingStop = pending;
    return pending;
  }

  replaceBridge(bridge: DesktopBridge): Promise<boolean> {
    if (bridge === this.bridge && this.pendingBridge === null) return Promise.resolve(true);
    this.pendingBridge = bridge;

    const phase = this.state.phase;
    if (
      this.state.sessionId === null &&
      phase !== 'starting' &&
      phase !== 'retiring' &&
      phase !== 'retirement_failed'
    ) {
      this.installPendingBridge();
      this.terminalRetirement = false;
      this.publish({
        phase: this.disposed ? 'disposed' : 'idle',
        snapshot: null,
        snapshotHistorical: false,
        stoppedAtMs: null,
        probeAction: null,
        probeIdentity: null,
        error: null,
      });
      return Promise.resolve(true);
    }

    return this.stop().then((stopped) => stopped && this.bridge === bridge);
  }

  dispose(): Promise<boolean> {
    this.disposed = true;
    this.available = false;
    this.pendingBridge = null;
    if (this.state.sessionId === null && this.state.phase !== 'starting') {
      this.publish({
        phase: 'disposed',
        snapshot: null,
        snapshotHistorical: false,
        stoppedAtMs: null,
        probeAction: null,
        probeIdentity: null,
      });
      return Promise.resolve(true);
    }
    return this.stop();
  }

  action(action: NetworkProbeAction): void {
    const id = this.state.sessionId;
    const generation = this.generation;
    if (
      !id ||
      !this.available ||
      this.disposed ||
      this.pendingBridge ||
      this.state.phase !== 'running' ||
      this.isTerminalSnapshot(this.state.snapshot)
    ) {
      return;
    }

    const intent = action.kind === 'start_gateway' ? 'start' : 'stop';
    const current = this.state.probeAction;
    if (current?.intent === 'stop' || (current?.intent === 'start' && intent === 'start')) return;

    const probe = this.state.snapshot?.gatewayProbe;
    if (!probe || (intent === 'start' && probe.state === 'running')) return;
    if (intent === 'stop' && probe.state === 'stopped' && !current) return;

    const requestId = ++this.actionSequence;
    const identity =
      action.kind === 'start_gateway'
        ? {
            adapterId: action.adapterId,
            targetAddress: action.targetAddress,
            sourceAddress: action.sourceAddress,
            remoteAddress: action.remoteAddress,
            remotePort: action.remotePort,
          }
        : this.state.probeIdentity;
    this.publish({
      probeAction: { intent, requestId },
      probeIdentity: identity,
      error: null,
    });

    void this.enqueue(async () => {
      if (
        !this.isCurrentSession(id, generation) ||
        this.state.probeAction?.requestId !== requestId
      ) {
        return;
      }
      this.actionRequestInFlight = true;
      try {
        const snapshot = await this.bridge.networkSnapshot({ sessionId: id, action });
        if (!this.isCurrentSession(id, generation)) return;
        if (this.isTerminalSnapshot(snapshot)) {
          await this.beginTerminalRetirement(id, generation, snapshot);
          return;
        }
        const pending = this.state.probeAction;
        const probeState = snapshot.gatewayProbe.state;
        this.publish({
          snapshot,
          probeAction:
            pending?.requestId === requestId ? reconcileAction(pending, probeState) : pending,
          probeIdentity: isProbeFinished(probeState) ? null : this.state.probeIdentity,
          error: null,
        });
      } catch (error) {
        const message = errorMessage(error);
        if (
          this.state.sessionId === id &&
          this.state.phase === 'running' &&
          this.generation === generation
        ) {
          const pending = this.state.probeAction;
          this.publish({
            probeAction: pending?.requestId === requestId ? null : pending,
            probeIdentity: intent === 'start' ? null : this.state.probeIdentity,
            error: message,
          });
          // An action may have taken effect before its acknowledgement was lost.
          // Retire the owned observer behind this command and require stop acknowledgement.
          void this.stop(
            `Local test action acknowledgement failed; inspection is being retired. ${message}`,
          );
        } else if (this.state.sessionId === id && this.state.phase === 'retiring') {
          const reason = `Local test action acknowledgement failed during retirement: ${message}`;
          this.retirementContextError = this.retirementContextError ?? reason;
          this.publish({ error: this.retirementContextError });
        }
      } finally {
        this.actionRequestInFlight = false;
      }
    });
  }
  poll(): void {
    const id = this.state.sessionId;
    const generation = this.generation;
    if (
      !id ||
      !this.available ||
      this.disposed ||
      this.state.phase !== 'running' ||
      this.pollQueued ||
      this.actionRequestInFlight
    ) {
      return;
    }

    this.pollQueued = true;
    void this.enqueue(async () => {
      try {
        if (!this.isCurrentSession(id, generation)) return;
        const snapshot = await this.bridge.networkSnapshot({ sessionId: id });
        if (!this.isCurrentSession(id, generation)) return;
        if (this.isTerminalSnapshot(snapshot)) {
          await this.beginTerminalRetirement(id, generation, snapshot);
          return;
        }
        this.publish({
          snapshot,
          probeAction: reconcileAction(this.state.probeAction, snapshot.gatewayProbe.state),
          probeIdentity: isProbeFinished(snapshot.gatewayProbe.state)
            ? null
            : this.state.probeIdentity,
          error: null,
        });
      } catch (error) {
        if (!this.isCurrentSession(id, generation)) return;
        const message = errorMessage(error);
        this.publish({ phase: 'retiring', error: message });
        const stopped = await this.retireOwnedSession(id, message);
        if (!stopped && this.state.sessionId === id) {
          this.publish({
            error: `${message} Native stop acknowledgement failed: ${this.state.error}`,
          });
        }
      } finally {
        this.pollQueued = false;
      }
    });
  }

  private isCurrentStart(generation: number): boolean {
    return (
      this.generation === generation &&
      this.state.phase === 'starting' &&
      this.available &&
      !this.disposed &&
      this.pendingBridge === null
    );
  }

  private isCurrentSession(id: string, generation: number): boolean {
    return (
      this.generation === generation &&
      this.state.phase === 'running' &&
      this.state.sessionId === id &&
      !this.disposed
    );
  }

  private isTerminalSnapshot(snapshot: NetworkSnapshot | null): boolean {
    return snapshot?.terminalReason !== null && snapshot?.terminalReason !== undefined;
  }

  private async beginTerminalRetirement(
    id: string,
    generation: number,
    snapshot: NetworkSnapshot,
  ): Promise<void> {
    if (this.generation !== generation || this.state.sessionId !== id) return;
    this.terminalRetirement = true;
    this.publish({
      phase: 'retiring',
      snapshot,
      probeAction: null,
      probeIdentity: null,
      error: snapshot.terminalReason,
    });
    await this.retireOwnedSession(id, snapshot.terminalReason ?? undefined);
  }

  private retireOwnedSession(id: string, completionError?: string): Promise<boolean> {
    if (this.retirementPromise) return this.retirementPromise;
    const bridge = this.bridge;
    let tracked!: Promise<boolean>;
    tracked = (async () => {
      try {
        const result = await bridge.networkStop({ sessionId: id });
        if (result.sessionId !== id || !result.stopped) {
          throw new Error('Native stop did not acknowledge retirement of this session.');
        }
        if (this.state.sessionId === id) this.finishRetirement(completionError);
        return true;
      } catch (error) {
        if (this.state.sessionId === id) {
          const failure = errorMessage(error);
          this.publish({
            phase: 'retirement_failed',
            error: this.retirementContextError
              ? `${this.retirementContextError} Native stop acknowledgement failed: ${failure}`
              : failure,
          });
        }
        return false;
      }
    })().finally(() => {
      if (this.retirementPromise === tracked) this.retirementPromise = null;
    });
    this.retirementPromise = tracked;
    return tracked;
  }

  private finishRetirement(completionError: string | undefined): void {
    const pendingBridge = this.pendingBridge;
    if (pendingBridge) this.installPendingBridge();
    const terminal = !pendingBridge && this.terminalRetirement;
    const phase = this.disposed ? 'disposed' : terminal ? 'terminal' : 'idle';
    const error = completionError ?? this.retirementContextError;
    this.terminalRetirement = false;
    this.retirementContextError = null;
    this.publish({
      phase,
      sessionId: null,
      snapshot: pendingBridge || this.disposed ? null : this.state.snapshot,
      snapshotHistorical: !pendingBridge && !this.disposed && this.state.snapshot !== null,
      stoppedAtMs: !pendingBridge && !this.disposed && this.state.snapshot ? Date.now() : null,
      probeAction: null,
      probeIdentity: null,
      error: error ?? null,
    });
  }

  private finishEmptyRetirement(): void {
    if (this.state.sessionId !== null) return;
    const pendingBridge = this.pendingBridge;
    if (pendingBridge) this.installPendingBridge();
    const terminal = !pendingBridge && this.terminalRetirement;
    const error = this.retirementContextError;
    this.terminalRetirement = false;
    this.retirementContextError = null;
    this.publish({
      phase: this.disposed ? 'disposed' : terminal ? 'terminal' : 'idle',
      snapshot: terminal ? this.state.snapshot : null,
      snapshotHistorical: terminal && this.state.snapshot !== null,
      stoppedAtMs: terminal && this.state.snapshot ? Date.now() : null,
      probeAction: null,
      probeIdentity: null,
      error,
    });
  }

  private installPendingBridge(): void {
    if (!this.pendingBridge) return;
    this.bridge = this.pendingBridge;
    this.pendingBridge = null;
  }

  private enqueue<T>(operation: () => Promise<T>): Promise<T> {
    const result = this.commandTail.then(operation, operation);
    this.commandTail = result.then(
      () => undefined,
      (error: unknown) => {
        this.publish({ error: errorMessage(error) });
      },
    );
    return result;
  }

  private publish(patch: Partial<NetworkInspectorSessionState>): void {
    this.state = { ...this.state, ...patch };
    for (const listener of this.listeners) listener();
  }
}

function reconcileAction(
  pending: PendingNetworkProbeAction | null,
  state: NetworkSnapshot['gatewayProbe']['state'],
): PendingNetworkProbeAction | null {
  if (!pending) return null;
  if (pending.intent === 'start' && state === 'starting') return pending;
  if (pending.intent === 'stop' && state === 'stopping') return pending;
  return null;
}

function isProbeFinished(state: NetworkSnapshot['gatewayProbe']['state']): boolean {
  return state === 'idle' || state === 'stopped' || state === 'unavailable' || state === 'error';
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
