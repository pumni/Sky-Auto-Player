import { Channel, invoke } from '@tauri-apps/api/core';
import {
  COMMANDS,
  UI_EVENTS_COMMAND,
  type CommandRequestMap,
  type CommandResponseMap,
  type DesktopCommandName,
} from './generated/commands';
import type {
  DesktopBridge,
  DetailRequest,
  SearchRequest,
  SettingsPatch,
  PlaybackPrepare,
  PlaybackStart,
  PlaybackSessionCommand,
  DiagnosticsSetEnabled,
  UiEvent,
  Unsubscribe,
  ViewportRequest,
  UpdateCheckRequest,
  UpdatePatch,
  NetworkSnapshot,
  NetworkSnapshotRequest,
} from './DesktopBridge';

type UiChannelEvent = UiEvent;

function normalizeEvent(event: UiChannelEvent): UiEvent {
  return event;
}

export function encodeCommandArgs(request?: unknown): Record<string, unknown> | undefined {
  return request === undefined ? undefined : { params: request };
}

function call<K extends DesktopCommandName>(
  command: K,
  request?: CommandRequestMap[K],
): Promise<CommandResponseMap[K]> {
  return invoke<CommandResponseMap[K]>(command, encodeCommandArgs(request));
}

export function createTauriBridge(): DesktopBridge {
  return {
    bootstrap: () => call(COMMANDS.bootstrap),
    searchSongs: (request: SearchRequest) => call(COMMANDS.searchSongs, request),
    getSongDetail: (request: DetailRequest) => call(COMMANDS.getSongDetail, request),
    reloadLibrary: () => call(COMMANDS.reloadLibrary),
    setLibraryViewport: (request: ViewportRequest) => call(COMMANDS.setLibraryViewport, request),
    setSongLiked: (request) => call(COMMANDS.setSongLiked, request),
    listLibraryNavigation: () => call(COMMANDS.libraryListPlaylists),
    createPlaylist: (name) => call(COMMANDS.libraryCreatePlaylist, { name }),
    renamePlaylist: (playlistId, name) =>
      call(COMMANDS.libraryRenamePlaylist, { playlistId, name }),
    deletePlaylist: (playlistId) => call(COMMANDS.libraryDeletePlaylist, { playlistId }),
    addSongsToPlaylist: (playlistId, songIds) =>
      call(COMMANDS.libraryAddSongs, { playlistId, songIds }),
    removeSongsFromPlaylist: (playlistId, songIds) =>
      call(COMMANDS.libraryRemoveSongs, { playlistId, songIds }),
    importLocalFilesToPlaylist: (playlistId) =>
      call(COMMANDS.libraryImportLocalFilesToPlaylist, { playlistId }),
    importLocalFolderToPlaylist: (playlistId) =>
      call(COMMANDS.libraryImportLocalFolderToPlaylist, { playlistId }),
    getSettings: () => call(COMMANDS.getSettings),
    patchSettings: (patch: SettingsPatch) => call(COMMANDS.patchSettings, patch),
    checkForUpdate: (request: UpdateCheckRequest) => call(COMMANDS.checkForUpdate, request),
    getUpdatePreferences: () => call(COMMANDS.getUpdatePreferences),
    patchUpdatePreferences: (patch: UpdatePatch) => call(COMMANDS.patchUpdatePreferences, patch),
    beginUpdateHandoff: (targetVersion: string) =>
      call(COMMANDS.beginUpdateHandoff, { targetVersion }),
    preparePlayback: (request: PlaybackPrepare) => call(COMMANDS.preparePlayback, request),
    startPlayback: (request: PlaybackStart) => call(COMMANDS.startPlayback, request),
    getPlaybackStatus: () => call(COMMANDS.getPlaybackStatus),
    stopPlayback: (request: PlaybackSessionCommand) => call(COMMANDS.stopPlayback, request),
    pausePlayback: (request: PlaybackSessionCommand) => call(COMMANDS.pausePlayback, request),
    resumePlayback: (request: PlaybackSessionCommand) => call(COMMANDS.resumePlayback, request),
    skipPlayback: (request: PlaybackSessionCommand) => call(COMMANDS.skipPlayback, request),
    setDiagnosticsEnabled: (request: DiagnosticsSetEnabled) =>
      call(COMMANDS.setDiagnosticsEnabled, request),
    networkStart: () => call(COMMANDS.networkStart),
    networkSnapshot: (request: NetworkSnapshotRequest): Promise<NetworkSnapshot> =>
      call(COMMANDS.networkSnapshot, request),
    networkStop: (request) => call(COMMANDS.networkStop, request),
    exportSenderTrace: () => call(COMMANDS.exportSenderTrace),
    subscribeUiEvents: async (listener): Promise<Unsubscribe> => {
      const channel = new Channel<UiChannelEvent>();
      channel.onmessage = (event) => listener(normalizeEvent(event));
      await invoke(UI_EVENTS_COMMAND, { channel });
      return () => {
        channel.onmessage = () => undefined;
      };
    },
    shutdown: async (failed = false) => {
      if (failed) {
        await call(COMMANDS.shutdown, { failed: true });
        return;
      }
      await call(COMMANDS.shutdown);
    },
  };
}
