import type {
  DesktopBridge,
  NetworkProbeAction,
  NetworkSnapshot,
} from '../../bridge/DesktopBridge';

export interface NetworkInspectorSessionState {
  sessionId: string | null;
  snapshot: NetworkSnapshot | null;
  busy: boolean;
  error: string | null;
}

const initialState: NetworkInspectorSessionState = {
  sessionId: null,
  snapshot: null,
  busy: false,
  error: null,
};

/** Owns the native session and serializes every command against its retirement. */
export class NetworkInspectorSession {
  private state: NetworkInspectorSessionState = { ...initialState };
  private available = false;
  private sessionIntent = false;
  private attached = false;
  private operation = 0;
  private sessionGeneration = 0;
  private pollQueued = false;
  private pendingStop: { promise: Promise<void>; showError: boolean } | null = null;
  private commandTail: Promise<void> = Promise.resolve();
  private listener: ((state: NetworkInspectorSessionState) => void) | null = null;

  constructor(private readonly bridge: DesktopBridge) {}

  getState(): NetworkInspectorSessionState {
    return this.state;
  }

  attach(listener: (state: NetworkInspectorSessionState) => void): () => void {
    this.attached = true;
    this.listener = listener;
    listener(this.state);
    return () => {
      this.attached = false;
      this.listener = null;
      this.setAvailable(false);
    };
  }

  setAvailable(available: boolean): void {
    this.available = available;
    if (!available) void this.stop(false);
  }

  start(): void {
    if (!this.available || this.sessionIntent || this.state.sessionId || this.state.busy) return;
    this.sessionIntent = true;
    const sessionGeneration = ++this.sessionGeneration;
    const operation = ++this.operation;
    this.patch({ busy: true, error: null });
    void this.enqueue(async () => {
      let startedId: string | null = null;
      try {
        const started = await this.bridge.networkStart();
        startedId = started.sessionId;
        if (!this.isCurrentSessionIntent(sessionGeneration)) {
          await this.bridge.networkStop({ sessionId: startedId });
          return;
        }
        this.patch({ sessionId: started.sessionId, snapshot: started.snapshot });
      } catch (error) {
        if (this.isCurrentOperation(operation)) {
          this.sessionIntent = false;
          this.patch({ error: errorMessage(error) });
        }
      } finally {
        if (this.isCurrentOperation(operation)) this.patch({ busy: false });
        if (startedId && !this.isCurrentSessionIntent(sessionGeneration)) {
          this.patch({ sessionId: null, snapshot: null });
        }
      }
    });
  }

  stop(showError: boolean): Promise<void> {
    if (this.pendingStop) {
      this.pendingStop.showError ||= showError;
      return this.pendingStop.promise;
    }
    const id = this.state.sessionId;
    const startPending = this.state.busy && this.sessionIntent;
    if (!id && !startPending && !this.sessionIntent) return Promise.resolve();
    this.sessionIntent = false;
    this.sessionGeneration += 1;
    const operation = ++this.operation;
    this.patch({ busy: true, error: null });
    const intent = { promise: Promise.resolve(), showError };
    const result = this.enqueue(async () => {
      try {
        const currentId = this.state.sessionId;
        if (currentId) await this.bridge.networkStop({ sessionId: currentId });
        this.patch({ sessionId: null, snapshot: null });
      } catch (error) {
        if (intent.showError && this.attached && this.isCurrentOperation(operation)) {
          this.patch({ error: errorMessage(error) });
        }
      } finally {
        if (this.isCurrentOperation(operation)) this.patch({ busy: false });
      }
    });
    const pending = result.finally(() => {
      if (this.pendingStop === intent) this.pendingStop = null;
    });
    intent.promise = pending;
    this.pendingStop = intent;
    return pending;
  }

  action(action: NetworkProbeAction): void {
    const id = this.state.sessionId;
    if (!id || !this.available || !this.sessionIntent) return;
    const sessionGeneration = this.sessionGeneration;
    const operation = ++this.operation;
    this.patch({ busy: true, error: null });
    void this.enqueue(async () => {
      try {
        if (!this.isCurrentSession(id, sessionGeneration)) return;
        const result = await this.bridge.networkSnapshot({ sessionId: id, action });
        if (this.isCurrentSession(id, sessionGeneration)) this.patch({ snapshot: result });
      } catch (error) {
        if (this.isCurrentSession(id, sessionGeneration) && this.isCurrentOperation(operation)) {
          this.patch({ error: errorMessage(error) });
        }
      } finally {
        if (this.isCurrentOperation(operation)) this.patch({ busy: false });
      }
    });
  }

  poll(): void {
    const id = this.state.sessionId;
    if (!id || !this.available || !this.sessionIntent || this.state.busy || this.pollQueued) {
      return;
    }
    const sessionGeneration = this.sessionGeneration;
    this.pollQueued = true;
    void this.enqueue(async () => {
      try {
        if (!this.isCurrentSession(id, sessionGeneration)) return;
        const result = await this.bridge.networkSnapshot({ sessionId: id });
        if (this.isCurrentSession(id, sessionGeneration))
          this.patch({ snapshot: result, error: null });
      } catch (error) {
        if (this.isCurrentSession(id, sessionGeneration)) {
          const message = errorMessage(error);
          this.patch({ error: message });
          void this.stop(false).finally(() => {
            if (
              this.attached &&
              this.sessionGeneration === sessionGeneration + 1 &&
              !this.sessionIntent
            ) {
              this.patch({ error: message });
            }
          });
        }
      } finally {
        this.pollQueued = false;
      }
    });
  }

  private enqueue(operation: () => Promise<void>): Promise<void> {
    const result = this.commandTail.then(operation, operation);
    this.commandTail = result.catch(() => undefined);
    return result;
  }

  private isCurrentOperation(operation: number): boolean {
    return this.attached && this.operation === operation;
  }

  private isCurrentSessionIntent(sessionGeneration: number): boolean {
    return (
      this.attached &&
      this.available &&
      this.sessionIntent &&
      this.sessionGeneration === sessionGeneration
    );
  }

  private isCurrentSession(id: string, sessionGeneration: number): boolean {
    return this.isCurrentSessionIntent(sessionGeneration) && this.state.sessionId === id;
  }

  private patch(patch: Partial<NetworkInspectorSessionState>): void {
    if (!this.attached) return;
    this.state = { ...this.state, ...patch };
    this.listener?.(this.state);
  }
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
