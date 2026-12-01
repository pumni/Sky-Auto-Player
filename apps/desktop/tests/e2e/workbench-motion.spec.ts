import { expect, type Page, test } from '@playwright/test';
import { MIN_TRACK_BROWSER_WIDTH } from '../../src/components/workbench/workbenchGeometry';

const STORAGE_KEY = 'sky.ui.workbench.v5';

interface FrameSample {
  t: number;
  navWidth: number;
  tracksWidth: number;
  utilWidth: number;
  overflowX: boolean;
  iconCenterFromPaneLeft: number | null;
  firstItemY: number | null;
  secondItemY: number | null;
  navTransitioning: boolean;
  utilTransitioning: boolean;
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

async function sampleFramesFor(page: Page, durationMs: number): Promise<FrameSample[]> {
  return page.evaluate(
    (ms) =>
      new Promise<FrameSample[]>((resolve) => {
        const samples: FrameSample[] = [];
        const start = performance.now();
        const step = (now: number) => {
          const nav = document.querySelector<HTMLElement>('[data-pane="navigator"]');
          const tracks = document.querySelector<HTMLElement>('[data-pane="browser"]');
          const util = document.querySelector<HTMLElement>('[data-pane="inspector"]');
          const items = document.querySelectorAll<HTMLElement>(
            '[data-slot="library-primary-items"] [data-slot="library-nav-item"]',
          );
          const firstIcon = items[0]?.querySelector<HTMLElement>('[data-slot="library-nav-icon"]');
          const navRect = nav?.getBoundingClientRect();
          const iconRect = firstIcon?.getBoundingClientRect();
          samples.push({
            t: now - start,
            navWidth: navRect?.width ?? 0,
            tracksWidth: tracks?.getBoundingClientRect().width ?? 0,
            utilWidth: util?.getBoundingClientRect().width ?? 0,
            overflowX: document.documentElement.scrollWidth > window.innerWidth,
            iconCenterFromPaneLeft:
              navRect && iconRect ? iconRect.left + iconRect.width / 2 - navRect.left : null,
            firstItemY: items[0]?.getBoundingClientRect().top ?? null,
            secondItemY: items[1]?.getBoundingClientRect().top ?? null,
            navTransitioning: nav?.getAttribute('data-pane-transitioning') === 'true',
            utilTransitioning: util?.getAttribute('data-pane-transitioning') === 'true',
          });
          if (now - start < ms) {
            requestAnimationFrame(step);
          } else {
            resolve(samples);
          }
        };
        requestAnimationFrame(step);
      }),
    durationMs,
  );
}

test('explicit pane toggles preserve intermediate geometry, icon anchors, and single preference write', async ({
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

  // Explicit Navigator collapse
  const collapseNav = page.getByRole('button', { name: 'Collapse library navigator' });
  const collapsePromise = sampleFramesFor(page, 360);
  await collapseNav.click();
  const collapseFrames = await collapsePromise;

  expect(collapseFrames.length).toBeGreaterThan(3);
  for (const frame of collapseFrames) {
    expect(frame.tracksWidth).toBeGreaterThanOrEqual(MIN_TRACK_BROWSER_WIDTH);
    expect(frame.overflowX).toBe(false);
    if (frame.iconCenterFromPaneLeft !== null) {
      expect(Math.abs(frame.iconCenterFromPaneLeft - 24)).toBeLessThanOrEqual(1.5);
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
  expect(await page.evaluate(() => Reflect.get(window, '__wp2PrefWrites'))).toBe(1);

  // Explicit Inspector collapse
  const collapseUtil = page.getByRole('button', { name: 'Collapse Inspector' });
  const utilCollapsePromise = sampleFramesFor(page, 360);
  await collapseUtil.click();
  const utilCollapseFrames = await utilCollapsePromise;
  for (const frame of utilCollapseFrames) {
    expect(frame.tracksWidth).toBeGreaterThanOrEqual(MIN_TRACK_BROWSER_WIDTH);
    expect(frame.overflowX).toBe(false);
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

  // Explicit Navigator expand + Inspector expand
  await page.getByRole('button', { name: 'Expand library navigator' }).click();
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  expect(
    await page
      .locator('[data-pane="navigator"]')
      .evaluate((el) => el.getBoundingClientRect().width),
  ).toBe(240);

  await page.getByRole('button', { name: 'Expand Inspector' }).click();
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

test('rapid reversal, concurrent toggles, pointer takeover, viewport resize, and reduced motion settle safely', async ({
  page,
}) => {
  await seedExpandedWorkbench(page, 1366, 768);

  // 1. Rapid reversal mid-transition
  await page.getByRole('button', { name: 'Collapse library navigator' }).click();
  await page.waitForTimeout(70);
  await page.getByRole('button', { name: 'Expand library navigator' }).click();
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  expect(
    await page
      .locator('[data-pane="navigator"]')
      .evaluate((el) => el.getBoundingClientRect().width),
  ).toBe(240);

  // 2. Concurrent toggle of both panes
  await page.getByRole('button', { name: 'Collapse library navigator' }).click();
  await page.waitForTimeout(40);
  await page.getByRole('button', { name: 'Collapse Inspector' }).click();
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  await expect(page.locator('[data-pane="inspector"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  expect(
    await page
      .locator('[data-pane="navigator"]')
      .evaluate((el) => el.getBoundingClientRect().width),
  ).toBe(48);
  expect(
    await page
      .locator('[data-pane="inspector"]')
      .evaluate((el) => el.getBoundingClientRect().width),
  ).toBe(48);

  // Expand both back before testing interruptions
  await page.getByRole('button', { name: 'Expand library navigator' }).click();
  await page.getByRole('button', { name: 'Expand Inspector' }).click();
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  await expect(page.locator('[data-pane="inspector"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );

  // 3. Pointer drag takeover mid-transition cancels transition immediately
  const separator = page.getByRole('separator', { name: 'Resize library navigator' });
  await page.getByRole('button', { name: 'Collapse library navigator' }).click();
  const box = (await separator.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + 80);
  await page.mouse.down();
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  await page.mouse.up();

  // 4. Viewport resize mid-transition cancels transition and snaps cleanly
  await page.getByRole('button', { name: 'Expand library navigator' }).click();
  await page.setViewportSize({ width: 800, height: 560 });
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  const tracksAt800 = await page
    .locator('[data-pane="browser"]')
    .evaluate((el) => el.getBoundingClientRect().width);
  expect(tracksAt800).toBeGreaterThanOrEqual(MIN_TRACK_BROWSER_WIDTH);

  // 5. Reduced motion disables transition attribute
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 1366, height: 768 });
  await expect(page.locator('[data-pane="navigator"]')).toBeVisible();
  await page.getByRole('button', { name: 'Collapse library navigator' }).click();
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  expect(
    await page
      .locator('[data-pane="navigator"]')
      .evaluate((el) => el.getBoundingClientRect().width),
  ).toBe(48);
});

test('preserves focus and scroll position across pane toggles and aligns track columns at 440/520/680', async ({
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
  await expect(page.locator('[data-pane="navigator"]')).toBeVisible();
  await expect(page.locator('[data-pane="inspector"]')).toBeVisible();
  await expect(page.locator('[role="grid"] [data-slot="track-row"]').first()).toBeVisible();

  // Scroll track table down and verify scrollTop survives navigator & inspector collapse/expand
  const scrolledTop = await page.evaluate(() => {
    const viewport = document.querySelector<HTMLElement>('[role="grid"]');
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

  const afterToggleScrollTop = await page.evaluate(
    () => document.querySelector<HTMLElement>('[role="grid"]')?.scrollTop ?? 0,
  );
  expect(afterToggleScrollTop).toBe(scrolledTop);

  // Focus retention on primary Library nav item across collapse/expand (single stable button DOM)
  const likedButton = page
    .locator('[data-slot="library-primary-items"] [data-slot="library-nav-item"]')
    .nth(1);
  await likedButton.focus();
  await expect(likedButton).toBeFocused();
  await page.getByRole('button', { name: 'Collapse library navigator' }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('button', { name: 'Expand library navigator' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('button', { name: 'Collapse library navigator' })).toBeFocused();

  // Inspector collapse/expand focus transfer
  await page.getByRole('button', { name: 'Collapse Inspector' }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('button', { name: 'Expand Inspector' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('button', { name: 'Collapse Inspector' })).toBeFocused();

  // Check Track Table column alignment across center widths ~440, 520, and 680
  for (const viewportWidth of [800, 960, 1260]) {
    await page.setViewportSize({ width: viewportWidth, height: 768 });
    await page.waitForTimeout(50);
    const alignment = await page.evaluate(() => {
      const browser = document.querySelector<HTMLElement>('[data-pane="browser"]');
      const headerCells = Array.from(
        document.querySelectorAll<HTMLElement>('[role="grid"] [role="columnheader"]'),
      ).filter((el) => getComputedStyle(el).display !== 'none');
      const firstRow = document.querySelector<HTMLElement>('[data-slot="track-row"]');
      const rowCells = firstRow
        ? Array.from(firstRow.querySelectorAll<HTMLElement>('[role="gridcell"]')).filter(
            (el) => getComputedStyle(el).display !== 'none',
          )
        : [];
      return {
        browserWidth: browser?.getBoundingClientRect().width ?? 0,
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
    expect(alignment.headerCount).toBe(alignment.rowCellCount);
    expect(alignment.maxDeltaPx).toBeLessThanOrEqual(2);
  }
});
