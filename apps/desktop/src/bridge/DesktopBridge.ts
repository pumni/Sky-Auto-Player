import type {
  BootstrapDto,
  AppearanceMode as GeneratedAppearanceMode,
  CatalogDetailRequest,
  CatalogSetLikedDto,
  CatalogSetLikedRequest,
  CatalogRowDto,
  CatalogSearchDto,
  CatalogSearchRequest,
  CatalogViewportDto,
  CatalogViewportRequest,
  LibraryPlaylistSummaryDto,
  LibraryPlaylistImportResultDto,
  LibraryNavigationDto,
  LibrarySource as GeneratedLibrarySource,
  DiagnosticsBackendStatus,
  DiagnosticsEnabledDto,
  DiagnosticsSetEnabledRequest,
  DiagnosticsSnapshotDto,
  NetworkProbeAction as GeneratedNetworkProbeAction,
  NetworkProbeDto as GeneratedNetworkProbeDto,
  NetworkRouteContextDto,
  NetworkSnapshotDto,
  NetworkSnapshotRequest as GeneratedNetworkSnapshotRequest,
  NetworkStartDto,
  NetworkStopDto,
  NetworkStopRequest as GeneratedNetworkStopRequest,
  NativeBuildDto,
  PlaybackConfigDto,
  PlaybackCommandAckDto,
  PlaybackControlProjectionDto as GeneratedPlaybackControlProjectionDto,
  PlaybackDecision,
  PlaybackDecisionAcceptanceDto,
  PlaybackPrepareRequest,
  PlaybackSessionCommandRequest,
  PlaybackSessionDto,
  PlaybackStatusDto,
  PreparedPlaybackDto,
  SheetAnalysisDto,
  SheetConversionModeDto,
  SheetPitchDto,
  PlaybackStartRequest,
  PlaybackDefaultsDto,
  PlaybackOptionSetsDto,
  PlaybackPatch as GeneratedPlaybackPatch,
  PlaybackRecommendationDto,
  RiskSummaryDto,
  SettingsDto,
  SettingsPatch as GeneratedSettingsPatch,
  SongDetailDto,
  UiEvent as GeneratedUiEvent,
  UpdatePreferencesDto,
  UpdateChannel as GeneratedUpdateChannel,
  UpdateState as GeneratedUpdateState,
  UpdateCheckAckDto,
  UpdateCheckDisposition,
  UpdateCheckOrigin,
  UpdateCheckRequest,
  UpdateErrorCode,
  UpdateInstallAckDto,
  UpdateProgressDto,
  UpdateRetryAction,
  UpdateSnapshotPayload,
} from './generated';

export type PaletteId = 'graphite' | 'aurora' | 'minimalist' | 'slate' | 'cyberpunk' | 'classic';
export type AppearanceMode = GeneratedAppearanceMode;
export type RiskLevel = 'low' | 'medium' | 'high' | 'unknown';
export type NativeBuild = NativeBuildDto;
export type PlaybackDefaults = PlaybackDefaultsDto;
export type PlaybackOptionSets = PlaybackOptionSetsDto;
export type UpdatePreferences = Omit<UpdatePreferencesDto, 'channel'> & {
  channel: GeneratedUpdateChannel;
};
export type UpdateChannelId = GeneratedUpdateChannel;
export type UpdateState = GeneratedUpdateState;
export type UpdateStateId = GeneratedUpdateState;
export type UpdateCheck = UpdateCheckAckDto;
export type UpdateCheckAck = UpdateCheckAckDto;
export type {
  NetworkRouteContextDto,
  UpdateCheckDisposition,
  UpdateCheckOrigin,
  UpdateCheckRequest,
  UpdateErrorCode,
  UpdateProgressDto,
  UpdateRetryAction,
  UpdateSnapshotPayload,
};
export type UpdateProgress = UpdateProgressDto;
export type UpdateSnapshot = UpdateSnapshotPayload;
export type UpdateInstallAck = UpdateInstallAckDto;
export type UpdateHandoff = UpdateInstallAckDto;
export type UpdatePatch = Partial<{
  autoCheck: boolean;
  channel: GeneratedUpdateChannel;
  skipVersion: string;
}>;
export type Bootstrap = Omit<
  BootstrapDto,
  | 'settings'
  | 'playback_defaults'
  | 'palette'
  | 'theme'
  | 'telemetry_enabled'
  | 'update_preferences'
> & { settings: Settings };
export type SearchRequest = Omit<CatalogSearchRequest, 'generation'> & {
  generation?: number;
};
export type SearchResult = Omit<CatalogSearchDto, 'items'> & { items: SongRow[] };
export type DetailRequest = Omit<CatalogDetailRequest, 'generation'> & {
  generation?: number;
};
export type SetSongLikedRequest = Omit<CatalogSetLikedRequest, 'generation'> & {
  generation?: number;
};
export type RiskSummary = Omit<RiskSummaryDto, 'level'> & { level: RiskLevel };
export type PlaybackRecommendation = PlaybackRecommendationDto;
export type SongDetail = Omit<SongDetailDto, 'risk'> & { risk: RiskSummary };
export type SheetAnalysis = SheetAnalysisDto;
export type SheetConversionMode = SheetConversionModeDto;
export type SheetPitch = SheetPitchDto;
export type ViewportRequest = CatalogViewportRequest;
export type ViewportResult = Omit<CatalogViewportDto, 'items'> & { items: SongRow[] };
export type LibrarySource = GeneratedLibrarySource;
export type LibraryPlaylistSummary = LibraryPlaylistSummaryDto;
export type LibraryNavigation = LibraryNavigationDto;
export type LibraryPlaylistImportResult = LibraryPlaylistImportResultDto;
export type Settings = Omit<SettingsDto, 'appearance_mode' | 'palette' | 'update_preferences'> & {
  appearance_mode: AppearanceMode;
  palette: PaletteId;
  update_preferences: UpdatePreferences;
};
export type PlaybackPatch = Partial<
  Omit<GeneratedPlaybackPatch, 'holdFrames' | 'timingMarginUs' | 'tempoScale' | 'fps'> & {
    holdFrames: number;
    timingMarginUs: number;
    tempoScale: number;
    fps: number;
  }
>;
export type SettingsPatch = Partial<
  Omit<
    GeneratedSettingsPatch,
    | 'appearanceMode'
    | 'palette'
    | 'telemetryEnabled'
    | 'verboseHud'
    | 'playbackDefaults'
    | 'autoPlay'
    | 'updatePreferences'
  > & {
    appearanceMode: AppearanceMode;
    palette: PaletteId;
    telemetryEnabled: boolean;
    verboseHud: boolean;
    playbackDefaults: PlaybackPatch;
    autoPlay: boolean;
    updatePreferences: UpdatePatch;
  }
>;
export type GeneratedCoreEvent = GeneratedUiEvent;

export type SongRow = Omit<CatalogRowDto, 'risk_level' | 'metadata_state'> & {
  risk_level: RiskLevel;
  metadata_state:
    | 'pending'
    | 'ready'
    | 'error'
    | 'malformed'
    | 'unsupported'
    | 'unplayable'
    | 'requires_confirmation'
    | 'physical_risk';
};

export type UiEvent = GeneratedUiEvent;
export type PlaybackConfig = PlaybackConfigDto;
export type PlaybackControlProjectionDto = GeneratedPlaybackControlProjectionDto;
export type PlaybackCommandAck = PlaybackCommandAckDto;
export type PlaybackPrepare = PlaybackPrepareRequest;
export type PlaybackDecisionAcceptance = PlaybackDecisionAcceptanceDto;
export type PlaybackDecisionId = PlaybackDecision;
export type PreparedPlayback = PreparedPlaybackDto;
export type PlaybackStart = PlaybackStartRequest;
export type PlaybackSession = PlaybackSessionDto;
export type PlaybackSessionCommand = PlaybackSessionCommandRequest;
export type PlaybackStatus = PlaybackStatusDto;
export type DiagnosticsSnapshot = DiagnosticsSnapshotDto;
export type DiagnosticsBackend = DiagnosticsBackendStatus;
export type DiagnosticsEnabled = DiagnosticsEnabledDto;
export type DiagnosticsSetEnabled = DiagnosticsSetEnabledRequest;
export type NetworkSnapshot = NetworkSnapshotDto;
export type NetworkStart = NetworkStartDto;
export type NetworkStop = NetworkStopDto;
export type NetworkProbeAction = GeneratedNetworkProbeAction;
export type NetworkProbeDto = GeneratedNetworkProbeDto;
export type NetworkSnapshotRequest = GeneratedNetworkSnapshotRequest;
export type NetworkStopRequest = GeneratedNetworkStopRequest;
export type Unsubscribe = () => void;

export interface DesktopBridge {
  bootstrap(): Promise<Bootstrap>;
  searchSongs(request: SearchRequest): Promise<SearchResult>;
  getSongDetail(request: DetailRequest): Promise<SongDetail>;
  reloadLibrary(): Promise<{ generation: number; total: number }>;
  setLibraryViewport(request: ViewportRequest): Promise<ViewportResult>;
  setSongLiked(request: SetSongLikedRequest): Promise<CatalogSetLikedDto>;
  listLibraryNavigation(): Promise<LibraryNavigation>;
  createPlaylist(name: string): Promise<LibraryPlaylistSummary>;
  renamePlaylist(playlistId: string, name: string): Promise<LibraryPlaylistSummary>;
  deletePlaylist(playlistId: string): Promise<boolean>;
  addSongsToPlaylist(playlistId: string, songIds: string[]): Promise<LibraryPlaylistSummary>;
  removeSongsFromPlaylist(playlistId: string, songIds: string[]): Promise<LibraryPlaylistSummary>;
  importLocalFilesToPlaylist(playlistId: string): Promise<LibraryPlaylistImportResult>;
  importLocalFolderToPlaylist(playlistId: string): Promise<LibraryPlaylistImportResult>;
  getSettings(): Promise<Settings>;
  patchSettings(patch: SettingsPatch): Promise<Settings>;
  checkForUpdate(request: UpdateCheckRequest): Promise<UpdateCheckAck>;
  getUpdatePreferences(): Promise<UpdatePreferences>;
  patchUpdatePreferences(patch: UpdatePatch): Promise<UpdatePreferences>;
  beginUpdateHandoff(targetVersion: string): Promise<UpdateInstallAck>;
  preparePlayback(request: PlaybackPrepare): Promise<PreparedPlayback>;
  startPlayback(request: PlaybackStart): Promise<PlaybackSession>;
  getPlaybackStatus(): Promise<PlaybackStatus>;
  stopPlayback(request: PlaybackSessionCommand): Promise<PlaybackCommandAckDto>;
  pausePlayback(request: PlaybackSessionCommand): Promise<PlaybackCommandAckDto>;
  resumePlayback(request: PlaybackSessionCommand): Promise<PlaybackCommandAckDto>;
  skipPlayback(request: PlaybackSessionCommand): Promise<PlaybackCommandAckDto>;
  setDiagnosticsEnabled(request: DiagnosticsSetEnabled): Promise<DiagnosticsEnabled>;
  networkStart(): Promise<NetworkStart>;
  networkSnapshot(request: NetworkSnapshotRequest): Promise<NetworkSnapshot>;
  networkStop(request: NetworkStopRequest): Promise<NetworkStop>;
  exportSenderTrace(): Promise<string>;
  subscribeUiEvents(listener: (event: UiEvent) => void): Promise<Unsubscribe>;
  shutdown(failed?: boolean): Promise<void>;
}
