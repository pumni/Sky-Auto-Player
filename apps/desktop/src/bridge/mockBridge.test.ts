import { afterEach, describe, expect, it } from 'vitest';
import type { UiEvent } from './DesktopBridge';
import { createMockBridge } from './mockBridge';

const initialMockBridgeTestUrl = window.location.href;

afterEach(() => {
  window.history.replaceState(null, '', initialMockBridgeTestUrl);
});

describe('mock bridge timing contracts', () => {
  it('keeps Network Inspector lifecycle explicit and rejects stale sessions and unobserved local tests', async () => {
    const bridge = createMockBridge();
    const started = await bridge.networkStart();
    expect(started.snapshot.status).toBe('collecting');
    await expect(bridge.networkStart()).rejects.toThrow('already active');
    await expect(
      bridge.networkSnapshot({
        sessionId: started.sessionId,
        action: {
          kind: 'start_gateway',
          adapterId: 'luid-10',
          targetAddress: '192.0.2.1',
          sourceAddress: '192.0.2.2',
          remoteAddress: '198.51.100.42',
          remotePort: 443,
        },
      }),
    ).rejects.toThrow('observed Sky TCP peer');

    const stopped = await bridge.networkStop({ sessionId: started.sessionId });
    expect(stopped).toEqual({ sessionId: started.sessionId, stopped: true });
    expect(await bridge.networkStop({ sessionId: started.sessionId })).toEqual(stopped);
    await expect(bridge.networkSnapshot({ sessionId: started.sessionId })).rejects.toThrow('stale');
  });

  it('models accepted probe actions and terminal snapshots before native retirement', async () => {
    const bridge = createMockBridge({
      networkSnapshotFixture: {
        status: 'available',
        endpointStatus: 'observed',
        tcpConnections: [
          {
            remoteAddress: '198.51.100.42',
            remotePort: 443,
            state: 'Established',
            routeContext: {
              status: 'available',
              interfaceId: 'luid-10',
              interfaceName: 'Ethernet',
              sourceAddress: '192.0.2.2',
              gatewayAddress: '192.0.2.1',
              reason: null,
            },
          },
        ],
      },
    });
    const started = await bridge.networkStart();
    const accepted = await bridge.networkSnapshot({
      sessionId: started.sessionId,
      action: {
        kind: 'start_gateway',
        adapterId: 'luid-10',
        targetAddress: '192.0.2.1',
        sourceAddress: '192.0.2.2',
        remoteAddress: '198.51.100.42',
        remotePort: 443,
      },
    });
    expect(accepted.gatewayProbe.state).toBe('starting');
    expect(accepted.gatewayProbe.targetAddress).toBe('192.0.2.1');
    expect(
      (await bridge.networkSnapshot({ sessionId: started.sessionId })).gatewayProbe.state,
    ).toBe('running');

    const stopping = await bridge.networkSnapshot({
      sessionId: started.sessionId,
      action: { kind: 'stop_gateway' },
    });
    expect(stopping.gatewayProbe.state).toBe('stopping');
    expect(
      (await bridge.networkSnapshot({ sessionId: started.sessionId })).gatewayProbe.state,
    ).toBe('stopped');
    await bridge.networkStop({ sessionId: started.sessionId });

    const terminalBridge = createMockBridge({ networkTerminalAfterPolls: 1 });
    const terminalStart = await terminalBridge.networkStart();
    const terminal = await terminalBridge.networkSnapshot({ sessionId: terminalStart.sessionId });
    expect(terminal.terminalReason).toContain('terminal error state');
    await expect(
      terminalBridge.networkSnapshot({
        sessionId: terminalStart.sessionId,
        action: {
          kind: 'start_gateway',
          adapterId: 'luid-10',
          targetAddress: '192.0.2.1',
          sourceAddress: '192.0.2.2',
          remoteAddress: '198.51.100.42',
          remotePort: 443,
        },
      }),
    ).rejects.toThrow('has finished');
    await terminalBridge.networkStop({ sessionId: terminalStart.sessionId });
  });

  it('rejects a local test action that targets the observed remote peer', async () => {
    const bridge = createMockBridge({
      networkSnapshotFixture: {
        status: 'available',
        endpointStatus: 'observed',
        tcpConnections: [
          {
            remoteAddress: '198.51.100.42',
            remotePort: 443,
            state: 'Established',
            routeContext: {
              status: 'available',
              interfaceId: 'luid-10',
              interfaceName: 'Ethernet',
              sourceAddress: '192.0.2.2',
              gatewayAddress: '192.0.2.1',
              reason: null,
            },
          },
        ],
      },
    });
    const started = await bridge.networkStart();
    await expect(
      bridge.networkSnapshot({
        sessionId: started.sessionId,
        action: {
          kind: 'start_gateway',
          adapterId: 'luid-10',
          targetAddress: '198.51.100.42',
          sourceAddress: '192.0.2.2',
          remoteAddress: '198.51.100.42',
          remotePort: 443,
        },
      }),
    ).rejects.toThrow('cannot target an observed Sky peer');
    await bridge.networkStop({ sessionId: started.sessionId });
  });

  it('projects nominal hold from the request playback configuration', async () => {
    const bridge = createMockBridge();
    const search = await bridge.searchSongs({
      query: '',
      offset: 0,
      limit: 1,
      source: { kind: 'smart', id: 'all' },
    });
    const song = search.items[0];
    if (!song) throw new Error('mock Library is empty');
    const config = {
      fps: 50,
      hold_frames: 2,
      timing_margin_us: 750,
      tempo_scale: 1,
      dry_run: false,
    };

    const prepared = await bridge.preparePlayback({
      songId: song.song_id,
      generation: search.generation,
      config,
    });
    const summary = prepared.variants[0]?.nominal_timing;

    expect(summary).toMatchObject({
      hold_us: 40_750,
      dry_run_is_hypothetical: false,
    });
  });

  it('defaults fresh mock settings to System and keeps the dark palette independent', async () => {
    const bridge = createMockBridge();
    expect((await bridge.getSettings()).appearance_mode).toBe('system');

    await bridge.patchSettings({ appearanceMode: 'light' });
    await bridge.patchSettings({ palette: 'slate' });
    expect(await bridge.getSettings()).toMatchObject({
      appearance_mode: 'light',
      palette: 'slate',
    });

    const migratedLegacy = createMockBridge({ appearanceMode: 'dark' });
    expect((await migratedLegacy.getSettings()).appearance_mode).toBe('dark');
  });

  it('loads URL release-note fixtures through the browser mock', async () => {
    window.history.replaceState(null, '', '/?mockReleaseNotes=maximum');
    const bridge = createMockBridge();
    const events: UiEvent[] = [];
    const unsubscribe = await bridge.subscribeUiEvents((event) => events.push(event));

    await bridge.checkForUpdate({ origin: 'manual' });

    const update = events.find((event) => event.name === 'update.changed');
    expect(update?.name).toBe('update.changed');
    if (update?.name !== 'update.changed') throw new Error('missing update fixture event');
    expect(update.payload.state).toBe('available');
    expect(update.payload.release_notes).toHaveLength(16_384);
    expect(update.payload.release_notes).toContain('FINAL RELEASE NOTE LINE — Hoàn tất cập nhật.');
    unsubscribe();
  });

  it('prefers an explicit update snapshot over a URL release-note fixture', async () => {
    window.history.replaceState(null, '', '/?mockReleaseNotes=maximum');
    const bridge = createMockBridge({
      updateSnapshot: {
        state: 'current',
        current_version: '4.8.0-mock',
        available_version: null,
        release_notes: 'Explicit caller fixture.',
      },
    });
    const events: UiEvent[] = [];
    const unsubscribe = await bridge.subscribeUiEvents((event) => events.push(event));

    await bridge.checkForUpdate({ origin: 'manual' });

    const update = events.find((event) => event.name === 'update.changed');
    expect(update?.name).toBe('update.changed');
    if (update?.name !== 'update.changed') throw new Error('missing explicit update event');
    expect(update.payload).toMatchObject({
      state: 'current',
      current_version: '4.8.0-mock',
      release_notes: 'Explicit caller fixture.',
    });
    unsubscribe();
  });

  it('prefers an explicit transport error over a URL error fixture', async () => {
    window.history.replaceState(null, '', '/?mockUpdateState=error-long');
    const bridge = createMockBridge({
      updateCheckTransportError: 'Explicit mock transport error.',
    });

    await expect(bridge.checkForUpdate({ origin: 'manual' })).rejects.toThrow(
      'Explicit mock transport error.',
    );
  });

  it('keeps the default update fixture with no fixture query', async () => {
    window.history.replaceState(null, '', '/');
    const bridge = createMockBridge();
    const events: UiEvent[] = [];
    const unsubscribe = await bridge.subscribeUiEvents((event) => events.push(event));

    await bridge.checkForUpdate({ origin: 'manual' });

    const update = events.find((event) => event.name === 'update.changed');
    expect(update?.name).toBe('update.changed');
    if (update?.name !== 'update.changed') throw new Error('missing default update event');
    expect(update.payload.release_notes).toBe('A deterministic update fixture for the desktop UI.');
    unsubscribe();
  });

  it('emits diagnostics with retired miss counters zeroed', async () => {
    const bridge = createMockBridge();
    const events: UiEvent[] = [];
    const unsubscribe = await bridge.subscribeUiEvents((event) => events.push(event));

    await bridge.setDiagnosticsEnabled({ enabled: true });

    const event = events.find((candidate) => candidate.name === 'diagnostics.snapshot');
    expect(event).toBeDefined();
    if (event?.name !== 'diagnostics.snapshot') throw new Error('missing diagnostics');
    expect(event.payload.missed_down_boundaries).toBe(0);
    expect(event.payload.missed_down_keys).toBe(0);
    expect(event.payload.missed_unobserved_backlog_boundaries).toBe(0);
    expect(event.payload.missed_physical_window_boundaries).toBe(0);
    await bridge.setDiagnosticsEnabled({ enabled: false });
    unsubscribe();
  });

  it('exports the current sender-trace envelope and timing-policy schemas', async () => {
    const bridge = createMockBridge();
    const trace = JSON.parse(await bridge.exportSenderTrace()) as {
      export_schema_version: number;
      raw_packet_trace_status: string;
      session_id: string;
      song_id: string;
      timing_policy: {
        fps: number;
        frame_period_us: number;
        hold_frames: number;
        frame_base_hold_us: number;
        timing_margin_us: number;
        target_hold_us: number;
      };
      telemetry: { schema_version: number };
    };

    expect(trace.export_schema_version).toBe(2);
    expect(trace.raw_packet_trace_status).toBe('not_captured');
    expect(trace).toMatchObject({
      session_id: 'a'.repeat(32),
      song_id: 'fixture-song',
      timing_policy: {
        fps: 60,
        frame_period_us: 16_667,
        hold_frames: 1,
        frame_base_hold_us: 16_667,
        timing_margin_us: 500,
        target_hold_us: 17_167,
      },
    });
    expect(trace.telemetry.schema_version).toBe(19);
  });
});
