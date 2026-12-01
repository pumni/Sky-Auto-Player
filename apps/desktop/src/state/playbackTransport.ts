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
  operationIsCurrent: (epoch: number) => boolean;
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
    operationIsCurrent,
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
        if (
          latest.sessionId !== sessionId ||
          acknowledgement.session_id !== sessionId ||
          !operationIsCurrent(operationEpoch) ||
          acknowledgement.control.pause_generation < latest.control.pause_generation
        )
          return;
        set({
          playback: {
            ...latest,
            control: acknowledgement.control,
            resumeRequest: acknowledgement.accepted ? null : latest.resumeRequest,
          },
        });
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
        if (get().playback.sessionId === sessionId && operationIsCurrent(operationEpoch)) {
          finishOperation(operationEpoch, error instanceof Error ? error.message : String(error));
        }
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
      const pausedArmedPreroll =
        playback.state === 'starting' &&
        playback.snapshot?.session_id === sessionId &&
        (playback.snapshot?.pre_roll_remaining_us ?? 0) > 0;
      if (
        !sessionId ||
        !(playback.state === 'playing' || pausedArmedPreroll || cancelResume) ||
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
        if (
          latest.sessionId !== sessionId ||
          acknowledgement.session_id !== sessionId ||
          !operationIsCurrent(operationEpoch) ||
          acknowledgement.control.pause_generation < latest.control.pause_generation
        )
          return;
        set({
          playback: {
            ...latest,
            control: acknowledgement.control,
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
        if (acknowledgement.state === 'paused' && acknowledgement.pending_command === null)
          finishOperation(operationEpoch);
      } catch (error) {
        if (get().playback.sessionId === sessionId && operationIsCurrent(operationEpoch)) {
          finishOperation(operationEpoch, error instanceof Error ? error.message : String(error));
          void get().retryPlaybackStatus();
        }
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
      const resumeRequest = { pauseGeneration, operationEpoch, phase: 'submitting' as const };
      set({
        playback: {
          ...get().playback,
          resumeRequest,
        },
      });
      try {
        const acknowledgement = await bridge.resumePlayback({ sessionId, pauseGeneration });
        const latest = get().playback;
        if (
          latest.sessionId !== sessionId ||
          acknowledgement.session_id !== sessionId ||
          latest.resumeRequest?.pauseGeneration !== pauseGeneration ||
          latest.resumeRequest.operationEpoch !== operationEpoch ||
          acknowledgement.control.pause_generation < latest.control.pause_generation
        ) {
          return;
        }
        const terminal = ['finished', 'failed', 'stopping'].includes(acknowledgement.state);
        const committed =
          acknowledgement.control.pause_generation > pauseGeneration &&
          !acknowledgement.control.resume_pending;
        const resolved = acknowledgement.accepted && (terminal || committed);
        set({
          playback: {
            ...latest,
            control: acknowledgement.control,
            state: resolved ? acknowledgement.state : latest.state,
            resumeRequest: resolved ? null : { ...resumeRequest, phase: 'pending' },
            error: null,
          },
        });
        // A Paused acknowledgement alone does not complete Resume. Keep the
        // generation-bound request visible until commit, supersession or cancel.
        finishOperation(operationEpoch);
        if (!resolved) void get().retryPlaybackStatus();
      } catch {
        const latest = get().playback;
        const ownsRequest =
          latest.sessionId === sessionId &&
          latest.resumeRequest?.pauseGeneration === pauseGeneration &&
          latest.resumeRequest.operationEpoch === operationEpoch;
        if (ownsRequest) {
          set({
            playback: {
              ...latest,
              resumeRequest: { ...latest.resumeRequest!, phase: 'pending' },
            },
          });
          finishOperation(operationEpoch);
          void get().retryPlaybackStatus();
        }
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
