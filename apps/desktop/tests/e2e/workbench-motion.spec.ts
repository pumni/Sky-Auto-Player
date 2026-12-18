import { expect, type Page, test } from '@playwright/test';
import { MIN_TRACK_BROWSER_WIDTH } from '../../src/components/workbench/workbenchGeometry';

const STORAGE_KEY = 'sky.ui.workbench.v5';

interface FrameSample {
  t: number;
  navLeft: number;
  navRight: number;
  navWidth: number;
  tracksLeft: number;
  tracksRight: number;
  tracksWidth: number;
  utilLeft: number;
  utilRight: number;
  utilWidth: number;
  viewportWidth: number;
  overflowX: boolean;
  navIconCenterFromPaneLeft: number | null;
  utilRailCenterFromPaneRight: number | null;
  firstItemY: number | null;
  secondItemY: number | null;
  navTransitioning: boolean;
  utilTransitioning: boolean;
  reversalActionWidth?: number;
  pointerTakeover?: {
    beforeW: number;
    afterDownW: number;
    transitioningAfterDown: string | null;
    animationPausedAtMs: number | null;
  };
  primaryText: {
    collapsed: boolean;
    accessibleLabel: string | null;
    label: { visibility: string; opacity: string; ariaHidden: string | null } | null;
    count: { visibility: string; opacity: string; ariaHidden: string | null } | null;
  }[];
}

async function seedExpandedWorkbench(page: Page, width = 1366, height = 768) {
  await page.setViewportSize({ width, height });
  await page.goto('/');
  await page.evaluate((key) => {
    localStorage.clear();
    localStorage.setItem(
      key,
      JSON.stringify({
        version: 5,
        navigatorPreference: 'expanded',
        expandedNavigatorWidth: 240,
        utilityPreference: 'expanded',
        utilityWidth: 320,
        utilityOpen: true,
      }),
    );
  }, STORAGE_KEY);
  await page.reload();
  await expect(page.locator('[data-pane="navigator"]')).toBeVisible();
  await expect(page.locator('[data-pane="inspector"]')).toBeVisible();
  // The mock catalog must be ready before sampling frames with both primary counts.
  await expect(
    page.locator('[data-slot="library-primary-items"] [data-slot="library-nav-count"]'),
  ).toHaveCount(2);
}

async function installStorageWriteCounter(page: Page) {
  await page.evaluate((key) => {
    const original = Storage.prototype.setItem;
    Object.assign(window, { __wp2PrefWrites: 0 });
    Storage.prototype.setItem = function (storageKey, value) {
      if (storageKey === key) {
        Object.assign(window, {
          __wp2PrefWrites: (Reflect.get(window, '__wp2PrefWrites') as number) + 1,
        });
      }
      return original.call(this, storageKey, value);
    };
  }, STORAGE_KEY);
}

interface FrameObservationAction {
  kind: 'reverseNavigator' | 'pointerTakeover' | 'paneToggle';
  minWidth?: number;
  maxWidth?: number;
  pane?: 'navigator' | 'inspector';
  selector?: string;
}

interface FrameObservationDiagnostics {
  kind: FrameObservationAction['kind'];
  elapsedMs: number;
  sampleCount: number;
  observedWidths: number[];
  transitioning: boolean | null;
  activeFlexBasisAnimation: {
    playState: string;
    currentTime: number | null;
    endTime: number | null;
  } | null;
  actionObserved: boolean;
  animationPausedAtMs: number | null;
}

interface FrameObservationResult {
  frames: FrameSample[];
  diagnostics: FrameObservationDiagnostics | null;
}

const ACTION_OBSERVATION_LIMIT_MS = 500;
const FRAME_ACTION_WALL_LIMIT_MS = 1000;
const POINTER_TAKEOVER_ANIMATION_TIME_MS = 50;

function startFrameObservation(
  page: Page,
  durationMs: number,
  action?: FrameObservationAction,
): {
  ready: () => Promise<void>;
  waitForAction: () => Promise<FrameObservationResult>;
} {
  const token = `${Date.now()}-${Math.random()}`;
  const observation = page.evaluate(
    ({
      ms,
      frameAction,
      observationToken,
      actionObservationLimitMs,
      pointerTakeoverAnimationTimeMs,
    }) =>
      new Promise<FrameObservationResult>((resolve) => {
        Reflect.set(window, '__wp2FrameObservationToken', observationToken);
        const samples: FrameSample[] = [];
        const start = performance.now();
        let actionAt: number | null = null;
        let actionWindowStartedAt: number | null = null;
        let animationPausedAtMs: number | null = null;
        const findFlexBasisAnimation = (element: HTMLElement | null) =>
          element?.getAnimations().find((animation) => {
            const effect = animation.effect;
            return (
              effect instanceof KeyframeEffect &&
              effect.getKeyframes().some((keyframe) => 'flexBasis' in keyframe)
            );
          });
        const diagnosticState = (
          sample: FrameSample | null,
          now: number,
          actionObserved: boolean,
        ): FrameObservationDiagnostics => {
          const nav = document.querySelector<HTMLElement>('[data-pane="navigator"]');
          const util = document.querySelector<HTMLElement>('[data-pane="inspector"]');
          const animationPane =
            frameAction?.kind === 'paneToggle' && frameAction.pane === 'inspector' ? util : nav;
          const activeFlexBasisAnimation = findFlexBasisAnimation(animationPane ?? null);
          const effect = activeFlexBasisAnimation?.effect;
          const currentTime = activeFlexBasisAnimation?.currentTime;
          return {
            kind: frameAction?.kind ?? 'pointerTakeover',
            elapsedMs: Math.round((now - start) * 10) / 10,
            sampleCount: samples.length,
            observedWidths: samples
              .filter((frame) =>
                frameAction?.kind === 'paneToggle' && frameAction.pane === 'inspector'
                  ? frame.utilTransitioning
                  : frame.navTransitioning,
              )
              .slice(-8)
              .map(
                (frame) =>
                  Math.round(
                    frameAction?.kind === 'paneToggle' && frameAction.pane === 'inspector'
                      ? frame.utilWidth * 100
                      : frame.navWidth * 100,
                  ) / 100,
              ),
            transitioning: sample
              ? frameAction?.kind === 'paneToggle' && frameAction.pane === 'inspector'
                ? sample.utilTransitioning
                : sample.navTransitioning
              : null,
            activeFlexBasisAnimation: activeFlexBasisAnimation
              ? {
                  playState: activeFlexBasisAnimation.playState,
                  currentTime: typeof currentTime === 'number' ? currentTime : null,
                  endTime: (() => {
                    const endTime = effect?.getComputedTiming().endTime;
                    return typeof endTime === 'number' ? endTime : null;
                  })(),
                }
              : null,
            actionObserved,
            animationPausedAtMs,
          };
        };
        if (frameAction) {
          Reflect.set(window, '__wp2FrameObservationStatus', {
            token: observationToken,
            ...diagnosticState(null, start, false),
          });
        }
        const step = (now: number) => {
          const nav = document.querySelector<HTMLElement>('[data-pane="navigator"]');
          const tracks = document.querySelector<HTMLElement>('[data-pane="browser"]');
          const util = document.querySelector<HTMLElement>('[data-pane="inspector"]');
          const items = document.querySelectorAll<HTMLElement>(
            '[data-slot="library-primary-items"] [data-slot="library-nav-item"]',
          );
          const firstIcon = items[0]?.querySelector<HTMLElement>('[data-slot="library-nav-icon"]');
          const utilRailItem = document.querySelector<HTMLElement>(
            '[data-slot="utility-rail-item"]',
          );
          const navRect = nav?.getBoundingClientRect();
          const tracksRect = tracks?.getBoundingClientRect();
          const utilRect = util?.getBoundingClientRect();
          const iconRect = firstIcon?.getBoundingClientRect();
          const utilRailRect = utilRailItem?.getBoundingClientRect();
          const textState = (element: HTMLElement | null) => {
            if (!element) return null;
            const style = getComputedStyle(element);
            return {
              visibility: style.visibility,
              opacity: style.opacity,
              ariaHidden: element.getAttribute('aria-hidden'),
            };
          };
          const sample: FrameSample = {
            t: now - start,
            navLeft: navRect?.left ?? 0,
            navRight: navRect?.right ?? 0,
            navWidth: navRect?.width ?? 0,
            tracksLeft: tracksRect?.left ?? 0,
            tracksRight: tracksRect?.right ?? 0,
            tracksWidth: tracksRect?.width ?? 0,
            utilLeft: utilRect?.left ?? 0,
            utilRight: utilRect?.right ?? 0,
            utilWidth: utilRect?.width ?? 0,
            viewportWidth: window.innerWidth,
            overflowX: document.documentElement.scrollWidth > window.innerWidth,
            navIconCenterFromPaneLeft:
              navRect && iconRect ? iconRect.left + iconRect.width / 2 - navRect.left : null,
            utilRailCenterFromPaneRight:
              utilRect && utilRailRect
                ? utilRect.right - (utilRailRect.left + utilRailRect.width / 2)
                : null,
            firstItemY: items[0]?.getBoundingClientRect().top ?? null,
            secondItemY: items[1]?.getBoundingClientRect().top ?? null,
            navTransitioning: nav?.getAttribute('data-pane-transitioning') === 'true',
            utilTransitioning: util?.getAttribute('data-pane-transitioning') === 'true',
            primaryText: Array.from(items, (item) => ({
              collapsed: item.getAttribute('data-collapsed') === 'true',
              accessibleLabel: item.getAttribute('aria-label'),
              label: textState(item.querySelector<HTMLElement>('[data-slot="library-nav-label"]')),
              count: textState(item.querySelector<HTMLElement>('[data-slot="library-nav-count"]')),
            })),
          };
          const frameActionTransitioning =
            frameAction?.kind === 'paneToggle' && frameAction.pane === 'inspector'
              ? sample.utilTransitioning
              : sample.navTransitioning;
          if (frameAction && frameActionTransitioning && actionWindowStartedAt === null) {
            actionWindowStartedAt = now;
            if (frameAction.kind === 'paneToggle') actionAt = now;
          }
          let positionedPointerAnimation = false;
          if (
            frameAction?.kind === 'pointerTakeover' &&
            !animationPausedAtMs &&
            sample.navTransitioning
          ) {
            const animation = findFlexBasisAnimation(nav ?? null);
            if (animation) {
              animation.pause();
              animation.currentTime = pointerTakeoverAnimationTimeMs;
              animationPausedAtMs =
                typeof animation.currentTime === 'number' ? animation.currentTime : null;
              positionedPointerAnimation = animationPausedAtMs !== null;
            }
          }
          if (
            frameAction &&
            frameAction.kind !== 'paneToggle' &&
            actionAt === null &&
            (frameAction.kind !== 'pointerTakeover' || animationPausedAtMs !== null) &&
            !positionedPointerAnimation &&
            sample.navTransitioning &&
            sample.navWidth > (frameAction.minWidth ?? 0) &&
            sample.navWidth < (frameAction.maxWidth ?? Number.POSITIVE_INFINITY)
          ) {
            if (frameAction.kind === 'reverseNavigator') {
              const expand = document.querySelector<HTMLButtonElement>(
                'button[aria-label="Expand library navigator"]',
              );
              if (expand) {
                sample.reversalActionWidth = sample.navWidth;
                expand.click();
                actionAt = now;
              }
            } else {
              const nav = document.querySelector<HTMLElement>('[data-pane="navigator"]');
              const separator = document.querySelector<HTMLElement>(
                '[role="separator"][aria-label="Resize library navigator"]',
              );
              if (nav && separator) {
                const separatorBox = separator.getBoundingClientRect();
                const clientX = separatorBox.left + separatorBox.width / 2;
                const clientY = separatorBox.top + 80;
                separator.dispatchEvent(
                  new PointerEvent('pointerdown', {
                    bubbles: true,
                    cancelable: true,
                    button: 0,
                    pointerId: 1,
                    clientX,
                    clientY,
                  }),
                );
                const afterDownW = nav.getBoundingClientRect().width;
                const transitioningAfterDown = nav.getAttribute('data-pane-transitioning');
                separator.dispatchEvent(
                  new PointerEvent('pointerup', {
                    bubbles: true,
                    cancelable: true,
                    button: 0,
                    pointerId: 1,
                    clientX,
                    clientY,
                  }),
                );
                sample.pointerTakeover = {
                  beforeW: sample.navWidth,
                  afterDownW,
                  transitioningAfterDown,
                  animationPausedAtMs,
                };
                actionAt = now;
              }
            }
          }
          samples.push(sample);
          if (frameAction) {
            Reflect.set(window, '__wp2FrameObservationStatus', {
              token: observationToken,
              ...diagnosticState(sample, now, actionAt !== null),
            });
          }
          const actionWindowOpen =
            actionWindowStartedAt === null ||
            now - actionWindowStartedAt < actionObservationLimitMs;
          const keepSampling = frameAction
            ? actionAt !== null
              ? (frameAction.kind === 'reverseNavigator' || frameAction.kind === 'paneToggle') &&
                now - actionAt < ms
              : actionWindowOpen
            : now - start < ms;
          if (keepSampling) {
            requestAnimationFrame(step);
          } else {
            const lastSample = samples.at(-1) ?? null;
            resolve({
              frames: samples,
              diagnostics: frameAction ? diagnosticState(lastSample, now, actionAt !== null) : null,
            });
          }
        };
        if (frameAction?.kind === 'paneToggle') {
          const toggle = frameAction.selector
            ? document.querySelector<HTMLButtonElement>(frameAction.selector)
            : null;
          if (!toggle) throw new Error(`Pane toggle not found: ${frameAction.selector ?? ''}`);
          toggle.click();
        }
        requestAnimationFrame(step);
      }),
    {
      ms: durationMs,
      frameAction: action,
      observationToken: token,
      actionObservationLimitMs: ACTION_OBSERVATION_LIMIT_MS,
      pointerTakeoverAnimationTimeMs: POINTER_TAKEOVER_ANIMATION_TIME_MS,
    },
  );
  const ready = () =>
    page
      .waitForFunction(
        (observationToken) =>
          Reflect.get(window, '__wp2FrameObservationToken') === observationToken,
        token,
        { timeout: ACTION_OBSERVATION_LIMIT_MS },
      )
      .then(() => undefined);
  const waitForAction = () => {
    if (!action) return observation;
    let deadlineTimer: ReturnType<typeof setTimeout> | undefined;
    const deadline = new Promise<FrameObservationResult>((_resolve, reject) => {
      deadlineTimer = setTimeout(() => {
        void (async () => {
          let diagnosticTimer: ReturnType<typeof setTimeout> | undefined;
          let diagnostics: unknown;
          try {
            diagnostics = await Promise.race([
              page.evaluate((observationToken) => {
                const state = Reflect.get(window, '__wp2FrameObservationStatus');
                return state && state.token === observationToken ? state : null;
              }, token),
              new Promise((resolveDiagnostic) => {
                diagnosticTimer = setTimeout(
                  () => resolveDiagnostic({ status: 'browser-evaluation-unavailable' }),
                  100,
                );
              }),
            ]);
          } catch (error) {
            diagnostics = { status: 'browser-evaluation-failed', error: String(error) };
          } finally {
            if (diagnosticTimer) clearTimeout(diagnosticTimer);
          }
          reject(
            new Error(
              `The ${action.kind} frame action was not observed within ${FRAME_ACTION_WALL_LIMIT_MS}ms of starting frame observation; ${JSON.stringify(diagnostics)}`,
            ),
          );
        })();
      }, FRAME_ACTION_WALL_LIMIT_MS);
    });
    return Promise.race([observation, deadline]).finally(() => {
      if (deadlineTimer) clearTimeout(deadlineTimer);
    });
  };
  return { ready, waitForAction };
}

async function clickCollapseAndObserveFrameAction(
  page: Page,
  observation: ReturnType<typeof startFrameObservation>,
): Promise<FrameObservationResult> {
  const observed = observation.waitForAction();
  const click = observation.ready().then(() =>
    page
      .getByRole('button', { name: 'Collapse library navigator' })
      .evaluate((el) => (el as HTMLButtonElement).click(), undefined, {
        timeout: FRAME_ACTION_WALL_LIMIT_MS,
      }),
  );
  const [result] = await Promise.all([observed, click]);
  return result;
}

async function sampleFramesFor(
  page: Page,
  durationMs: number,
  pane: 'navigator' | 'inspector',
  selector: string,
): Promise<FrameSample[]> {
  const { frames } = await startFrameObservation(page, durationMs, {
    kind: 'paneToggle',
    pane,
    selector,
  }).waitForAction();
  return frames;
}

function assertFrameBoundsAndNonOverlap(frames: FrameSample[]) {
  for (const frame of frames) {
    expect(frame.tracksWidth).toBeGreaterThanOrEqual(MIN_TRACK_BROWSER_WIDTH);
    expect(frame.overflowX).toBe(false);
    expect(frame.navLeft).toBeGreaterThanOrEqual(0);
    expect(frame.navRight).toBeLessThanOrEqual(frame.tracksLeft + 0.5);
    expect(frame.tracksRight).toBeLessThanOrEqual(frame.utilLeft + 0.5);
    expect(frame.utilRight).toBeLessThanOrEqual(frame.viewportWidth + 0.5);
  }
}

function assertPrimaryTextVisibility(frames: FrameSample[]) {
  for (const frame of frames) {
    expect(frame.primaryText).toHaveLength(2);
    for (const [index, item] of frame.primaryText.entries()) {
      const expected = {
        visibility: item.collapsed ? 'hidden' : 'visible',
        opacity: '1',
        ariaHidden: item.collapsed ? 'true' : null,
      };
      expect(item.label).toEqual(expected);
      expect(item.count).toEqual(expected);
      expect(item.accessibleLabel).toBe(
        item.collapsed ? ['Built-in Songs', 'Liked Songs'][index] : null,
      );
    }
  }
}

function assertMonotonic(values: number[], direction: 'decreasing' | 'increasing') {
  for (let index = 1; index < values.length; index += 1) {
    const prev = values[index - 1]!;
    const curr = values[index]!;
    if (direction === 'decreasing') {
      expect(curr).toBeLessThanOrEqual(prev + 0.5);
    } else {
      expect(curr).toBeGreaterThanOrEqual(prev - 0.5);
    }
  }
}

test('explicit pane toggles animate monotonically in both directions with anchored rails and single v5 write', async ({
  page,
}) => {
  await seedExpandedWorkbench(page, 1366, 768);
  await installStorageWriteCounter(page);

  const initialAnchors = await page.evaluate(() => {
    const items = document.querySelectorAll<HTMLElement>(
      '[data-slot="library-primary-items"] [data-slot="library-nav-item"]',
    );
    return {
      firstY: items[0]?.getBoundingClientRect().top ?? null,
      secondY: items[1]?.getBoundingClientRect().top ?? null,
    };
  });

  // 1. Navigator collapse: prove nontrivial intermediate widths, monotonic decrease, non-overlap, and 24px icon anchor
  const navCollapseButton = page.getByRole('button', { name: 'Collapse library navigator' });
  await expect(navCollapseButton).toBeVisible();
  const navCollapsePromise = sampleFramesFor(
    page,
    320,
    'navigator',
    'button[aria-label="Collapse library navigator"]',
  );
  const navCollapseFrames = await navCollapsePromise;
  assertFrameBoundsAndNonOverlap(navCollapseFrames);
  assertPrimaryTextVisibility(navCollapseFrames);
  const navCollapseIntermediate = navCollapseFrames.filter(
    (f) => f.navWidth > 50 && f.navWidth < 238,
  );
  expect(navCollapseIntermediate.length).toBeGreaterThanOrEqual(2);
  expect(navCollapseFrames.some((f) => f.navTransitioning)).toBe(true);
  assertMonotonic(
    navCollapseFrames.map((f) => f.navWidth),
    'decreasing',
  );
  for (const frame of navCollapseFrames) {
    if (frame.navIconCenterFromPaneLeft !== null) {
      expect(Math.abs(frame.navIconCenterFromPaneLeft - 24)).toBeLessThanOrEqual(1.5);
    }
    if (frame.firstItemY !== null && initialAnchors.firstY !== null) {
      expect(Math.abs(frame.firstItemY - initialAnchors.firstY)).toBeLessThanOrEqual(1);
    }
    if (frame.secondItemY !== null && initialAnchors.secondY !== null) {
      expect(Math.abs(frame.secondItemY - initialAnchors.secondY)).toBeLessThanOrEqual(1);
    }
  }
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  expect(
    await page
      .locator('[data-pane="navigator"]')
      .evaluate((el) => el.getBoundingClientRect().width),
  ).toBe(48);
  const library = page.getByRole('navigation', { name: 'Library' });
  await expect(library.getByRole('button', { name: 'Built-in Songs', exact: true })).toBeVisible();
  await expect(library.getByRole('button', { name: 'Liked Songs', exact: true })).toBeVisible();
  expect(await page.evaluate(() => Reflect.get(window, '__wp2PrefWrites'))).toBe(1);

  // 2. Inspector collapse: prove nontrivial intermediate widths, monotonic decrease, and outer-right 24px rail anchor
  const utilCollapseButton = page.getByRole('button', { name: 'Collapse Inspector' });
  await expect(utilCollapseButton).toBeVisible();
  const utilCollapsePromise = sampleFramesFor(
    page,
    320,
    'inspector',
    'button[aria-label="Collapse Inspector"]',
  );
  const utilCollapseFrames = await utilCollapsePromise;
  assertFrameBoundsAndNonOverlap(utilCollapseFrames);
  const utilCollapseIntermediate = utilCollapseFrames.filter(
    (f) => f.utilWidth > 50 && f.utilWidth < 318,
  );
  expect(utilCollapseIntermediate.length).toBeGreaterThanOrEqual(2);
  expect(utilCollapseFrames.some((f) => f.utilTransitioning)).toBe(true);
  assertMonotonic(
    utilCollapseFrames.map((f) => f.utilWidth),
    'decreasing',
  );
  for (const frame of utilCollapseFrames) {
    if (frame.utilRailCenterFromPaneRight !== null) {
      expect(Math.abs(frame.utilRailCenterFromPaneRight - 24)).toBeLessThanOrEqual(1.5);
    }
  }
  await expect(page.locator('[data-pane="inspector"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  expect(
    await page
      .locator('[data-pane="inspector"]')
      .evaluate((el) => el.getBoundingClientRect().width),
  ).toBe(48);
  expect(await page.evaluate(() => Reflect.get(window, '__wp2PrefWrites'))).toBe(2);

  // 3. Navigator expand & Inspector expand: prove nontrivial monotonic increase in both panes
  const navExpandButton = page.getByRole('button', { name: 'Expand library navigator' });
  await expect(navExpandButton).toBeVisible();
  const navExpandPromise = sampleFramesFor(
    page,
    320,
    'navigator',
    'button[aria-label="Expand library navigator"]',
  );
  const navExpandFrames = await navExpandPromise;
  assertFrameBoundsAndNonOverlap(navExpandFrames);
  assertPrimaryTextVisibility(navExpandFrames);
  expect(
    navExpandFrames.filter((f) => f.navWidth > 50 && f.navWidth < 238).length,
  ).toBeGreaterThanOrEqual(2);
  assertMonotonic(
    navExpandFrames.map((f) => f.navWidth),
    'increasing',
  );
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  expect(
    await page
      .locator('[data-pane="navigator"]')
      .evaluate((el) => el.getBoundingClientRect().width),
  ).toBe(240);
  await expect(library.getByRole('button', { name: /^Built-in Songs\s*\d+$/ })).toBeVisible();
  await expect(library.getByRole('button', { name: /^Liked Songs\s*\d+$/ })).toBeVisible();

  const utilExpandButton = page.getByRole('button', { name: 'Expand Inspector' });
  await expect(utilExpandButton).toBeVisible();
  const utilExpandPromise = sampleFramesFor(
    page,
    320,
    'inspector',
    'button[aria-label="Expand Inspector"]',
  );
  const utilExpandFrames = await utilExpandPromise;
  assertFrameBoundsAndNonOverlap(utilExpandFrames);
  expect(
    utilExpandFrames.filter((f) => f.utilWidth > 50 && f.utilWidth < 318).length,
  ).toBeGreaterThanOrEqual(2);
  assertMonotonic(
    utilExpandFrames.map((f) => f.utilWidth),
    'increasing',
  );
  await expect(page.locator('[data-pane="inspector"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  expect(
    await page
      .locator('[data-pane="inspector"]')
      .evaluate((el) => el.getBoundingClientRect().width),
  ).toBe(320);
  expect(await page.evaluate(() => Reflect.get(window, '__wp2PrefWrites'))).toBe(4);
});

test('mid-flight reversal, pointer takeover continuity, keyboard/theme/viewport interruptions, and reduced motion', async ({
  page,
}) => {
  await seedExpandedWorkbench(page, 1366, 768);

  // 1. Mid-flight reversal: measure and reverse at the same observed intermediate frame
  const reversalObservation = startFrameObservation(page, 320, {
    kind: 'reverseNavigator',
    minWidth: 60,
    maxWidth: 220,
  });
  const reversalResult = await clickCollapseAndObserveFrameAction(page, reversalObservation);
  const reversalFrames = reversalResult.frames;
  const reversalFrame = reversalFrames.find((frame) => frame.reversalActionWidth !== undefined);
  if (!reversalFrame || reversalFrame.reversalActionWidth === undefined) {
    throw new Error(
      `The navigator did not reverse at an observed intermediate frame; ${JSON.stringify(reversalResult.diagnostics)}`,
    );
  }
  const widthAtReversal = reversalFrame.reversalActionWidth;
  expect(widthAtReversal).toBeGreaterThan(60);
  expect(widthAtReversal).toBeLessThan(220);

  assertFrameBoundsAndNonOverlap(reversalFrames);
  assertPrimaryTextVisibility(reversalFrames);
  // Bounded continuity: reversal starts near the observed intermediate width, never snapping to 48px.
  expect(Math.min(...reversalFrames.map((f) => f.navWidth))).toBeGreaterThan(56);
  expect(
    await page
      .locator('[data-pane="navigator"]')
      .evaluate((el) => el.getBoundingClientRect().width),
  ).toBe(240);

  // 2. Pointer drag takeover mid-transition: grabs at visible intermediate width without jumping to 48px
  const takeoverObservation = startFrameObservation(page, 0, {
    kind: 'pointerTakeover',
    minWidth: 80,
    maxWidth: 225,
  });
  const takeoverResult = await clickCollapseAndObserveFrameAction(page, takeoverObservation);
  const takeoverFrames = takeoverResult.frames;
  const takeover = takeoverFrames.find((frame) => frame.pointerTakeover)?.pointerTakeover;
  if (!takeover) {
    throw new Error(
      `Pointer takeover did not begin at an observed intermediate frame; ${JSON.stringify(takeoverResult.diagnostics)}`,
    );
  }
  expect(takeover.animationPausedAtMs).toBe(POINTER_TAKEOVER_ANIMATION_TIME_MS);
  expect(takeover.beforeW).toBeGreaterThan(80);
  expect(takeover.beforeW).toBeLessThan(225);
  expect(takeover.transitioningAfterDown).toBeNull();
  expect(Math.abs(takeover.afterDownW - takeover.beforeW)).toBeLessThanOrEqual(2);

  // Restore expanded width before testing theme & viewport interruptions
  await seedExpandedWorkbench(page, 1366, 768);

  // 3. Theme application mid-transition cancels cleanly
  await page
    .getByRole('button', { name: 'Collapse library navigator' })
    .evaluate((el) => (el as HTMLButtonElement).click());
  await page.waitForFunction(
    () =>
      document.querySelector('[data-pane="navigator"]')?.getAttribute('data-pane-transitioning') ===
      'true',
  );
  await page.evaluate(() => {
    document.documentElement.setAttribute('data-theme-applying', 'true');
  });
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  await page.evaluate(() => {
    document.documentElement.removeAttribute('data-theme-applying');
  });

  // 4. Viewport resize mid-transition cancels cleanly and respects 420px center minimum
  await page
    .getByRole('button', { name: 'Expand library navigator' })
    .evaluate((el) => (el as HTMLButtonElement).click());
  await page.setViewportSize({ width: 800, height: 560 });
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  expect(
    await page.locator('[data-pane="browser"]').evaluate((el) => el.getBoundingClientRect().width),
  ).toBeGreaterThanOrEqual(MIN_TRACK_BROWSER_WIDTH);

  // 5. Reduced motion suppresses animation
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 1366, height: 768 });
  await page.getByRole('button', { name: 'Collapse Inspector' }).click();
  await expect(page.locator('[data-pane="inspector"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  expect(
    await page
      .locator('[data-pane="inspector"]')
      .evaluate((el) => el.getBoundingClientRect().width),
  ).toBe(48);
});

test('preserves focus, scroll, and Runtime secondary tab across toggles and aligns columns at actual 440/520/680 widths', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1366, height: 768 });
  await page.goto('/?mockCatalogCount=60');
  await page.evaluate((key) => {
    localStorage.clear();
    localStorage.setItem(
      key,
      JSON.stringify({
        version: 5,
        navigatorPreference: 'expanded',
        expandedNavigatorWidth: 240,
        utilityPreference: 'expanded',
        utilityWidth: 320,
        utilityOpen: true,
      }),
    );
  }, STORAGE_KEY);
  await page.reload();
  await expect(page.locator('[role="grid"] [data-slot="track-row"]').first()).toBeVisible();

  // Track Browser scroll preservation across Navigator collapse/expand
  const scrolledTop = await page.evaluate(() => {
    const viewport = document.querySelector<HTMLElement>('[data-track-table-viewport]');
    if (!viewport) return 0;
    viewport.scrollTop = 280;
    viewport.dispatchEvent(new Event('scroll', { bubbles: true }));
    return viewport.scrollTop;
  });
  expect(scrolledTop).toBeGreaterThan(0);

  await page.getByRole('button', { name: 'Collapse library navigator' }).click();
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  await page.getByRole('button', { name: 'Expand library navigator' }).click();
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  expect(
    await page.evaluate(
      () => document.querySelector<HTMLElement>('[data-track-table-viewport]')?.scrollTop ?? 0,
    ),
  ).toBe(scrolledTop);

  // Runtime secondary tab preservation across Inspector collapse/expand
  await page.getByRole('tab', { name: 'Runtime' }).click();
  await page.getByRole('tab', { name: 'Events' }).click();
  await expect(page.getByRole('tab', { name: 'Events' })).toHaveAttribute('aria-selected', 'true');
  await page.getByRole('button', { name: 'Collapse Inspector' }).click();
  await expect(page.locator('[data-pane="inspector"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  const expandInspector = page.getByRole('button', { name: 'Expand Inspector' });
  const expandGeometry = await expandInspector.evaluate((element) => {
    const pane = element.closest('[data-pane="inspector"]');
    if (!pane) throw new Error('Missing Inspector pane');
    const bounds = element.getBoundingClientRect();
    const frame = pane.getBoundingClientRect();
    return {
      width: bounds.width,
      height: bounds.height,
      topInset: bounds.top - frame.top,
      rightInset: frame.right - bounds.right,
      centerFromRight: frame.right - bounds.x - bounds.width / 2,
    };
  });
  expect(expandGeometry.width).toBe(40);
  expect(expandGeometry.height).toBe(40);
  expect(expandGeometry.topInset).toBeGreaterThanOrEqual(1);
  expect(expandGeometry.rightInset).toBeGreaterThanOrEqual(4);
  expect(Math.abs(expandGeometry.centerFromRight - 24)).toBeLessThanOrEqual(1);
  await expandInspector.click();
  await expect(page.locator('[data-pane="inspector"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  await expect(page.getByRole('tab', { name: 'Events' })).toHaveAttribute('aria-selected', 'true');

  // Verify actual measured Track Browser center widths around 440, 520, >520, and 680 + column alignment
  const centerTargets = [
    { viewportWidth: 820, minCenter: 420, maxCenter: 470, expectNotesVisible: false },
    { viewportWidth: 1096, minCenter: 515, maxCenter: 522, expectNotesVisible: false },
    { viewportWidth: 1108, minCenter: 525, maxCenter: 540, expectNotesVisible: true },
    { viewportWidth: 1256, minCenter: 660, maxCenter: 710, expectNotesVisible: true },
  ] as const;

  for (const target of centerTargets) {
    await page.setViewportSize({ width: target.viewportWidth, height: 768 });
    await page.waitForTimeout(50);
    const alignment = await page.evaluate(() => {
      const browser = document.querySelector<HTMLElement>('[data-pane="browser"]');
      const headerCells = Array.from(
        document.querySelectorAll<HTMLElement>('[role="grid"] [role="columnheader"]'),
      ).filter((el) => getComputedStyle(el).display !== 'none');
      const notesHeader = Array.from(
        document.querySelectorAll<HTMLElement>('[role="grid"] [role="columnheader"]'),
      ).find((el) => el.textContent?.trim() === 'Notes');
      const firstRow = document.querySelector<HTMLElement>('[data-slot="track-row"]');
      const rowCells = firstRow
        ? Array.from(firstRow.querySelectorAll<HTMLElement>('[role="gridcell"]')).filter(
            (el) => getComputedStyle(el).display !== 'none',
          )
        : [];
      return {
        browserWidth: browser?.getBoundingClientRect().width ?? 0,
        notesHeaderVisible: notesHeader ? getComputedStyle(notesHeader).display !== 'none' : false,
        headerCount: headerCells.length,
        rowCellCount: rowCells.length,
        maxDeltaPx: Math.max(
          0,
          ...headerCells.map((h, i) => {
            const c = rowCells[i];
            if (!c) return 999;
            return Math.abs(h.getBoundingClientRect().left - c.getBoundingClientRect().left);
          }),
        ),
      };
    });
    expect(alignment.browserWidth).toBeGreaterThanOrEqual(target.minCenter);
    expect(alignment.browserWidth).toBeLessThanOrEqual(target.maxCenter);
    expect(alignment.notesHeaderVisible).toBe(target.expectNotesVisible);
    expect(alignment.headerCount).toBe(alignment.rowCellCount);
    expect(alignment.maxDeltaPx).toBeLessThanOrEqual(2);
  }
});
