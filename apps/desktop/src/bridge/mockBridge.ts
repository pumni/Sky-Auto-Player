import type {
  AppearanceMode,
  Bootstrap,
  PlaybackConfig,
  PreparedPlayback,
  DesktopBridge,
  DetailRequest,
  SearchRequest,
  SearchResult,
  Settings,
  SettingsPatch,
  SheetAnalysis,
  SheetConversionMode,
  SheetPitch,
  DiagnosticsEnabled,
  DiagnosticsSetEnabled,
  LibraryPlaylistSummary,
  LibraryPlaylistImportResult,
  LibraryNavigation,
  UiEvent,
  ViewportRequest,
  ViewportResult,
  UpdateCheck,
  UpdateCheckDisposition,
  UpdateCheckRequest,
  UpdateErrorCode,
  UpdateInstallAck,
  UpdatePatch,
  UpdatePreferences,
  UpdateRetryAction,
  UpdateSnapshotPayload,
  NetworkSnapshot,
  NetworkProbeAction,
  NetworkSnapshotRequest,
  NetworkStart,
  NetworkStop,
  NetworkStopRequest,
} from './DesktopBridge';
import type { DiagnosticsBackend } from './DesktopBridge';
import type { NetworkProbeDto, NominalTimingSummaryDto } from './generated';
import { getMockUpdateFixtureOptions } from './mockUpdateFixtures';
import type { MockUpdateFixtureOptions } from './mockUpdateFixtures';

function mockNominalTiming(
  status: NominalTimingSummaryDto['status'],
  config: PlaybackConfig,
  zeroSlackRepeats = 0,
): NominalTimingSummaryDto {
  const frameUs = Math.ceil(1_000_000 / config.fps);
  return {
    status,
    generation_count: status === 'analyzed' ? 12 : null,
    hold_us: Math.ceil(config.hold_frames * frameUs) + config.timing_margin_us,
    min_same_key_slack_us: zeroSlackRepeats > 0 ? 0 : 500,
    same_key_repeat_count: 2,
    zero_slack_repeat_count: zeroSlackRepeats,
    dry_run_is_hypothetical: config.dry_run,
  };
}

function emptyNetworkProbe(): NetworkProbeDto {
  return {
    state: 'idle',
    targetAddress: null,
    reason: null,
    successfulCount: 0,
    eligibleAttemptCount: 0,
    timeoutCount: 0,
    p50Ms: null,
    p95MinusP50Ms: null,
    timeoutRatePercent: null,
  };
}

function emptyNetworkSnapshot(sessionId: string, generation: number): NetworkSnapshot {
  return {
    sessionId,
    generation,
    sequence: 0,
    status: 'collecting',
    terminalReason: null,
    endpointStatus: 'not_observed',
    endpointReason: null,
    tcpConnections: [],
    gatewayProbe: emptyNetworkProbe(),
  };
}

interface PendingMockNetworkAction {
  action: NetworkProbeAction;
}

function acceptMockNetworkAction(
  snapshot: NetworkSnapshot,
  action: NetworkProbeAction,
  pendingActions: PendingMockNetworkAction[],
): NetworkSnapshot {
  const intent = action.kind === 'start_gateway' ? 'start' : 'stop';
  const pending = pendingActions[0];
  if (pending) {
    const pendingIntent = pending.action.kind === 'start_gateway' ? 'start' : 'stop';
    if (pendingIntent === 'stop' || (pendingIntent === 'start' && intent === 'start')) {
      if (pendingIntent === intent) return snapshot;
      throw new Error('Wait for the accepted local test stop before starting another test.');
    }
    pendingActions.shift();
  }

  const current = snapshot.gatewayProbe;
  if (intent === 'start' && (current.state === 'running' || current.state === 'stopping')) {
    throw new Error('Stop the current local test before starting another test.');
  }
  if (intent === 'stop' && !['running', 'starting', 'stopping'].includes(current.state)) {
    return snapshot;
  }

  if (action.kind === 'start_gateway') validateMockGatewayAction(snapshot, action);
  pendingActions.push({ action });
  const targetAddress = action.kind === 'start_gateway' ? action.targetAddress : undefined;
  const nextProbe = {
    ...current,
    state: intent === 'start' ? ('starting' as const) : ('stopping' as const),
    ...(targetAddress === undefined ? {} : { targetAddress }),
    reason: null,
  };
  return {
    ...snapshot,
    sequence: snapshot.sequence + 1,
    gatewayProbe: nextProbe,
  };
}

function applyMockNetworkAction(
  snapshot: NetworkSnapshot,
  { action }: PendingMockNetworkAction,
): NetworkSnapshot {
  const nextProbe =
    action.kind === 'start_gateway'
      ? { ...snapshot.gatewayProbe, state: 'running' as const }
      : { ...emptyNetworkProbe(), state: 'stopped' as const };
  return {
    ...snapshot,
    sequence: snapshot.sequence + 1,
    gatewayProbe: nextProbe,
  };
}

function validateMockGatewayAction(
  snapshot: NetworkSnapshot,
  action: Extract<NetworkProbeAction, { kind: 'start_gateway' }>,
): void {
  if (action.targetAddress === action.remoteAddress) {
    throw new Error('A local gateway test cannot target an observed Sky peer.');
  }
  const eligibleConnections = snapshot.tcpConnections.filter(
    (connection) =>
      connection.state.toLowerCase() === 'established' &&
      connection.remoteAddress !== null &&
      connection.remotePort !== null,
  );
  if (eligibleConnections.length === 0) {
    throw new Error('A local gateway test requires an observed Sky TCP peer.');
  }
  const routes = eligibleConnections.map((connection) => connection.routeContext);
  if (
    routes.some(
      (route) =>
        route.status !== 'available' ||
        !route.interfaceId ||
        !route.gatewayAddress ||
        !route.sourceAddress,
    )
  ) {
    throw new Error('A single local gateway tied to an observed source is unavailable.');
  }
  const candidates = new Set(routes.map((route) => `${route.interfaceId}|${route.gatewayAddress}`));
  const match = eligibleConnections.find(
    (connection) =>
      connection.remoteAddress === action.remoteAddress &&
      connection.remotePort === action.remotePort &&
      connection.routeContext.sourceAddress === action.sourceAddress &&
      connection.routeContext.interfaceId === action.adapterId &&
      connection.routeContext.gatewayAddress === action.targetAddress,
  );
  if (candidates.size !== 1 || !match) {
    throw new Error('The observed connection route changed. Refresh before starting a local test.');
  }
}
const MOCK_NATIVE: Bootstrap['native_build'] = {
  native_build_commit: 'mock-native-build',
  native_version: '3.5.0-mock',
  schema_version: 10,
  native_abi: 'mock',
  rustc_version: 'mock',
  win32_backend: true,
};

const titles = [
  'Aurora Landing',
  'Blue Bird',
  'Candle Run',
  'Dawn Chorus',
  'Elder Song',
  'First Flight',
  'Home',
  'Isle of Dawn',
  'Jellyfish Waltz',
  'Kite Dance',
  'Light Manta',
  'Moonlit Village',
];

const LONG_CONTENT_INDEX = 495;
const LONG_CONTENT_TITLE = 'A sheet with an intentionally long title for layout verification';
const LONG_CONTENT_REASON =
  'This intentionally long timing-risk explanation verifies wrapping and prevents horizontal overflow in narrow layouts.';
const MODERN_MULTI_INDEX = 496;
const MODERN_UNSUPPORTED_INDEX = 497;
const MODERN_PITCH_INDEX = 498;

function mockId(index: number): string {
  return index.toString(16).padStart(32, '0');
}

function mockSheetAnalysis(
  index: number,
  mode?: SheetConversionMode,
  targetPitch?: SheetPitch,
  confirmationFingerprint?: string,
): SheetAnalysis {
  const isMulti = index === MODERN_MULTI_INDEX;
  const isUnsupported = index === MODERN_UNSUPPORTED_INDEX;
  const isPitch = index === MODERN_PITCH_INDEX;
  const modern = isMulti || isUnsupported || isPitch;
  if (!modern) {
    return {
      stage: 'schedule_admitted',
      readiness: 'ready',
      format_label: 'Legacy flat',
      schema_version: null,
      source_note_count: 128 + index * 9,
      source_track_count: null,
      tracks: [],
      conversion_mode: null,
      target_pitch: null,
      target_pitch_assumed_from_source: false,
      output_onset_count: 128 + index * 9,
      merged_duplicate_count: 0,
      tempo_quantization_collapse_count: 0,
      source_unpitched_count: 0,
      source_unresolved_count: 0,
      target_unplayable_count: 0,
      omitted_source_event_count: 0,
      authored_sustain_lost_count: 0,
      impossible_same_key_repeats: 0,
      loss_reasons: [],
      error_message: null,
      confirmation_fingerprint: null,
      confirmation_received: false,
    };
  }
  if (isUnsupported) {
    return {
      stage: 'discovered',
      readiness: 'unsupported',
      format_label: 'Composed v99',
      schema_version: 99,
      source_note_count: null,
      source_track_count: null,
      tracks: [],
      conversion_mode: null,
      target_pitch: null,
      target_pitch_assumed_from_source: false,
      output_onset_count: null,
      merged_duplicate_count: null,
      tempo_quantization_collapse_count: null,
      source_unpitched_count: null,
      source_unresolved_count: null,
      target_unplayable_count: null,
      omitted_source_event_count: null,
      authored_sustain_lost_count: null,
      impossible_same_key_repeats: null,
      loss_reasons: [],
      error_message:
        'Unsupported composed sheet version 99. Export this song using a supported schema version.',
      confirmation_fingerprint: null,
      confirmation_received: false,
    };
  }
  const selectedMode = mode ?? { kind: 'merge_playable' as const };
  const selectedTargetPitch = targetPitch ?? (isPitch ? 'Ab' : 'C');
  const lossy = isMulti;
  const omitted = selectedMode.kind === 'single_track' ? 6 : 0;
  return {
    stage: 'schedule_admitted',
    readiness: lossy ? 'requires_confirmation' : 'ready',
    format_label: isMulti ? 'Composed v5' : 'Composed v4',
    schema_version: isMulti ? 5 : 4,
    source_note_count: isMulti ? 12 : 18,
    source_track_count: isMulti ? 2 : 1,
    tracks: isMulti
      ? [
          { track_id: 0, instrument: 'Piano', effective_pitch: 'C' },
          { track_id: 2, instrument: 'Piano', effective_pitch: 'C' },
        ]
      : [{ track_id: 0, instrument: 'Piano', effective_pitch: 'Ab' }],
    conversion_mode: selectedMode,
    target_pitch: selectedTargetPitch,
    target_pitch_assumed_from_source: targetPitch === undefined,
    output_onset_count: isMulti ? (omitted > 0 ? 4 : 8) : 18,
    merged_duplicate_count: isMulti ? 1 : 0,
    tempo_quantization_collapse_count: isMulti ? 1 : 0,
    source_unpitched_count: isMulti ? 1 : 0,
    source_unresolved_count: 0,
    target_unplayable_count: isMulti ? 1 : 0,
    omitted_source_event_count: omitted,
    authored_sustain_lost_count: isMulti ? 4 : 0,
    impossible_same_key_repeats: 0,
    loss_reasons: isMulti
      ? [
          'Different authored onsets collapse to the same scheduled onset.',
          'Some source events have no playable pitch.',
          'Some pitches fall outside the selected Piano range.',
          'Authored sustain is not reproduced by Piano one-shots.',
          ...(omitted > 0 ? ['Events from unselected tracks are omitted.'] : []),
        ]
      : [],
    error_message: null,
    confirmation_fingerprint: confirmationFingerprint ?? null,
    confirmation_received: false,
  };
}

function row(index: number, title: string): SearchResult['items'][number] {
  const isMulti = index === MODERN_MULTI_INDEX;
  const isUnsupported = index === MODERN_UNSUPPORTED_INDEX;
  const isPitch = index === MODERN_PITCH_INDEX;
  return {
    song_id: mockId(index),
    title: isMulti
      ? 'Composed multi-track loss demo'
      : isUnsupported
        ? 'Unsupported Composed v99 demo'
        : isPitch
          ? 'Source pitch assumption demo'
          : title,
    format_label: isMulti || isUnsupported || isPitch ? 'JSON' : 'TXT',
    duration_us: 120_000_000 + index * 5_000_000,
    note_count: 128 + index * 9,
    risk_level: index % 5 === 0 ? 'medium' : 'low',
    metadata_state: isMulti ? 'requires_confirmation' : isUnsupported ? 'unsupported' : 'ready',
    liked: false,
  };
}

const rows = Array.from({ length: 500 }, (_, index) =>
  row(
    index,
    index === LONG_CONTENT_INDEX
      ? LONG_CONTENT_TITLE
      : (titles[index] ?? `Song ${String(index + 1).padStart(3, '0')}`),
  ),
);

function initialSettings(): Settings {
  return {
    appearance_mode: 'system',
    palette: 'graphite',
    ui_background_mode: 'opaque',
    playback_defaults: {
      hold_frames: 1,
      timing_margin_us: 500,
      tempo_scale: 1,
      fps: 60,
      dry_run: false,
    },
    auto_play: true,
    telemetry_enabled: true,
    verbose_hud: false,
    update_preferences: {
      auto_check: true,
      channel: 'stable',
      skip_version: '',
      check_interval_s: 86_400,
      last_check_ts: 0,
      last_error_ts: 0,
    },
  };
}

export interface MockBridgeOptions {
  appearanceMode?: AppearanceMode;
  catalogRows?: SearchResult['items'];
  catalogCount?: number;
  builtinSongIds?: readonly string[];
  builtinAvailable?: boolean;
  libraryNavigationFailures?: number;
  searchDelayMs?: number;
  searchControl?: {
    started: (requestId: number, request: SearchRequest) => void;
    waitForResponse: (requestId: number, request: SearchRequest) => Promise<void>;
    resolved: (requestId: number, request: SearchRequest) => void;
  };
  diagnosticsBackendStatus?: DiagnosticsBackend;
  readyPlanNominalTimingStatus?: NominalTimingSummaryDto['status'];
  playbackDurationMs?: number;
  playbackTotalUs?: number;
  playbackStartOffsetUs?: number;
  startDelayMs?: number;
  startResponseDelayMs?: number;
  autoPlayHandoffControl?: {
    waitForPredecessorFinish: () => Promise<void>;
    predecessorFinished: (session: { sessionId: string; title: string }) => void;
    waitForSuccessorStart: (session: { sessionId: string; title: string }) => Promise<void>;
  };
  statusQueryFailures?: number;
  neverCreateSession?: boolean;
  startFailure?: { code: string; message: string };
  emitSnapshots?: boolean;
  dropPlaybackStartConfirmation?: boolean;
  resumePendingCount?: number;
  playbackDurationsMs?: number[];
  networkSnapshotFixture?: Partial<Omit<NetworkSnapshot, 'sessionId' | 'generation' | 'sequence'>>;
  networkTerminalAfterPolls?: number;
  networkTerminalStatus?: 'error' | 'stopped';
  updateCheckResult?: {
    state:
      | 'idle'
      | 'checking'
      | 'current'
      | 'available'
      | 'downloading'
      | 'ready'
      | 'installing'
      | 'error';
    current_version?: string;
    available_version?: string | null;
    channel?: 'stable' | 'beta';
    release_notes?: string | null;
    published_at?: string | null;
    error?: string | null;
  };
  updateCheckTransportError?: string;
  updateSnapshot?: Partial<UpdateSnapshotPayload>;
  updateCheckDisposition?: UpdateCheckDisposition;
  beginUpdateProductError?: {
    code: UpdateErrorCode;
    detail: string;
    retryAction: UpdateRetryAction;
    preserveCandidate: boolean;
  };
  beginUpdateTransportError?: string;
}

export function createMockBridge(options: MockBridgeOptions = {}): DesktopBridge {
  const urlUpdateFixtures: MockUpdateFixtureOptions =
    typeof window === 'undefined' ? {} : getMockUpdateFixtureOptions(window.location.search);
  const updateSnapshot = options.updateSnapshot ?? urlUpdateFixtures.updateSnapshot;
  const updateCheckTransportError =
    options.updateCheckTransportError ?? urlUpdateFixtures.updateCheckTransportError;
  const requestedCatalogCount = options.catalogCount;
  const catalogRows =
    options.catalogRows ??
    (Number.isSafeInteger(requestedCatalogCount) &&
    requestedCatalogCount !== undefined &&
    requestedCatalogCount >= 0 &&
    requestedCatalogCount <= 10_000
      ? Array.from({ length: requestedCatalogCount }, (_, index) => row(index, `Song ${index + 1}`))
      : rows);
  const builtinSongIds = options.builtinSongIds ? new Set(options.builtinSongIds) : null;
  const builtinRows = builtinSongIds
    ? catalogRows.filter((item) => builtinSongIds.has(item.song_id))
    : catalogRows;
  const builtinAvailable = options.builtinAvailable ?? true;
  let libraryNavigationFailuresRemaining = Number.isFinite(options.libraryNavigationFailures)
    ? Math.max(0, Math.min(Math.floor(options.libraryNavigationFailures ?? 0), 3))
    : 0;
  const searchDelayMs = Math.max(0, Math.min(options.searchDelayMs ?? 0, 5_000));
  let searchRequestSequence = 0;
  const defaultPlaybackDurationMs = Math.max(50, options.playbackDurationMs ?? 15_000);
  const playbackDurationsMs = options.playbackDurationsMs?.map((duration) =>
    Math.max(50, duration),
  );
  const startDelayMs = Math.max(0, options.startDelayMs ?? 30);
  let resumePendingAttempts = Math.max(0, Math.floor(options.resumePendingCount ?? 0));
  let statusQueryFailures = Math.max(0, Math.floor(options.statusQueryFailures ?? 0));
  let generation = 1;
  let settings = { ...initialSettings(), appearance_mode: options.appearanceMode ?? 'system' };
  let playbackSessionSequence = 0;
  let preparedPlaybackSequence = 0;
  let activeSession: {
    sessionId: string;
    preparedId: string;
    songId: string;
    title: string;
    config: PlaybackConfig;
    totalUs: number;
    playbackDurationMs: number;
    startedAt: number;
    pausedAt: number | null;
    pausedTotalMs: number;
    pauseGeneration: number;
    resumePending: boolean;
    sequence: number;
    state: 'starting' | 'playing' | 'paused' | 'stopping';
  } | null = null;
  let lastTerminal: {
    session_id: string;
    prepared_id: string;
    song_id: string;
    state: 'finished' | 'failed';
    outcome: string | null;
    failure_code: string | null;
    failure_message: string | null;
    terminal_release_verified: boolean | null;
    release_obligation_mask: number | null;
  } | null = null;
  let playbackTimer: ReturnType<typeof setInterval> | null = null;
  const preparedConfigs = new Map<string, PlaybackConfig>();
  const preparedVariantConfigs = new Map<string, Map<string, PlaybackConfig>>();
  const preparedSongIds = new Map<string, string>();
  let diagnosticsEnabled = false;
  let diagnosticsSeq = 0;
  let diagnosticsTimer: ReturnType<typeof setInterval> | null = null;
  let networkSessionId: string | null = null;
  let networkGeneration = 0;
  let networkSnapshot: NetworkSnapshot | null = null;
  let networkLastStoppedId: string | null = null;
  let networkPendingActions: PendingMockNetworkAction[] = [];
  let networkPollCount = 0;
  const likedSongIds = new Set<string>();
  const playlistMembership = new Map<string, Set<string>>();
  const localRows = new Map<string, SearchResult['items'][number]>([
    [mockId(900), row(900, 'Local Song B')],
    [mockId(901), row(901, 'Local Song C')],
  ]);
  let playlists: LibraryPlaylistSummary[] = [];
  let playlistSequence = 0;
  const listeners = new Set<(event: UiEvent) => void>();
  const emit = (event: UiEvent) => listeners.forEach((listener) => listener(event));
  let updateRevision = updateSnapshot?.revision ?? 0;
  let currentUpdateSnapshot: UpdateSnapshotPayload = {
    revision: updateRevision,
    state: 'idle',
    current_version: '4.0.0-alpha.1-mock',
    available_version: null,
    channel: settings.update_preferences.channel,
    release_notes: null,
    published_at: null,
    error_code: null,
    error_detail: null,
    retry_action: 'none',
    operation_id: null,
    progress: null,
    ...(updateSnapshot ?? {}),
  };
  const emitUpdateSnapshot = (snapshot: Omit<UpdateSnapshotPayload, 'revision'>) => {
    updateRevision += 1;
    currentUpdateSnapshot = {
      state: snapshot.state,
      current_version: snapshot.current_version,
      available_version: snapshot.available_version,
      channel: snapshot.channel,
      release_notes: snapshot.release_notes,
      published_at: snapshot.published_at,
      error_code: snapshot.error_code,
      error_detail: snapshot.error_detail,
      retry_action: snapshot.retry_action,
      operation_id: snapshot.operation_id,
      progress: snapshot.progress,
      revision: updateRevision,
    };
    emit({
      v: 2,
      name: 'update.changed',
      payload: currentUpdateSnapshot,
    });
  };
  const emitUpdateChanged = emitUpdateSnapshot;
  const emitDiagnostics = () => {
    if (!diagnosticsEnabled) return;
    diagnosticsSeq += 1;
    const config = activeSession?.config ?? {
      ...settings.playback_defaults,
      dry_run: false,
    };
    const frameUs = Math.ceil(1_000_000 / config.fps);
    const frameBaseHoldUs = Math.ceil(config.hold_frames * frameUs);
    emit({
      v: 2,
      name: 'diagnostics.snapshot',
      payload: {
        seq: diagnosticsSeq,
        physical_session: true,
        player_attached: true,
        sender_sample_count: diagnosticsSeq,
        max_lateness_us: diagnosticsSeq * 10,
        p50_ms: 0.4,
        p95_ms: 1.1,
        sigma_onset_ms: 0.2,
        late_2ms: 0,
        late_5ms: 0,
        late_10ms: 0,
        max_sendinput_pre_call_lateness_us: diagnosticsSeq * 8,
        pre_call_late_2ms: 0,
        pre_call_late_5ms: 0,
        pre_call_late_10ms: 0,
        fps: config.fps,
        frame_us: frameUs,
        hold_frames: config.hold_frames,
        frame_base_hold_us: frameBaseHoldUs,
        timing_margin_us: config.timing_margin_us,
        min_hold_us: frameBaseHoldUs + config.timing_margin_us,
        pre_call_lt_250us: 0,
        pre_call_250_500us: 0,
        pre_call_500_750us: 1,
        pre_call_750_1000us: 0,
        pre_call_1000_1500us: 0,
        pre_call_1500_2000us: 0,
        pre_call_ge_2000us: 0,
        active_keys: 0,
        stuck_keys: 0,
        keys_dropped: 0,
        chord_split_events: 0,
        missed_down_boundaries: 0,
        missed_down_keys: 0,
        missed_unobserved_backlog_boundaries: 0,
        missed_physical_window_boundaries: 0,
        final_sender_window_expirations: 0,
        hold_floor_delay_boundaries: 0,
        max_hold_floor_delay_us: 0,
        final_gate_control_rejections: 0,
        final_gate_target_changes: 1,
        final_gate_focus_losses: 1,
        final_gate_lease_expirations: 1,
        sendinput_partial_events: 1,
        sendinput_zero_progress_failures: 1,
        backend_status: options.diagnosticsBackendStatus ?? 'healthy',
        release_max_us: 0,
        release_late_2ms: 0,
        session_id: activeSession?.sessionId ?? null,
        last_error:
          options.diagnosticsBackendStatus === 'error'
            ? 'Mock sender backend reported an error.'
            : null,
        power_request_created: true,
        power_request_active: true,
        power_request_create_failures: 0,
        power_request_set_failures: 0,
        power_request_clear_failures: 0,
        power_request_close_failures: 0,
        suspend_resume_registered: true,
        suspend_resume_registration_failures: 0,
        suspend_resume_unregistration_failures: 0,
        system_suspend_active: false,
        system_suspend_notifications: 0,
        system_resume_notifications: 0,
        duplicate_system_power_notifications: 0,
      },
    });
  };
  const emitPlaybackState = (
    session: NonNullable<typeof activeSession>,
    state: 'starting' | 'playing' | 'paused' | 'stopping' | 'finished',
    message: string | null = null,
  ) => {
    if (options.dropPlaybackStartConfirmation && state === 'playing') return;
    session.sequence += 1;
    emit({
      v: 2,
      name: 'playback.state_changed',
      payload: {
        session_id: session.sessionId,
        seq: session.sequence,
        song_id: session.songId,
        state,
        control: {
          pause_generation: session.pauseGeneration,
          resume_pending: session.resumePending,
        },
        physical: false,
        message,
        outcome: state === 'finished' ? 'finished' : null,
      },
    });
  };
  const stopPlaybackTimer = () => {
    if (playbackTimer === null) return;
    clearInterval(playbackTimer);
    playbackTimer = null;
  };
  const playbackElapsedMs = (session: NonNullable<typeof activeSession>) =>
    Math.max(
      0,
      (session.state === 'paused' ? (session.pausedAt ?? Date.now()) : Date.now()) -
        session.startedAt -
        session.pausedTotalMs -
        (session.state === 'starting' ? startDelayMs : 0),
    );
  const emitPlaybackSnapshot = (session: NonNullable<typeof activeSession>) => {
    const elapsedMs = Math.min(session.playbackDurationMs, playbackElapsedMs(session));
    const startOffsetUs =
      options.playbackStartOffsetUs !== undefined
        ? Math.min(session.totalUs, Math.max(0, options.playbackStartOffsetUs))
        : null;
    const currentUs =
      startOffsetUs !== null
        ? Math.min(session.totalUs, startOffsetUs + Math.floor(elapsedMs * 1_000))
        : Math.min(
            session.totalUs,
            Math.floor((elapsedMs / session.playbackDurationMs) * session.totalUs),
          );
    emit({
      v: 2,
      name: 'playback.snapshot',
      payload: {
        session_id: session.sessionId,
        seq: ++session.sequence,
        control: {
          pause_generation: session.pauseGeneration,
          resume_pending: session.resumePending,
        },
        state:
          session.state === 'starting'
            ? 'starting'
            : session.state === 'paused'
              ? 'paused'
              : 'playing',
        song_id: session.songId,
        title: session.title,
        current_us: currentUs,
        total_us: session.totalUs,
        pre_roll_remaining_us:
          session.state === 'starting'
            ? Math.max(0, startDelayMs - (Date.now() - session.startedAt)) * 1_000
            : 0,
        focus_state:
          session.state === 'starting'
            ? 'waiting'
            : session.resumePending
              ? 'unfocused'
              : 'focused',
        health: 'healthy',
        input_path_degraded: false,
        message: null,
      },
    });
  };
  const retirePlaybackSession = (
    session: NonNullable<typeof activeSession>,
    outcome: string,
    message: string,
  ) => {
    if (activeSession !== session) return;
    emitPlaybackState(session, 'finished', message);
    lastTerminal = {
      session_id: session.sessionId,
      prepared_id: session.preparedId,
      song_id: session.songId,
      state: 'finished',
      outcome,
      failure_code: null,
      failure_message: null,
      terminal_release_verified: session.config.dry_run ? null : true,
      release_obligation_mask: session.config.dry_run ? null : 0,
    };
    activeSession = null;
    stopPlaybackTimer();
    emit({
      v: 2,
      name: 'playback.finished',
      payload: {
        session_id: session.sessionId,
        song_id: session.songId,
        outcome,
        total_us: session.totalUs,
        message,
      },
    });
  };
  const allRows = () => [...catalogRows, ...localRows.values()];
  const updatePlaylist = (playlistId: string, songIds: string[]) => {
    const playlist = playlists.find((item) => item.id === playlistId);
    if (!playlist) throw new Error('playlist was not found');
    const membership = playlistMembership.get(playlistId) ?? new Set<string>();
    songIds.forEach((songId) => membership.add(songId));
    playlistMembership.set(playlistId, membership);
    const next = { ...playlist, song_count: membership.size };
    playlists = playlists.map((item) => (item.id === playlistId ? next : item));
    return next;
  };
  const createMockImport = (
    playlistId: string,
    kind: 'file' | 'folder',
  ): LibraryPlaylistImportResult => {
    const importedSongIds = [...localRows.keys()].slice(0, kind === 'folder' ? 2 : 1);
    const playlist = updatePlaylist(playlistId, importedSongIds);
    generation += 1;
    emit({ v: 2, name: 'catalog.changed', payload: { generation, total: catalogRows.length } });
    return {
      playlist,
      imported_song_count: importedSongIds.length,
      catalog_generation: generation,
    };
  };

  return {
    async bootstrap() {
      return {
        app_version: '3.5.0-mock',
        protocol_version: 2,
        native_build: MOCK_NATIVE,
        settings: { ...settings },
        playback_defaults: settings.playback_defaults,
        option_sets: {
          hold_frames: [1, 1.25, 1.5],
          tempo_scales: [0.75, 0.9, 1, 1.1],
          fps: [30, 60, 120],
          timing_margin_min_us: 0,
          timing_margin_max_us: 3_000,
          timing_margin_step_us: 100,
        },
        palette: settings.palette,
        theme: settings.palette,
        telemetry_enabled: settings.telemetry_enabled,
        update_preferences: settings.update_preferences,
        catalog_state: 'ready',
        catalog_generation: generation,
        gui_smoke: false,
      };
    },
    async searchSongs(request: SearchRequest) {
      const requestId = ++searchRequestSequence;
      const searchControl = options.searchControl;
      const controlled = searchControl !== undefined && request.query.trim().length > 0;
      if (controlled) {
        searchControl.started(requestId, request);
        await searchControl.waitForResponse(requestId, request);
      } else if (searchDelayMs > 0) {
        await new Promise<void>((resolve) => setTimeout(resolve, searchDelayMs));
      }
      if (request.source.kind === 'smart' && request.source.id === 'builtin' && !builtinAvailable) {
        throw new Error('builtin songs are unavailable');
      }
      const query = request.query.trim().toLocaleLowerCase();
      const sourceRows =
        request.source.kind === 'smart' && request.source.id === 'liked'
          ? allRows().filter((item) => likedSongIds.has(item.song_id))
          : request.source.kind === 'smart' && request.source.id === 'builtin'
            ? builtinRows
            : request.source.kind === 'playlist'
              ? allRows().filter((item) =>
                  playlistMembership.get(request.source.id)?.has(item.song_id),
                )
              : catalogRows;
      const filtered = query
        ? sourceRows.filter((item) => item.title.toLocaleLowerCase().includes(query))
        : sourceRows;
      const result = {
        items: filtered
          .slice(request.offset, request.offset + request.limit)
          .map((item) => ({ ...item, liked: likedSongIds.has(item.song_id) })),
        offset: request.offset,
        limit: request.limit,
        total: filtered.length,
        liked_total: likedSongIds.size,
        generation,
      };
      if (controlled) searchControl.resolved(requestId, request);
      return result;
    },
    async getSongDetail(request: DetailRequest) {
      const found = allRows().find((item) => item.song_id === request.songId);
      if (!found) throw new Error('song was not found');
      const foundIndex = rows.findIndex((item) => item.song_id === request.songId);
      const sheetAnalysis = mockSheetAnalysis(
        foundIndex,
        request.conversionMode,
        request.targetPitch,
      );
      return {
        song_id: found.song_id,
        title: found.title,
        duration_us: found.duration_us ?? 0,
        note_count: found.note_count ?? 0,
        format_label: found.format_label,
        risk: {
          level: found.risk_level,
          headline: found.risk_level === 'low' ? 'Low timing risk' : 'Medium timing risk',
          reasons:
            found.risk_level === 'low'
              ? []
              : [
                  found.song_id === mockId(LONG_CONTENT_INDEX)
                    ? LONG_CONTENT_REASON
                    : 'Dense note transitions may need a slower tempo.',
                ],
          recommendations:
            found.risk_level === 'low' ? ['Keep the selected settings.'] : ['Try 0.9× tempo.'],
          min_same_key_slack_us: null,
          same_key_repeat_count: 0,
          zero_slack_repeat_count: 0,
        },
        recommendation: {
          recommended_hold_frames: 2,
          recommended_tempo_scale: found.risk_level === 'low' ? 1 : 0.9,
          summary:
            found.risk_level === 'low' ? 'Keep the selected settings.' : 'Try a slower tempo.',
        },
        sheet_analysis: sheetAnalysis,
      };
    },
    async reloadLibrary() {
      generation += 1;
      emit({ v: 2, name: 'catalog.changed', payload: { generation, total: catalogRows.length } });
      return { generation, total: catalogRows.length };
    },
    async setLibraryViewport(request: ViewportRequest): Promise<ViewportResult> {
      if (request.generation !== generation) throw new Error('catalog generation is stale');
      return {
        accepted: true,
        generation,
        first_index: request.firstIndex,
        last_index: request.lastIndex,
        selected_song_id: request.selectedSongId,
        items: (request.songIds.length > 0
          ? request.songIds
              .map((songId) => allRows().find((item) => item.song_id === songId))
              .filter((item): item is (typeof catalogRows)[number] => item !== undefined)
          : catalogRows.slice(request.firstIndex, request.lastIndex + 1)
        ).map((item) => ({ ...item, liked: likedSongIds.has(item.song_id) })),
      };
    },
    async setSongLiked(request) {
      if (!allRows().some((item) => item.song_id === request.songId)) {
        throw new Error('song was not found');
      }
      if (request.liked) likedSongIds.add(request.songId);
      else likedSongIds.delete(request.songId);
      return { song_id: request.songId, liked: request.liked, total: likedSongIds.size };
    },
    async listLibraryNavigation(): Promise<LibraryNavigation> {
      if (libraryNavigationFailuresRemaining > 0) {
        libraryNavigationFailuresRemaining -= 1;
        throw new Error('Library navigation request failed.');
      }
      return {
        builtin_available: builtinAvailable,
        builtin_song_count: builtinAvailable ? builtinRows.length : 0,
        playlists: playlists.map((playlist) => ({ ...playlist })),
      };
    },
    async createPlaylist(name: string): Promise<LibraryPlaylistSummary> {
      playlistSequence += 1;
      const playlist: LibraryPlaylistSummary = {
        id: `mock-playlist-${playlistSequence}`,
        name: name.trim(),
        song_count: 0,
      };
      playlists = [...playlists, playlist];
      playlistMembership.set(playlist.id, new Set());
      return playlist;
    },
    async renamePlaylist(playlistId: string, name: string): Promise<LibraryPlaylistSummary> {
      const index = playlists.findIndex((playlist) => playlist.id === playlistId);
      const current = playlists[index];
      if (!current) throw new Error('playlist was not found');
      const playlist: LibraryPlaylistSummary = { ...current, name: name.trim() };
      playlists = playlists.map((item, itemIndex) => (itemIndex === index ? playlist : item));
      return playlist;
    },
    async deletePlaylist(playlistId: string): Promise<boolean> {
      const next = playlists.filter((playlist) => playlist.id !== playlistId);
      const removed = next.length !== playlists.length;
      playlists = next;
      if (removed) playlistMembership.delete(playlistId);
      return removed;
    },
    async addSongsToPlaylist(
      playlistId: string,
      songIds: string[],
    ): Promise<LibraryPlaylistSummary> {
      return updatePlaylist(playlistId, songIds);
    },
    async removeSongsFromPlaylist(
      playlistId: string,
      songIds: string[],
    ): Promise<LibraryPlaylistSummary> {
      const playlist = playlists.find((item) => item.id === playlistId);
      if (!playlist) throw new Error('playlist was not found');
      const membership = playlistMembership.get(playlistId) ?? new Set<string>();
      songIds.forEach((songId) => membership.delete(songId));
      playlistMembership.set(playlistId, membership);
      const next = { ...playlist, song_count: membership.size };
      playlists = playlists.map((item) => (item.id === playlistId ? next : item));
      return next;
    },
    async importLocalFilesToPlaylist(playlistId: string): Promise<LibraryPlaylistImportResult> {
      return createMockImport(playlistId, 'file');
    },
    async importLocalFolderToPlaylist(playlistId: string): Promise<LibraryPlaylistImportResult> {
      return createMockImport(playlistId, 'folder');
    },
    async getSettings() {
      return settings;
    },
    async patchSettings(patch: SettingsPatch) {
      if (patch.updatePreferences?.channel === 'beta') {
        throw new Error('channel_unavailable: beta channel is not available in v4.0.0');
      }
      const beforeChannel = settings.update_preferences.channel;
      const beforeSkipVersion = settings.update_preferences.skip_version;
      const playback = patch.playbackDefaults;
      settings = {
        ...settings,
        ...(patch.appearanceMode === undefined ? {} : { appearance_mode: patch.appearanceMode }),
        ...(patch.palette === undefined ? {} : { palette: patch.palette }),
        ...(patch.telemetryEnabled === undefined
          ? {}
          : { telemetry_enabled: patch.telemetryEnabled }),
        ...(patch.verboseHud === undefined ? {} : { verbose_hud: patch.verboseHud }),
        ...(patch.autoPlay === undefined ? {} : { auto_play: patch.autoPlay }),
        ...(playback === undefined
          ? {}
          : {
              playback_defaults: {
                ...settings.playback_defaults,
                ...(playback.holdFrames === undefined ? {} : { hold_frames: playback.holdFrames }),
                ...(playback.timingMarginUs === undefined
                  ? {}
                  : { timing_margin_us: playback.timingMarginUs }),
                ...(playback.tempoScale === undefined ? {} : { tempo_scale: playback.tempoScale }),
                ...(playback.fps === undefined ? {} : { fps: playback.fps }),
              },
            }),
        ...(patch.updatePreferences === undefined
          ? {}
          : {
              update_preferences: {
                ...settings.update_preferences,
                ...(patch.updatePreferences.autoCheck === undefined
                  ? {}
                  : { auto_check: patch.updatePreferences.autoCheck }),
                ...(patch.updatePreferences.channel === undefined
                  ? {}
                  : { channel: patch.updatePreferences.channel }),
                ...(patch.updatePreferences.skipVersion === undefined
                  ? {}
                  : { skip_version: patch.updatePreferences.skipVersion }),
              },
            }),
      };
      const candidateIdentityChanged =
        beforeChannel !== settings.update_preferences.channel ||
        beforeSkipVersion !== settings.update_preferences.skip_version;
      if (candidateIdentityChanged) {
        emitUpdateChanged({
          state: 'idle',
          current_version: currentUpdateSnapshot.current_version,
          channel: settings.update_preferences.channel,
          available_version: null,
          release_notes: null,
          published_at: null,
          error_code: null,
          error_detail: null,
          retry_action: 'none',
          operation_id: null,
          progress: null,
        });
      }
      return settings;
    },
    async checkForUpdate(request: UpdateCheckRequest): Promise<UpdateCheck> {
      const transportError = updateCheckTransportError;
      if (transportError) {
        throw new Error(transportError);
      }
      if (request.origin === 'background') {
        if (!settings.update_preferences.auto_check) {
          return { disposition: 'disabled' };
        }
      }
      if (options.updateCheckDisposition) {
        return { disposition: options.updateCheckDisposition };
      }
      const timestamp = Math.floor(Date.now() / 1000);

      const legacyResult = options.updateCheckResult;
      if (legacyResult) {
        if (legacyResult.state === 'error') {
          settings = {
            ...settings,
            update_preferences: {
              ...settings.update_preferences,
              last_error_ts: timestamp,
            },
          };
          emitUpdateChanged({
            state: 'error',
            current_version: legacyResult.current_version ?? '4.0.0-alpha.1-mock',
            available_version: legacyResult.available_version ?? null,
            channel: legacyResult.channel ?? settings.update_preferences.channel,
            release_notes: legacyResult.release_notes ?? null,
            published_at: legacyResult.published_at ?? null,
            error_code: 'check_failed',
            error_detail: legacyResult.error ?? 'Mock update check failed.',
            retry_action: 'check',
            operation_id: null,
            progress: null,
          });
        } else {
          settings = {
            ...settings,
            update_preferences: {
              ...settings.update_preferences,
              last_check_ts: timestamp,
              last_error_ts: 0,
            },
          };
          emitUpdateChanged({
            state: legacyResult.state,
            current_version: legacyResult.current_version ?? '4.0.0-alpha.1-mock',
            available_version: legacyResult.available_version ?? null,
            channel: legacyResult.channel ?? settings.update_preferences.channel,
            release_notes: legacyResult.release_notes ?? null,
            published_at: legacyResult.published_at ?? null,
            error_code: null,
            error_detail: null,
            retry_action: 'none',
            operation_id: null,
            progress: null,
          });
        }
        return { disposition: 'performed' };
      }

      if (updateSnapshot) {
        if (updateSnapshot.state === 'error') {
          settings = {
            ...settings,
            update_preferences: {
              ...settings.update_preferences,
              last_error_ts: timestamp,
            },
          };
        } else {
          settings = {
            ...settings,
            update_preferences: {
              ...settings.update_preferences,
              last_check_ts: timestamp,
              last_error_ts: 0,
            },
          };
        }
        emitUpdateChanged({
          state: updateSnapshot.state ?? 'idle',
          current_version: updateSnapshot.current_version ?? '4.0.0-alpha.1-mock',
          available_version: updateSnapshot.available_version ?? null,
          channel: updateSnapshot.channel ?? settings.update_preferences.channel,
          release_notes: updateSnapshot.release_notes ?? null,
          published_at: updateSnapshot.published_at ?? null,
          error_code: updateSnapshot.error_code ?? null,
          error_detail: updateSnapshot.error_detail ?? null,
          retry_action: updateSnapshot.retry_action ?? 'none',
          operation_id: updateSnapshot.operation_id ?? null,
          progress: updateSnapshot.progress ?? null,
        });
        return { disposition: 'performed' };
      }

      settings = {
        ...settings,
        update_preferences: {
          ...settings.update_preferences,
          last_check_ts: timestamp,
          last_error_ts: 0,
        },
      };
      emitUpdateChanged({
        state: 'available',
        current_version: '4.0.0-alpha.1-mock',
        available_version: '4.0.0-alpha.2-mock',
        channel: settings.update_preferences.channel,
        release_notes: 'A deterministic update fixture for the desktop UI.',
        published_at: '2026-08-30T00:00:00Z',
        error_code: null,
        error_detail: null,
        retry_action: 'none',
        operation_id: null,
        progress: null,
      });
      return { disposition: 'performed' };
    },
    async getUpdatePreferences(): Promise<UpdatePreferences> {
      return settings.update_preferences;
    },
    async patchUpdatePreferences(patch: UpdatePatch): Promise<UpdatePreferences> {
      if (patch.channel === 'beta') {
        throw new Error('channel_unavailable: beta channel is not available in v4.0.0');
      }
      const beforeChannel = settings.update_preferences.channel;
      const beforeSkipVersion = settings.update_preferences.skip_version;
      settings = {
        ...settings,
        update_preferences: {
          ...settings.update_preferences,
          ...(patch.autoCheck === undefined ? {} : { auto_check: patch.autoCheck }),
          ...(patch.channel === undefined ? {} : { channel: patch.channel }),
          ...(patch.skipVersion === undefined ? {} : { skip_version: patch.skipVersion }),
        },
      };
      const candidateIdentityChanged =
        beforeChannel !== settings.update_preferences.channel ||
        beforeSkipVersion !== settings.update_preferences.skip_version;
      if (candidateIdentityChanged) {
        emitUpdateChanged({
          state: 'idle',
          current_version: currentUpdateSnapshot.current_version,
          channel: settings.update_preferences.channel,
          available_version: null,
          release_notes: null,
          published_at: null,
          error_code: null,
          error_detail: null,
          retry_action: 'none',
          operation_id: null,
          progress: null,
        });
      }
      return settings.update_preferences;
    },
    async beginUpdateHandoff(targetVersion: string): Promise<UpdateInstallAck> {
      const transportError = options.beginUpdateTransportError;
      if (transportError) {
        throw new Error(transportError);
      }
      if (options.beginUpdateProductError) {
        const preserve = options.beginUpdateProductError.preserveCandidate;
        emitUpdateSnapshot({
          state: 'error',
          current_version: currentUpdateSnapshot.current_version,
          available_version: preserve ? targetVersion : null,
          channel: settings.update_preferences.channel,
          release_notes: preserve ? currentUpdateSnapshot.release_notes : null,
          published_at: preserve ? currentUpdateSnapshot.published_at : null,
          error_code: options.beginUpdateProductError.code,
          error_detail: options.beginUpdateProductError.detail,
          retry_action: options.beginUpdateProductError.retryAction,
          operation_id: null,
          progress: null,
        });
        return { accepted: false };
      }
      const handoffId = `h${Date.now().toString(16).padStart(31, '0')}`.slice(-32);
      emitUpdateSnapshot({
        state: 'downloading',
        current_version: currentUpdateSnapshot.current_version,
        available_version: targetVersion,
        channel: settings.update_preferences.channel,
        release_notes: currentUpdateSnapshot.release_notes,
        published_at: currentUpdateSnapshot.published_at,
        error_code: null,
        error_detail: null,
        retry_action: 'none',
        operation_id: handoffId,
        progress: {
          completed: 0,
          total: 100,
          message: 'Downloading update',
        },
      });
      emitUpdateSnapshot({
        state: 'ready',
        current_version: currentUpdateSnapshot.current_version,
        available_version: targetVersion,
        channel: settings.update_preferences.channel,
        release_notes: currentUpdateSnapshot.release_notes,
        published_at: currentUpdateSnapshot.published_at,
        error_code: null,
        error_detail: null,
        retry_action: 'none',
        operation_id: handoffId,
        progress: {
          completed: 100,
          total: 100,
          message: 'Update is ready to install',
        },
      });
      emitUpdateSnapshot({
        state: 'installing',
        current_version: currentUpdateSnapshot.current_version,
        available_version: targetVersion,
        channel: settings.update_preferences.channel,
        release_notes: currentUpdateSnapshot.release_notes,
        published_at: currentUpdateSnapshot.published_at,
        error_code: null,
        error_detail: null,
        retry_action: 'none',
        operation_id: handoffId,
        progress: {
          completed: 100,
          total: 100,
          message: 'Installing update and restarting',
        },
      });
      return { accepted: true };
    },
    async preparePlayback(request) {
      const found = allRows().find((item) => item.song_id === request.songId);
      if (!found) throw new Error('song was not found');
      const foundIndex = rows.findIndex((item) => item.song_id === request.songId);
      const conversionMode = request.conversionMode ?? { kind: 'merge_playable' as const };
      const confirmationFingerprint = [
        'mock-sheet-consent-v1',
        found.song_id,
        JSON.stringify(conversionMode),
        request.targetPitch ?? 'source',
        request.config.fps,
        request.config.hold_frames,
        request.config.timing_margin_us,
        request.config.tempo_scale,
      ].join(':');
      const sheetAnalysis = mockSheetAnalysis(
        foundIndex,
        conversionMode,
        request.targetPitch,
        confirmationFingerprint,
      );
      sheetAnalysis.confirmation_received =
        request.conversionConfirmationFingerprint === confirmationFingerprint;
      const risk = found.risk_level === 'low' ? 'low' : 'medium';
      const riskSummary: PreparedPlayback['risk'] = {
        level: risk,
        headline: risk === 'low' ? 'Low timing risk' : 'Medium timing risk',
        reasons:
          risk === 'low'
            ? []
            : [
                found.song_id === mockId(LONG_CONTENT_INDEX)
                  ? LONG_CONTENT_REASON
                  : 'Dense note transitions may need a slower tempo.',
              ],
        recommendations: ['Keep the selected settings.'],
        min_same_key_slack_us: null,
        same_key_repeat_count: 0,
        zero_slack_repeat_count: 0,
      };
      const songDetail: PreparedPlayback['song'] = {
        song_id: found.song_id,
        title: found.title,
        duration_us: found.duration_us ?? 0,
        note_count: found.note_count ?? 0,
        format_label: found.format_label,
        risk: riskSummary,
        recommendation: null,
        sheet_analysis: sheetAnalysis,
      };
      if (sheetAnalysis.readiness === 'unsupported' || sheetAnalysis.readiness === 'unplayable') {
        return {
          prepared_id: null,
          song: songDetail,
          config: request.config,
          admission: 'blocked',
          risk: riskSummary,
          decisions: [],
          plan_fingerprint: null,
          variants: [],
          error_code: 'unsupported_sheet',
          error_message: sheetAnalysis.error_message ?? 'This sheet cannot be prepared.',
        };
      }
      if (
        sheetAnalysis.readiness === 'requires_confirmation' &&
        !sheetAnalysis.confirmation_received
      ) {
        return {
          prepared_id: null,
          song: songDetail,
          config: request.config,
          admission: 'confirmation_required',
          risk: riskSummary,
          decisions: [],
          plan_fingerprint: null,
          variants: [],
          error_code: 'conversion_confirmation_required',
          error_message: 'Explicit conversion loss consent is required before preparation.',
        };
      }
      const proceedNominalTimingStatus =
        risk === 'low' ? (options.readyPlanNominalTimingStatus ?? 'analyzed') : 'analyzed';
      const preparedId = `prepared-${++preparedPlaybackSequence}-${found.song_id}`;
      preparedConfigs.set(preparedId, request.config);
      preparedSongIds.set(preparedId, found.song_id);
      const dryRunConfig = { ...request.config, dry_run: true };
      const hasDryRunVariant = risk !== 'low' && !request.config.dry_run;
      preparedVariantConfigs.set(
        preparedId,
        new Map([
          ['proceed', request.config],
          ...(hasDryRunVariant ? ([['dry_run', dryRunConfig]] as const) : []),
        ]),
      );
      const denseClusterReason = 'Dense note clusters detected.';
      return {
        prepared_id: preparedId,
        song: {
          song_id: found.song_id,
          title: found.title,
          duration_us: found.duration_us ?? 0,
          note_count: found.note_count ?? 0,
          format_label: found.format_label,
          risk: {
            level: risk,
            headline: risk === 'low' ? 'Low timing risk' : 'Medium timing risk',
            reasons:
              risk === 'low'
                ? []
                : [
                    found.song_id === mockId(LONG_CONTENT_INDEX)
                      ? LONG_CONTENT_REASON
                      : denseClusterReason,
                  ],
            recommendations: [],
            min_same_key_slack_us: risk === 'low' ? 500 : 0,
            same_key_repeat_count: 2,
            zero_slack_repeat_count: risk === 'low' ? 0 : 1,
          },
          recommendation: null,
          sheet_analysis: sheetAnalysis,
        },
        config: request.config,
        admission: risk === 'low' ? 'ready' : 'confirmation_required',
        risk: {
          level: risk,
          headline: risk === 'low' ? 'Low timing risk' : 'Medium timing risk',
          reasons:
            risk === 'low'
              ? []
              : [
                  found.song_id === mockId(LONG_CONTENT_INDEX)
                    ? LONG_CONTENT_REASON
                    : denseClusterReason,
                ],
          recommendations: [],
          min_same_key_slack_us: risk === 'low' ? 500 : 0,
          same_key_repeat_count: 2,
          zero_slack_repeat_count: risk === 'low' ? 0 : 1,
        },
        decisions:
          risk === 'low'
            ? []
            : [
                { decision: 'proceed', label: 'Proceed with current settings' },
                ...(hasDryRunVariant
                  ? [{ decision: 'dry_run' as const, label: 'Run a dry-run first' }]
                  : []),
              ],
        plan_fingerprint: 'mock-plan',
        variants:
          risk === 'low'
            ? [
                {
                  decision: 'proceed',
                  config: request.config,
                  plan_fingerprint: 'mock-plan',
                  nominal_timing: mockNominalTiming(proceedNominalTimingStatus, request.config, 0),
                },
              ]
            : [
                {
                  decision: 'proceed',
                  config: request.config,
                  plan_fingerprint: 'mock-plan',
                  nominal_timing: mockNominalTiming('analyzed', request.config, 1),
                },
                ...(hasDryRunVariant
                  ? [
                      {
                        decision: 'dry_run' as const,
                        config: dryRunConfig,
                        plan_fingerprint: 'mock-dry-run-plan',
                        nominal_timing: mockNominalTiming('analyzed', dryRunConfig, 1),
                      },
                    ]
                  : []),
              ],
        error_code: null,
        error_message: null,
      };
    },
    async startPlayback(request) {
      if (activeSession) throw new Error('another playback session is active');
      const baseConfig = preparedConfigs.get(request.preparedId) ?? {
        ...settings.playback_defaults,
        dry_run: false,
      };
      const selectedDecision =
        request.decisions.find((item) => item.accepted)?.decision ?? 'proceed';
      const config =
        preparedVariantConfigs.get(request.preparedId)?.get(selectedDecision) ?? baseConfig;
      const songId = preparedSongIds.get(request.preparedId);
      if (!songId) throw new Error('prepared playback is stale or already consumed');
      const song = allRows().find((item) => item.song_id === songId);
      if (!song) throw new Error('song was not found');
      preparedSongIds.delete(request.preparedId);
      preparedConfigs.delete(request.preparedId);
      preparedVariantConfigs.delete(request.preparedId);
      if (options.startFailure) {
        throw new Error(`${options.startFailure.code}: ${options.startFailure.message}`);
      }
      if (options.neverCreateSession) {
        return new Promise(() => undefined);
      }
      const sessionDurationMs =
        playbackDurationsMs && playbackSessionSequence < playbackDurationsMs.length
          ? (playbackDurationsMs[playbackSessionSequence] ?? defaultPlaybackDurationMs)
          : defaultPlaybackDurationMs;
      playbackSessionSequence += 1;
      const sessionId = playbackSessionSequence.toString(16).padStart(32, '0');
      const handoffControl = options.autoPlayHandoffControl;
      if (handoffControl && playbackSessionSequence === 2) {
        // Hold both the start response and the playing event. Either can advance
        // the real frontend's state once the mock admits the successor.
        await handoffControl.waitForSuccessorStart({ sessionId, title: song.title });
      }
      const session = {
        sessionId,
        preparedId: request.preparedId,
        songId,
        title: song.title,
        config,
        totalUs: options.playbackTotalUs ?? song.duration_us ?? 1_000_000,
        playbackDurationMs: sessionDurationMs,
        startedAt: Date.now(),
        pausedAt: null,
        pausedTotalMs: 0,
        pauseGeneration: 0,
        resumePending: false,
        sequence: 0,
        state: 'starting' as 'starting' | 'playing' | 'paused' | 'stopping',
      };
      const controlPredecessor = handoffControl !== undefined && playbackSessionSequence === 1;
      let finishPredecessor = false;
      if (controlPredecessor) {
        void handoffControl.waitForPredecessorFinish().then(() => {
          finishPredecessor = true;
        });
      }
      activeSession = session;
      emitPlaybackState(session, 'starting');
      stopPlaybackTimer();
      playbackTimer = setInterval(() => {
        if (activeSession !== session) return;
        if (session.state === 'starting' && Date.now() - session.startedAt >= startDelayMs) {
          session.state = 'playing';
          emitPlaybackState(session, 'playing');
        }
        if (
          options.emitSnapshots !== false &&
          (session.state === 'playing' || session.state === 'paused')
        ) {
          emitPlaybackSnapshot(session);
        }
        if (
          session.state === 'playing' &&
          (controlPredecessor
            ? finishPredecessor
            : playbackElapsedMs(session) >= session.playbackDurationMs)
        ) {
          retirePlaybackSession(session, 'finished', 'Playback finished');
          if (controlPredecessor) handoffControl.predecessorFinished(session);
        }
      }, 40);
      if (options.startResponseDelayMs && options.startResponseDelayMs > 0) {
        await new Promise((resolve) => setTimeout(resolve, options.startResponseDelayMs));
      }
      return {
        session_id: session.sessionId,
        prepared_id: request.preparedId,
        song_id: session.songId,
        state: 'starting',
        config,
        plan_fingerprint: request.decisions.some((item) => item.decision === 'use_recommended')
          ? 'mock-recommended-plan'
          : request.decisions.some((item) => item.decision === 'dry_run')
            ? 'mock-dry-run-plan'
            : 'mock-plan',
      };
    },
    async getPlaybackStatus() {
      // Startup restoration must be able to establish an empty-session
      // baseline without consuming failures reserved for active-session
      // recovery after a command or dropped event.
      if (statusQueryFailures > 0 && activeSession) {
        statusQueryFailures -= 1;
        throw new Error('Mock playback status query unavailable.');
      }
      return {
        active: activeSession
          ? {
              session_id: activeSession.sessionId,
              seq: activeSession.sequence,
              prepared_id: activeSession.preparedId,
              song_id: activeSession.songId,
              title: activeSession.title,
              state: activeSession.state,
              control: {
                pause_generation: activeSession.pauseGeneration,
                resume_pending: activeSession.resumePending,
              },
            }
          : null,
        last_terminal: lastTerminal,
      };
    },
    async stopPlayback(request) {
      if (activeSession?.sessionId !== request.sessionId) {
        if (lastTerminal?.session_id === request.sessionId) {
          return {
            accepted: true,
            session_id: request.sessionId,
            state: lastTerminal.state,
            pending_command: null,
            control: { pause_generation: request.pauseGeneration, resume_pending: false },
            reason: null,
          };
        }
        throw new Error('stale session');
      }
      const session = activeSession;
      if (session.state !== 'stopping') {
        session.resumePending = false;
        session.state = 'stopping';
        emitPlaybackState(session, 'stopping');
        setTimeout(() => retirePlaybackSession(session, 'quit', 'Playback stopped'), 0);
      }
      return {
        accepted: true,
        session_id: request.sessionId,
        state: 'stopping',
        pending_command: null,
        control: {
          pause_generation: session.pauseGeneration,
          resume_pending: session.resumePending,
        },
        reason: null,
      };
    },
    async pausePlayback(request) {
      if (activeSession?.sessionId !== request.sessionId) throw new Error('stale session');
      const session = activeSession;
      if (request.pauseGeneration !== session.pauseGeneration) {
        throw new Error('pause generation is stale');
      }
      if (session.state === 'paused') {
        session.pauseGeneration += 1;
        session.resumePending = false;
        emitPlaybackState(session, 'paused');
        return {
          accepted: true,
          session_id: request.sessionId,
          state: 'paused',
          pending_command: null,
          control: {
            pause_generation: session.pauseGeneration,
            resume_pending: session.resumePending,
          },
          reason: 'already_paused',
        };
      }
      if (session.state !== 'playing') throw new Error('pause requires a playing session');
      session.state = 'paused';
      session.pausedAt = Date.now();
      session.pauseGeneration += 1;
      session.resumePending = false;
      emitPlaybackState(session, 'paused');
      return {
        accepted: true,
        session_id: request.sessionId,
        state: 'paused',
        pending_command: null,
        control: {
          pause_generation: session.pauseGeneration,
          resume_pending: session.resumePending,
        },
        reason: null,
      };
    },
    async resumePlayback(request) {
      if (activeSession?.sessionId !== request.sessionId) throw new Error('stale session');
      const session = activeSession;
      if (session.state !== 'paused') throw new Error('resume requires a paused session');
      if (request.pauseGeneration !== session.pauseGeneration) {
        throw new Error('resume pause generation is stale');
      }
      if (session.resumePending) {
        return {
          accepted: true,
          session_id: request.sessionId,
          state: 'paused',
          pending_command: 'resume',
          control: {
            pause_generation: session.pauseGeneration,
            resume_pending: true,
          },
          reason: 'already_pending',
        };
      }
      if (resumePendingAttempts > 0) {
        resumePendingAttempts -= 1;
        session.resumePending = true;
        emitPlaybackState(session, 'paused');
        return {
          accepted: true,
          session_id: request.sessionId,
          state: 'paused',
          pending_command: 'resume',
          control: {
            pause_generation: session.pauseGeneration,
            resume_pending: true,
          },
          reason: null,
        };
      }
      session.pausedTotalMs += Date.now() - (session.pausedAt ?? Date.now());
      session.pausedAt = null;
      session.resumePending = false;
      session.pauseGeneration += 1;
      session.state = 'playing';
      emitPlaybackState(session, 'playing');
      return {
        accepted: true,
        session_id: request.sessionId,
        state: 'playing',
        pending_command: null,
        control: {
          pause_generation: session.pauseGeneration,
          resume_pending: session.resumePending,
        },
        reason: null,
      };
    },
    async skipPlayback(request) {
      if (activeSession?.sessionId !== request.sessionId) throw new Error('stale session');
      const session = activeSession;
      if (session.state !== 'stopping') {
        session.resumePending = false;
        session.state = 'stopping';
        emitPlaybackState(session, 'stopping');
        setTimeout(() => retirePlaybackSession(session, 'skipped', 'Playback skipped'), 0);
      }
      return {
        accepted: true,
        session_id: request.sessionId,
        state: 'stopping',
        pending_command: null,
        control: {
          pause_generation: session.pauseGeneration,
          resume_pending: session.resumePending,
        },
        reason: null,
      };
    },
    async setDiagnosticsEnabled(request: DiagnosticsSetEnabled): Promise<DiagnosticsEnabled> {
      diagnosticsEnabled = request.enabled;
      if (diagnosticsTimer !== null) {
        clearInterval(diagnosticsTimer);
        diagnosticsTimer = null;
      }
      if (diagnosticsEnabled) {
        emitDiagnostics();
        diagnosticsTimer = setInterval(emitDiagnostics, 100);
      }
      return { enabled: diagnosticsEnabled };
    },
    async networkStart(): Promise<NetworkStart> {
      if (networkSessionId) throw new Error('A Network Inspector session is already active.');
      networkGeneration += 1;
      networkPollCount = 0;
      networkPendingActions = [];
      networkSessionId = mockId(1_000 + networkGeneration);
      networkSnapshot = {
        ...emptyNetworkSnapshot(networkSessionId, networkGeneration),
        ...options.networkSnapshotFixture,
        sessionId: networkSessionId,
        generation: networkGeneration,
        sequence: 0,
      };
      return { sessionId: networkSessionId, snapshot: networkSnapshot };
    },
    async networkSnapshot(request: NetworkSnapshotRequest): Promise<NetworkSnapshot> {
      if (!networkSessionId || request.sessionId !== networkSessionId || !networkSnapshot) {
        throw new Error('Network Inspector session is stale or stopped.');
      }
      if (networkSnapshot.terminalReason) {
        if (request.action) throw new Error('Network Inspector session has finished.');
        return networkSnapshot;
      }
      if (request.action) {
        networkSnapshot = acceptMockNetworkAction(
          networkSnapshot,
          request.action,
          networkPendingActions,
        );
      } else {
        networkPollCount += 1;
        const acceptedAction = networkPendingActions.shift();
        if (acceptedAction)
          networkSnapshot = applyMockNetworkAction(networkSnapshot, acceptedAction);
        if (
          options.networkTerminalAfterPolls !== undefined &&
          networkPollCount >= Math.max(1, options.networkTerminalAfterPolls) &&
          !networkSnapshot.terminalReason
        ) {
          const status = options.networkTerminalStatus ?? 'error';
          networkSnapshot = {
            ...networkSnapshot,
            status,
            terminalReason: `Network Inspector mock entered a terminal ${status} state.`,
            sequence: networkSnapshot.sequence + 1,
          };
          networkPendingActions = [];
        }
      }
      return networkSnapshot;
    },
    async networkStop(request: NetworkStopRequest): Promise<NetworkStop> {
      if (!networkSessionId && request.sessionId === networkLastStoppedId) {
        return { sessionId: request.sessionId, stopped: true };
      }
      if (!networkSessionId || request.sessionId !== networkSessionId) {
        throw new Error('Network Inspector session is stale or stopped.');
      }
      const stoppedId = networkSessionId;
      networkLastStoppedId = stoppedId;
      networkSessionId = null;
      networkSnapshot = null;
      networkPendingActions = [];
      return { sessionId: stoppedId, stopped: true };
    },
    async exportSenderTrace(): Promise<string> {
      return JSON.stringify({
        export_schema_version: 2,
        raw_packet_trace_status: 'not_captured',
        session_id: 'a'.repeat(32),
        song_id: 'fixture-song',
        song_title: 'Fixture Song',
        plan_fingerprint: 'b'.repeat(64),
        timing_policy: {
          fps: 60,
          frame_period_us: 16_667,
          hold_frames: 1,
          frame_base_hold_us: 16_667,
          timing_margin_us: 500,
          target_hold_us: 17_167,
        },
        telemetry: {
          schema_version: 19,
          qpc_frequency_hz: 10_000_000,
          records: [],
          attempted: 0,
          accepted: 0,
          dropped: 0,
          observer_queue_dropped: 0,
          truncated: false,
        },
      });
    },
    async subscribeUiEvents(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    async shutdown(_failed = false) {
      if (diagnosticsTimer !== null) clearInterval(diagnosticsTimer);
      stopPlaybackTimer();
      diagnosticsTimer = null;
      activeSession = null;
      listeners.clear();
    },
  };
}
