import AxeBuilder from '@axe-core/playwright';
import { expect, type Page, test } from '@playwright/test';
import { expectedUtilityPresentation } from './testHelpers';

const workbenchStorageKey = 'sky.ui.workbench.v5';

type InspectorHeaderElementGeometry = {
  x: number;
  right: number;
  y: number;
  height: number;
  width: number;
  flex: string;
  color: string;
  borderTopWidth: string;
  borderTopColor: string;
  borderBottomWidth: string;
  borderBottomStyle: string;
  borderBottomColor: string;
};

type InspectorHeaderGeometry = Record<string, InspectorHeaderElementGeometry | null>;

test.beforeEach(async ({ page }) => {
  await page.goto('/');
});

async function expectNoSeriousAccessibilityViolations(page: Page) {
  const results = await new AxeBuilder({ page }).analyze();
  expect(
    results.violations.filter(
      (violation) => violation.impact === 'critical' || violation.impact === 'serious',
    ),
  ).toEqual([]);
}

async function readWorkbenchGeometry(page: Page) {
  return page.evaluate(() => {
    const rectangle = (selector: string) => {
      const element = document.querySelector<HTMLElement>(selector);
      if (!element) return null;
      const box = element.getBoundingClientRect();
      return {
        x: box.x,
        y: box.y,
        right: box.right,
        bottom: box.bottom,
        width: box.width,
        height: box.height,
      };
    };
    const workbench = document.querySelector<HTMLElement>('[data-slot="workbench"]');
    return {
      mode: workbench?.dataset.utilityPresentation ?? 'missing',
      gutter:
        document
          .querySelector<HTMLElement>('[data-slot="resizable-separator"]')
          ?.getBoundingClientRect().width ?? Number.NaN,
      solverGutter: Number.parseFloat(workbench?.dataset.workbenchGap ?? 'NaN'),
      viewport: {
        width: window.innerWidth,
        height: window.innerHeight,
        dpr: window.devicePixelRatio,
      },
      workbench: rectangle('[data-slot="workbench"]'),
      navigator: rectangle('[data-pane="navigator"]'),
      track: rectangle('[data-pane="browser"]'),
      inspector: rectangle('[data-pane="inspector"]'),
      player: rectangle('[data-slot="player-dock"]'),
      document: {
        width: document.documentElement.scrollWidth,
        height: document.documentElement.scrollHeight,
      },
    };
  });
}

async function readInspectorHeaderGeometry(page: Page) {
  return page.evaluate(() => {
    const selectors = [
      '[data-pane="inspector"]',
      '[role="region"][aria-label^="Utility:"]',
      '[data-slot="utility-header"]',
      '[data-slot="utility-header"] > button',
      '[data-slot="utility-header"] > button svg',
      '[role="tablist"][aria-label="Utility views"]',
      '[role="tablist"][aria-label="Utility views"] [role="tab"]:nth-of-type(1)',
      '[role="tablist"][aria-label="Utility views"] [role="tab"]:nth-of-type(2)',
      '[role="tablist"][aria-label="Utility views"] [role="tab"]:nth-of-type(3)',
      '[data-slot="scroll-area-viewport"][aria-label="Song details"] p',
      '#song-details-title',
    ];
    return Object.fromEntries(
      selectors.map((selector) => {
        const element = document.querySelector<HTMLElement>(selector);
        if (!element) return [selector, null];
        const rect = element.getBoundingClientRect();
        const style = getComputedStyle(element);
        return [
          selector,
          {
            x: rect.x,
            right: rect.right,
            y: rect.y,
            height: rect.height,
            width: rect.width,
            flex: style.flex,
            color: style.color,
            borderTopWidth: style.borderTopWidth,
            borderTopColor: style.borderTopColor,
            borderBottomWidth: style.borderBottomWidth,
            borderBottomStyle: style.borderBottomStyle,
            borderBottomColor: style.borderBottomColor,
          },
        ];
      }),
    ) as InspectorHeaderGeometry;
  });
}

async function readInspectorTabTextAlignment(page: Page) {
  return page.evaluate(() =>
    Array.from(
      document.querySelectorAll<HTMLElement>(
        '[role="tablist"][aria-label="Utility views"] [role="tab"]',
      ),
    ).map((tab) => {
      const range = document.createRange();
      range.selectNodeContents(tab);
      const text = range.getBoundingClientRect();
      const button = tab.getBoundingClientRect();
      const label = tab.firstElementChild;
      const content = label?.getBoundingClientRect();
      const style = getComputedStyle(tab);
      return {
        label: tab.textContent?.trim() ?? '',
        xOffset: text.x + text.width / 2 - (button.x + button.width / 2),
        yOffset: text.y + text.height / 2 - (button.y + button.height / 2),
        textRect: { x: text.x, y: text.y, width: text.width, height: text.height },
        tabRect: { x: button.x, y: button.y, width: button.width, height: button.height },
        contentRect: content
          ? { x: content.x, y: content.y, width: content.width, height: content.height }
          : null,
        labelClientWidth: label instanceof HTMLElement ? label.clientWidth : 0,
        labelScrollWidth: label instanceof HTMLElement ? label.scrollWidth : 0,
        paddingInlineStart: style.paddingInlineStart,
        paddingInlineEnd: style.paddingInlineEnd,
        font: `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`,
      };
    }),
  );
}

async function expectInspectorGeometry(page: Page, mode: 'docked' | 'overlay') {
  if (mode === 'overlay') {
    await expect
      .poll(() =>
        page
          .locator('[data-pane="inspector"]')
          .evaluate((element) => getComputedStyle(element).translate),
      )
      .toBe('none');
  }
  const geometry = await readWorkbenchGeometry(page);
  expect(geometry.mode).toBe(mode);
  expect(geometry.workbench).not.toBeNull();
  expect(geometry.navigator).not.toBeNull();
  expect(geometry.track).not.toBeNull();
  expect(geometry.inspector).not.toBeNull();
  expect(geometry.player).not.toBeNull();
  if (
    !geometry.workbench ||
    !geometry.navigator ||
    !geometry.track ||
    !geometry.inspector ||
    !geometry.player
  ) {
    throw new Error('Workbench geometry is incomplete');
  }

  expect(geometry.solverGutter).toBe(geometry.gutter);

  expect(geometry.navigator.right).toBeLessThanOrEqual(geometry.track.x);
  expect(geometry.track.width).toBeGreaterThanOrEqual(420);
  expect(geometry.inspector.x).toBeGreaterThanOrEqual(geometry.workbench.x);
  expect(geometry.inspector.right).toBeLessThanOrEqual(geometry.workbench.right - geometry.gutter);
  expect(geometry.inspector.bottom).toBeLessThanOrEqual(
    geometry.workbench.bottom - geometry.gutter,
  );
  expect(geometry.document.width).toBeLessThanOrEqual(geometry.viewport.width);
  expect(geometry.document.height).toBeLessThanOrEqual(geometry.viewport.height);
  await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute('data-layout-fits', 'true');

  if (mode === 'docked') {
    expect(geometry.track.right).toBeLessThanOrEqual(geometry.inspector.x);
    expect(geometry.inspector.width).toBeGreaterThanOrEqual(280);
    await expect(page.getByRole('separator', { name: 'Resize utility pane' })).toBeVisible();
    await expect(page.locator('[data-pane="inspector"]')).not.toHaveAttribute(
      'data-presentation-mode',
      'overlay',
    );
  } else {
    expect(geometry.inspector.width).toBeGreaterThanOrEqual(280);
    expect(geometry.inspector.width).toBeLessThanOrEqual(400);
    expect(geometry.inspector.x).toBeLessThan(geometry.track.right);
    await expect(page.getByRole('separator', { name: 'Resize utility pane' })).toHaveCount(0);
    await expect(page.locator('[data-pane="inspector"]')).toHaveAttribute(
      'data-presentation-mode',
      'overlay',
    );
  }
  return geometry;
}

async function startMockPlayback(page: Page) {
  const player = page.getByRole('contentinfo', { name: 'Player controls' });
  await page
    .getByRole('row', { name: /Blue Bird/ })
    .locator('[data-track-title]')
    .click();
  await player.getByRole('button', { name: 'Play', exact: true }).click();
  const proceed = player.getByRole('button', { name: 'Proceed with current settings' });
  if (await proceed.isVisible().catch(() => false)) await proceed.click();
  await expect(player.getByText('Playing', { exact: true })).toBeVisible();
  return player;
}

test('Inspector presentation covers desktop sizes and Chromium-only narrow emulation', async ({
  page,
}) => {
  test.setTimeout(60_000);
  const supportedDesktopViewports = [
    { width: 1920, height: 1080 },
    { width: 1366, height: 768 },
    { width: 1024, height: 640 },
    { width: 900, height: 600 },
    { width: 800, height: 560 },
  ];
  // Playwright can emulate widths below Tauri's 800 px minimum; desktop resizing cannot reach them.
  const chromiumResponsiveFallbackViewports = [
    { width: 780, height: 540 },
    { width: 764, height: 540 },
    { width: 763, height: 540 },
    { width: 640, height: 448 },
  ];
  for (const viewport of [...supportedDesktopViewports, ...chromiumResponsiveFallbackViewports]) {
    await page.setViewportSize(viewport);
    await page.evaluate(() => window.localStorage.clear());
    await page.reload();

    const trigger = page.locator('button[aria-label$="utility panel"]');
    await trigger.click();
    await expect(trigger).toHaveAttribute('aria-expanded', 'true');
    const mode = expectedUtilityPresentation(viewport.width);
    await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
      'data-utility-presentation',
      mode,
    );
    const details = page.getByRole('region', { name: 'Utility: Song Details' });
    await expect(details).toBeVisible();
    await expectInspectorGeometry(page, mode);

    if ([640, 800, 1366].includes(viewport.width)) {
      await expectNoSeriousAccessibilityViolations(page);
    }

    await page.getByRole('tab', { name: 'Runtime' }).click();
    const diagnostics = page.getByRole('region', { name: 'Utility: Diagnostics' });
    await expect(diagnostics.locator('[data-slot="diagnostics-view"]')).toBeVisible();
    await expectInspectorGeometry(page, mode);
    await page.getByRole('tab', { name: 'Details' }).click();
    await expect(details).toBeVisible();
    await trigger.click();
    await expect(trigger).toHaveAttribute('aria-expanded', 'false');
    await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
      'data-utility-presentation',
      'closed',
    );
  }
});

test('Chromium fallback emulation keeps compact Inspector interactions usable', async ({
  page,
}) => {
  await page.setViewportSize({ width: 640, height: 448 });
  await page.goto('/');
  const trigger = page.locator('button[aria-label$="utility panel"]');
  const details = page.getByRole('region', { name: 'Utility: Song Details' });
  const grid = page.getByRole('grid', { name: 'Built-in Songs, page 1' });

  await trigger.focus();
  await page.keyboard.press('Enter');
  await expect(trigger).toHaveAttribute('aria-expanded', 'true');
  await expect(details.getByRole('tab', { name: 'Details' })).toBeFocused();
  await expect(details).not.toHaveAttribute('aria-modal');
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('region', { name: 'Utility: Diagnostics' })).toBeVisible();
  await page.keyboard.press('ArrowLeft');
  await expect(details).toBeVisible();
  const detailsTab = details.getByRole('tab', { name: 'Details' });
  await expect(detailsTab).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(details.getByRole('button', { name: 'Close utility' })).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(details.getByRole('tabpanel', { name: 'Details' })).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(details.getByRole('button', { name: 'Close utility' })).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(detailsTab).toBeFocused();

  const auroraTitle = page
    .getByRole('row', { name: /Aurora Landing/ })
    .locator('[data-track-title]');
  const auroraTitleBox = await auroraTitle.boundingBox();
  const inspectorBox = await page.locator('[data-pane="inspector"]').boundingBox();
  expect(auroraTitleBox).not.toBeNull();
  expect(inspectorBox).not.toBeNull();
  if (auroraTitleBox && inspectorBox) {
    expect(auroraTitleBox.x + auroraTitleBox.width / 2).toBeLessThan(inspectorBox.x);
  }
  await auroraTitle.click();
  await expect(page.getByRole('heading', { name: 'Aurora Landing' })).toBeVisible();
  await expect(details).toBeVisible();
  await expect(grid).toBeFocused();

  await page.setViewportSize({ width: 800, height: 560 });
  await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
    'data-utility-presentation',
    'docked',
  );
  await expect(grid).toBeFocused();
  await page.setViewportSize({ width: 640, height: 448 });
  await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
    'data-utility-presentation',
    'overlay',
  );
  await expect(grid).toBeFocused();

  await page.keyboard.press('Escape');
  await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
    'data-utility-presentation',
    'closed',
  );
  await expect(trigger).toHaveAttribute('aria-expanded', 'false');
  await expect(trigger).toBeFocused();

  await trigger.click();
  await expect(details.getByRole('tab', { name: 'Details' })).toBeFocused();
  await details.getByRole('button', { name: 'Close utility' }).click();
  await expect(trigger).toHaveAttribute('aria-expanded', 'false');
  await expect(trigger).toBeFocused();
  await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
    'data-utility-presentation',
    'closed',
  );

  await trigger.click();
  await expect(details).toBeVisible();
  await trigger.click();
  await expect(trigger).toHaveAttribute('aria-expanded', 'false');
  await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
    'data-utility-presentation',
    'closed',
  );
  await expect(trigger).toBeFocused();
});

test('Inspector header geometry stays stable at desktop and Chromium fallback widths', async ({
  page,
}, testInfo) => {
  for (const viewport of [
    { width: 1366, height: 768 },
    { width: 640, height: 448 },
  ]) {
    await page.setViewportSize(viewport);
    await page.goto('/');
    await page.evaluate(() => window.localStorage.clear());
    await page.reload();
    const trigger = page.locator('button[aria-label$="utility panel"]');
    await trigger.click();
    const inspector = page.locator('#utility-inspector');
    await expect(inspector).toBeVisible();
    await inspector.getByRole('tab', { name: 'Details' }).click();
    await expect(page.getByText('Select a song to view details.')).toBeVisible();
    const presentation = expectedUtilityPresentation(viewport.width);
    await expectInspectorGeometry(page, presentation);
    await page.mouse.move(0, 0);

    const measurements: Partial<
      Record<'empty' | 'selected' | 'cleared' | 'runtime' | 'network', InspectorHeaderGeometry>
    > = {};
    const tabTextAlignment: Partial<
      Record<
        'empty' | 'selected' | 'cleared' | 'runtime' | 'network',
        Awaited<ReturnType<typeof readInspectorTabTextAlignment>>
      >
    > = {};
    const record = async (state: 'empty' | 'selected' | 'cleared' | 'runtime' | 'network') => {
      const label = state === 'runtime' ? 'Runtime' : state === 'network' ? 'Network' : 'Details';
      const activeTab = inspector.getByRole('tab', { name: label });
      const inactiveLabel = state === 'runtime' ? 'Details' : 'Runtime';
      const inactiveTab = inspector.getByRole('tab', { name: inactiveLabel });
      const { foreground, textSecondary } = await page.evaluate(() => {
        const probe = document.createElement('span');
        document.body.append(probe);
        probe.style.color = 'var(--foreground)';
        const fg = getComputedStyle(probe).color;
        probe.style.color = 'var(--text-secondary)';
        const sec = getComputedStyle(probe).color;
        probe.remove();
        return { foreground: fg, textSecondary: sec };
      });
      await expect
        .poll(() => activeTab.evaluate((tab) => getComputedStyle(tab).color))
        .toBe(foreground);
      await expect
        .poll(() => inactiveTab.evaluate((tab) => getComputedStyle(tab).color))
        .toBe(textSecondary);
      await expect
        .poll(() =>
          page.evaluate(() => {
            const list = document.querySelector('[role="tablist"][aria-label="Utility views"]');
            const active = list?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]');
            if (!active) return false;
            return getComputedStyle(active).borderBottomWidth === '0px';
          }),
        )
        .toBe(true);
      measurements[state] = await readInspectorHeaderGeometry(page);
      tabTextAlignment[state] = await readInspectorTabTextAlignment(page);
      const geometryEvidence = {
        browser: await page.evaluate(() => navigator.userAgent),
        viewport,
        state,
        geometry: measurements[state],
        textAlignment: tabTextAlignment[state],
      };
      const round = (value: number) => Math.round(value * 100) / 100;
      const header = measurements[state]?.['[data-slot="utility-header"]'];
      const tabs = measurements[state]?.['[role="tablist"][aria-label="Utility views"]'];
      console.log(
        `[inspector-header-geometry] ${JSON.stringify({
          viewport: `${viewport.width}x${viewport.height}`,
          state,
          header: header && [header.x, header.y, header.width, header.height].map(round),
          tabs: tabs && [tabs.x, tabs.y, tabs.width, tabs.height].map(round),
          textOffsets: tabTextAlignment[state]?.map(({ label: tabLabel, xOffset, yOffset }) => ({
            label: tabLabel,
            x: round(xOffset),
            y: round(yOffset),
          })),
        })}`,
      );
      await testInfo.attach(`inspector-header-${state}.json`, {
        body: JSON.stringify(geometryEvidence, null, 2),
        contentType: 'application/json',
      });
    };
    await record('empty');

    const selectedRow = page.getByRole('row', { name: /Blue Bird/ });
    await selectedRow.locator('[data-track-title]').click();
    await expect(inspector.getByRole('heading', { name: 'Blue Bird' })).toBeVisible();
    await expectInspectorGeometry(page, presentation);
    await record('selected');

    await page.getByRole('searchbox', { name: 'Search Built-in Songs' }).fill('Moonlit');
    await expect(page.getByText('Select a song to view details.')).toBeVisible();
    await expectInspectorGeometry(page, presentation);
    await record('cleared');

    await inspector.getByRole('tab', { name: 'Runtime' }).click();
    await expect(page.getByRole('region', { name: 'Utility: Diagnostics' })).toBeVisible();
    await expectInspectorGeometry(page, presentation);
    await page.mouse.move(0, 0);
    await record('runtime');

    const geometryFor = (
      state: 'empty' | 'selected' | 'cleared' | 'runtime' | 'network',
      selector: string,
    ) => {
      const geometry = measurements[state]?.[selector];
      if (!geometry) throw new Error(`${selector} missing in ${state} Inspector state`);
      return geometry;
    };
    const baselineHeader = geometryFor('empty', '[data-slot="utility-header"]');
    const baselineTabs = geometryFor('empty', '[role="tablist"][aria-label="Utility views"]');
    const baselineClose = geometryFor('empty', '[data-slot="utility-header"] > button');
    const baselineCloseIcon = geometryFor('empty', '[data-slot="utility-header"] > button svg');
    const baselineSurface = geometryFor('empty', '[role="region"][aria-label^="Utility:"]');
    const baselineDetailsTab = geometryFor(
      'empty',
      '[role="tablist"][aria-label="Utility views"] [role="tab"]:nth-of-type(1)',
    );
    const baselineRuntimeTab = geometryFor(
      'empty',
      '[role="tablist"][aria-label="Utility views"] [role="tab"]:nth-of-type(2)',
    );
    const baselineNetworkTab = geometryFor(
      'empty',
      '[role="tablist"][aria-label="Utility views"] [role="tab"]:nth-of-type(3)',
    );
    const expectConnectedTabs = (
      state: 'empty' | 'selected' | 'cleared' | 'runtime' | 'network',
    ) => {
      const header = geometryFor(state, '[data-slot="utility-header"]');
      const tabs = geometryFor(state, '[role="tablist"][aria-label="Utility views"]');
      const details = geometryFor(
        state,
        '[role="tablist"][aria-label="Utility views"] [role="tab"]:nth-of-type(1)',
      );
      const runtime = geometryFor(
        state,
        '[role="tablist"][aria-label="Utility views"] [role="tab"]:nth-of-type(2)',
      );
      const network = geometryFor(
        state,
        '[role="tablist"][aria-label="Utility views"] [role="tab"]:nth-of-type(3)',
      );
      expect(header.height).toBe(36);
      expect(header.borderBottomWidth).toBe('1px');
      expect(header.borderBottomStyle).toBe('solid');
      const frame = geometryFor(state, '[data-pane="inspector"]');
      expect(header.borderBottomColor).toBe(frame.borderTopColor);
      expect(
        Math.abs(details.x - tabs.x),
        `${state} first tab joins the outer frame without a leading inset`,
      ).toBeLessThanOrEqual(1);
      expect(
        Math.abs(details.y - header.y),
        `${state} connected tab starts top-flush with the Inspector header`,
      ).toBeLessThanOrEqual(1);
      expect(
        Math.abs(runtime.y - header.y),
        `${state} second connected tab starts top-flush with the Inspector header`,
      ).toBeLessThanOrEqual(1);
      expect(
        Math.abs(network.y - header.y),
        `${state} third connected tab starts top-flush with the Inspector header`,
      ).toBeLessThanOrEqual(1);
      expect(details.x).toBeLessThan(runtime.x);
      expect(runtime.x).toBeLessThan(network.x);
      expect(details.flex).toBe('0 0 auto');
      expect(runtime.flex).toBe('0 0 auto');
      expect(network.flex).toBe('0 0 auto');
      expect(Math.abs(details.width - baselineDetailsTab.width)).toBeLessThanOrEqual(1);
      expect(Math.abs(runtime.width - baselineRuntimeTab.width)).toBeLessThanOrEqual(1);
      expect(Math.abs(network.width - baselineNetworkTab.width)).toBeLessThanOrEqual(1);
      expect(network.right).toBeLessThanOrEqual(tabs.right);
      expect(Math.abs(details.y - runtime.y)).toBeLessThanOrEqual(1);
      expect(Math.abs(runtime.y - network.y)).toBeLessThanOrEqual(1);
      const selectedTab = state === 'runtime' ? runtime : state === 'network' ? network : details;
      const inactiveTab = state === 'runtime' || state === 'network' ? details : runtime;
      expect(selectedTab.color).toBe('rgb(226, 228, 232)');
      expect(inactiveTab.color).toBe('rgb(179, 181, 184)');
      if (state === 'network') {
        expect(network.color).toBe('rgb(226, 228, 232)');
      } else {
        expect(network.color).toBe('rgb(179, 181, 184)');
      }
      expect(selectedTab.borderTopWidth).toBe(frame.borderTopWidth);
      expect(selectedTab.borderTopColor).toBe(frame.borderTopColor);
      expect(selectedTab.borderBottomWidth).toBe('0px');
      const textAlignment = tabTextAlignment[state];
      expect(textAlignment).toHaveLength(3);
      for (const alignment of textAlignment ?? []) {
        expect(
          Math.abs(alignment.xOffset),
          `${state} tab text horizontal-center offset ${alignment.xOffset}; ${JSON.stringify(alignment)}`,
        ).toBeLessThanOrEqual(1.5);
        expect(
          Math.abs(alignment.yOffset),
          `${state} tab text vertical-center offset ${alignment.yOffset}`,
        ).toBeLessThanOrEqual(1.5);
        expect(
          alignment.paddingInlineStart,
          `${state} ${alignment.label} connected-tab start padding`,
        ).toBe('6px');
        expect(
          alignment.paddingInlineEnd,
          `${state} ${alignment.label} connected-tab end padding`,
        ).toBe('6px');
        expect(
          alignment.labelScrollWidth,
          `${state} ${alignment.label} label text does not clip`,
        ).toBeLessThanOrEqual(alignment.labelClientWidth);
        expect(alignment.contentRect).not.toBeNull();
        expect(alignment.textRect.width).toBeLessThanOrEqual(alignment.contentRect?.width ?? 0);
      }
    };
    await expect(
      inspector.getByRole('tablist', { name: 'Utility views' }).getByRole('tab'),
    ).toHaveText(['Details', 'Runtime', 'Network']);
    expectConnectedTabs('empty');
    for (const state of ['selected', 'cleared', 'runtime'] as const) {
      const header = geometryFor(state, '[data-slot="utility-header"]');
      const tabs = geometryFor(state, '[role="tablist"][aria-label="Utility views"]');
      const close = geometryFor(state, '[data-slot="utility-header"] > button');
      const closeIcon = geometryFor(state, '[data-slot="utility-header"] > button svg');
      const surface = geometryFor(state, '[role="region"][aria-label^="Utility:"]');
      expect(Math.abs(header.x - baselineHeader.x)).toBeLessThanOrEqual(1);
      expect(Math.abs(header.y - baselineHeader.y)).toBeLessThanOrEqual(1);
      expect(Math.abs(header.width - baselineHeader.width)).toBeLessThanOrEqual(1);
      expect(Math.abs(header.height - baselineHeader.height)).toBeLessThanOrEqual(1);
      expect(Math.abs(tabs.x - baselineTabs.x)).toBeLessThanOrEqual(1);
      expect(Math.abs(tabs.y - baselineTabs.y)).toBeLessThanOrEqual(1);
      expect(Math.abs(tabs.height - baselineTabs.height)).toBeLessThanOrEqual(1);
      expect(Math.abs(tabs.width - baselineTabs.width)).toBeLessThanOrEqual(1);
      expect(Math.abs(close.x - baselineClose.x)).toBeLessThanOrEqual(1);
      expect(Math.abs(close.y - baselineClose.y)).toBeLessThanOrEqual(1);
      expect(Math.abs(closeIcon.x - baselineCloseIcon.x)).toBeLessThanOrEqual(1);
      expect(Math.abs(closeIcon.y - baselineCloseIcon.y)).toBeLessThanOrEqual(1);
      expect(Math.abs(close.width - 28)).toBeLessThanOrEqual(0.1);
      expect(Math.abs(close.height - 28)).toBeLessThanOrEqual(0.1);
      expect(Math.abs(surface.width - baselineSurface.width)).toBeLessThanOrEqual(1);
      expect(Math.abs(close.right - (header.right - 4))).toBeLessThanOrEqual(1);
      expect(Math.abs(tabs.x - header.x)).toBeLessThanOrEqual(1);
      expect(tabs.right).toBeLessThanOrEqual(close.x);
      expectConnectedTabs(state);
    }
    // The empty cue is centered; the populated Inspector starts at the top.
    expect(
      geometryFor('empty', '[data-slot="scroll-area-viewport"][aria-label="Song details"] p').y,
    ).toBeGreaterThan(geometryFor('selected', '#song-details-title').y + 80);
    const widthOverflow = await page.evaluate(() =>
      [
        '[role="region"][aria-label^="Utility:"]',
        '[data-slot="tabs-list"]',
        '[data-slot="utility-header"]',
        '[role="tablist"][aria-label="Utility views"]',
        '[data-slot="tabs-content"]',
      ].map((selector) => {
        const element = document.querySelector<HTMLElement>(selector);
        return element ? element.scrollWidth <= element.clientWidth + 1 : false;
      }),
    );
    expect(widthOverflow.every(Boolean)).toBe(true);

    await inspector.getByRole('tab', { name: 'Network' }).click();
    await expect(page.getByRole('region', { name: 'Utility: Network Inspector' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Start inspection' })).toBeVisible();
    await expectInspectorGeometry(page, presentation);
    await page.mouse.move(0, 0);
    await record('network');
    expectConnectedTabs('network');
    const networkHeader = geometryFor('network', '[data-slot="utility-header"]');
    const networkTabs = geometryFor('network', '[role="tablist"][aria-label="Utility views"]');
    const networkTabClose = geometryFor('network', '[data-slot="utility-header"] > button');
    expect(Math.abs(networkHeader.width - baselineHeader.width)).toBeLessThanOrEqual(1);
    expect(Math.abs(networkTabs.width - baselineTabs.width)).toBeLessThanOrEqual(1);
    expect(Math.abs(networkTabClose.x - baselineClose.x)).toBeLessThanOrEqual(1);
    const networkWidthOverflow = await page.evaluate(() =>
      [
        '[role="region"][aria-label^="Utility:"]',
        '[data-slot="tabs-list"]',
        '[data-slot="utility-header"]',
        '[role="tablist"][aria-label="Utility views"]',
        '[data-slot="tabs-content"]',
      ].map((selector) => {
        const element = document.querySelector<HTMLElement>(selector);
        return element ? element.scrollWidth <= element.clientWidth + 1 : false;
      }),
    );
    expect(networkWidthOverflow.every(Boolean)).toBe(true);
    const guideOpener = page.getByRole('button', { name: 'Playback guide' });
    await guideOpener.click();
    const guideDialog = page.getByRole('dialog', { name: 'Playback guide' });
    await expect(guideDialog.getByRole('heading', { name: 'Playback Guide' })).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(guideDialog).toBeHidden();
    await expect(guideOpener).toBeFocused();

    if (presentation === 'overlay') {
      await expect(inspector).not.toHaveAttribute('aria-modal');
      await expect(page.getByRole('row', { name: /Moonlit Village/ })).toBeVisible();
      await inspector.getByRole('tab', { name: 'Network' }).focus();
      await page.keyboard.press('Escape');
      await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
        'data-utility-presentation',
        'closed',
      );
      await expect(trigger).toBeFocused();
      await trigger.click();
      await expect(inspector).toBeVisible();
      await inspector.getByRole('button', { name: 'Close utility' }).click();
      await expect(trigger).toBeFocused();
      await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
        'data-utility-presentation',
        'closed',
      );
    }
  }
});

test('populated Network Inspector stays responsive and restores its scroll position', async ({
  page,
}) => {
  await page.setViewportSize({ width: 640, height: 448 });
  await page.goto('/?mockNetworkInspector=populated');
  await page.evaluate(() => window.localStorage.clear());
  await page.reload();
  await page.getByRole('button', { name: 'Open utility panel' }).click();
  const inspector = page.locator('#utility-inspector');
  await inspector.getByRole('tab', { name: 'Network' }).click();
  const network = inspector.getByRole('region', { name: 'Network Inspector' });
  await network.getByRole('button', { name: 'Start inspection' }).click();
  await expect(network.getByRole('status').first()).toHaveText('Observing');
  await expect(network.getByText('Remote TCP peers')).toBeVisible();
  await expect(network.getByText('[2001:db8::1]:443', { exact: true })).toBeVisible();
  await expect(network.getByText('Show remaining TCP peers · 22')).toBeVisible();

  await network.getByText('Show remaining TCP peers · 22').click();
  await network.getByText('About these connections').click();
  const viewport = network;
  const scrollArea = network.locator('xpath=..');
  await expect(viewport).toHaveCount(1);
  await expect(scrollArea).toHaveAttribute('data-slot', 'scroll-area');
  await expect(scrollArea.locator('[data-slot="scroll-area-viewport"]')).toHaveCount(1);
  await expect
    .poll(() => viewport.evaluate((element) => element.scrollHeight > element.clientHeight))
    .toBe(true);
  const networkBounds = await viewport.boundingBox();
  expect(networkBounds).not.toBeNull();
  if (networkBounds) {
    await page.mouse.move(
      networkBounds.x + networkBounds.width / 2,
      networkBounds.y + networkBounds.height / 2,
    );
    await page.mouse.wheel(0, 400);
  }
  await expect.poll(() => viewport.evaluate((element) => element.scrollTop)).toBeGreaterThan(100);
  const originalScrollTop = await viewport.evaluate((element) => element.scrollTop);

  await inspector.getByRole('tab', { name: 'Runtime' }).click();
  await expect(inspector).toHaveAttribute('aria-label', 'Utility: Diagnostics');
  await inspector.getByRole('tab', { name: 'Network' }).click();
  await expect(network.getByText('Last observed')).toBeVisible();
  await expect(network.getByRole('heading', { name: 'Local connection test' })).toHaveCount(0);
  const restoredScrollLimit = await viewport.evaluate(
    (element) => element.scrollHeight - element.clientHeight,
  );
  const expectedRestoredScrollTop = Math.min(originalScrollTop, restoredScrollLimit);
  await expect
    .poll(() => viewport.evaluate((element) => element.scrollTop))
    .toBeGreaterThanOrEqual(expectedRestoredScrollTop - 1);
  await expect
    .poll(() => viewport.evaluate((element) => element.scrollTop))
    .toBeLessThanOrEqual(expectedRestoredScrollTop + 1);

  const horizontalOverflow = await viewport.evaluate(
    (element) => element.scrollWidth - element.clientWidth,
  );
  expect(horizontalOverflow).toBeLessThanOrEqual(0);
  await page.emulateMedia({ forcedColors: 'active' });
  await expect
    .poll(() =>
      network
        .locator('xpath=..')
        .locator('[data-slot="scroll-area-scrollbar"]')
        .evaluate((element) => getComputedStyle(element).opacity),
    )
    .toBe('1');
  await expectNoSeriousAccessibilityViolations(page);
});

test('Playback Guide returns focus to its titlebar opener and keeps Escape within the dialog', async ({
  page,
}) => {
  await page.goto('/');
  const guideOpener = page.getByRole('button', { name: 'Playback guide' });
  await guideOpener.focus();
  await page.keyboard.press('Enter');
  const guideDialog = page.getByRole('dialog', { name: 'Playback guide' });
  await expect(guideDialog.getByRole('heading', { name: 'Playback Guide' })).toBeVisible();

  await page.keyboard.press('Escape');
  await expect(guideDialog).toBeHidden();
  await expect(guideOpener).toBeFocused();
  await expect(page.getByRole('row', { name: /Blue Bird/ })).toBeVisible();
});

test('compact Player Dock presents one readable dry-run status without moving transport controls', async ({
  page,
}) => {
  await page.setViewportSize({ width: 640, height: 448 });
  await page.goto('/?mockPlaybackDurationMs=120000&mockStartDelayMs=10');
  const player = page.getByRole('contentinfo', { name: 'Player controls' });
  await page.getByRole('row', { name: /Blue Bird/ }).click();
  await player.getByRole('button', { name: 'Play', exact: true }).click();
  const proceed = player.getByRole('button', { name: 'Proceed with current settings' });
  if (await proceed.isVisible().catch(() => false)) await proceed.click();
  const title = player.locator('[role="group"][aria-label^="Playback for"] strong');
  const status = player.locator('[data-slot="player-track-status"]');
  await expect(title).toHaveText('Blue Bird');
  await expect(status).toHaveText('Playing');
  await expect(player.locator('[data-slot="player-mode-badge"]')).toHaveCount(0);
  await expect(status).toHaveCount(1);
  await expect(player.getByText('Now Playing', { exact: true })).toHaveCount(0);

  await page.getByRole('row', { name: /Candle Run/ }).click();
  await expect(title).toHaveText('Blue Bird');
  await expect(status).toHaveText('Playing');
  await expect(page.getByRole('row', { name: /Candle Run/ })).toHaveAttribute(
    'aria-selected',
    'true',
  );
  await player.getByRole('button', { name: 'Stop', exact: true }).click();
  await expect(player.getByRole('button', { name: 'Play', exact: true })).toBeVisible();

  await player.getByRole('button', { name: 'Configure playback profile' }).click();
  await page
    .getByRole('dialog', { name: 'Playback profile' })
    .getByRole('button', { name: 'Test playback (no input)' })
    .click();

  await expect(title).toHaveText('Blue Bird');
  await expect(status).toHaveText('Playing');
  await expect(status).toHaveAttribute('aria-label', /no keyboard input is sent/i);
  await expect(player.locator('[data-slot="status-badge"][data-appearance="plain"]')).toHaveText(
    'Test mode',
  );
  await expect(
    player.locator('[data-slot="status-badge"][data-appearance="plain"]'),
  ).toHaveAttribute('aria-label', /no keyboard input is sent/i);
  await expect(status).toHaveCount(1);
  await expect(player.getByRole('button', { name: 'Pause' })).toBeVisible();
  await expect(player.getByRole('button', { name: 'Add to Liked Songs' })).toBeVisible();
  await expect(player.getByRole('button', { name: 'Auto Play' })).toBeVisible();
  await expect(player.getByRole('button', { name: 'Configure playback profile' })).toBeVisible();
  await expect(player.getByRole('button', { name: 'Open utility panel' })).toBeVisible();

  const geometry = await page.evaluate(() => {
    const getRect = (selector: string) => {
      const rect = document.querySelector(selector)?.getBoundingClientRect();
      return rect
        ? { x: rect.x, y: rect.y, right: rect.right, width: rect.width, height: rect.height }
        : null;
    };
    const statusElement = document.querySelector<HTMLElement>('[data-slot="player-track-status"]');
    const testModeElement = document.querySelector<HTMLElement>(
      '[data-slot="status-badge"][data-appearance="plain"]',
    );
    const progressElement = document.querySelector<HTMLElement>(
      '[data-slot="player-timeline"] progress',
    );
    return {
      dock: getRect('[data-slot="player-dock"]'),
      title: getRect('[role="group"][aria-label^="Playback for"] strong'),
      status: getRect('[data-slot="player-track-status"]'),
      transport: getRect('[data-slot="player-transport"]'),
      testModeMetrics: testModeElement
        ? { clientWidth: testModeElement.clientWidth, scrollWidth: testModeElement.scrollWidth }
        : null,
      progressStyles: progressElement
        ? {
            borderTopWidth: getComputedStyle(progressElement).borderTopWidth,
            overflow: getComputedStyle(progressElement).overflow,
            height: getComputedStyle(progressElement).height,
            alignSelf: getComputedStyle(progressElement).alignSelf,
          }
        : null,
      statusMetrics: statusElement
        ? {
            display: getComputedStyle(statusElement).display,
            whiteSpace: getComputedStyle(statusElement).whiteSpace,
            clientHeight: statusElement.clientHeight,
            scrollHeight: statusElement.scrollHeight,
            clientWidth: statusElement.clientWidth,
            scrollWidth: statusElement.scrollWidth,
          }
        : null,
      primary: getRect('[data-slot="player-transport"] [data-slot="primary-transport"]'),
    };
  });
  expect(geometry.dock?.height).toBe(76);
  expect(geometry.title).not.toBeNull();
  expect(geometry.status).not.toBeNull();
  expect(geometry.transport).not.toBeNull();
  expect(geometry.primary).not.toBeNull();
  if (geometry.title && geometry.status && geometry.transport && geometry.primary) {
    expect(geometry.status.y).toBeGreaterThan(geometry.title.y);
    expect(geometry.status.y + geometry.status.height).toBeLessThanOrEqual(
      geometry.dock!.y + geometry.dock!.height,
    );
    expect(geometry.status.right).toBeLessThanOrEqual(geometry.transport.x);
    expect(geometry.primary.x + geometry.primary.width / 2).toBeCloseTo(
      geometry.transport.x + geometry.transport.width / 2,
      0,
    );
  }
  expect(geometry.statusMetrics?.display).not.toBe('grid');
  expect(geometry.statusMetrics?.whiteSpace).toBe('nowrap');
  expect(geometry.statusMetrics?.scrollHeight).toBeLessThanOrEqual(
    (geometry.statusMetrics?.clientHeight ?? 0) + 1,
  );
  expect(geometry.statusMetrics?.scrollWidth).toBeLessThanOrEqual(
    (geometry.statusMetrics?.clientWidth ?? 0) + 1,
  );
  expect(geometry.testModeMetrics?.scrollWidth).toBeLessThanOrEqual(
    (geometry.testModeMetrics?.clientWidth ?? 0) + 1,
  );
  expect(geometry.progressStyles).toEqual({
    borderTopWidth: '0px',
    overflow: 'hidden',
    height: '4px',
    alignSelf: 'center',
  });
});

test('active Runtime tab and focus survive docked-to-overlay viewport transitions', async ({
  page,
}) => {
  await page.setViewportSize({ width: 800, height: 560 });
  await page.goto('/');
  const trigger = page.locator('button[aria-label$="utility panel"]');
  await trigger.click();
  await page.getByRole('tab', { name: 'Runtime' }).click();
  const diagnostics = page.getByRole('region', { name: 'Utility: Diagnostics' });
  const runtimeTab = diagnostics.getByRole('tab', { name: 'Runtime' });
  await expect(diagnostics).toBeVisible();
  await expect(runtimeTab).toBeFocused();

  await page.setViewportSize({ width: 640, height: 448 });
  await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
    'data-utility-presentation',
    'overlay',
  );
  await expect(diagnostics).toBeVisible();
  await expect(runtimeTab).toBeFocused();
  await expectInspectorGeometry(page, 'overlay');

  await page.setViewportSize({ width: 1366, height: 768 });
  await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
    'data-utility-presentation',
    'docked',
  );
  await expect(diagnostics).toBeVisible();
  await expect(runtimeTab).toBeFocused();
  await expectInspectorGeometry(page, 'docked');

  await trigger.click();
  await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
    'data-utility-presentation',
    'closed',
  );
  await expect(trigger).toHaveAttribute('aria-expanded', 'false');
  await trigger.click();
  const reopenedDiagnostics = page.getByRole('region', { name: 'Utility: Diagnostics' });
  await expect(reopenedDiagnostics).toBeVisible();
  await expect(reopenedDiagnostics.getByRole('tab', { name: 'Runtime' })).toHaveAttribute(
    'aria-selected',
    'true',
  );
  await expect(trigger).toBeFocused();

  await trigger.click();
  await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
    'data-utility-presentation',
    'closed',
  );
  await expect(trigger).toBeFocused();
});

test('resizing never rewrites persisted widths or the user open preference', async ({ page }) => {
  const viewports = [
    { width: 640, height: 448 },
    { width: 800, height: 560 },
    { width: 1366, height: 768 },
    { width: 780, height: 540 },
  ];

  for (const utilityOpen of [false, true]) {
    const preferences = {
      version: 5,
      navigatorPreference: 'expanded',
      expandedNavigatorWidth: 312,
      utilityWidth: 372,
      utilityOpen,
    };
    await page.evaluate(
      ({ key, value }) => window.localStorage.setItem(key, JSON.stringify(value)),
      { key: workbenchStorageKey, value: preferences },
    );
    await page.reload();
    const persistedBeforeResize = await page.evaluate(
      (key) => window.localStorage.getItem(key),
      workbenchStorageKey,
    );

    for (const viewport of viewports) {
      await page.setViewportSize(viewport);
      const expectedMode = utilityOpen ? expectedUtilityPresentation(viewport.width) : 'closed';
      await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
        'data-utility-presentation',
        expectedMode,
      );
      if (utilityOpen) {
        await expect(page.getByRole('region', { name: 'Utility: Song Details' })).toBeVisible();
      } else {
        await expect(page.locator('[data-pane="inspector"]')).toHaveCount(0);
      }
      await expect
        .poll(() => page.evaluate((key) => window.localStorage.getItem(key), workbenchStorageKey))
        .toBe(persistedBeforeResize);
    }
  }
});

test('Graphite overlay width is responsive and preserves docked width preferences', async ({
  page,
}) => {
  for (const utilityWidth of [280, 320, 380]) {
    await page.setViewportSize({ width: 1366, height: 768 });
    const preference = {
      version: 5,
      navigatorPreference: 'expanded',
      expandedNavigatorWidth: 240,
      utilityWidth,
      utilityOpen: true,
    };
    await page.evaluate(
      ({ key, value }) => window.localStorage.setItem(key, JSON.stringify(value)),
      { key: workbenchStorageKey, value: preference },
    );
    await page.reload();
    await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
      'data-utility-presentation',
      'docked',
    );
    const dockedPane = page.locator('[data-pane="inspector"]');
    await expect(dockedPane).toBeVisible();
    await expect
      .poll(() => dockedPane.evaluate((element) => element.getBoundingClientRect().width))
      .toBe(utilityWidth);
    const preferenceBeforeOverlay = await page.evaluate(
      (key) => window.localStorage.getItem(key),
      workbenchStorageKey,
    );

    await page.setViewportSize({ width: 640, height: 448 });
    await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
      'data-utility-presentation',
      'overlay',
    );
    await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
      'data-workbench-width',
      '640',
    );
    await expect
      .poll(() => dockedPane.evaluate((element) => element.getBoundingClientRect().width))
      .toBe(288);
    await expect(page.getByRole('region', { name: 'Utility: Song Details' })).toBeVisible();
    await expect
      .poll(() => page.evaluate((key) => window.localStorage.getItem(key), workbenchStorageKey))
      .toBe(preferenceBeforeOverlay);

    await page.setViewportSize({ width: 1366, height: 768 });
    await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
      'data-utility-presentation',
      'docked',
    );
    await expect
      .poll(() => dockedPane.evaluate((element) => element.getBoundingClientRect().width))
      .toBe(utilityWidth);
    await expect
      .poll(() => page.evaluate((key) => window.localStorage.getItem(key), workbenchStorageKey))
      .toBe(preferenceBeforeOverlay);
  }
});

test('long Song Details content scrolls independently in the compact overlay', async ({ page }) => {
  await page.setViewportSize({ width: 640, height: 448 });
  await page.goto('/');
  for (let pageNumber = 2; pageNumber <= 5; pageNumber += 1) {
    await page.getByRole('button', { name: 'Next page' }).click();
    await expect(
      page.getByRole('grid', { name: `Built-in Songs, page ${pageNumber}` }),
    ).toBeVisible();
  }
  const trackTable = page.locator('[data-track-table-viewport]');
  await trackTable.evaluate((element) => {
    const rowPitch =
      element.querySelector<HTMLElement>('[data-slot="track-row"]')?.getBoundingClientRect()
        .height || 40;
    element.scrollTop = 95 * rowPitch;
    element.dispatchEvent(new Event('scroll'));
  });
  const longTitle = /A sheet with an intentionally long title/;
  const longRow = page.getByRole('row', { name: longTitle });
  await expect(longRow).toBeVisible();
  await longRow.locator('[data-track-title]').click();
  await page.locator('button[aria-label$="utility panel"]').click();

  const details = page.getByRole('region', { name: 'Utility: Song Details' });
  await expect(details.getByRole('heading', { name: longTitle })).toBeVisible();
  await expect(
    details.getByText(/This intentionally long timing-risk explanation verifies wrapping/),
  ).toBeVisible();
  await expectNoSeriousAccessibilityViolations(page);
  const detailsContent = details.locator('[data-song-details]');
  const contentSize = await detailsContent.evaluate((element) => ({
    clientWidth: element.clientWidth,
    scrollWidth: element.scrollWidth,
    clientHeight: element.clientHeight,
    scrollHeight: element.scrollHeight,
    trackScrollTop:
      document.querySelector<HTMLElement>('[data-track-table-viewport]')?.scrollTop ?? 0,
  }));
  expect(contentSize.scrollWidth).toBeLessThanOrEqual(contentSize.clientWidth);
  expect(contentSize.scrollHeight).toBeGreaterThan(contentSize.clientHeight);
  const inspectorScrollbar = details.locator('[data-slot="scroll-area-scrollbar"]');
  await page.mouse.move(0, 0);
  await expect(inspectorScrollbar).toHaveCSS('opacity', '0');
  await details.locator('[data-slot="utility-header"]').hover();
  await expect(inspectorScrollbar).toHaveCSS('opacity', '1');
  await expect(inspectorScrollbar).toHaveCSS('pointer-events', 'auto');
  await detailsContent.focus();
  await expect(detailsContent).toBeFocused();
  await page.keyboard.press('PageDown');
  await expect
    .poll(() => detailsContent.evaluate((element) => element.scrollTop), { timeout: 1_000 })
    .toBeGreaterThan(0);
  expect(await trackTable.evaluate((element) => element.scrollTop)).toBe(
    contentSize.trackScrollTop,
  );
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(640);
  await expectInspectorGeometry(page, 'overlay');
});

test('compact Runtime retains live metrics, event history, trace export, and independent scrolling', async ({
  page,
}) => {
  await page.setViewportSize({ width: 640, height: 448 });
  await page.goto('/?mockPlaybackDurationMs=120000&mockStartDelayMs=10');
  const player = await startMockPlayback(page);
  const pause = player.getByRole('button', { name: 'Pause' });
  const resume = player.getByRole('button', { name: 'Resume' });
  for (let transition = 0; transition < 10; transition += 1) {
    await pause.click();
    await expect(resume).toBeVisible();
    await resume.click();
    await expect(pause).toBeVisible();
  }
  const playerBeforeInspector = await player.boundingBox();
  const trigger = page.locator('button[aria-label$="utility panel"]');
  await trigger.click();
  const details = page.getByRole('region', { name: 'Utility: Song Details' });
  await expect(details.getByRole('tab', { name: 'Details' })).toBeFocused();
  await page.keyboard.press('ArrowRight');

  const diagnostics = page.getByRole('region', { name: 'Utility: Diagnostics' });
  await expect(diagnostics.getByRole('tab', { name: 'Performance' })).toBeVisible();
  const senderSamples = diagnostics.getByText('Sender samples', { exact: true }).locator('..');
  await expect
    .poll(async () => Number(await senderSamples.locator('strong').textContent()))
    .toBeGreaterThan(3);
  await expect(senderSamples).toContainText(/[1-9]\d*/);
  await expect(diagnostics.getByText('Completion p95', { exact: true })).toBeVisible();

  const runtimeView = diagnostics
    .getByRole('tabpanel')
    .locator('[data-slot="scroll-area-viewport"]');
  const trackScrollTop = await page
    .locator('[data-track-table-viewport]')
    .evaluate((element) => element.scrollTop);
  const performanceSize = await runtimeView.evaluate((element) => ({
    clientHeight: element.clientHeight,
    scrollHeight: element.scrollHeight,
  }));
  expect(performanceSize.scrollHeight).toBeGreaterThan(performanceSize.clientHeight);
  await runtimeView.evaluate((element) => {
    element.scrollTop = element.scrollHeight;
  });
  expect(await runtimeView.evaluate((element) => element.scrollTop)).toBeGreaterThan(0);
  expect(
    await page.locator('[data-track-table-viewport]').evaluate((element) => element.scrollTop),
  ).toBe(trackScrollTop);

  await runtimeView.evaluate((element) => {
    element.scrollTop = 0;
  });
  await diagnostics.getByRole('tab', { name: 'Performance' }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(diagnostics.getByRole('img', { name: /SendInput pre-call lateness/ })).toBeVisible();
  await page.keyboard.press('ArrowRight');
  const eventPanel = diagnostics.getByRole('tabpanel');
  const eventScroll = eventPanel.locator('[data-slot="scroll-area-viewport"]');
  await expect(
    eventPanel.locator('li strong').filter({ hasText: 'playback.state_changed' }).first(),
  ).toBeVisible();
  const eventPanelSize = await eventScroll.evaluate((element) => ({
    clientHeight: element.clientHeight,
    scrollHeight: element.scrollHeight,
  }));
  expect(eventPanelSize.scrollHeight).toBeGreaterThan(eventPanelSize.clientHeight);
  await eventScroll.evaluate((element) => {
    element.scrollTop = element.scrollHeight;
  });
  expect(await eventScroll.evaluate((element) => element.scrollTop)).toBeGreaterThan(0);

  await runtimeView.evaluate((element) => {
    element.scrollTop = 0;
  });
  const [traceDownload] = await Promise.all([
    page.waitForEvent('download'),
    diagnostics.getByRole('button', { name: 'Export sender metadata' }).click(),
  ]);
  expect(traceDownload.suggestedFilename()).toBe('sky-sender-trace.json');

  await expectNoSeriousAccessibilityViolations(page);
  const playerAfterInspector = await player.boundingBox();
  expect(playerAfterInspector).toEqual(playerBeforeInspector);
  await expectInspectorGeometry(page, 'overlay');

  await page.keyboard.press('Escape');
  await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
    'data-utility-presentation',
    'closed',
  );
  await expect(trigger).toBeFocused();
});

test('compact Inspector exit is inert, survives a quick reopen, and cleans up after transition end', async ({
  page,
}) => {
  await page.setViewportSize({ width: 640, height: 448 });
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto('/');

  const trigger = page.locator('button[aria-label$="utility panel"]');
  await trigger.click();
  const pane = page.locator('[data-pane="inspector"]');
  await expect(page.getByRole('region', { name: 'Utility: Song Details' })).toBeVisible();
  const transitionProperties = await pane.evaluate(
    (element) => getComputedStyle(element).transitionProperty,
  );
  expect(transitionProperties).toContain('opacity');
  expect(transitionProperties).toContain('translate');

  await pane.getByRole('button', { name: 'Close utility' }).click();
  expect(await pane.count()).toBe(1);
  await expect(trigger).toHaveAttribute('aria-expanded', 'false');
  await expect(pane).toHaveAttribute('aria-hidden', 'true');
  await expect(pane).toHaveAttribute('inert', '');
  await expect(pane).toHaveAttribute('data-open', 'false');
  await expect(trigger).toBeFocused();

  await page.evaluate(() => {
    document.querySelector<HTMLButtonElement>('button[aria-label="Open utility panel"]')?.click();
  });
  await expect(trigger).toHaveAttribute('aria-expanded', 'true');
  await expect(pane).toHaveAttribute('aria-hidden', 'false');
  await expect(pane).not.toHaveAttribute('inert');
  await expect(pane).toHaveAttribute('data-open', 'true');

  await pane.getByRole('button', { name: 'Close utility' }).click();
  await expect(pane).toHaveAttribute('data-open', 'false');
  await expect(pane).toHaveCount(0);
  await expect(trigger).toBeFocused();
});

test('compact Inspector skips exit movement when reduced motion is requested', async ({ page }) => {
  await page.setViewportSize({ width: 640, height: 448 });
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/');

  const trigger = page.locator('button[aria-label$="utility panel"]');
  await trigger.click();
  const pane = page.locator('[data-pane="inspector"]');
  await expect(pane).toBeVisible();
  await pane.getByRole('button', { name: 'Close utility' }).click();
  await expect(pane).toHaveCount(0);
  await expect(trigger).toBeFocused();
});

test('Chromium fallback emulation stays usable at DPR 1.25', async ({ browser, page }) => {
  // Playwright's DPR setting is browser emulation, not Windows DPI or native-window evidence.
  const baseUrl = new URL('/', page.url()).toString();
  const context = await browser.newContext({
    viewport: { width: 640, height: 448 },
    deviceScaleFactor: 1.25,
  });
  try {
    const scaledPage = await context.newPage();
    await scaledPage.goto(baseUrl);
    await scaledPage.locator('button[aria-label$="utility panel"]').click();
    const geometry = await expectInspectorGeometry(scaledPage, 'overlay');
    expect(geometry.viewport).toEqual({ width: 640, height: 448, dpr: 1.25 });
    await expect(scaledPage.getByRole('region', { name: 'Utility: Song Details' })).toBeVisible();
    await expectNoSeriousAccessibilityViolations(scaledPage);
  } finally {
    await context.close();
  }
});
