import { type RefObject, useCallback, useEffect, useLayoutEffect, useRef } from 'react';
import { solveWorkbenchGeometry } from './workbenchGeometry';

export const PANE_TOGGLE_DURATION_MS = 190;
export const PANE_TOGGLE_FALLBACK_MS = PANE_TOGGLE_DURATION_MS + 90;
const PANE_TOGGLE_EASING = 'cubic-bezier(0.2, 0, 0, 1)';

interface PendingToggleIntent {
  startNav: number;
  startUtil: number;
  viewportWidth: number;
  utilityDocked: boolean;
}

interface ActivePaneMotion {
  token: number;
  animations: Animation[];
  remaining: Set<'navigator' | 'inspector'>;
}

interface UseWorkbenchMotionInput {
  workbenchRef: RefObject<HTMLElement | null>;
  viewportWidth: number;
  viewportRevision: number;
  utilityDocked: boolean;
  navigatorWidth: number;
  utilityWidth: number;
  isDragging: () => boolean;
}

function prefersReducedMotion(): boolean {
  return (
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches
  );
}

function isThemeApplying(): boolean {
  return (
    typeof document !== 'undefined' && document.documentElement.hasAttribute('data-theme-applying')
  );
}

function measurePaneWidth(element: HTMLElement | null, fallback: number): number {
  if (!element) return fallback;
  const measured = Math.round(element.getBoundingClientRect().width);
  return measured > 0 ? measured : fallback;
}

export function useWorkbenchMotion({
  workbenchRef,
  viewportWidth,
  viewportRevision,
  utilityDocked,
  navigatorWidth,
  utilityWidth,
  isDragging,
}: UseWorkbenchMotionInput) {
  const tokenRef = useRef(0);
  const timerRef = useRef<number | null>(null);
  const pendingToggleRef = useRef<PendingToggleIntent | null>(null);
  const activeMotionRef = useRef<ActivePaneMotion | null>(null);
  const isDraggingRef = useRef(isDragging);
  const latestTargetsRef = useRef({
    viewportWidth,
    viewportRevision,
    utilityDocked,
    navigatorWidth,
    utilityWidth,
  });
  const lastCommittedRef = useRef({
    viewportWidth,
    viewportRevision,
    utilityDocked,
    navigatorWidth,
    utilityWidth,
  });

  const clearTimer = useCallback(() => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
  }, []);

  const clearTransitionAttributes = useCallback(
    (syncTargets: boolean) => {
      const workbench = workbenchRef.current;
      if (!workbench) return;
      const navEl = workbench.querySelector<HTMLElement>('[data-pane="navigator"]');
      const utilEl = workbench.querySelector<HTMLElement>('[data-pane="inspector"]');
      navEl?.removeAttribute('data-pane-transitioning');
      utilEl?.removeAttribute('data-pane-transitioning');
      if (syncTargets) {
        const targets = latestTargetsRef.current;
        navEl?.style.setProperty('--navigator-pane-width', `${targets.navigatorWidth}px`);
        if (targets.utilityDocked) {
          utilEl?.style.setProperty('--utility-pane-width', `${targets.utilityWidth}px`);
        }
      }
    },
    [workbenchRef],
  );

  const cancelActiveAnimations = useCallback(() => {
    const active = activeMotionRef.current;
    if (!active) return;
    for (const animation of active.animations) {
      animation.onfinish = null;
      animation.oncancel = null;
      animation.cancel();
    }
  }, []);

  const cancelMotion = useCallback(
    (syncTargets = true) => {
      tokenRef.current += 1;
      pendingToggleRef.current = null;
      cancelActiveAnimations();
      activeMotionRef.current = null;
      clearTimer();
      clearTransitionAttributes(syncTargets);
    },
    [cancelActiveAnimations, clearTimer, clearTransitionAttributes],
  );

  const prepareExplicitToggle = useCallback(() => {
    const dragging = isDraggingRef.current();
    if (dragging || prefersReducedMotion() || isThemeApplying()) {
      cancelMotion(!dragging);
      return;
    }
    const workbench = workbenchRef.current;
    const navEl = workbench?.querySelector<HTMLElement>('[data-pane="navigator"]') ?? null;
    const utilEl = utilityDocked
      ? (workbench?.querySelector<HTMLElement>('[data-pane="inspector"]') ?? null)
      : null;
    const startNav = measurePaneWidth(navEl, lastCommittedRef.current.navigatorWidth);
    const startUtil = utilityDocked
      ? measurePaneWidth(utilEl, lastCommittedRef.current.utilityWidth)
      : 0;
    pendingToggleRef.current = {
      startNav,
      startUtil,
      viewportWidth,
      utilityDocked,
    };
  }, [cancelMotion, utilityDocked, viewportWidth, workbenchRef]);

  useLayoutEffect(() => {
    isDraggingRef.current = isDragging;
    latestTargetsRef.current = {
      viewportWidth,
      viewportRevision,
      utilityDocked,
      navigatorWidth,
      utilityWidth,
    };
    const previous = lastCommittedRef.current;
    lastCommittedRef.current = {
      viewportWidth,
      viewportRevision,
      utilityDocked,
      navigatorWidth,
      utilityWidth,
    };

    const pending = pendingToggleRef.current;
    pendingToggleRef.current = null;

    if (isDraggingRef.current()) {
      if (activeMotionRef.current !== null) cancelMotion(false);
      return;
    }

    if (!pending) {
      const geometryChanged =
        previous.viewportWidth !== viewportWidth ||
        previous.viewportRevision !== viewportRevision ||
        previous.utilityDocked !== utilityDocked ||
        previous.navigatorWidth !== navigatorWidth ||
        previous.utilityWidth !== utilityWidth;
      if (activeMotionRef.current !== null && geometryChanged) {
        cancelMotion(true);
      }
      return;
    }

    if (
      pending.viewportWidth !== viewportWidth ||
      pending.utilityDocked !== utilityDocked ||
      prefersReducedMotion() ||
      isThemeApplying()
    ) {
      cancelMotion(true);
      return;
    }

    const startGeometry = solveWorkbenchGeometry({
      viewportWidth,
      navigatorWidth: pending.startNav,
      utilityWidth: pending.startUtil,
    });
    const targetGeometry = solveWorkbenchGeometry({
      viewportWidth,
      navigatorWidth,
      utilityWidth,
    });
    if (!startGeometry.fits || !targetGeometry.fits) {
      cancelMotion(true);
      return;
    }

    const navChanged = Math.abs(pending.startNav - navigatorWidth) >= 1;
    const utilChanged = utilityDocked && Math.abs(pending.startUtil - utilityWidth) >= 1;
    const workbench = workbenchRef.current;
    if (!workbench || (!navChanged && !utilChanged)) {
      cancelMotion(true);
      return;
    }

    const navEl = navChanged
      ? workbench.querySelector<HTMLElement>('[data-pane="navigator"]')
      : null;
    const utilEl = utilChanged
      ? workbench.querySelector<HTMLElement>('[data-pane="inspector"]')
      : null;
    if (!navEl && !utilEl) {
      cancelMotion(true);
      return;
    }

    cancelActiveAnimations();
    clearTimer();
    const token = ++tokenRef.current;
    const remaining = new Set<'navigator' | 'inspector'>();
    const animations: Animation[] = [];

    const markSettled = (pane: 'navigator' | 'inspector', element: HTMLElement) => {
      if (activeMotionRef.current?.token !== token) return;
      element.removeAttribute('data-pane-transitioning');
      activeMotionRef.current.remaining.delete(pane);
      if (activeMotionRef.current.remaining.size === 0) {
        activeMotionRef.current = null;
        clearTimer();
      }
    };

    const startPaneAnimation = (
      pane: 'navigator' | 'inspector',
      element: HTMLElement,
      fromWidth: number,
      toWidth: number,
    ) => {
      element.setAttribute('data-pane-transitioning', 'true');
      remaining.add(pane);
      if (typeof element.animate === 'function') {
        const animation = element.animate(
          [{ flexBasis: `${fromWidth}px` }, { flexBasis: `${toWidth}px` }],
          {
            duration: PANE_TOGGLE_DURATION_MS,
            easing: PANE_TOGGLE_EASING,
            fill: 'none',
          },
        );
        animation.onfinish = () => markSettled(pane, element);
        animation.oncancel = () => markSettled(pane, element);
        animations.push(animation);
      }
    };

    if (navEl) startPaneAnimation('navigator', navEl, pending.startNav, navigatorWidth);
    if (utilEl) startPaneAnimation('inspector', utilEl, pending.startUtil, utilityWidth);

    activeMotionRef.current = { token, animations, remaining };
    timerRef.current = window.setTimeout(() => {
      if (activeMotionRef.current?.token !== token) return;
      cancelActiveAnimations();
      activeMotionRef.current = null;
      timerRef.current = null;
      clearTransitionAttributes(true);
    }, PANE_TOGGLE_FALLBACK_MS);
  }, [
    cancelActiveAnimations,
    cancelMotion,
    clearTimer,
    clearTransitionAttributes,
    isDragging,
    navigatorWidth,
    utilityDocked,
    utilityWidth,
    viewportRevision,
    viewportWidth,
    workbenchRef,
  ]);

  useEffect(() => {
    const media =
      typeof window !== 'undefined' && typeof window.matchMedia === 'function'
        ? window.matchMedia('(prefers-reduced-motion: reduce)')
        : null;
    const onReducedMotionChange = (event: MediaQueryListEvent) => {
      if (event.matches) cancelMotion(!isDraggingRef.current());
    };
    media?.addEventListener?.('change', onReducedMotionChange);

    let observer: MutationObserver | null = null;
    if (typeof MutationObserver !== 'undefined' && typeof document !== 'undefined') {
      observer = new MutationObserver(() => {
        if (document.documentElement.hasAttribute('data-theme-applying')) {
          cancelMotion(!isDraggingRef.current());
        }
      });
      observer.observe(document.documentElement, {
        attributes: true,
        attributeFilter: ['data-theme-applying'],
      });
    }

    return () => {
      media?.removeEventListener?.('change', onReducedMotionChange);
      observer?.disconnect();
      tokenRef.current += 1;
      pendingToggleRef.current = null;
      cancelActiveAnimations();
      activeMotionRef.current = null;
      clearTimer();
    };
  }, [cancelActiveAnimations, cancelMotion, clearTimer]);

  return {
    prepareExplicitToggle,
    cancelMotion,
  };
}
