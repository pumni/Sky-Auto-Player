import type { DesktopBridge } from '../bridge/DesktopBridge';
import {
  createShuffleTraversal,
  nextPlaybackPosition,
  previousPlaybackPosition,
} from './selectors';
import { sourceKey } from './libraryHelpers';
import type { DesktopStore, PlaybackContext, TransportOperation } from './types';

type DesktopStoreSetter = (partial: Partial<DesktopStore>) => void;

export interface PlaybackTransportActions {
  stopPlayback: DesktopStore['stopPlayback'];
  retryPlaybackStatus: DesktopStore['retryPlaybackStatus'];
  pausePlayback: DesktopStore['pausePlayback'];
  resumePlayback: DesktopStore['resumePlayback'];
  setShuffleEnabled: DesktopStore['setShuffleEnabled'];
  previousPlayback: DesktopStore['previousPlayback'];
  nextPlayback: DesktopStore['nextPlayback'];
}

export interface PlaybackTransportContext {
  bridge: DesktopBridge;
  get: () => DesktopStore;
  set: DesktopStoreSetter;
  beginOperation: (
    operation: Exclude<TransportOperation, null>,
    preemptTransport?: boolean,
  ) => number | null;
  finishOperation: (epoch: number, error?: string | null) => boolean;
  getTransportOperationEpoch: () => number;
  nextReconciliationToken: () => number;
  reconcilePlaybackAfterTimeout: (
    token: number,
    operation: Exclude<TransportOperation, null>,
    epoch: number,
    expectedSessionId: string | null,
    expectedStartRequestId: number | null,
  ) => Promise<void>;
  playbackContextIsCurrent: (context: PlaybackContext) => boolean;
  transitionContextPlayback: (
    context: PlaybackContext,
    targetPosition: number,
    operation: 'advancing' | 'restarting',
    sessionId: string | null,
  ) => Promise<void>;
  nextShuffleTraversalSequence: () => number;
}

export function createPlaybackTransportActions(
  context: PlaybackTransportContext,
): PlaybackTransportActions {
  const {
    bridge,
    get,
    set,
    beginOperation,
    finishOperation,
    getTransportOperationEpoch,
    nextReconciliationToken,
    reconcilePlaybackAfterTimeout,
    playbackContextIsCurrent,
    transitionContextPlayback,
    nextShuffleTraversalSequence,
  } = context;
  let playbackStatusRetryPromise: Promise<void> | null = null;
  let playbackStatusRetryToken = 0;

  return {
    async stopPlayback() {
      const playback = get().playback;
      const sessionId = playback.sessionId;
      const preemptTransport = playback.transportOperation !== null;
      if (
        !sessionId ||
        !['starting', 'playing', 'paused', 'stopping', 'finished', 'failed'].includes(
          playback.state,
        )
      ) {
        return;
      }
      const operationEpoch = beginOperation('stopping', preemptTransport);
      if (operationEpoch === null) return;
      try {
        const acknowledgement = await bridge.stopPlayback({
          sessionId,
          pauseGeneration: playback.control.pause_generation,
        });
        const latest = get().playback;
        if (latest.sessionId === sessionId) {
          set({
            playback: {
              ...latest,
              control:
                acknowledgement.control.pause_generation >= latest.control.pause_generation
                  ? acknowledgement.control
                  : latest.control,
              resumeRequest: acknowledgement.accepted ? null : latest.resumeRequest,
            },
          });
        }
        if (['finished', 'failed'].includes(acknowledgement.state)) {
          const token = nextReconciliationToken();
          await reconcilePlaybackAfterTimeout(
            token,
            'stopping',
            operationEpoch,
            sessionId,
            playback.startRequestId,
          );
        }
      } catch (error) {
        finishOperation(operationEpoch, error instanceof Error ? error.message : String(error));
      }
    },

    retryPlaybackStatus() {
      if (playbackStatusRetryPromise) return playbackStatusRetryPromise;
      const playback = get().playback;
      const token = nextReconciliationToken();
      playbackStatusRetryToken = token;
      const operation = playback.transportOperation ?? 'starting';
      const epoch = getTransportOperationEpoch();
      set({ playback: { ...playback, statusRetryPending: true } });
      const retryPromise = reconcilePlaybackAfterTimeout(
        token,
        operation,
        epoch,
        playback.sessionId,
        playback.startRequestId,
      ).finally(() => {
        if (playbackStatusRetryPromise !== retryPromise || playbackStatusRetryToken !== token)
          return;
        playbackStatusRetryPromise = null;
        const latest = get().playback;
        set({ playback: { ...latest, statusRetryPending: false } });
      });
      playbackStatusRetryPromise = retryPromise;
      return retryPromise;
    },

    async pausePlayback() {
      const playback = get().playback;
      const sessionId = playback.sessionId;
      const cancelResume = playback.state === 'paused' && playback.resumeRequest !== null;
      const canceledResumeGeneration = playback.resumeRequest?.pauseGeneration;
      if (
        !sessionId ||
        !(playback.state === 'playing' || cancelResume) ||
        (playback.transportOperation !== null && !cancelResume)
      )
        return;
      const operationEpoch = beginOperation('pausing', cancelResume);
      if (operationEpoch === null) return;
      try {
        const acknowledgement = await bridge.pausePlayback({
          sessionId,
          pauseGeneration: playback.control.pause_generation,
        });
        const latest = get().playback;
        if (latest.sessionId === sessionId) {
          set({
            playback: {
              ...latest,
              control:
                acknowledgement.control.pause_generation >= latest.control.pause_generation
                  ? acknowledgement.control
                  : latest.control,
              state:
                acknowledgement.accepted &&
                acknowledgement.state === 'paused' &&
                acknowledgement.pending_command === null
                  ? 'paused'
                  : latest.state,
              resumeRequest:
                cancelResume &&
                acknowledgement.accepted &&
                acknowledgement.state === 'paused' &&
                acknowledgement.pending_command === null &&
                canceledResumeGeneration !== undefined &&
                acknowledgement.control.pause_generation > canceledResumeGeneration
                  ? null
                  : latest.resumeRequest,
            },
          });
        }
        if (acknowledgement.state === 'paused' && acknowledgement.pending_command === null)
          finishOperation(operationEpoch);
      } catch (error) {
        finishOperation(operationEpoch, error instanceof Error ? error.message : String(error));
      }
    },

    async resumePlayback() {
      const playback = get().playback;
      const sessionId = playback.sessionId;
      if (
        !sessionId ||
        playback.state !== 'paused' ||
        playback.transportOperation !== null ||
        playback.resumeRequest !== null
      )
        return;
      const operationEpoch = beginOperation('resuming');
      if (operationEpoch === null) return;
      const pauseGeneration = playback.control.pause_generation;
      set({
        playback: {
          ...get().playback,
          resumeRequest: { pauseGeneration, phase: 'submitting' },
        },
      });
      try {
        const acknowledgement = await bridge.resumePlayback({ sessionId, pauseGeneration });
        const latest = get().playback;
        if (
          latest.sessionId !== sessionId ||
          latest.resumeRequest?.pauseGeneration !== pauseGeneration
        ) {
          return;
        }
        const control =
          acknowledgement.control.pause_generation >= latest.control.pause_generation
            ? acknowledgement.control
            : latest.control;
        const resolved =
          acknowledgement.accepted &&
          (acknowledgement.state === 'playing' ||
            acknowledgement.state === 'finished' ||
            acknowledgement.state === 'failed' ||
            acknowledgement.state === 'stopping' ||
            acknowledgement.control.pause_generation > pauseGeneration);
        set({
          playback: {
            ...latest,
            control,
            state: acknowledgement.state === 'playing' ? 'playing' : latest.state,
            resumeRequest: resolved ? null : { pauseGeneration, phase: 'pending' },
            error: null,
          },
        });
        // A Paused acknowledgement alone does not complete Resume. Keep the
        // generation-bound request visible until commit, supersession or cancel.
        finishOperation(operationEpoch);
      } catch (error) {
        const latest = get().playback;
        const ownsRequest = latest.resumeRequest?.pauseGeneration === pauseGeneration;
        if (ownsRequest) {
          set({ playback: { ...latest, resumeRequest: null } });
        }
        finishOperation(operationEpoch, error instanceof Error ? error.message : String(error));
        if (ownsRequest) void get().retryPlaybackStatus();
      }
    },

    setShuffleEnabled(enabled) {
      const playback = get().playback;
      if (
        playback.shuffleEnabled === enabled ||
        playback.transportOperation !== null ||
        playback.prepared?.admission === 'confirmation_required'
      ) {
        return;
      }
      const updateTraversal = (playbackContext: PlaybackContext | null): PlaybackContext | null => {
        if (!playbackContext || !playbackContextIsCurrent(playbackContext)) return playbackContext;
        return {
          ...playbackContext,
          shuffleTraversal: enabled
            ? createShuffleTraversal(
                playbackContext.total,
                playbackContext.currentIndex,
                `${playbackContext.generation}:${sourceKey(playbackContext.source)}:${playbackContext.query}:${playbackContext.currentSongId}:${nextShuffleTraversalSequence()}`,
              )
            : null,
        };
      };
      const playbackContext = updateTraversal(playback.context);
      const preparedContext = updateTraversal(playback.preparedContext);
      set({
        playback: {
          ...playback,
          shuffleEnabled: enabled,
          context: playbackContext,
          preparedContext,
        },
      });
    },

    async previousPlayback() {
      const playback = get().playback;
      const playbackContext = playback.context;
      if (
        !playbackContext ||
        !playbackContextIsCurrent(playbackContext) ||
        playback.prepared?.admission === 'confirmation_required' ||
        playback.transportOperation !== null
      ) {
        return;
      }
      const currentUs =
        playback.snapshot?.session_id === playback.sessionId ? playback.snapshot.current_us : 0;
      const targetPosition = previousPlaybackPosition(playbackContext, currentUs);
      if (targetPosition === null) return;
      await transitionContextPlayback(
        playbackContext,
        targetPosition,
        'restarting',
        playback.sessionId,
      );
    },

    async nextPlayback() {
      const playback = get().playback;
      const playbackContext = playback.context;
      if (
        !playbackContext ||
        !playbackContextIsCurrent(playbackContext) ||
        playback.prepared?.admission === 'confirmation_required' ||
        playback.transportOperation !== null
      ) {
        return;
      }
      const targetPosition = nextPlaybackPosition(playbackContext);
      if (targetPosition === null) return;
      await transitionContextPlayback(
        playbackContext,
        targetPosition,
        'advancing',
        playback.sessionId,
      );
    },
  };
}
