import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { createTauriBridge } from './bridge/tauriBridge';
import { App } from './app/App';
import { ErrorBoundary } from './app/ErrorBoundary';
import { isTauriRuntime } from './platform/runtime';
import { recordStartupTelemetry } from './bridge/startupTelemetry';
import './styles/globals.css';

recordStartupTelemetry('frontend.entry');
const mockDurations = (
  new URLSearchParams(window.location.search).get('mockPlaybackDurationMs') ?? ''
)
  .split(',')
  .map((value) => Number(value.trim()))
  .filter((value) => Number.isFinite(value) && value > 0)
  .map((value) => Math.min(value, 120_000));
const mockParams = new URLSearchParams(window.location.search);
const mockLibraryState = mockParams.get('mockLibraryState');
const mockCatalogCount = Number(mockParams.get('mockCatalogCount'));
const mockSearchDelay = Number(mockParams.get('mockSearchDelayMs'));
const mockSearchControlled = mockParams.get('mockSearchControlled') === '1';
const mockNavigationFailures = Number(mockParams.get('mockNavigationFailures'));
const diagnosticsStatuses = ['healthy', 'degraded', 'unavailable', 'error'] as const;
const mockDiagnosticsStatus = diagnosticsStatuses.find(
  (status) => status === mockParams.get('mockDiagnosticsStatus'),
);
const mockUpdateState = mockParams.get('mockUpdateState');
const mockStartDelay = Number(mockParams.get('mockStartDelayMs'));
const mockPlaybackTotalUs = Number(mockParams.get('mockPlaybackTotalUs'));
const mockPlaybackStartOffsetUs = Number(mockParams.get('mockPlaybackStartOffsetUs'));
const mockStartResponseDelay = Number(mockParams.get('mockStartResponseDelayMs'));
const mockStatusQueryFailures = Number(mockParams.get('mockStatusQueryFailures'));
const mockResumePendingCount = Number(mockParams.get('mockResumePendingCount'));
const mockStartFailureCode = mockParams.get('mockStartFailure');
const mockStartFailures: Record<string, { code: string; message: string }> = {
  target_not_found: {
    code: 'target_not_found',
    message:
      'Sky window was not found. Open Sky and make sure its window is visible, then try again.',
  },
  target_integrity_mismatch: {
    code: 'target_integrity_mismatch',
    message:
      'Sky is running with different permissions. Restart both applications at the same level.',
  },
  target_focus_failed: {
    code: 'target_focus_failed',
    message:
      'The validated Sky window could not be focused. Bring Sky to the foreground and try again.',
  },
};
function publishMockAutoPlayHandoff(
  phase: 'predecessor-finished' | 'successor-requested',
  { sessionId, title }: { sessionId: string; title: string },
) {
  window.dispatchEvent(
    new CustomEvent('sky-desktop-mock-auto-play', { detail: { phase, sessionId, title } }),
  );
}

function waitForMockAutoPlayRelease(phase: 'finish-predecessor' | 'start-successor') {
  return new Promise<void>((resolve) => {
    const releaseEvent = 'sky-desktop-mock-auto-play-release';
    const release = (event: Event) => {
      const requested = (event as CustomEvent<string>).detail;
      if (requested !== phase && requested !== 'all') return;
      window.removeEventListener(releaseEvent, release);
      resolve();
    };
    window.addEventListener(releaseEvent, release);
  });
}

const createBrowserBridge = async () => {
  const { createMockBridge } = await import('./bridge/mockBridge');
  return createMockBridge({
    ...(mockParams.has('mockCatalogCount') && Number.isSafeInteger(mockCatalogCount)
      ? { catalogCount: mockCatalogCount }
      : {}),
    ...(mockLibraryState === 'empty' ? { catalogRows: [] } : {}),
    ...(mockLibraryState === 'unavailable' || mockParams.get('mockBuiltinAvailable') === '0'
      ? { builtinAvailable: false, builtinSongIds: [], catalogRows: [] }
      : {}),
    ...(Number.isFinite(mockSearchDelay) && mockSearchDelay > 0
      ? { searchDelayMs: Math.min(mockSearchDelay, 5_000) }
      : {}),
    ...(mockSearchControlled
      ? {
          searchControl: {
            started: (requestId: number, request: { query: string }) => {
              window.dispatchEvent(
                new CustomEvent('sky-desktop-mock-search', {
                  detail: { phase: 'started', requestId, query: request.query },
                }),
              );
            },
            waitForResponse: (requestId: number) =>
              new Promise<void>((resolve) => {
                const releaseEvent = 'sky-desktop-mock-search-release';
                const release = (event: Event) => {
                  if ((event as CustomEvent<{ requestId: number }>).detail.requestId !== requestId)
                    return;
                  window.removeEventListener(releaseEvent, release);
                  resolve();
                };
                window.addEventListener(releaseEvent, release);
              }),
            resolved: (requestId: number, request: { query: string }) => {
              window.dispatchEvent(
                new CustomEvent('sky-desktop-mock-search', {
                  detail: { phase: 'resolved', requestId, query: request.query },
                }),
              );
            },
          },
        }
      : {}),
    ...(Number.isFinite(mockNavigationFailures) && mockNavigationFailures > 0
      ? { libraryNavigationFailures: Math.min(mockNavigationFailures, 3) }
      : {}),
    ...(mockDiagnosticsStatus ? { diagnosticsBackendStatus: mockDiagnosticsStatus } : {}),
    ...(mockDurations.length === 1 && mockDurations[0] !== undefined
      ? { playbackDurationMs: mockDurations[0] }
      : mockDurations.length > 1 && mockDurations[0] !== undefined
        ? {
            playbackDurationMs: mockDurations[0],
            playbackDurationsMs: mockDurations,
          }
        : {}),
    ...(Number.isFinite(mockPlaybackTotalUs) && mockPlaybackTotalUs > 0
      ? { playbackTotalUs: Math.min(mockPlaybackTotalUs, 360_000_000_000) }
      : {}),
    ...(Number.isFinite(mockPlaybackStartOffsetUs) && mockPlaybackStartOffsetUs >= 0
      ? { playbackStartOffsetUs: Math.min(mockPlaybackStartOffsetUs, 360_000_000_000) }
      : {}),
    ...(Number.isFinite(mockStartDelay) && mockStartDelay > 0
      ? { startDelayMs: Math.min(mockStartDelay, 15_000) }
      : {}),
    ...(Number.isFinite(mockStartResponseDelay) && mockStartResponseDelay > 0
      ? { startResponseDelayMs: Math.min(mockStartResponseDelay, 60_000) }
      : {}),
    ...(Number.isFinite(mockStatusQueryFailures) && mockStatusQueryFailures > 0
      ? { statusQueryFailures: Math.min(mockStatusQueryFailures, 10) }
      : {}),
    ...(Number.isFinite(mockResumePendingCount) && mockResumePendingCount > 0
      ? { resumePendingCount: Math.min(mockResumePendingCount, 10) }
      : {}),
    ...(mockUpdateState === 'current'
      ? {
          updateSnapshot: {
            state: 'current' as const,
            current_version: '4.0.0-alpha.1-mock',
            available_version: null,
          },
        }
      : {}),
    ...(mockParams.get('mockAutoPlayHandoff') === '1'
      ? {
          autoPlayHandoffControl: {
            waitForPredecessorFinish: () => waitForMockAutoPlayRelease('finish-predecessor'),
            predecessorFinished: (session: { sessionId: string; title: string }) =>
              publishMockAutoPlayHandoff('predecessor-finished', session),
            waitForSuccessorStart: (session: { sessionId: string; title: string }) => {
              const released = waitForMockAutoPlayRelease('start-successor');
              publishMockAutoPlayHandoff('successor-requested', session);
              return released;
            },
          },
        }
      : {}),
    ...(mockParams.get('mockNeverCreateSession') === '1' ? { neverCreateSession: true } : {}),
    ...(mockParams.get('mockDropPlaybackSnapshots') === '1' ? { emitSnapshots: false } : {}),
    ...(mockParams.get('mockDropPlaybackStartConfirmation') === '1'
      ? { dropPlaybackStartConfirmation: true }
      : {}),
    ...(mockStartFailureCode && mockStartFailures[mockStartFailureCode]
      ? { startFailure: mockStartFailures[mockStartFailureCode] }
      : {}),
  });
};
const root = document.getElementById('root');

if (!root) throw new Error('desktop root element is missing');

const bridge = isTauriRuntime() ? Promise.resolve(createTauriBridge()) : createBrowserBridge();
void bridge.then((resolvedBridge) => {
  createRoot(root).render(
    <StrictMode>
      <ErrorBoundary>
        <App bridge={resolvedBridge} />
      </ErrorBoundary>
    </StrictMode>,
  );
});
