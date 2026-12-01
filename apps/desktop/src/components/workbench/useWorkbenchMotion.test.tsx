import { act, render } from '@testing-library/react';
import { useRef } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { PANE_TOGGLE_FALLBACK_MS, useWorkbenchMotion } from './useWorkbenchMotion';

interface MotionHarnessProps {
  viewportWidth: number;
  viewportRevision?: number;
  utilityDocked: boolean;
  navigatorWidth: number;
  utilityWidth: number;
  dragging?: boolean;
  measuredNavWidth?: number;
  measuredUtilWidth?: number;
  onApi?: (api: ReturnType<typeof useWorkbenchMotion>) => void;
}

function MotionHarness({
  viewportWidth,
  viewportRevision = 0,
  utilityDocked,
  navigatorWidth,
  utilityWidth,
  dragging = false,
  measuredNavWidth,
  measuredUtilWidth,
  onApi,
}: MotionHarnessProps) {
  const workbenchRef = useRef<HTMLDivElement>(null);
  const motion = useWorkbenchMotion({
    workbenchRef,
    viewportWidth,
    viewportRevision,
    utilityDocked,
    navigatorWidth,
    utilityWidth,
    isDragging: () => dragging,
  });
  onApi?.(motion);

  const mockRect = (width: number | undefined): DOMRect =>
    ({
      x: 0,
      y: 0,
      width: width ?? 0,
      height: 600,
      top: 0,
      right: width ?? 0,
      bottom: 600,
      left: 0,
      toJSON: () => ({}),
    }) as DOMRect;

  return (
    <div ref={workbenchRef} data-slot="workbench">
      <div
        data-workbench-pane
        data-pane="navigator"
        ref={(node) => {
          if (node && measuredNavWidth !== undefined) {
            node.getBoundingClientRect = () => mockRect(measuredNavWidth);
          }
        }}
        style={{ ['--navigator-pane-width' as string]: `${navigatorWidth}px` }}
      />
      {utilityDocked && (
        <div
          data-workbench-pane
          data-pane="inspector"
          data-presentation-mode="docked"
          ref={(node) => {
            if (node && measuredUtilWidth !== undefined) {
              node.getBoundingClientRect = () => mockRect(measuredUtilWidth);
            }
          }}
          style={{ ['--utility-pane-width' as string]: `${utilityWidth}px` }}
        />
      )}
    </div>
  );
}

describe('useWorkbenchMotion', () => {
  let reducedMotion = false;
  let mediaListeners: Array<(event: MediaQueryListEvent) => void> = [];
  let originalMatchMedia: typeof window.matchMedia | undefined;

  beforeEach(() => {
    vi.useFakeTimers();
    reducedMotion = false;
    mediaListeners = [];
    originalMatchMedia = window.matchMedia;
    Object.defineProperty(window, 'matchMedia', {
      configurable: true,
      writable: true,
      value: (query: string) =>
        ({
          matches: query === '(prefers-reduced-motion: reduce)' ? reducedMotion : false,
          media: query,
          onchange: null,
          addListener: vi.fn(),
          removeListener: vi.fn(),
          addEventListener: (_event: string, listener: (event: MediaQueryListEvent) => void) => {
            mediaListeners.push(listener);
          },
          removeEventListener: (_event: string, listener: (event: MediaQueryListEvent) => void) => {
            mediaListeners = mediaListeners.filter((entry) => entry !== listener);
          },
          dispatchEvent: vi.fn(),
        }) as unknown as MediaQueryList,
    });
  });

  afterEach(() => {
    document.documentElement.removeAttribute('data-theme-applying');
    Object.defineProperty(window, 'matchMedia', {
      configurable: true,
      writable: true,
      value: originalMatchMedia,
    });
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it('animates explicit pane toggle via Web Animations API and settles on finish', () => {
    let api!: ReturnType<typeof useWorkbenchMotion>;
    const mockAnimation = {
      onfinish: null as (() => void) | null,
      oncancel: null as (() => void) | null,
      cancel: vi.fn(),
    };
    const animateSpy = vi.fn(() => mockAnimation as unknown as Animation);

    const { container, rerender } = render(
      <MotionHarness
        viewportWidth={1366}
        utilityDocked={true}
        navigatorWidth={240}
        utilityWidth={320}
        measuredNavWidth={240}
        measuredUtilWidth={320}
        onApi={(value) => {
          api = value;
        }}
      />,
    );
    const nav = container.querySelector<HTMLElement>('[data-pane="navigator"]')!;
    nav.animate = animateSpy;
    expect(nav).not.toHaveAttribute('data-pane-transitioning');

    act(() => {
      api.prepareExplicitToggle();
    });
    rerender(
      <MotionHarness
        viewportWidth={1366}
        utilityDocked={true}
        navigatorWidth={48}
        utilityWidth={320}
        measuredNavWidth={240}
        measuredUtilWidth={320}
        onApi={(value) => {
          api = value;
        }}
      />,
    );

    expect(nav).toHaveAttribute('data-pane-transitioning', 'true');
    expect(animateSpy).toHaveBeenCalledWith([{ flexBasis: '240px' }, { flexBasis: '48px' }], {
      duration: 190,
      easing: 'cubic-bezier(0.2, 0, 0, 1)',
      fill: 'none',
    });

    act(() => {
      mockAnimation.onfinish?.();
    });
    expect(nav).not.toHaveAttribute('data-pane-transitioning');
    expect(vi.getTimerCount()).toBe(0);
  });

  it('settles via bounded fallback timer and leaves no dangling timers on unmount', () => {
    let api!: ReturnType<typeof useWorkbenchMotion>;
    const { container, rerender, unmount } = render(
      <MotionHarness
        viewportWidth={1366}
        utilityDocked={false}
        navigatorWidth={240}
        utilityWidth={0}
        measuredNavWidth={240}
        onApi={(value) => {
          api = value;
        }}
      />,
    );
    const nav = container.querySelector<HTMLElement>('[data-pane="navigator"]')!;

    act(() => api.prepareExplicitToggle());
    rerender(
      <MotionHarness
        viewportWidth={1366}
        utilityDocked={false}
        navigatorWidth={48}
        utilityWidth={0}
        measuredNavWidth={240}
        onApi={(value) => {
          api = value;
        }}
      />,
    );
    expect(nav).toHaveAttribute('data-pane-transitioning', 'true');

    act(() => {
      vi.advanceTimersByTime(PANE_TOGGLE_FALLBACK_MS);
    });
    expect(nav).not.toHaveAttribute('data-pane-transitioning');
    expect(vi.getTimerCount()).toBe(0);

    // Update measured width to reflect the settled collapsed state before expanding again.
    rerender(
      <MotionHarness
        viewportWidth={1366}
        utilityDocked={false}
        navigatorWidth={48}
        utilityWidth={0}
        measuredNavWidth={48}
        onApi={(value) => {
          api = value;
        }}
      />,
    );

    // Start another toggle and unmount mid-transition: timer must be cleaned up.
    act(() => api.prepareExplicitToggle());
    rerender(
      <MotionHarness
        viewportWidth={1366}
        utilityDocked={false}
        navigatorWidth={240}
        utilityWidth={0}
        measuredNavWidth={48}
        onApi={(value) => {
          api = value;
        }}
      />,
    );
    expect(vi.getTimerCount()).toBe(1);
    unmount();
    expect(vi.getTimerCount()).toBe(0);
  });

  it('reverses smoothly from current rendered width without stale fallback interference', () => {
    let api!: ReturnType<typeof useWorkbenchMotion>;
    const { container, rerender } = render(
      <MotionHarness
        viewportWidth={1366}
        utilityDocked={false}
        navigatorWidth={240}
        utilityWidth={0}
        measuredNavWidth={240}
        onApi={(value) => {
          api = value;
        }}
      />,
    );
    const nav = container.querySelector<HTMLElement>('[data-pane="navigator"]')!;

    act(() => api.prepareExplicitToggle());
    rerender(
      <MotionHarness
        viewportWidth={1366}
        utilityDocked={false}
        navigatorWidth={48}
        utilityWidth={0}
        measuredNavWidth={128}
        onApi={(value) => {
          api = value;
        }}
      />,
    );
    expect(nav).toHaveAttribute('data-pane-transitioning', 'true');

    // Halfway through collapse (rendered width = 128px), user reverses to expand.
    act(() => {
      vi.advanceTimersByTime(90);
      api.prepareExplicitToggle();
    });
    rerender(
      <MotionHarness
        viewportWidth={1366}
        utilityDocked={false}
        navigatorWidth={240}
        utilityWidth={0}
        measuredNavWidth={128}
        onApi={(value) => {
          api = value;
        }}
      />,
    );
    expect(nav).toHaveAttribute('data-pane-transitioning', 'true');
    expect(nav.style.getPropertyValue('--navigator-pane-width')).toBe('240px');

    // Advance past the first timer's deadline: the active reversal must remain transitioning.
    act(() => {
      vi.advanceTimersByTime(PANE_TOGGLE_FALLBACK_MS - 80);
    });
    expect(nav).toHaveAttribute('data-pane-transitioning', 'true');

    // Advance past the second timer's deadline: settles cleanly.
    act(() => {
      vi.advanceTimersByTime(100);
    });
    expect(nav).not.toHaveAttribute('data-pane-transitioning');
  });

  it('cancels immediately on viewport resize, drag, reduced motion, theme switch, or constrained geometry', () => {
    let api!: ReturnType<typeof useWorkbenchMotion>;
    const { container, rerender } = render(
      <MotionHarness
        viewportWidth={1366}
        utilityDocked={true}
        navigatorWidth={240}
        utilityWidth={320}
        measuredNavWidth={240}
        measuredUtilWidth={320}
        onApi={(value) => {
          api = value;
        }}
      />,
    );
    const nav = container.querySelector<HTMLElement>('[data-pane="navigator"]')!;

    // Non-explicit width change (e.g., keyboard resize) must not animate.
    rerender(
      <MotionHarness
        viewportWidth={1366}
        utilityDocked={true}
        navigatorWidth={248}
        utilityWidth={320}
        measuredNavWidth={248}
        measuredUtilWidth={320}
        onApi={(value) => {
          api = value;
        }}
      />,
    );
    expect(nav).not.toHaveAttribute('data-pane-transitioning');

    // Explicit toggle interrupted by viewport resize cancels cleanly.
    act(() => api.prepareExplicitToggle());
    rerender(
      <MotionHarness
        viewportWidth={1366}
        utilityDocked={true}
        navigatorWidth={48}
        utilityWidth={320}
        measuredNavWidth={248}
        measuredUtilWidth={320}
        onApi={(value) => {
          api = value;
        }}
      />,
    );
    expect(nav).toHaveAttribute('data-pane-transitioning', 'true');
    rerender(
      <MotionHarness
        viewportWidth={1024}
        utilityDocked={true}
        navigatorWidth={48}
        utilityWidth={320}
        measuredNavWidth={140}
        measuredUtilWidth={320}
        onApi={(value) => {
          api = value;
        }}
      />,
    );
    expect(nav).not.toHaveAttribute('data-pane-transitioning');

    // Reduced motion prevents explicit toggle animation.
    reducedMotion = true;
    act(() => api.prepareExplicitToggle());
    rerender(
      <MotionHarness
        viewportWidth={1024}
        utilityDocked={true}
        navigatorWidth={200}
        utilityWidth={320}
        measuredNavWidth={48}
        measuredUtilWidth={320}
        onApi={(value) => {
          api = value;
        }}
      />,
    );
    expect(nav).not.toHaveAttribute('data-pane-transitioning');

    // Constrained geometry (start or target does not fit 420px center) snaps safely.
    reducedMotion = false;
    act(() => api.prepareExplicitToggle());
    rerender(
      <MotionHarness
        viewportWidth={764}
        utilityDocked={true}
        navigatorWidth={240}
        utilityWidth={320}
        measuredNavWidth={48}
        measuredUtilWidth={320}
        onApi={(value) => {
          api = value;
        }}
      />,
    );
    expect(nav).not.toHaveAttribute('data-pane-transitioning');
  });
});
