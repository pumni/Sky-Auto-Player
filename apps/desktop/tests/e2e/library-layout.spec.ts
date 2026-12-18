import { expect, test } from '@playwright/test';
import { palettes, selectPalette } from './testHelpers';

test.beforeEach(async ({ page }) => {
  await page.goto('/');
});

test('shared Library and Track Browser geometry stays fixed across palettes', async ({ page }) => {
  test.setTimeout(120_000);
  const navigator = page.getByRole('navigation', { name: 'Library' });
  for (const name of ['Geometry playlist one', 'Geometry playlist two']) {
    await navigator.locator('[data-slot="library-add-button"]').click();
    const dialog = page.getByRole('dialog', { name: 'New playlist' });
    await dialog.getByLabel('Playlist name').fill(name);
    await dialog.getByRole('button', { name: 'Create', exact: true }).click();
    await expect(navigator.getByRole('button', { name, exact: true })).toBeVisible();
  }
  await navigator.getByRole('button', { name: /^Built-in Songs/ }).click();
  await expect(page.getByRole('heading', { name: 'Built-in Songs' })).toBeVisible();
  for (const palette of palettes) {
    await page.setViewportSize({ width: 1366, height: 768 });
    await selectPalette(page, palette);
    const expanded = await page.evaluate(() => {
      const rect = (element: Element | null) => {
        if (!(element instanceof Element)) throw new Error('Expected layout element is missing');
        const box = element.getBoundingClientRect();
        return { x: box.x, y: box.y, right: box.right, width: box.width, height: box.height };
      };
      const navigator = document.querySelector<HTMLElement>('[data-slot="library-navigator"]');
      const navigatorPane = document.querySelector('[data-pane="navigator"]');
      const heading = document.querySelector<HTMLElement>(
        '[data-slot="library-navigator-heading"]',
      );
      const primaryItems = document.querySelector('[data-slot="library-primary-items"]');
      const rows = Array.from(
        document.querySelectorAll<HTMLElement>(
          '[data-slot="library-primary-items"] [data-slot="library-nav-item"], [data-slot="playlist-nav-item"]',
        ),
      ).map((row) => {
        const item = row.matches('[data-slot="playlist-nav-item"]')
          ? row.querySelector('[data-slot="library-nav-item"]')
          : row;
        return {
          row: rect(row),
          icon: rect(item?.querySelector('[data-slot="library-nav-icon"]') ?? null),
          svg: rect(item?.querySelector('[data-slot="library-nav-icon"] svg') ?? null),
          label: rect(item?.querySelector('[data-slot="library-nav-label"]') ?? null),
        };
      });
      if (!navigator || !heading || !primaryItems) throw new Error('Library layout is incomplete');
      const navigatorStyle = getComputedStyle(navigator);
      const headingStyle = getComputedStyle(heading);
      return {
        navigator: rect(navigatorPane),
        navigatorPadding: [
          navigatorStyle.paddingTop,
          navigatorStyle.paddingRight,
          navigatorStyle.paddingBottom,
          navigatorStyle.paddingLeft,
        ],
        headingMinHeight: headingStyle.minHeight,
        headingMarginBottom: headingStyle.marginBottom,
        primaryRowGap: getComputedStyle(primaryItems).rowGap,
        rows,
        trackHeader: rect(document.querySelector('[data-slot="track-browser-header"]')),
        columnHeader: rect(document.querySelector('[role="row"][aria-rowindex="1"]')),
        firstSong: rect(document.querySelector('[data-slot="track-row"]')),
        documentWidth: document.documentElement.scrollWidth,
      };
    });
    expect(expanded.navigator.width).toBe(240);
    expect(expanded.navigatorPadding).toEqual(['0px', '3px', '8px', '3px']);
    expect(expanded.headingMinHeight).toBe('36px');
    expect(expanded.headingMarginBottom).toBe('12px');
    expect(expanded.primaryRowGap).toBe('4px');
    expect(expanded.rows).toHaveLength(4);
    for (const row of expanded.rows) {
      expect(row.row.height).toBe(40);
      expect(row.icon.width).toBe(38);
      expect(row.svg.width).toBe(24);
      expect(row.svg.height).toBe(24);
      expect(
        Math.abs(row.svg.x + row.svg.width / 2 - (expanded.navigator.x + 24)),
      ).toBeLessThanOrEqual(1);
      expect(Math.abs(row.label.x - (row.icon.x + 38))).toBeLessThanOrEqual(1);
    }
    expect(expanded.trackHeader.height).toBe(36);
    expect(expanded.columnHeader.height).toBe(32);
    expect(expanded.firstSong.height).toBe(40);
    expect(expanded.firstSong.y).toBeCloseTo(expanded.columnHeader.y + 32, 0);
    expect(expanded.documentWidth).toBeLessThanOrEqual(1366);

    await page.setViewportSize({ width: 640, height: 448 });
    await expect(page.locator('[data-pane="navigator"]')).toHaveAttribute('data-collapsed', 'true');
    const compact = await page.evaluate(() => {
      const pane = document.querySelector<HTMLElement>('[data-pane="navigator"]');
      if (!pane) throw new Error('Collapsed Library pane is missing');
      const paneRect = pane.getBoundingClientRect();
      const tiles = [
        'button[aria-label="Collapse library navigator"], button[aria-label="Expand library navigator"]',
        '[data-slot="library-nav-item"]',
        '[data-slot="library-add-button"][data-collapsed="true"]',
        '[data-slot="collapsed-playlist-tile"]',
      ].flatMap((selector) =>
        Array.from(document.querySelectorAll<HTMLElement>(selector)).map((element) => {
          const box = element.getBoundingClientRect();
          const hit = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2);
          return {
            x: box.x,
            width: box.width,
            height: box.height,
            targeted: hit === element || (hit !== null && element.contains(hit)),
          };
        }),
      );
      return {
        paneWidth: paneRect.width,
        paneCenterX: paneRect.x + paneRect.width / 2,
        tiles,
        headerHeight: document
          .querySelector('[data-slot="track-browser-header"]')
          ?.getBoundingClientRect().height,
        documentWidth: document.documentElement.scrollWidth,
      };
    });
    expect(compact.paneWidth).toBe(48);
    expect(compact.tiles).toHaveLength(6);
    for (const tile of compact.tiles) {
      expect(tile.width).toBe(40);
      expect(tile.height).toBe(40);
      expect(Math.abs(tile.x + tile.width / 2 - compact.paneCenterX)).toBeLessThanOrEqual(1);
      expect(tile.targeted).toBe(true);
    }
    expect(compact.headerHeight).toBe(36);
    expect(compact.documentWidth).toBeLessThanOrEqual(640);
  }
});

test('Graphite workspace header follows the Track Browser width without changing row height', async ({
  page,
}) => {
  for (const viewport of [
    { width: 1366, height: 768 },
    { width: 800, height: 560 },
    { width: 640, height: 448 },
  ]) {
    await page.setViewportSize(viewport);
    await expect(page.locator('[data-slot="track-browser-header"]')).toBeVisible();
    await expect(page.locator('[data-slot="track-row"]').first()).toBeVisible();
    const geometry = await page.evaluate(() => {
      const rect = (selector: string) => {
        const element = document.querySelector<HTMLElement>(selector);
        if (!element) return null;
        const { x, y, width, height, right, bottom } = element.getBoundingClientRect();
        return { x, y, width, height, right, bottom };
      };
      const style = (selector: string) => {
        const element = document.querySelector<HTMLElement>(selector);
        if (!element) return null;
        const computed = getComputedStyle(element);
        return {
          background: computed.backgroundColor,
          color: computed.color,
          fontSize: computed.fontSize,
          lineHeight: computed.lineHeight,
          fontWeight: computed.fontWeight,
          alignItems: computed.alignItems,
          borderBottomWidth: computed.borderBottomWidth,
          borderBottomColor: computed.borderBottomColor,
        };
      };
      const browser = document.querySelector<HTMLElement>('[data-pane="browser"]');
      const tableHeader = document.querySelector<HTMLElement>('[role="row"][aria-rowindex="1"]');
      const divider = (() => {
        if (!tableHeader) return null;
        const headerStyle = getComputedStyle(tableHeader);
        const ruleStyle = getComputedStyle(tableHeader, '::after');
        return {
          height: ruleStyle.height,
          backgroundColor: ruleStyle.backgroundColor,
          left: Number.parseFloat(ruleStyle.left),
          right: Number.parseFloat(ruleStyle.right),
          width: Number.parseFloat(ruleStyle.width),
          headerWidth: tableHeader.getBoundingClientRect().width,
          paddingLeft: Number.parseFloat(headerStyle.paddingLeft),
          paddingRight: Number.parseFloat(headerStyle.paddingRight),
        };
      })();
      return {
        divider,
        viewportWidth: innerWidth,
        browserWidth: browser?.clientWidth ?? 0,
        browserScrollWidth: browser?.scrollWidth ?? 0,
        documentWidth: document.documentElement.scrollWidth,
        header: rect('[data-slot="track-browser-header"]'),
        source: rect('[data-slot="track-browser-header"] h1'),
        title: rect('[data-slot="track-browser-header"] h1'),
        count: rect('[data-slot="track-browser-count"]'),
        columnHeader: rect('[role="row"][aria-rowindex="1"]'),
        firstSong: rect('[data-slot="track-row"]'),
        headingTag: document.querySelector('[data-slot="track-browser"] h1')?.tagName ?? null,
        headerTablists: document.querySelectorAll(
          '[data-slot="track-browser-header"] [role="tablist"]',
        ).length,
        headerStyle: style('[data-slot="track-browser-header"]'),
        sourceStyle: style('[data-slot="track-browser-header"] h1'),
        titleStyle: style('[data-slot="track-browser-header"] h1'),
        countStyle: style('[data-slot="track-browser-count"]'),
        headingContentStyle: style('[data-slot="track-browser-heading-content"]'),
        browserStyle: style('[data-pane="browser"]'),
        columnStyle: style('[role="row"][aria-rowindex="1"]'),
      };
    });

    expect(geometry.header).not.toBeNull();
    expect(geometry.source).not.toBeNull();
    expect(geometry.title).not.toBeNull();
    expect(geometry.count).not.toBeNull();
    expect(geometry.columnHeader).not.toBeNull();
    expect(geometry.firstSong).not.toBeNull();
    if (
      !geometry.header ||
      !geometry.source ||
      !geometry.title ||
      !geometry.count ||
      !geometry.columnHeader ||
      !geometry.firstSong
    ) {
      throw new Error('Graphite workspace header geometry is incomplete');
    }

    expect(geometry.header.height).toBe(36);
    expect(geometry.columnHeader.height).toBe(32);
    expect(geometry.firstSong.height).toBe(40);
    expect(geometry.firstSong.y).toBeCloseTo(geometry.columnHeader.bottom, 0);
    expect(geometry.headingContentStyle?.alignItems).toBe('baseline');
    expect(geometry.headingTag).toBe('H1');
    expect(geometry.headerTablists).toBe(0);
    expect(geometry.headerStyle?.background).toBe('rgb(18, 19, 20)');
    expect(geometry.sourceStyle?.background).toBe('rgba(0, 0, 0, 0)');
    expect(geometry.sourceStyle?.color).toBe('rgb(214, 216, 220)');
    expect(geometry.titleStyle?.fontSize).toBe('14px');
    expect(geometry.titleStyle?.lineHeight).toBe('20px');
    expect(geometry.titleStyle?.fontWeight).toBe('600');
    expect(geometry.countStyle?.fontSize).toBe('12px');
    expect(geometry.browserStyle?.background).toBe('rgb(18, 19, 20)');
    expect(geometry.columnStyle?.background).toBe('rgb(18, 19, 20)');
    expect(geometry.columnStyle?.borderBottomWidth).toBe('0px');
    expect(geometry.divider).not.toBeNull();
    if (!geometry.divider) throw new Error('Graphite inset column divider is missing');
    expect(geometry.divider.height).toBe('1px');
    expect(geometry.divider.backgroundColor).toBe('rgb(42, 43, 44)');
    expect(geometry.divider.left).toBeCloseTo(geometry.divider.paddingLeft, 1);
    expect(geometry.divider.right).toBeCloseTo(geometry.divider.paddingRight, 1);
    expect(geometry.divider.left + geometry.divider.width + geometry.divider.right).toBeCloseTo(
      geometry.divider.headerWidth,
      1,
    );
    expect(geometry.browserScrollWidth).toBeLessThanOrEqual(geometry.browserWidth);
    expect(geometry.documentWidth).toBeLessThanOrEqual(viewport.width);
    await expect(page.getByRole('heading', { name: 'Built-in Songs' })).toBeVisible();
    await expect(page.getByText('500 songs', { exact: true })).toBeVisible();
  }

  await page.setViewportSize({ width: 1366, height: 768 });
  const browserPane = page.locator('[data-pane="browser"]');
  const previousFlex = await browserPane.evaluate((element) => element.style.flex);
  await browserPane.evaluate((element) => {
    element.style.flex = '0 0 520px';
  });
  await expect
    .poll(() => browserPane.evaluate((element) => element.clientWidth))
    .toBeLessThanOrEqual(520);
  await expect(page.locator('[data-slot="track-browser-header"]')).toHaveCSS('height', '36px');
  await expect(page.locator('[data-slot="track-browser-header"] h1')).toHaveCSS(
    'font-size',
    '14px',
  );
  await browserPane.evaluate((element, flex) => {
    element.style.flex = flex;
  }, previousFlex);
});

test('collapsed Library rail stays compact and keyboard-accessible at 800 and 640 widths', async ({
  page,
}) => {
  await page.setViewportSize({ width: 800, height: 560 });
  await page.goto('/');
  const navigator = page.getByRole('navigation', { name: 'Library' });
  const collapseButton = navigator.locator(
    'button[aria-label="Collapse library navigator"], button[aria-label="Expand library navigator"]',
  );
  await collapseButton.click();
  await expect(collapseButton).not.toHaveAttribute('aria-pressed');
  await expect(navigator.getByRole('button', { name: 'Expand library navigator' })).toBeVisible();
  await expect(navigator.getByRole('button', { name: 'Create playlist' })).toBeVisible();
  await expect(navigator.getByRole('button', { name: 'Built-in Songs' })).toBeVisible();
  await expect(navigator.getByRole('button', { name: 'Liked Songs' })).toBeVisible();
  const primaryItems = navigator.locator('[data-slot="library-primary-items"]');
  const primaryText = primaryItems.locator(
    '[data-slot="library-nav-label"], [data-slot="library-nav-count"]',
  );
  const expectCollapsedText = async () => {
    await expect(primaryText).toHaveCount(4);
    for (const text of await primaryText.all()) {
      await expect(text).toHaveAttribute('aria-hidden', 'true');
      await expect(text).toBeHidden();
      await expect(text).toHaveCSS('visibility', 'hidden');
      await expect(text).toHaveCSS('opacity', '1');
    }
    await expect(
      navigator.getByRole('button', { name: 'Built-in Songs', exact: true }),
    ).toBeVisible();
    await expect(navigator.getByRole('button', { name: 'Liked Songs', exact: true })).toBeVisible();
  };
  await expectCollapsedText();
  const collapsedLayout = await page.evaluate(() => {
    const navigator = document.querySelector<HTMLElement>('[data-slot="library-navigator"]');
    const launchers = document.querySelector<HTMLElement>(
      '[data-slot="library-collapsed-playlists"]',
    );
    const footer = document.querySelector<HTMLElement>('[data-slot="library-navigator-footer"]');
    if (!navigator || !footer) throw new Error('Collapsed Library areas are missing');
    const navigatorStyle = getComputedStyle(navigator);
    const footerStyle = getComputedStyle(footer);
    const launcherStyle = launchers ? getComputedStyle(launchers) : null;
    return {
      paddingTop: navigatorStyle.paddingTop,
      paddingBottom: navigatorStyle.paddingBottom,
      launcherCount: navigator.querySelectorAll('[data-slot="library-collapsed-playlists"]').length,
      launcherItemCount:
        launchers?.querySelectorAll('[data-slot="collapsed-playlist-tile"]').length ?? 0,
      secondarySectionCount: navigator.querySelectorAll('[data-slot="library-secondary-sections"]')
        .length,
      launcherMarginTop: launcherStyle?.marginTop ?? null,
      launcherPaddingTop: launcherStyle?.paddingTop ?? null,
      footerPaddingTop: footerStyle.paddingTop,
    };
  });
  expect(collapsedLayout.paddingTop).toBe('0px');
  expect(collapsedLayout.paddingBottom).toBe('8px');
  expect(collapsedLayout.footerPaddingTop).toBe('8px');
  expect(collapsedLayout.secondarySectionCount).toBe(0);
  expect(collapsedLayout.launcherCount).toBe(1);
  expect(collapsedLayout.launcherItemCount).toBe(0);
  expect(collapsedLayout.launcherMarginTop).toBe('8px');
  expect(collapsedLayout.launcherPaddingTop).toBe('6px');
  await page.mouse.move(0, 0);
  await expect
    .poll(() =>
      collapseButton.evaluate((element) => {
        const style = getComputedStyle(element);
        return { color: style.color, background: style.backgroundColor };
      }),
    )
    .toEqual({
      color: 'rgb(164, 166, 170)',
      background: 'rgba(0, 0, 0, 0)',
    });
  await collapseButton.hover();
  await expect
    .poll(() =>
      collapseButton.evaluate((element) => {
        const style = getComputedStyle(element);
        return { color: style.color, background: style.backgroundColor };
      }),
    )
    .toEqual({
      color: 'rgb(174, 176, 180)',
      background: 'rgb(48, 49, 50)',
    });
  const pane = await page.locator('[data-pane="navigator"]').boundingBox();
  expect(pane).not.toBeNull();
  if (pane) {
    expect(Math.round(pane.width)).toBe(48);
    const tiles = await navigator
      .locator(
        '[data-slot="library-nav-item"], [data-slot="library-add-button"][data-collapsed="true"], button[aria-label="Collapse library navigator"], button[aria-label="Expand library navigator"]',
      )
      .evaluateAll((elements) =>
        elements.map((element) => {
          const rect = element.getBoundingClientRect();
          const hit = document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2);
          return {
            name: element.getAttribute('aria-label') ?? (element as HTMLElement).dataset.slot,
            className: (element as HTMLElement).className,
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
            hitTargeted: hit === element || (hit !== null && element.contains(hit)),
          };
        }),
      );
    expect(tiles.length).toBeGreaterThan(0);
    for (const tile of tiles) {
      expect(tile.width, JSON.stringify(tiles)).toBeCloseTo(40, 0);
      expect(tile.height).toBeCloseTo(40, 0);
      expect(Math.abs(tile.x + tile.width / 2 - (pane.x + pane.width / 2))).toBeLessThanOrEqual(1);
      expect(tile.hitTargeted).toBe(true);
    }
  }
  await page.keyboard.press('Tab');
  await collapseButton.evaluate((element) => element.focus());
  expect(await collapseButton.evaluate((element) => element.matches(':focus-visible'))).toBe(true);
  const collapseBounds = await collapseButton.boundingBox();
  const collapsedPaneBounds = await page.locator('[data-pane="navigator"]').boundingBox();
  expect(collapseBounds).not.toBeNull();
  expect(collapsedPaneBounds).not.toBeNull();
  if (collapseBounds && collapsedPaneBounds) {
    expect(collapseBounds.x - collapsedPaneBounds.x).toBeGreaterThanOrEqual(3);
    expect(
      collapsedPaneBounds.x + collapsedPaneBounds.width - collapseBounds.x - collapseBounds.width,
    ).toBeGreaterThanOrEqual(3);
  }
  expect(await collapseButton.evaluate((element) => getComputedStyle(element).outlineWidth)).toBe(
    '2px',
  );
  await expect(page.getByRole('contentinfo', { name: 'Player controls' })).toBeVisible();
  await expect(page.locator('[data-pane="inspector"]')).toHaveCount(0);

  await navigator.getByRole('button', { name: 'Expand library navigator' }).click();
  await expect(navigator.getByText('Your Library')).toBeVisible();
  await expect(primaryText).toHaveCount(4);
  for (const text of await primaryText.all()) {
    await expect(text).toBeVisible();
    await expect(text).not.toHaveAttribute('aria-hidden', 'true');
    await expect(text).toHaveCSS('opacity', '1');
  }
  await page.setViewportSize({ width: 640, height: 448 });
  await expect(page.locator('[data-pane="navigator"]')).toHaveAttribute('data-collapsed', 'true');
  await expect(navigator.getByRole('button', { name: 'Create playlist' })).toBeVisible();
  await expectCollapsedText();
  const compactPadding = await page
    .locator('[data-slot="library-navigator"]')
    .evaluate((element) => {
      const style = getComputedStyle(element);
      return [style.paddingTop, style.paddingBottom];
    });
  expect(compactPadding).toEqual(['0px', '8px']);
  const compactTileBounds = await navigator
    .locator(
      '[data-slot="library-nav-item"], [data-slot="library-add-button"][data-collapsed="true"], button[aria-label="Collapse library navigator"], button[aria-label="Expand library navigator"]',
    )
    .evaluateAll((elements) =>
      elements.map((element) => {
        const rect = element.getBoundingClientRect();
        return { width: rect.width, height: rect.height };
      }),
    );
  expect(compactTileBounds.length).toBeGreaterThan(0);
  for (const tile of compactTileBounds) {
    expect(tile.width).toBeCloseTo(40, 0);
    expect(tile.height).toBeCloseTo(40, 0);
  }
});

test('Graphite Library keeps its headings, rows, actions, dividers, and compact tiles aligned', async ({
  page,
}) => {
  await page.evaluate(() => {
    window.localStorage.setItem(
      'sky.ui.workbench.v5',
      JSON.stringify({
        version: 5,
        navigatorPreference: 'expanded',
        expandedNavigatorWidth: 240,
        utilityWidth: 320,
        utilityOpen: false,
      }),
    );
  });
  await page.setViewportSize({ width: 1366, height: 768 });
  await page.goto('/?mockPlaybackDurationMs=120000&mockStartDelayMs=10');
  const navigator = page.getByRole('navigation', { name: 'Library' });
  const createPlaylist = async (name: string) => {
    await navigator.locator('[data-slot="library-add-button"]').click();
    const dialog = page.getByRole('dialog', { name: 'New playlist' });
    await dialog.getByLabel('Playlist name').fill(name);
    await dialog.getByRole('button', { name: 'Create', exact: true }).click();
    await expect(navigator.getByRole('button', { name, exact: true })).toBeVisible();
  };
  await createPlaylist('Longest playlist title for alignment');
  await createPlaylist('Short list');
  const playlistActions = navigator.getByRole('button', { name: 'More actions for Short list' });
  await playlistActions.hover();
  await expect(playlistActions).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
  await expect(playlistActions).toHaveCSS('opacity', '1');
  await page.mouse.move(0, 0);

  const expanded = await page.evaluate(() => {
    const box = (element: Element | null) => {
      if (!(element instanceof HTMLElement)) throw new Error('Library geometry element is missing');
      const rect = element.getBoundingClientRect();
      return {
        x: rect.x,
        y: rect.y,
        right: rect.right,
        bottom: rect.bottom,
        width: rect.width,
        height: rect.height,
        centerX: rect.x + rect.width / 2,
      };
    };
    const pane = document.querySelector('[data-pane="navigator"]');
    const navigator = document.querySelector<HTMLElement>('[data-slot="library-navigator"]');
    const navigatorHeading = document.querySelector<HTMLElement>(
      '[data-slot="library-navigator-heading"]',
    );
    const heading = document.querySelector('[data-slot="library-navigator-heading"] h2');
    const sectionHeading = document.querySelector('[data-slot="library-section-heading"]');
    const headingActions = document.querySelector('[data-slot="library-heading-actions"]');
    const divider = document.querySelector('[data-slot="library-secondary-sections"]');
    const primaryItems = document.querySelector('[data-slot="library-primary-items"]');
    const footer = document.querySelector('[data-slot="library-navigator-footer"]');
    const rows = Array.from(
      document.querySelectorAll<HTMLElement>(
        '[data-slot="library-primary-items"] [data-slot="library-nav-item"], [data-slot="playlist-nav-item"]',
      ),
    ).map((row) => {
      const item = row.matches('[data-slot="playlist-nav-item"]')
        ? row.querySelector('[data-slot="library-nav-item"]')
        : row;
      const menu = row.querySelector('button[aria-label^="More actions for"]');
      return {
        row: box(row),
        icon: box(item?.querySelector('[data-slot="library-nav-icon"]') ?? null),
        label: box(item?.querySelector('[data-slot="library-nav-label"]') ?? null),
        menu: menu ? box(menu) : null,
      };
    });
    const paneBox = box(pane);
    if (!navigator || !navigatorHeading || !primaryItems) {
      throw new Error('Library navigator geometry is missing');
    }
    if (!divider) throw new Error('Library divider is missing');
    const navigatorStyle = getComputedStyle(navigator);
    const headingStyle = getComputedStyle(navigatorHeading);
    const dividerStyle = getComputedStyle(divider);
    const dividerBox = box(divider);
    return {
      pane: paneBox,
      navigatorInnerLeft:
        box(navigator).x + Number.parseFloat(getComputedStyle(navigator).paddingLeft),
      navigatorPadding: [
        navigatorStyle.paddingTop,
        navigatorStyle.paddingRight,
        navigatorStyle.paddingBottom,
        navigatorStyle.paddingLeft,
      ],
      headingStyle: {
        minHeight: headingStyle.minHeight,
        marginBottom: headingStyle.marginBottom,
        paddingTop: headingStyle.paddingTop,
        paddingRight: headingStyle.paddingRight,
        paddingBottom: headingStyle.paddingBottom,
        paddingLeft: headingStyle.paddingLeft,
      },
      dividerSpacing: {
        marginTop: dividerStyle.marginTop,
        paddingTop: dividerStyle.paddingTop,
      },
      primaryRowGap: getComputedStyle(primaryItems).rowGap,
      heading: box(heading),
      sectionHeading: box(sectionHeading),
      headingActions: box(headingActions),
      dividerInsets: [dividerBox.x - paneBox.x, paneBox.right - dividerBox.right],
      footerCenter: box(footer).centerX,
      rows,
    };
  });
  expect(expanded.navigatorPadding).toEqual(['0px', '3px', '8px', '3px']);
  expect(expanded.headingStyle).toEqual({
    minHeight: '36px',
    marginBottom: '12px',
    paddingTop: '0px',
    paddingRight: '4px',
    paddingBottom: '0px',
    paddingLeft: '0px',
  });
  expect(expanded.dividerSpacing).toEqual({ marginTop: '12px', paddingTop: '8px' });
  expect(expanded.primaryRowGap).toBe('4px');
  expect(Math.abs(expanded.footerCenter - expanded.pane.centerX)).toBeLessThanOrEqual(1);
  expect(expanded.dividerInsets).toHaveLength(2);
  const [firstDividerInset, secondDividerInset] = expanded.dividerInsets;
  if (firstDividerInset === undefined || secondDividerInset === undefined) {
    throw new Error('Expected two divider insets');
  }
  expect(Math.abs(firstDividerInset - secondDividerInset)).toBeLessThanOrEqual(1);
  expect(expanded.rows).toHaveLength(4);
  for (const row of expanded.rows) {
    expect(row.icon.width).toBeCloseTo(38, 0);
    expect(Math.abs(row.icon.x + row.icon.width / 2 - (expanded.pane.x + 24))).toBeLessThanOrEqual(
      1,
    );
    expect(Math.abs(row.label.x - (row.icon.x + 38))).toBeLessThanOrEqual(1);
  }
  for (const row of expanded.rows) expect(row.row.height).toBeCloseTo(40, 0);
  const playlistMenus = expanded.rows.map((row) => row.menu).filter((menu) => menu !== null);
  expect(playlistMenus).toHaveLength(2);
  for (const menu of playlistMenus) {
    expect(menu!.right).toBeLessThanOrEqual(expanded.pane.right);
  }

  const expectCollapsedGeometry = async () => {
    const compact = await page.evaluate(() => {
      const pane = document.querySelector<HTMLElement>('[data-pane="navigator"]');
      const heading = document.querySelector<HTMLElement>(
        '[data-slot="library-navigator-heading"]',
      );
      const launchers = document.querySelector<HTMLElement>(
        '[data-slot="library-collapsed-playlists"]',
      );
      const toggle = pane?.querySelector<HTMLElement>(
        'button[aria-label="Expand library navigator"]',
      );
      const firstNavItem = pane?.querySelector<HTMLElement>(
        '[data-slot="library-primary-items"] [data-slot="library-nav-item"]',
      );
      const selectors = [
        'button[aria-label="Collapse library navigator"], button[aria-label="Expand library navigator"]',
        '[data-slot="library-nav-item"]',
        '[data-slot="library-add-button"][data-collapsed="true"]',
      ];
      if (!pane || !heading || !toggle || !firstNavItem) {
        throw new Error('Collapsed Library geometry is missing');
      }
      const paneRect = pane.getBoundingClientRect();
      const headingStyle = getComputedStyle(heading);
      const launcherStyle = launchers ? getComputedStyle(launchers) : null;
      const firstButtonGap =
        firstNavItem.getBoundingClientRect().top - toggle.getBoundingClientRect().bottom;
      const tiles = selectors.flatMap((selector) =>
        Array.from(document.querySelectorAll<HTMLElement>(selector)).map((element) => {
          const rect = element.getBoundingClientRect();
          const hit = document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2);
          return {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
            centerX: rect.x + rect.width / 2,
            targeted: hit === element || (hit !== null && element.contains(hit)),
          };
        }),
      );
      return {
        pane: { x: paneRect.x, width: paneRect.width, centerX: paneRect.x + paneRect.width / 2 },
        heading: {
          minHeight: headingStyle.minHeight,
          marginBottom: headingStyle.marginBottom,
          padding: headingStyle.padding,
        },
        firstButtonGap,
        launcherItemCount:
          launchers?.querySelectorAll('[data-slot="collapsed-playlist-tile"]').length ?? 0,
        launcherCount: pane.querySelectorAll('[data-slot="library-collapsed-playlists"]').length,
        launcher: launcherStyle
          ? { marginTop: launcherStyle.marginTop, paddingTop: launcherStyle.paddingTop }
          : null,
        tiles,
      };
    });
    expect(compact.pane.width).toBeCloseTo(48, 0);
    expect(compact.heading).toEqual({
      minHeight: '40px',
      marginBottom: '8px',
      padding: '0px',
    });
    expect(compact.firstButtonGap).toBe(4);
    expect(compact.launcherItemCount).toBe(2);
    expect(compact.launcherCount).toBe(1);
    expect(compact.launcher).toEqual({ marginTop: '8px', paddingTop: '6px' });
    expect(compact.tiles).toHaveLength(4);
    for (const tile of compact.tiles) {
      expect(tile.width).toBeCloseTo(40, 0);
      expect(tile.height).toBeCloseTo(40, 0);
      expect(Math.abs(tile.centerX - compact.pane.centerX)).toBeLessThanOrEqual(1);
      expect(tile.targeted).toBe(true);
    }
  };

  await page.setViewportSize({ width: 800, height: 560 });
  const responsiveCollapse = navigator.locator(
    'button[aria-label="Collapse library navigator"], button[aria-label="Expand library navigator"]',
  );
  await expect(responsiveCollapse).toBeVisible();
  if (
    !(await page
      .locator('[data-pane="navigator"]')
      .evaluate((pane) => pane.dataset.collapsed === 'true'))
  ) {
    await responsiveCollapse.click();
  }
  await expect(page.locator('[data-pane="navigator"]')).toHaveAttribute('data-collapsed', 'true');
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  await expectCollapsedGeometry();
  await page.setViewportSize({ width: 640, height: 448 });
  await expect(page.locator('[data-pane="navigator"]')).toHaveAttribute('data-collapsed', 'true');
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  await expectCollapsedGeometry();

  await page.setViewportSize({ width: 1366, height: 768 });
  const responsiveExpand = navigator.locator(
    'button[aria-label="Collapse library navigator"], button[aria-label="Expand library navigator"]',
  );
  await expect(responsiveExpand).toBeVisible();
  if (
    await page
      .locator('[data-pane="navigator"]')
      .evaluate((pane) => pane.dataset.collapsed === 'true')
  ) {
    await responsiveExpand.click();
  }
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-collapsed',
    'true',
  );
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  for (const name of ['Longest playlist title for alignment', 'Short list']) {
    await page.getByRole('button', { name: `More actions for ${name}` }).click();
    await page.getByRole('menuitem', { name: 'Delete playlist' }).click();
    const dialog = page.getByRole('alertdialog', { name: /Delete/ });
    await dialog.getByRole('button', { name: 'Delete playlist', exact: true }).click();
  }
  const empty = await page.evaluate(() => {
    const box = (selector: string) => {
      const element = document.querySelector<HTMLElement>(selector);
      if (!element) throw new Error(`${selector} is missing`);
      const rect = element.getBoundingClientRect();
      return { x: rect.x, right: rect.right, centerX: rect.x + rect.width / 2 };
    };
    return {
      playlistCount: document.querySelectorAll('[data-slot="playlist-nav-item"]').length,
      sectionHeading: box('[data-slot="library-section-heading"]'),
      emptyAction: box('[data-slot="library-empty-playlists-create"]'),
      footer: box('[data-slot="library-navigator-footer"]'),
      pane: box('[data-pane="navigator"]'),
    };
  });
  expect(empty.playlistCount).toBe(0);
  expect(Math.abs(empty.emptyAction.x - empty.sectionHeading.x)).toBeLessThanOrEqual(1);
  expect(Math.abs(empty.footer.centerX - empty.pane.centerX)).toBeLessThanOrEqual(1);

  await page.setViewportSize({ width: 800, height: 560 });
  const emptyCollapseButton = navigator.locator(
    'button[aria-label="Collapse library navigator"], button[aria-label="Expand library navigator"]',
  );
  if (
    !(await page
      .locator('[data-pane="navigator"]')
      .evaluate((pane) => pane.dataset.collapsed === 'true'))
  ) {
    await emptyCollapseButton.click();
  }
  await expect(page.locator('[data-pane="navigator"]')).toHaveAttribute('data-collapsed', 'true');
  const emptyCollapsed = await navigator.evaluate((element) => ({
    playlistTileCount: element.querySelectorAll(
      '[data-slot="library-collapsed-playlist-scroller"] [data-slot="collapsed-playlist-tile"]',
    ).length,
    launchers: element.querySelectorAll('[data-slot="library-collapsed-playlists"]').length,
    expandedPlaylistSection: element.querySelectorAll('[data-slot="library-secondary-sections"]')
      .length,
    children: Array.from(element.children).map((child) => (child as HTMLElement).dataset.slot),
  }));
  expect(emptyCollapsed).toEqual({
    playlistTileCount: 0,
    launchers: 1,
    expandedPlaylistSection: 0,
    children: [
      'library-navigator-heading',
      'library-primary-items',
      'library-collapsed-playlists',
      'library-navigator-footer',
    ],
  });
});

test('Graphite automatic compact navigation preserves the saved expanded preference', async ({
  page,
}) => {
  const navigator = page.getByRole('navigation', { name: 'Library' });
  await page.evaluate(() => {
    window.localStorage.setItem(
      'sky.ui.workbench.v5',
      JSON.stringify({
        version: 5,
        navigatorPreference: 'expanded',
        expandedNavigatorWidth: 240,
        utilityWidth: 320,
        utilityOpen: false,
      }),
    );
  });
  await page.reload();
  const preference = () =>
    page.evaluate(
      () =>
        JSON.parse(window.localStorage.getItem('sky.ui.workbench.v5') ?? 'null')
          ?.navigatorPreference,
    );

  await expect.poll(preference).toBe('expanded');
  await page.setViewportSize({ width: 640, height: 448 });
  await expect(page.locator('[data-pane="navigator"]')).toHaveAttribute('data-collapsed', 'true');
  await expect(navigator.getByRole('button', { name: 'Expand library navigator' })).toBeVisible();
  await expect.poll(preference).toBe('expanded');

  await navigator.getByRole('button', { name: 'Expand library navigator' }).click();
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-collapsed',
    'true',
  );
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute('data-layout-fits', 'true');
  await expect.poll(preference).toBe('expanded');

  await page.setViewportSize({ width: 800, height: 560 });
  await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
    'data-workbench-width',
    '800',
  );
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-collapsed',
    'true',
  );
  await expect(page.locator('[data-pane="navigator"]')).not.toHaveAttribute(
    'data-pane-transitioning',
  );
  await expect.poll(preference).toBe('expanded');
  await page.setViewportSize({ width: 640, height: 448 });
  await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
    'data-workbench-width',
    '640',
  );
  await expect(page.locator('[data-pane="navigator"]')).toHaveAttribute('data-collapsed', 'true');
  await expect.poll(preference).toBe('expanded');
  await expect
    .poll(() => page.evaluate(() => document.documentElement.scrollWidth))
    .toBeLessThanOrEqual(640);
});

test('Library leading toggle anchor stays fixed and Track Browser column edges align across breakpoints', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1366, height: 768 });
  await page.goto('/');
  await expect(page.locator('[data-slot="library-nav-icon"] svg').first()).toBeVisible();
  const readNavAnchors = () =>
    page.evaluate(() => {
      const pane = document.querySelector<HTMLElement>('[data-pane="navigator"]');
      const toggle = document.querySelector<HTMLElement>(
        'button[aria-label="Collapse library navigator"], button[aria-label="Expand library navigator"]',
      );
      const firstIcon = document.querySelector<SVGElement>('[data-slot="library-nav-icon"] svg');
      if (!pane || !toggle || !firstIcon) return null;
      const p = pane.getBoundingClientRect();
      const t = toggle.getBoundingClientRect();
      const i = firstIcon.getBoundingClientRect();
      return {
        toggleCenterX: t.x + t.width / 2 - p.x,
        toggleCenterY: t.y + t.height / 2 - p.y,
        iconCenterX: i.x + i.width / 2 - p.x,
      };
    });

  const expandedAnchors = await readNavAnchors();
  expect(expandedAnchors).not.toBeNull();
  await page.getByRole('button', { name: 'Collapse library navigator' }).click();
  await expect(page.locator('[data-pane="navigator"]')).toHaveAttribute('data-collapsed', 'true');
  const collapsedAnchors = await readNavAnchors();
  expect(collapsedAnchors).not.toBeNull();
  if (expandedAnchors && collapsedAnchors) {
    expect(Math.abs(expandedAnchors.toggleCenterX - 24)).toBeLessThanOrEqual(1);
    expect(Math.abs(collapsedAnchors.toggleCenterX - 24)).toBeLessThanOrEqual(1);
    expect(Math.abs(expandedAnchors.iconCenterX - 24)).toBeLessThanOrEqual(1);
    expect(Math.abs(collapsedAnchors.iconCenterX - 24)).toBeLessThanOrEqual(1);
    expect(Math.abs(collapsedAnchors.toggleCenterY - 24)).toBeLessThanOrEqual(1.5);
  }

  for (const width of [1366, 800, 640]) {
    await page.setViewportSize({ width, height: 560 });
    await expect(page.locator('[data-slot="track-row"]').first()).toBeVisible();
    const columns = await page.evaluate(() => {
      const headerCells = Array.from(
        document.querySelectorAll<HTMLElement>(
          '[role="row"][aria-rowindex="1"] [role="columnheader"]',
        ),
      )
        .filter((el) => getComputedStyle(el).display !== 'none')
        .map((el) => {
          const r = el.getBoundingClientRect();
          return { x: r.x, right: r.right };
        });
      const rowCells = Array.from(
        document.querySelectorAll<HTMLElement>(
          '[data-slot="track-row"]:first-of-type [role="gridcell"]',
        ),
      )
        .filter((el) => getComputedStyle(el).display !== 'none')
        .map((el) => {
          const r = el.getBoundingClientRect();
          return { x: r.x, right: r.right };
        });
      return { headerCells, rowCells };
    });
    expect(columns.headerCells.length).toBe(columns.rowCells.length);
    for (let i = 0; i < columns.headerCells.length; i += 1) {
      expect(Math.abs(columns.headerCells[i]!.x - columns.rowCells[i]!.x)).toBeLessThanOrEqual(2);
      expect(
        Math.abs(columns.headerCells[i]!.right - columns.rowCells[i]!.right),
      ).toBeLessThanOrEqual(2);
    }
  }
});

test('Songs heading scrolls away while column headers and pagination remain usable', async ({
  page,
}) => {
  await page.goto('/?mockCatalogCount=106');
  const viewport = page.locator('[data-track-table-viewport]');
  const grid = page.getByRole('grid', { name: 'Built-in Songs, page 1' });
  const title = page.getByRole('heading', { name: 'Built-in Songs', exact: true });
  const pager = page.locator('[data-slot="builtin-pager"]');
  const readGeometry = () =>
    viewport.evaluate((element) => {
      const rect = element.getBoundingClientRect();
      const heading = element.querySelector('[data-slot="track-browser-header"]');
      const columns = element.querySelector('[role="row"][aria-rowindex="1"]');
      if (!heading || !columns) throw new Error('Missing Songs header geometry');
      const headerRect = heading.getBoundingClientRect();
      const columnsRect = columns.getBoundingClientRect();
      const hit = document.elementFromPoint(
        columnsRect.x + columnsRect.width / 2,
        columnsRect.y + columnsRect.height / 2,
      );
      return {
        top: rect.top,
        headingTop: headerRect.top,
        headingBottom: headerRect.bottom,
        columnsTop: columnsRect.top,
        columnsHeight: columnsRect.height,
        columnsHit: hit !== null && columns.contains(hit),
        scrollTop: element.scrollTop,
      };
    });

  for (const size of [
    { width: 1366, height: 768 },
    { width: 800, height: 560 },
    { width: 640, height: 448 },
  ]) {
    await page.setViewportSize(size);
    await viewport.evaluate((element) => {
      element.scrollTop = 0;
    });
    await expect(title).toBeInViewport();
    await expect(grid).toBeVisible();
    const before = await readGeometry();
    expect(Math.abs(before.headingTop - before.top)).toBeLessThanOrEqual(1);
    expect(Math.abs(before.columnsTop - before.headingBottom)).toBeLessThanOrEqual(1);
    expect(before.columnsHeight).toBe(32);
    const pagerBefore = await pager.boundingBox();

    await viewport.hover();
    await page.mouse.wheel(0, 240);
    await expect
      .poll(async () => {
        const geometry = await readGeometry();
        return (
          geometry.scrollTop >= 100 &&
          geometry.headingBottom <= geometry.top &&
          Math.abs(geometry.columnsTop - geometry.top) <= 1 &&
          geometry.columnsHit
        );
      })
      .toBe(true);
    expect(await pager.boundingBox()).toEqual(pagerBefore);
    await expect(title).not.toBeInViewport();

    await grid.focus();
    await page.keyboard.press('End');
    const lastRow = grid.getByRole('row', { name: /Song 100\b/ });
    await expect(lastRow).toHaveAttribute('aria-selected', 'true');
    await expect(lastRow).toBeInViewport();
    await page.keyboard.press('Home');
    await expect.poll(async () => (await readGeometry()).scrollTop).toBe(0);
    await expect(title).toBeInViewport();
  }

  await viewport.evaluate((element) => {
    element.scrollTop = 240;
  });
  await page.getByRole('button', { name: 'Next page' }).click();
  await expect(page.getByRole('grid', { name: 'Built-in Songs, page 2' })).toBeVisible();
  await expect.poll(() => viewport.evaluate((element) => element.scrollTop)).toBe(0);
  await expect(title).toBeInViewport();
});

test('expanded playlist section stretches with the navigator pane in both axes', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1366, height: 768 });
  await page.goto('/');
  const navigator = page.getByRole('navigation', { name: 'Library' });
  // A short playlist name keeps the section's content width below the pane
  // width, so a section that only hugs its content cannot pass by accident.
  await navigator.locator('[data-slot="library-add-button"]').click();
  const dialog = page.getByRole('dialog', { name: 'New playlist' });
  await dialog.getByLabel('Playlist name').fill('test');
  await dialog.getByRole('button', { name: 'Create', exact: true }).click();
  await expect(navigator.getByRole('button', { name: 'test', exact: true })).toBeVisible();

  const measure = () =>
    page.evaluate(() => {
      const box = (selector: string) => {
        const element = document.querySelector<HTMLElement>(selector);
        if (!element) throw new Error(`${selector} is missing`);
        const rect = element.getBoundingClientRect();
        return { x: rect.x, y: rect.y, width: rect.width, height: rect.height, right: rect.right };
      };
      const root = box('[data-slot="library-secondary-sections"]');
      return {
        primary: box('[data-slot="library-primary-items"]'),
        root,
        viewport: box(
          '[data-slot="library-secondary-sections"] [data-slot="scroll-area-viewport"]',
        ),
        playlistItem: box('[data-slot="playlist-nav-item"]'),
        footer: box('[data-slot="library-navigator-footer"]'),
      };
    });

  const initial = await measure();
  expect(initial.root.width).toBe(initial.primary.width);
  expect(initial.root.right).toBe(initial.primary.right);
  expect(initial.viewport.width).toBe(initial.root.width);
  expect(initial.playlistItem.width).toBe(initial.primary.width);
  expect(initial.root.y + initial.root.height).toBe(initial.footer.y);

  const pane = page.locator('[data-pane="navigator"]');
  const previousFlex = await pane.evaluate((element) => element.style.flex);
  await pane.evaluate((element) => {
    element.style.flex = '0 0 460px';
  });
  await expect
    .poll(async () => (await measure()).root.width - (await measure()).primary.width)
    .toBe(0);
  const widened = await measure();
  expect(widened.root.width).toBe(452);
  expect(widened.playlistItem.width).toBe(widened.primary.width);
  expect(widened.playlistItem.right).toBe(widened.primary.right);
  await pane.evaluate((element, flex) => {
    element.style.flex = flex;
  }, previousFlex);
  await expect.poll(async () => (await measure()).root.width).toBe(initial.root.width);

  await page.setViewportSize({ width: 1366, height: 1100 });
  await expect.poll(async () => (await measure()).root.height).toBe(initial.root.height + 332);
  const taller = await measure();
  expect(taller.root.y + taller.root.height).toBe(taller.footer.y);
  expect(taller.root.width).toBe(taller.primary.width);
});
