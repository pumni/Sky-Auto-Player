import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { expect, type Locator, type Page, test } from '@playwright/test';
import { chooseSelectOption, palettes } from '../e2e/testHelpers';

const captureStage = process.env.GRAPHITE_WORKSPACE_CAPTURE;
const requestedCaptureViews = process.env.GRAPHITE_WORKSPACE_CAPTURE_VIEWS?.split(',')
  .map((view) => view.trim())
  .filter(Boolean);
const evidenceDirectory = resolve(process.cwd(), 'test-results/graphite-workspace-checkpoint');
const workbenchPreferenceKey = 'sky.ui.workbench.v5';

async function openApp(
  page: Page,
  viewport: { width: number; height: number },
  navigatorPreference: 'expanded' | 'collapsed' = 'expanded',
  utilityOpen = false,
  query = '',
) {
  await page.setViewportSize(viewport);
  await page.addInitScript(
    ({ key, preference, openUtility }) => {
      window.localStorage.clear();
      window.localStorage.setItem(
        key,
        JSON.stringify({
          version: 5,
          navigatorPreference: preference,
          expandedNavigatorWidth: 240,
          utilityWidth: 320,
          utilityOpen: openUtility,
        }),
      );
    },
    { key: workbenchPreferenceKey, preference: navigatorPreference, openUtility: utilityOpen },
  );
  await page.goto(`/?${query ? `${query}&` : ''}mockPlaybackDurationMs=120000&mockStartDelayMs=10`);
  await expect(page.locator('[data-app-shell]')).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('data-palette', 'graphite');
  await expect(page.getByText('500 songs', { exact: true })).toBeVisible();
}

async function startDryRunWithSelection(page: Page) {
  const player = page.getByRole('contentinfo', { name: 'Player controls' });
  const playingRow = page.getByRole('row', { name: /Candle Run/ });
  await playingRow.click();
  await player.getByRole('button', { name: 'Configure playback profile' }).click();
  await page
    .getByRole('dialog', { name: 'Playback profile' })
    .getByRole('button', { name: 'Test playback (no input)' })
    .click();
  await expect(player.getByRole('button', { name: 'Pause' })).toBeVisible();
  await page.getByRole('row', { name: /Blue Bird/ }).click();
  await expect(page.getByRole('row', { name: /Blue Bird/ })).toHaveAttribute(
    'aria-selected',
    'true',
  );
  await expect(playingRow).toHaveAttribute('aria-current', 'true');
  await expect(player.locator('[data-slot="player-track-status"]')).toHaveText('Playing');
  return player;
}

async function openDetails(page: Page) {
  const utilityToggle = page.locator('button[aria-label$="utility panel"]');
  await expect(utilityToggle).toBeVisible();
  if ((await utilityToggle.getAttribute('aria-expanded')) !== 'true') await utilityToggle.click();
  const inspector = page.locator('[role="region"][aria-label^="Utility:"]');
  await expect(inspector).toBeVisible();
  await expect
    .poll(() =>
      page
        .locator('[data-pane="inspector"]')
        .evaluate((element) => getComputedStyle(element).translate),
    )
    .toBe('none');
  await inspector.getByRole('tab', { name: 'Details' }).click();
  return inspector;
}

async function openRuntimeDiagnostics(page: Page) {
  const utilityToggle = page.locator('button[aria-label$="utility panel"]');
  await expect(utilityToggle).toBeVisible();
  if ((await utilityToggle.getAttribute('aria-expanded')) !== 'true') await utilityToggle.click();
  const inspector = page.locator('[role="region"][aria-label^="Utility:"]');
  await expect(inspector).toBeVisible();
  await expect
    .poll(() =>
      page
        .locator('[data-pane="inspector"]')
        .evaluate((element) => getComputedStyle(element).translate),
    )
    .toBe('none');
  await inspector.getByRole('tab', { name: 'Runtime' }).click();
  await expect(page.getByRole('region', { name: 'Utility: Diagnostics' })).toBeVisible();
  return inspector;
}

async function openNetworkInspector(
  page: Page,
  viewport: { width: number; height: number },
  fixture = '',
) {
  await openApp(page, viewport, 'expanded', true, fixture);
  const inspector = page.locator('#utility-inspector');
  await expect(inspector).toBeVisible();
  await inspector.getByRole('tab', { name: 'Network' }).click();
  const network = inspector.getByRole('region', { name: 'Network Inspector' });
  await expect(network).toBeVisible();
  return network;
}

async function capture(page: Page, name: string, movePointer = true) {
  mkdirSync(evidenceDirectory, { recursive: true });
  if (movePointer) await page.mouse.move(0, 0);
  await page.screenshot({
    path: resolve(evidenceDirectory, name),
    animations: 'disabled',
  });
}

async function captureContactSheet(
  page: Page,
  outputFile: string,
  items: { label: string; file: string }[],
) {
  const captures = items.map(({ label, file }) => ({
    label,
    data: readFileSync(resolve(evidenceDirectory, file)).toString('base64'),
  }));
  const png = await page.evaluate(async (tiles) => {
    const tileWidth = 500;
    const labelHeight = 28;
    const tileHeight = 281;
    const columns = 2;
    const rows = Math.ceil(tiles.length / columns);
    const canvas = document.createElement('canvas');
    canvas.width = tileWidth * columns;
    canvas.height = (tileHeight + labelHeight) * rows;
    const context = canvas.getContext('2d');
    if (!context) throw new Error('Could not create a canvas for the palette comparison.');
    context.fillStyle = '#0e0f11';
    context.fillRect(0, 0, canvas.width, canvas.height);
    for (const [index, tile] of tiles.entries()) {
      const image = new Image();
      image.src = `data:image/png;base64,${tile.data}`;
      await image.decode();
      const x = (index % columns) * tileWidth;
      const y = Math.floor(index / columns) * (tileHeight + labelHeight);
      context.fillStyle = '#0e0f11';
      context.fillRect(x, y, tileWidth, tileHeight + labelHeight);
      context.fillStyle = '#f2f3f5';
      context.font = '600 14px system-ui, sans-serif';
      context.fillText(tile.label, x + 10, y + 19);
      context.drawImage(image, x, y + labelHeight, tileWidth, tileHeight);
    }
    return canvas.toDataURL('image/png').slice('data:image/png;base64,'.length);
  }, captures);
  writeFileSync(resolve(evidenceDirectory, outputFile), Buffer.from(png, 'base64'));
}

async function capturePaletteContactSheet(page: Page) {
  await captureContactSheet(page, 'candidate-palette-comparison-contact-sheet.png', [
    { label: 'Light', file: 'candidate-appearance-preview-light-1366x768.png' },
    ...palettes.map((palette) => ({
      label: palette,
      file: `candidate-palette-${palette}-1366x768.png`,
    })),
  ]);
}

async function captureWorkbenchPaletteContactSheet(page: Page) {
  await captureContactSheet(page, 'candidate-workbench-palette-contact-sheet.png', [
    { label: 'Light', file: 'candidate-light-1366x768.png' },
    ...palettes.map((palette) => ({
      label: palette,
      file: `candidate-workbench-${palette}-1366x768.png`,
    })),
  ]);
}

function shouldCapture(view: string) {
  return !requestedCaptureViews?.length || requestedCaptureViews.includes(view);
}

test('captures selected Graphite workspace evidence views on request', async ({ page }) => {
  test.setTimeout(120_000);
  expect(captureStage).toBe('candidate');

  await openApp(page, { width: 1366, height: 768 }, 'expanded', true);
  const widePlayer = await startDryRunWithSelection(page);
  const wideInspector = await openDetails(page);
  await expect(wideInspector.getByRole('heading', { name: 'Blue Bird' })).toBeVisible();
  await expect(widePlayer.locator('[role="group"][aria-label^="Playback for"] strong')).toHaveText(
    'Candle Run',
  );
  const settingsTooltipTrigger = page.getByRole('button', { name: 'Open settings' });
  await settingsTooltipTrigger.hover();
  await expect(page.getByRole('tooltip', { name: 'Settings · Ctrl+,' })).toBeVisible();
  if (shouldCapture('tooltip'))
    await capture(page, 'candidate-tooltip-settings-1366x768.png', false);
  await page.mouse.move(0, 0);
  if (shouldCapture('transport-playing'))
    await capture(page, 'candidate-transport-pause-playing-1366x768.png');
  await widePlayer.getByRole('button', { name: 'Pause', exact: true }).click();
  await expect(widePlayer.locator('[data-slot="player-track-status"]')).toHaveText('Paused');
  if (shouldCapture('transport-paused'))
    await capture(page, 'candidate-transport-resume-paused-1366x768.png');
  await widePlayer.getByRole('button', { name: 'Resume', exact: true }).click();
  await expect(widePlayer.locator('[data-slot="player-track-status"]')).toHaveText('Playing');
  await page.getByRole('row', { name: /Aurora Landing/ }).hover();
  await expect
    .poll(() =>
      page
        .locator('[data-pane="browser"] [data-slot="scroll-area-scrollbar"]')
        .evaluate((element) => getComputedStyle(element).opacity),
    )
    .toBe('1');
  if (shouldCapture('inspector-details'))
    await capture(page, 'candidate-inspector-details-1366x768.png');
  const tableViewport = page.locator('[data-track-table-viewport]');
  const tableGrid = page.getByRole('grid');
  const tableScrollbar = page
    .locator('[data-slot="scroll-area"]:has([role="grid"])')
    .locator('[data-slot="scroll-area-scrollbar"][data-orientation="vertical"]');
  await page.mouse.move(0, 0);
  await tableGrid.focus();
  await expect(tableGrid).toBeFocused();
  await expect
    .poll(() => tableScrollbar.evaluate((element) => getComputedStyle(element).opacity))
    .toBe('0');
  if (shouldCapture('scrollbar-idle'))
    await capture(page, 'candidate-scrollbar-idle-workbench.png');
  if (shouldCapture('populated')) await capture(page, 'candidate-populated-1366x768.png');

  const scrollTopBeforeWheel = await tableViewport.evaluate((element) => element.scrollTop);
  await tableViewport.hover();
  await page.mouse.wheel(0, 320);
  await expect
    .poll(() => tableViewport.evaluate((element) => element.scrollTop))
    .toBeGreaterThan(scrollTopBeforeWheel);
  await expect
    .poll(() => tableScrollbar.evaluate((element) => element.hasAttribute('data-scrolling')))
    .toBe(true);
  await expect
    .poll(() => tableScrollbar.evaluate((element) => getComputedStyle(element).opacity))
    .toBe('1');
  await expect
    .poll(() => tableScrollbar.evaluate((element) => getComputedStyle(element).pointerEvents))
    .toBe('auto');
  if (shouldCapture('scrollbar-scrolling'))
    await capture(page, 'candidate-scrollbar-scrolling-workbench.png');

  const workbenchThumb = tableScrollbar.locator('[data-slot="scroll-area-thumb"]');
  const workbenchThumbBounds = await workbenchThumb.boundingBox();
  expect(workbenchThumbBounds).not.toBeNull();
  if (!workbenchThumbBounds) throw new Error('The Library scrollbar thumb is not measurable.');
  await page.mouse.move(
    workbenchThumbBounds.x + workbenchThumbBounds.width / 2,
    workbenchThumbBounds.y + workbenchThumbBounds.height / 2,
  );
  await page.mouse.down();
  await page.mouse.move(
    workbenchThumbBounds.x + workbenchThumbBounds.width / 2,
    workbenchThumbBounds.y + workbenchThumbBounds.height / 2 + 14,
  );
  await expect.poll(() => tableScrollbar.getAttribute('data-dragging')).toBe('true');
  await expect
    .poll(() => tableScrollbar.evaluate((element) => element.hasAttribute('data-scrolling')))
    .toBe(true);
  await expect
    .poll(() => tableScrollbar.evaluate((element) => element.hasAttribute('data-scrolling')))
    .toBe(false);
  await expect
    .poll(() => tableScrollbar.evaluate((element) => getComputedStyle(element).opacity))
    .toBe('1');
  await expect
    .poll(() => tableScrollbar.evaluate((element) => getComputedStyle(element).pointerEvents))
    .toBe('auto');
  if (shouldCapture('scrollbar-dragging'))
    await capture(page, 'candidate-scrollbar-dragging-workbench.png', false);
  await page.mouse.up();
  await page.mouse.move(0, 0);

  await openApp(page, { width: 1366, height: 768 });
  await page.getByRole('row', { name: /Candle Run/ }).click();
  const idlePlayer = page.getByRole('contentinfo', { name: 'Player controls' });
  await expect(idlePlayer.locator('[data-slot="player-track-status"]')).toHaveText('Selected');
  if (shouldCapture('transport-idle'))
    await capture(page, 'candidate-transport-play-idle-1366x768.png');

  await openApp(page, { width: 640, height: 448 });
  const longTitle = 'A sheet with an intentionally long title for layout verification';
  await page.getByRole('searchbox', { name: 'Search Built-in Songs' }).fill(longTitle);
  const longTitleRow = page.getByRole('row', { name: /A sheet with an intentionally long title/ });
  await expect(longTitleRow).toBeVisible();
  await longTitleRow.click();
  const longTitlePlayer = page.getByRole('contentinfo', { name: 'Player controls' });
  await longTitlePlayer.getByRole('button', { name: 'Play', exact: true }).click();
  await expect(page.getByRole('group', { name: 'Playback confirmation' })).toBeVisible();
  if (shouldCapture('transport-long-title'))
    await capture(page, 'candidate-transport-long-title-640x448.png');

  await openApp(page, { width: 800, height: 560 }, 'collapsed');
  await startDryRunWithSelection(page);
  await page.getByRole('row', { name: /Aurora Landing/ }).hover();
  if (shouldCapture('compact')) await capture(page, 'candidate-workbench-800x560.png');

  await openApp(page, { width: 640, height: 448 }, 'expanded');
  const compactPlayer = await startDryRunWithSelection(page);
  const compactInspector = await openDetails(page);
  await expect(page.locator('[data-slot="workbench"]')).toHaveAttribute(
    'data-utility-presentation',
    'overlay',
  );
  await expect(page.getByRole('button', { name: 'Expand library navigator' })).toBeVisible();
  await expect(compactPlayer.locator('[data-slot="player-track-status"]')).toHaveText('Playing');
  await expect(compactInspector).toBeVisible();
  await page.getByRole('row', { name: /Aurora Landing/ }).hover({ position: { x: 24, y: 23 } });
  if (shouldCapture('overlay')) await capture(page, 'candidate-overlay-640x448.png');

  await openApp(page, { width: 1366, height: 768 }, 'expanded', true);
  const runtimePlayer = await startDryRunWithSelection(page);
  const runtime = await openRuntimeDiagnostics(page);
  await expect(
    runtime.getByText('Mode: Test mode (dry run) · no physical input sent', { exact: true }),
  ).toBeVisible();
  await expect(
    runtime.getByText('Test mode (dry run) · sender timing not measured', { exact: true }),
  ).toBeVisible();
  await expect(
    runtime.getByText(
      'This session sends no physical keyboard input. Start normal playback to collect physical sender measurements.',
      { exact: true },
    ),
  ).toBeVisible();
  await expect(runtime.getByText('Sender samples', { exact: true })).toHaveCount(0);
  await expect(
    runtimePlayer.locator('[role="group"][aria-label^="Playback for"] strong'),
  ).toHaveText('Candle Run');
  if (shouldCapture('runtime')) await capture(page, 'candidate-runtime-diagnostics-1366x768.png');
  const runtimeTabs = runtime.getByRole('tablist', { name: 'Diagnostics views' });
  await expect(runtimeTabs.getByRole('tab')).toHaveCount(3);
  await runtimeTabs.getByRole('tab', { name: 'Timing' }).click();
  await expect(runtimeTabs.getByRole('tab', { name: 'Timing' })).toHaveAttribute(
    'aria-selected',
    'true',
  );
  if (shouldCapture('runtime-timing')) await capture(page, 'candidate-runtime-timing-1366x768.png');
  await runtimeTabs.getByRole('tab', { name: 'Events' }).click();
  await expect(runtimeTabs.getByRole('tab', { name: 'Events' })).toHaveAttribute(
    'aria-selected',
    'true',
  );
  const eventRegion = page.getByRole('region', { name: 'Diagnostics events' });
  await expect(eventRegion.locator('li').first()).toBeVisible();
  const firstEventLayout = await eventRegion
    .locator('li')
    .first()
    .evaluate((row) => {
      const bounds = (element: Element | null) => {
        const rect = element?.getBoundingClientRect();
        return rect
          ? { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom }
          : null;
      };
      const time = row.querySelector('time');
      const name = row.querySelector('strong');
      const detail = row.querySelector('p');
      return {
        row: bounds(row),
        time: bounds(time),
        name: bounds(name),
        detail: bounds(detail),
        timeWhitespace: time ? getComputedStyle(time).whiteSpace : null,
        nameOverflow: name ? name.scrollWidth - name.clientWidth : null,
        detailOverflow: detail ? detail.scrollWidth - detail.clientWidth : null,
      };
    });
  expect(firstEventLayout.row).not.toBeNull();
  expect(firstEventLayout.timeWhitespace).toBe('nowrap');
  expect(firstEventLayout.nameOverflow).toBeLessThanOrEqual(1);
  expect(firstEventLayout.detailOverflow).toBeLessThanOrEqual(1);
  if (firstEventLayout.row && firstEventLayout.name && firstEventLayout.detail) {
    expect(firstEventLayout.detail.left).toBeLessThanOrEqual(firstEventLayout.name.left + 1);
    expect(firstEventLayout.detail.top).toBeGreaterThanOrEqual(firstEventLayout.name.top);
    expect(firstEventLayout.detail.right).toBeLessThanOrEqual(firstEventLayout.row.right + 1);
  }
  if (shouldCapture('runtime-events')) await capture(page, 'candidate-runtime-events-1366x768.png');

  await openApp(page, { width: 640, height: 448 });
  await page.getByRole('button', { name: 'Open settings' }).click();
  const compactSettings = page.getByRole('dialog', { name: 'Settings' });
  const categoryNavigation = compactSettings.getByRole('navigation', {
    name: 'Settings categories',
  });
  const categoryNames = ['Playback', 'Appearance', 'Diagnostics', 'Updates', 'Donate', 'About'];
  for (const name of categoryNames) {
    await expect(categoryNavigation.getByRole('button', { name, exact: true })).toBeInViewport();
  }
  if (shouldCapture('settings-nav')) await capture(page, 'candidate-settings-nav-640x448.png');

  await openApp(page, { width: 640, height: 320 });
  await page.getByRole('button', { name: 'Open settings' }).click();
  const tinySettings = page.getByRole('dialog', { name: 'Settings' });
  const tinyNavigation = tinySettings.getByRole('navigation', {
    name: 'Settings categories',
  });
  const navigationOverflow = await tinyNavigation.evaluate(
    (element) => element.scrollHeight > element.clientHeight,
  );
  expect(navigationOverflow).toBe(true);
  await tinyNavigation.hover();
  await page.mouse.wheel(0, 420);
  await expect(tinyNavigation.getByRole('button', { name: 'About', exact: true })).toBeInViewport();
  if (shouldCapture('settings-nav-tiny'))
    await capture(page, 'candidate-settings-nav-640x320-scrolled.png');

  await openApp(page, { width: 640, height: 320 });
  await page.getByRole('button', { name: 'Open settings' }).click();
  const tinyAppearance = page.getByRole('dialog', { name: 'Settings' });
  await tinyAppearance.getByRole('button', { name: 'Appearance', exact: true }).click();
  await tinyAppearance.getByRole('combobox', { name: 'Dark palette' }).click();
  await expect(page.locator('[data-slot="select-content"]:visible')).toBeVisible();
  if (shouldCapture('settings-select'))
    await capture(page, 'candidate-settings-select-open-640x320.png');

  await openApp(page, { width: 800, height: 560 });
  await page.getByRole('row', { name: /Blue Bird/ }).click();
  await page.getByRole('button', { name: 'Configure playback profile' }).click();
  const compactProfile = page.getByRole('dialog', { name: 'Playback profile' });
  await compactProfile.getByText('Advanced timing', { exact: true }).click();
  await expect(compactProfile.getByLabel('FPS')).toBeVisible();
  if (shouldCapture('profile-expanded'))
    await capture(page, 'candidate-profile-expanded-800x560.png');
  await compactProfile.getByRole('combobox', { name: 'Base hold' }).click();
  await expect(page.locator('[data-slot="select-content"]:visible')).toBeVisible();
  if (shouldCapture('profile-select'))
    await capture(page, 'candidate-profile-select-open-800x560.png');
  await page.emulateMedia({ colorScheme: 'light' });
  await expect(page.locator('html')).toHaveAttribute('data-color-mode', 'light');
  if (shouldCapture('profile-select-light'))
    await capture(page, 'candidate-profile-select-open-light-800x560.png');
  await page.emulateMedia({ colorScheme: 'dark' });
  await expect(page.locator('html')).toHaveAttribute('data-color-mode', 'dark');

  await openApp(page, { width: 640, height: 448 });
  await page.getByRole('row', { name: /Aurora Landing/ }).click();
  const compactAdmissionPlayer = page.getByRole('contentinfo', { name: 'Player controls' });
  await compactAdmissionPlayer.getByRole('button', { name: 'Play', exact: true }).click();
  const compactAdmission = page.getByRole('group', { name: 'Playback confirmation' });
  await expect(compactAdmission).toBeVisible();
  const compactTrackInfo = compactAdmissionPlayer.getByRole('group', {
    name: 'Playback for Aurora Landing',
  });
  await expect(compactTrackInfo.locator('strong')).toHaveText('Aurora Landing');
  await expect(compactTrackInfo.locator('[data-slot="status-badge"]')).toHaveText('Medium risk');
  const compactTitleFits = await compactTrackInfo.locator('strong').evaluate((title) => {
    const element = title as HTMLElement;
    return element.scrollWidth <= element.clientWidth;
  });
  expect(compactTitleFits).toBe(true);
  if (shouldCapture('compact-admission')) await capture(page, 'candidate-admission-640x448.png');

  await openApp(page, { width: 1366, height: 768 });
  const appearanceSettings = async () => {
    await page.getByRole('button', { name: 'Open settings' }).click();
    const dialog = page.getByRole('dialog', { name: 'Settings' });
    await dialog.getByRole('button', { name: 'Appearance', exact: true }).click();
    return dialog;
  };
  const selectThemeRadio = async (dialog: Locator, mode: 'light' | 'dark') => {
    await dialog
      .getByRole('radiogroup', { name: 'Theme' })
      .getByRole('radio', { name: mode === 'light' ? 'Light' : 'Dark', exact: true })
      .click();
  };

  // Capture all six Settings categories in Graphite Dark and Light at matched 1366x768 viewport
  const pairedCategories = [
    { id: 'playback', label: 'Playback' },
    { id: 'appearance', label: 'Appearance' },
    { id: 'diagnostics', label: 'Diagnostics' },
    { id: 'updates', label: 'Updates' },
    { id: 'donate', label: 'Donate' },
    { id: 'about', label: 'About' },
  ] as const;
  const anyPairedSettingsCapture = pairedCategories.some(
    ({ id }) => shouldCapture(`settings-${id}-dark`) || shouldCapture(`settings-${id}-light`),
  );
  if (anyPairedSettingsCapture) {
    const pairedDialog = await appearanceSettings();
    await selectThemeRadio(pairedDialog, 'dark');
    await expect(page.locator('html')).toHaveAttribute('data-color-mode', 'dark');
    for (const { id, label } of pairedCategories) {
      await pairedDialog.getByRole('button', { name: label, exact: true }).click();
      if (shouldCapture(`settings-${id}-dark`))
        await capture(page, `candidate-settings-${id}-dark-1366x768.png`);
    }
    await pairedDialog.getByRole('button', { name: 'Appearance', exact: true }).click();
    await selectThemeRadio(pairedDialog, 'light');
    await expect(page.locator('html')).toHaveAttribute('data-color-mode', 'light');
    for (const { id, label } of pairedCategories) {
      if (id === 'appearance') continue;
      await pairedDialog.getByRole('button', { name: label, exact: true }).click();
      if (shouldCapture(`settings-${id}-light`))
        await capture(page, `candidate-settings-${id}-light-1366x768.png`);
    }
    await pairedDialog.getByRole('button', { name: 'Close settings' }).click();
  }

  const lightSettings = await appearanceSettings();
  await selectThemeRadio(lightSettings, 'light');
  await expect(page.locator('html')).toHaveAttribute('data-color-mode', 'light');
  if (shouldCapture('appearance-preview-light'))
    await capture(page, 'candidate-appearance-preview-light-1366x768.png');
  await lightSettings.getByRole('button', { name: 'Close settings' }).click();

  for (const palette of palettes) {
    const paletteSettings = await appearanceSettings();
    await selectThemeRadio(paletteSettings, 'dark');
    await chooseSelectOption(
      page,
      paletteSettings.getByRole('combobox', { name: 'Dark palette' }),
      palette,
    );
    await expect(page.locator('html')).toHaveAttribute('data-palette', palette);
    await expect(page.locator('html')).toHaveAttribute('data-color-mode', 'dark');
    if (shouldCapture(`palette-${palette}`))
      await capture(page, `candidate-palette-${palette}-1366x768.png`);
    await paletteSettings.getByRole('button', { name: 'Close settings' }).click();
  }
  if (shouldCapture('palette-contact-sheet')) await capturePaletteContactSheet(page);

  await openApp(page, { width: 1366, height: 768 }, 'expanded', true);
  await startDryRunWithSelection(page);
  await openRuntimeDiagnostics(page);
  const captureUndimmedWorkbench = async (
    mode: 'light' | 'dark',
    palette: string,
    file: string,
    viewKey: string,
  ) => {
    const dialog = await appearanceSettings();
    await selectThemeRadio(dialog, mode);
    if (mode === 'dark') {
      await chooseSelectOption(
        page,
        dialog.getByRole('combobox', { name: 'Dark palette' }),
        palette,
      );
    }
    await expect(page.locator('html')).toHaveAttribute('data-color-mode', mode);
    await expect(page.locator('html')).toHaveAttribute('data-palette', palette);
    await dialog.getByRole('button', { name: 'Close settings' }).click();
    const idleRow = page.locator('[data-slot="track-row"][data-state="idle"]').first();
    await idleRow.hover();
    if (shouldCapture(viewKey)) await capture(page, file, false);
  };

  await captureUndimmedWorkbench('light', 'graphite', 'candidate-light-1366x768.png', 'light');
  for (const palette of palettes) {
    await captureUndimmedWorkbench(
      'dark',
      palette,
      `candidate-workbench-${palette}-1366x768.png`,
      `workbench-${palette}`,
    );
  }
  if (shouldCapture('workbench-palette-contact-sheet'))
    await captureWorkbenchPaletteContactSheet(page);

  // Capture the published light admission and paired dark/light recovery and update states.
  if (shouldCapture('admission-light')) {
    await page.emulateMedia({ colorScheme: 'light', reducedMotion: 'no-preference' });
    await openApp(page, { width: 640, height: 448 }, 'expanded', true);
    await page.getByRole('row', { name: /Aurora Landing/ }).click();
    await page
      .getByRole('contentinfo', { name: 'Player controls' })
      .getByRole('button', { name: 'Play', exact: true })
      .click();
    const lightAdmission = page.locator('[data-slot="playback-admission"]');
    await expect(lightAdmission).toBeVisible();
    await expect
      .poll(() => lightAdmission.evaluate((el) => getComputedStyle(el).opacity))
      .toBe('1');
    await capture(page, 'candidate-admission-light-640x448.png');
  }

  for (const mode of ['dark', 'light'] as const) {
    if (shouldCapture(`recovery-${mode}`)) {
      await page.emulateMedia({ colorScheme: mode, reducedMotion: 'no-preference' });
      await page.setViewportSize({ width: 800, height: 560 });
      await page.goto('/?mockStartFailure=target_not_found');
      await expect(page.locator('html')).toHaveAttribute('data-color-mode', mode);
      await page.getByRole('row', { name: /Blue Bird/ }).click();
      const recPlayer = page.getByRole('contentinfo', { name: 'Player controls' });
      await recPlayer.getByRole('button', { name: 'Play', exact: true }).click();
      const proceed = recPlayer.getByRole('button', { name: 'Proceed with current settings' });
      if (await proceed.isVisible().catch(() => false)) await proceed.click();
      const recovery = page.getByRole('alert');
      await expect(recovery).toContainText('Sky window was not found');
      await expect.poll(() => recovery.evaluate((el) => getComputedStyle(el).opacity)).toBe('1');
      await capture(page, `candidate-recovery-${mode}-800x560.png`);
    }
    if (shouldCapture(`update-${mode}`)) {
      await page.emulateMedia({ colorScheme: mode, reducedMotion: 'no-preference' });
      await page.setViewportSize({ width: 800, height: 560 });
      await page.goto('/?mockReleaseNotes=short');
      await expect(page.locator('html')).toHaveAttribute('data-color-mode', mode);
      await page.getByRole('button', { name: /Open update 4\.0\.0-alpha\.2-mock/ }).click();
      const updateDialog = page.getByRole('dialog');
      await expect(updateDialog).toContainText('Version 4.0.0-alpha.2-mock is available');
      await capture(page, `candidate-update-${mode}-800x560.png`);
    }
  }

  for (const mode of ['dark', 'light'] as const) {
    const view = `playback-guide-${mode}`;
    if (!shouldCapture(view)) continue;
    await page.emulateMedia({ colorScheme: mode, reducedMotion: 'no-preference' });
    await openApp(page, { width: 1366, height: 768 });
    await page.getByRole('button', { name: 'Playback guide' }).click();
    const guide = page.getByRole('dialog', { name: 'Playback guide' });
    await expect(guide.getByRole('heading', { name: 'Playback Guide' })).toBeVisible();
    await expect(page.locator('html')).toHaveAttribute('data-color-mode', mode);
    await capture(page, `candidate-playback-guide-${mode}-1366x768.png`);
  }

  if (shouldCapture('playback-guide-compact')) {
    await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'no-preference' });
    await openApp(page, { width: 640, height: 320 });
    await page.getByRole('button', { name: 'Playback guide' }).click();
    const guide = page.getByRole('dialog', { name: 'Playback guide' });
    await expect(guide).toBeVisible();
    await capture(page, 'candidate-playback-guide-compact-640x320.png');
    const compactRecommendation = guide.getByText(
      'Best settings in my testing so far. Multiplayer synchronization is still under investigation; results may vary.',
      { exact: true },
    );
    await compactRecommendation.scrollIntoViewIfNeeded();
    await expect(compactRecommendation).toBeVisible();
    await capture(page, 'candidate-playback-guide-compact-scrolled-640x320.png');
  }

  if (shouldCapture('network-idle')) {
    const network = await openNetworkInspector(page, { width: 1366, height: 768 });
    await expect(network.getByText('Not checked')).toBeVisible();
    await expect(network.getByRole('button', { name: 'Start inspection' })).toBeVisible();
    await capture(page, 'candidate-network-idle-1366x768.png');
  }

  if (shouldCapture('network-populated')) {
    const network = await openNetworkInspector(
      page,
      { width: 1366, height: 768 },
      'mockNetworkInspector=populated',
    );
    await network.getByRole('button', { name: 'Start inspection' }).click();
    await expect(network.getByRole('status').first()).toHaveText('Observing');
    await expect(network.getByText('[2001:db8::1]:443', { exact: true })).toBeVisible();
    await capture(page, 'candidate-network-populated-1366x768.png');
  }

  if (shouldCapture('network-populated-light')) {
    await page.emulateMedia({ colorScheme: 'light', reducedMotion: 'no-preference' });
    const network = await openNetworkInspector(
      page,
      { width: 1366, height: 768 },
      'mockNetworkInspector=populated',
    );
    await expect(page.locator('html')).toHaveAttribute('data-color-mode', 'light');
    await network.getByRole('button', { name: 'Start inspection' }).click();
    await expect(network.getByRole('status').first()).toHaveText('Observing');
    await expect(network.getByText('[2001:db8::1]:443', { exact: true })).toBeVisible();
    await capture(page, 'candidate-network-populated-light-1366x768.png');
  }

  if (shouldCapture('network-populated-compact')) {
    const network = await openNetworkInspector(
      page,
      { width: 640, height: 448 },
      'mockNetworkInspector=populated',
    );
    await network.getByRole('button', { name: 'Start inspection' }).click();
    await expect(network.getByRole('status').first()).toHaveText('Observing');
    await capture(page, 'candidate-network-populated-compact-640x448.png');
    await network.getByText('Show remaining TCP peers · 22').click();
    const longPeer = network.getByText('[2001:db8::18]:466');
    await expect(longPeer).toBeVisible();
    await longPeer.scrollIntoViewIfNeeded();
    await capture(page, 'candidate-network-populated-compact-scrolled-640x448.png');
  }

  if (shouldCapture('network-measured-compact')) {
    const network = await openNetworkInspector(
      page,
      { width: 640, height: 448 },
      'mockNetworkInspector=measured',
    );
    await network.getByRole('button', { name: 'Start inspection' }).click();
    const attemptCount = network.getByText('Last 60 seconds · 6 measured attempts');
    await expect(attemptCount).toBeVisible();
    await attemptCount.scrollIntoViewIfNeeded();
    await expect(network.getByText('42.7 ms')).toBeVisible();
    await capture(page, 'candidate-network-measured-compact-640x448.png');
  }

  if (shouldCapture('network-error-compact')) {
    const network = await openNetworkInspector(
      page,
      { width: 640, height: 448 },
      'mockNetworkInspector=error',
    );
    await network.getByRole('button', { name: 'Start inspection' }).click();
    const errorReason = network.getByText('The operating system declined the local gateway test.', {
      exact: true,
    });
    await expect(errorReason).toBeVisible();
    await errorReason.scrollIntoViewIfNeeded();
    await capture(page, 'candidate-network-error-compact-640x448.png');
  }

  if (shouldCapture('network-stopped-compact')) {
    const network = await openNetworkInspector(
      page,
      { width: 640, height: 448 },
      'mockNetworkInspector=populated',
    );
    await network.getByRole('button', { name: 'Start inspection' }).click();
    await expect(network.getByRole('status').first()).toHaveText('Observing');
    await network.getByRole('button', { name: 'Stop inspection' }).click();
    await expect(network.getByText('Last observed')).toBeVisible();
    await expect(network.getByRole('status').first()).toHaveText('Stopped');
    await expect(network.getByRole('button', { name: 'Start test' })).toHaveCount(0);
    await expect(network.getByRole('heading', { name: 'Local connection test' })).toHaveCount(0);
    await capture(page, 'candidate-network-stopped-compact-640x448.png');
  }
});
