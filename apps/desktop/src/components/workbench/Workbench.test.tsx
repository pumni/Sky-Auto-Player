import { StrictMode } from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  COMPACT_NAVIGATOR_WIDTH,
  DEFAULT_NAVIGATOR_WIDTH,
  LEGACY_WORKBENCH_V1_STORAGE_KEY,
  LEGACY_WORKBENCH_V2_STORAGE_KEY,
  LEGACY_WORKBENCH_V3_STORAGE_KEY,
  LEGACY_WORKBENCH_V4_STORAGE_KEY,
  loadWorkbenchPreferences,
  MIN_NAVIGATOR_WIDTH,
  updateWorkbenchPreferences,
  WORKBENCH_STORAGE_KEY,
} from '../../state/workbenchPreferences';
import { ResizableSeparator } from './ResizableSeparator';
import { useWorkbenchLayout } from './useWorkbenchLayout';
import {
  AUTO_COLLAPSE_NAVIGATOR_MAX_WIDTH,
  getNavigatorWidthMax,
  getUtilityOverlayWidth,
  getUtilityPresentationMode,
  getUtilityWidthMax,
  OUTER_INLINE_PADDING,
  solveWorkbenchGeometry,
  WORKBENCH_GUTTER,
} from './workbenchGeometry';

function LayoutUpdateHarness() {
  const layout = useWorkbenchLayout(1200, true);
  return (
    <>
      <output data-testid="layout-values">
        {layout.expandedNavigatorWidth}:{layout.utilityWidth}
      </output>
      <button
        type="button"
        onClick={() => {
          layout.setNavigatorWidth(300);
          layout.setUtilityWidth(400);
        }}
      >
        Update layout
      </button>
      <button type="button" onClick={() => layout.setUtilityWidth(410, true)}>
        Commit utility width
      </button>
    </>
  );
}

function ResponsiveNavigatorHarness({
  viewportWidth,
  viewportRevision = 0,
}: {
  viewportWidth: number;
  viewportRevision?: number;
}) {
  const layout = useWorkbenchLayout(viewportWidth, false, viewportRevision);
  return (
    <>
      <output data-testid="responsive-navigator">
        {`${layout.navigatorCollapsed}:${layout.navigatorWidth}:${layout.navigatorPreference}:${layout.expandedNavigatorWidth}`}
      </output>
      <button type="button" onClick={() => layout.setNavigatorPreference('expanded')}>
        Expand navigator
      </button>
    </>
  );
}

describe('ResizableSeparator', () => {
  afterEach(() => window.localStorage.clear());

  it('supports keyboard resize, clamping, and reset', () => {
    const onChange = vi.fn();
    const onCommit = vi.fn();
    const { rerender } = render(
      <ResizableSeparator
        label="Resize library navigator"
        value={260}
        min={200}
        max={340}
        defaultValue={DEFAULT_NAVIGATOR_WIDTH}
        onChange={onChange}
        onCommit={onCommit}
      />,
    );
    const separator = screen.getByRole('separator', { name: 'Resize library navigator' });

    fireEvent.keyDown(separator, { key: 'ArrowRight' });
    expect(onChange).toHaveBeenLastCalledWith(268);
    expect(onCommit).toHaveBeenLastCalledWith(268);

    rerender(
      <ResizableSeparator
        label="Resize library navigator"
        value={268}
        min={200}
        max={340}
        defaultValue={DEFAULT_NAVIGATOR_WIDTH}
        onChange={onChange}
        onCommit={onCommit}
      />,
    );
    fireEvent.keyDown(screen.getByRole('separator', { name: 'Resize library navigator' }), {
      key: 'ArrowLeft',
      shiftKey: true,
    });
    expect(onChange).toHaveBeenLastCalledWith(236);
    fireEvent.keyDown(screen.getByRole('separator', { name: 'Resize library navigator' }), {
      key: 'Home',
    });
    expect(onChange).toHaveBeenLastCalledWith(200);
    fireEvent.keyDown(screen.getByRole('separator', { name: 'Resize library navigator' }), {
      key: 'End',
    });
    expect(onChange).toHaveBeenLastCalledWith(340);
    fireEvent.keyDown(screen.getByRole('separator', { name: 'Resize library navigator' }), {
      key: 'Enter',
    });
    expect(onChange).toHaveBeenLastCalledWith(DEFAULT_NAVIGATOR_WIDTH);
  });

  it('reverses pointer semantics for a pane owned after the separator', () => {
    const onChange = vi.fn();
    const onCommit = vi.fn();
    const { rerender } = render(
      <ResizableSeparator
        label="Resize utility pane"
        value={360}
        min={280}
        max={440}
        defaultValue={320}
        direction={-1}
        onChange={onChange}
        onCommit={onCommit}
      />,
    );
    const separator = screen.getByRole('separator', { name: 'Resize utility pane' });

    fireEvent.keyDown(separator, { key: 'ArrowRight' });
    expect(onChange).toHaveBeenLastCalledWith(352);
    rerender(
      <ResizableSeparator
        label="Resize utility pane"
        value={352}
        min={280}
        max={440}
        defaultValue={320}
        direction={-1}
        onChange={onChange}
        onCommit={onCommit}
      />,
    );
    fireEvent.keyDown(separator, { key: 'ArrowLeft', shiftKey: true });
    expect(onChange).toHaveBeenLastCalledWith(384);
    expect(onCommit).toHaveBeenLastCalledWith(384);
  });
});

describe('workbench layout persistence', () => {
  afterEach(() => {
    vi.restoreAllMocks();
    window.localStorage.clear();
  });

  it('loads valid v5 values and clamps widths to current bounds', () => {
    window.localStorage.setItem(
      WORKBENCH_STORAGE_KEY,
      JSON.stringify({
        version: 5,
        navigatorPreference: 'collapsed',
        expandedNavigatorWidth: 640,
        utilityWidth: 490,
        utilityOpen: true,
      }),
    );
    expect(loadWorkbenchPreferences()).toEqual({
      version: 5,
      navigatorPreference: 'collapsed',
      expandedNavigatorWidth: 340,
      utilityPreference: 'expanded',
      utilityWidth: 440,
      utilityOpen: true,
    });
  });

  it('soft-migrates valid v4 geometry and defaults utility open to false', () => {
    window.localStorage.setItem(
      LEGACY_WORKBENCH_V4_STORAGE_KEY,
      JSON.stringify({
        version: 4,
        navigatorPreference: 'expanded',
        expandedNavigatorWidth: 640,
        utilityWidth: 340,
      }),
    );
    expect(loadWorkbenchPreferences()).toEqual({
      version: 5,
      navigatorPreference: 'expanded',
      expandedNavigatorWidth: 340,
      utilityPreference: 'expanded',
      utilityWidth: 340,
      utilityOpen: false,
    });
  });

  it('soft-migrates valid v3 geometry and defaults utility open to false', () => {
    window.localStorage.setItem(
      LEGACY_WORKBENCH_V3_STORAGE_KEY,
      JSON.stringify({
        version: 3,
        navigatorPreference: 'expanded',
        expandedNavigatorWidth: 360,
        utilityWidth: 340,
      }),
    );
    expect(loadWorkbenchPreferences()).toEqual({
      version: 5,
      navigatorPreference: 'expanded',
      expandedNavigatorWidth: 340,
      utilityPreference: 'expanded',
      utilityWidth: 340,
      utilityOpen: false,
    });
  });

  it('soft-migrates valid v2 geometry and defaults utility open to false', () => {
    window.localStorage.setItem(
      LEGACY_WORKBENCH_V2_STORAGE_KEY,
      JSON.stringify({ version: 2, navigatorWidth: 280, utilityWidth: 490 }),
    );
    expect(loadWorkbenchPreferences()).toEqual({
      version: 5,
      navigatorPreference: 'expanded',
      expandedNavigatorWidth: 280,
      utilityPreference: 'expanded',
      utilityWidth: 440,
      utilityOpen: false,
    });
  });

  it('soft-migrates v1 geometry and ignores historical utility open state', () => {
    window.localStorage.setItem(
      LEGACY_WORKBENCH_V1_STORAGE_KEY,
      JSON.stringify({ version: 1, libraryWidth: 280, utilityWidth: 490, utilityOpen: true }),
    );
    expect(loadWorkbenchPreferences()).toEqual({
      version: 5,
      navigatorPreference: 'expanded',
      expandedNavigatorWidth: 280,
      utilityPreference: 'expanded',
      utilityWidth: 440,
      utilityOpen: false,
    });
  });

  it('falls back to defaults for malformed or wrong-version values', () => {
    window.localStorage.setItem(WORKBENCH_STORAGE_KEY, '{not json');
    expect(loadWorkbenchPreferences().expandedNavigatorWidth).toBe(DEFAULT_NAVIGATOR_WIDTH);
    window.localStorage.clear();
    window.localStorage.setItem(WORKBENCH_STORAGE_KEY, JSON.stringify({ version: 3 }));
    expect(loadWorkbenchPreferences().expandedNavigatorWidth).toBe(DEFAULT_NAVIGATOR_WIDTH);
    expect(loadWorkbenchPreferences().utilityPreference).toBe('expanded');
    expect(loadWorkbenchPreferences().utilityWidth).toBe(320);
    expect(loadWorkbenchPreferences().utilityOpen).toBe(false);
  });

  it('preserves an already persisted utility-open preference during a width update', () => {
    window.localStorage.setItem(
      WORKBENCH_STORAGE_KEY,
      JSON.stringify({
        version: 5,
        navigatorPreference: 'expanded',
        expandedNavigatorWidth: 300,
        utilityWidth: 320,
        utilityOpen: true,
      }),
    );

    expect(updateWorkbenchPreferences({ utilityWidth: 400 })).toEqual({
      version: 5,
      navigatorPreference: 'expanded',
      expandedNavigatorWidth: 300,
      utilityPreference: 'expanded',
      utilityWidth: 400,
      utilityOpen: true,
    });
  });

  it('preserves persisted geometry during a utility-open update', () => {
    window.localStorage.setItem(
      WORKBENCH_STORAGE_KEY,
      JSON.stringify({
        version: 5,
        navigatorPreference: 'collapsed',
        expandedNavigatorWidth: 310,
        utilityPreference: 'collapsed',
        utilityWidth: 390,
        utilityOpen: false,
      }),
    );

    expect(updateWorkbenchPreferences({ utilityOpen: true })).toEqual({
      version: 5,
      navigatorPreference: 'collapsed',
      expandedNavigatorWidth: 310,
      utilityPreference: 'collapsed',
      utilityWidth: 390,
      utilityOpen: true,
    });
  });

  it('accounts for padding, separators, and the minimum track browser width', () => {
    expect(getNavigatorWidthMax(900)).toBe(340);
    expect(getNavigatorWidthMax(1200, 340)).toBe(340);
    expect(getNavigatorWidthMax(920, 320)).toBe(MIN_NAVIGATOR_WIDTH);
    expect(getUtilityWidthMax(920)).toBe(436);
    const minimum = solveWorkbenchGeometry({
      viewportWidth: 800,
      navigatorWidth: COMPACT_NAVIGATOR_WIDTH,
      utilityWidth: getUtilityWidthMax(800),
    });
    expect(minimum.trackBrowserWidth).toBe(420);
    expect(minimum.fits).toBe(true);
    expect(COMPACT_NAVIGATOR_WIDTH).toBe(48);
    expect(getNavigatorWidthMax(920)).toBeGreaterThanOrEqual(MIN_NAVIGATOR_WIDTH);
  });

  it('uses the shared compact rail width in inspector limits', () => {
    expect(getUtilityWidthMax(800)).toBe(316);
    const geometry = solveWorkbenchGeometry({
      viewportWidth: 800,
      navigatorWidth: COMPACT_NAVIGATOR_WIDTH,
      utilityWidth: getUtilityWidthMax(800),
    });
    expect(geometry).toMatchObject({ navigatorWidth: 48, trackBrowserWidth: 420, fits: true });
  });

  it('automatically collapses at 640 without persisting or changing the saved preference', () => {
    window.localStorage.setItem(
      WORKBENCH_STORAGE_KEY,
      JSON.stringify({
        version: 5,
        navigatorPreference: 'expanded',
        expandedNavigatorWidth: 286,
        utilityWidth: 320,
        utilityOpen: false,
      }),
    );
    const write = vi.spyOn(Storage.prototype, 'setItem');
    const { rerender } = render(<ResponsiveNavigatorHarness viewportWidth={640} />);

    expect(screen.getByTestId('responsive-navigator')).toHaveTextContent('true:48:expanded:286');
    expect(write).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: 'Expand navigator' }));
    expect(screen.getByTestId('responsive-navigator')).toHaveTextContent('false:208:expanded:286');
    expect(write).not.toHaveBeenCalled();

    rerender(<ResponsiveNavigatorHarness viewportWidth={800} viewportRevision={1} />);
    expect(screen.getByTestId('responsive-navigator')).toHaveTextContent('false:286:expanded:286');
    expect(write).not.toHaveBeenCalled();

    rerender(<ResponsiveNavigatorHarness viewportWidth={640} viewportRevision={2} />);
    expect(screen.getByTestId('responsive-navigator')).toHaveTextContent('true:48:expanded:286');
    expect(write).not.toHaveBeenCalled();
    expect(loadWorkbenchPreferences().navigatorPreference).toBe('expanded');
    expect(AUTO_COLLAPSE_NAVIGATOR_MAX_WIDTH).toBe(640);
  });

  it('uses one shared spacing and geometry calculation', () => {
    expect(WORKBENCH_GUTTER).toBe(4);
    expect(OUTER_INLINE_PADDING).toBe(8);

    const geometry = solveWorkbenchGeometry({
      viewportWidth: 1366,
      navigatorWidth: 240,
      utilityWidth: 320,
    });
    expect(geometry).toMatchObject({
      outerInlinePadding: 8,
      gutter: 4,
      separatorSpace: 8,
      navigatorWidth: 240,
      trackBrowserWidth: 790,
      utilityWidth: 320,
      fits: true,
    });

    expect(getUtilityWidthMax(764)).toBe(280);
    expect(getUtilityWidthMax(763)).toBe(279);
    expect(getUtilityPresentationMode(764, true)).toBe('docked');
    expect(getUtilityPresentationMode(763, true)).toBe('overlay');
  });

  it('chooses docked presentation only when the minimum inspector width fits', () => {
    for (const viewportWidth of [1920, 1366, 1024, 900, 800, 788, 787, 780, 764]) {
      expect(getUtilityPresentationMode(viewportWidth, true)).toBe('docked');
    }
    for (const viewportWidth of [763, 640]) {
      expect(getUtilityPresentationMode(viewportWidth, true)).toBe('overlay');
    }
    expect(getUtilityPresentationMode(640, false)).toBe('closed');
    expect(getUtilityWidthMax(788)).toBe(304);
    expect(getUtilityWidthMax(787)).toBe(303);
  });

  it('computes a compact overlay width independently from docked width preferences', () => {
    expect(getUtilityOverlayWidth(640)).toBe(288);
    expect(getUtilityOverlayWidth(780)).toBe(351);
    expect(getUtilityOverlayWidth(400)).toBe(288);
    expect(getUtilityOverlayWidth(800)).toBe(352);
    expect(getUtilityOverlayWidth(250)).toBe(242);
  });

  it('combines rapid functional updates while persisting only explicit commits', () => {
    const setItem = vi.spyOn(Storage.prototype, 'setItem');
    render(
      <StrictMode>
        <LayoutUpdateHarness />
      </StrictMode>,
    );

    fireEvent.click(screen.getByRole('button', { name: 'Update layout' }));

    expect(screen.getByTestId('layout-values')).toHaveTextContent('300:400');
    expect(setItem).not.toHaveBeenCalled();
    expect(window.localStorage.getItem(WORKBENCH_STORAGE_KEY)).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Commit utility width' }));

    expect(JSON.parse(window.localStorage.getItem(WORKBENCH_STORAGE_KEY)!)).toMatchObject({
      expandedNavigatorWidth: 300,
      utilityWidth: 410,
    });
    expect(setItem).toHaveBeenCalledTimes(1);
  });
});
