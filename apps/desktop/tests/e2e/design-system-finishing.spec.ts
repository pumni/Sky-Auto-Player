import { expect, test, type Locator, type Page } from '@playwright/test';
import { contrast } from '../colorContrast';
import {
  expectNoSeriousAccessibilityViolations,
  palettes,
  selectPalette,
  type PaletteId,
} from './testHelpers';

test('Inspector uses connected tabs and Runtime uses a compact line indicator', async ({
  page,
}) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Open utility panel' }).click();
  const songDetails = page.getByRole('region', { name: 'Utility: Song Details' });
  await songDetails.getByRole('tab', { name: 'Runtime' }).click();

  const assertColorsAndGeometry = async () => {
    await expect
      .poll(() =>
        page.evaluate(() => {
          const active = document.querySelector<HTMLElement>(
            '[data-slot="tabs-list"][aria-label="Diagnostics views"] [role="tab"][aria-selected="true"]',
          );
          const probe = document.createElement('span');
          document.body.append(probe);
          probe.style.color = 'var(--accent-ink)';
          const expected = getComputedStyle(probe).color;
          probe.remove();
          return active ? getComputedStyle(active).color === expected : false;
        }),
      )
      .toBe(true);
    const result = await page.evaluate(() => {
      const probe = document.createElement('span');
      document.body.append(probe);
      const color = (role: string) => {
        probe.style.color = `var(${role})`;
        return getComputedStyle(probe).color;
      };
      const measure = (label: string) => {
        const list = document.querySelector<HTMLElement>(
          `[data-slot="tabs-list"][aria-label="${label}"]`,
        );
        const indicator = list?.querySelector<HTMLElement>('[data-slot="tabs-indicator"]');
        const active = list?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]');
        const triggers = Array.from(list?.querySelectorAll<HTMLElement>('[role="tab"]') ?? []);
        if (!list || !active) return null;
        const listRect = list.getBoundingClientRect();
        const indicatorRect = indicator?.getBoundingClientRect() ?? null;
        const activeRect = active.getBoundingClientRect();
        return {
          variant: list.dataset.variant,
          indicatorCount: list.querySelectorAll('[data-slot="tabs-indicator"]').length,
          listWidth: listRect.width,
          listHeight: listRect.height,
          listTop: listRect.top,
          listPaddingTop: getComputedStyle(list).paddingTop,
          headerTop: list.parentElement?.getBoundingClientRect().top ?? 0,
          headerPaddingTop: list.parentElement
            ? getComputedStyle(list.parentElement).paddingTop
            : '',
          parentWidth: (() => {
            const parent = list.parentElement;
            if (!parent) return 0;
            const parentStyle = getComputedStyle(parent);
            return (
              parent.clientWidth -
              Number.parseFloat(parentStyle.paddingLeft) -
              Number.parseFloat(parentStyle.paddingRight)
            );
          })(),
          track: getComputedStyle(list).backgroundColor,
          indicator: indicator ? getComputedStyle(indicator).backgroundColor : null,
          indicatorHeight: indicatorRect?.height ?? null,
          indicatorLeftDelta: indicatorRect ? indicatorRect.left - activeRect.left : null,
          indicatorWidthDelta: indicatorRect ? indicatorRect.width - activeRect.width : null,
          activeBackground: getComputedStyle(active).backgroundColor,
          activeText: getComputedStyle(active).color,
          activeWeight: Number.parseInt(getComputedStyle(active).fontWeight, 10),
          activeTop: activeRect.top,
          activeBorderTopWidth: getComputedStyle(active).borderTopWidth,
          activeBorderTop: getComputedStyle(active).borderTopColor,
          frameBorder: list.closest('[data-pane="inspector"]')
            ? getComputedStyle(list.closest('[data-pane="inspector"]')!).borderTopColor
            : null,
          activeBorderRight: getComputedStyle(active).borderRightColor,
          activeBorderBottomWidth: getComputedStyle(active).borderBottomWidth,
          activeTopLeftRadius: getComputedStyle(active).borderTopLeftRadius,
          activeTopRightRadius: getComputedStyle(active).borderTopRightRadius,
          leftShoulder: getComputedStyle(active, '::before').width,
          rightShoulder: getComputedStyle(active, '::after').width,
          triggerWidths: triggers.map((trigger) => trigger.getBoundingClientRect().width),
          triggerTops: triggers.map((trigger) => trigger.getBoundingClientRect().top),
          card: color('--card'),
          controlHover: color('--control-hover'),
          foreground: color('--foreground'),
          border: color('--border'),
          accentInk: color('--accent-ink'),
        };
      };
      const measured = {
        connected: measure('Utility views'),
        line: measure('Diagnostics views'),
      };
      probe.remove();
      return measured;
    });
    expect(result.connected).not.toBeNull();
    expect(result.line).not.toBeNull();
    if (!result.connected || !result.line) return;

    expect(result.connected.variant).toBe('connected');
    expect(result.connected.indicatorCount).toBe(0);
    expect(result.connected.listPaddingTop).toBe('0px');
    expect(result.connected.headerPaddingTop).toBe('0px');
    for (const top of result.connected.triggerTops) {
      expect(Math.abs(top - result.connected.headerTop)).toBeLessThanOrEqual(1);
    }
    expect(result.connected.activeBackground).toBe(result.connected.card);
    expect(result.connected.activeText).toBe(result.connected.foreground);
    expect(result.connected.activeWeight).toBeGreaterThanOrEqual(600);
    expect(result.connected.activeBorderTopWidth).toBe('1px');
    expect(result.connected.activeBorderTop).toBe(result.connected.frameBorder);
    expect(result.connected.activeBorderRight).toBe(result.connected.frameBorder);
    expect(result.connected.activeBorderBottomWidth).toBe('0px');
    expect(result.connected.activeTopLeftRadius).toBe('10px');
    expect(result.connected.activeTopRightRadius).toBe('10px');
    expect(result.connected.leftShoulder).toBe('10px');
    expect(result.connected.rightShoulder).toBe('10px');

    // Both hover surfaces stay inside the full hit target and leave selection unchanged.
    const detailsTab = page
      .getByRole('tablist', { name: 'Utility views' })
      .getByRole('tab', { name: 'Details' });
    const detailsBefore = await detailsTab.boundingBox();
    await detailsTab.hover();
    await expect
      .poll(() => detailsTab.evaluate((el) => getComputedStyle(el, '::before').backgroundColor))
      .toBe(result.connected.controlHover);
    expect(
      await detailsTab.evaluate((el) => {
        const style = getComputedStyle(el);
        const hover = getComputedStyle(el, '::before');
        return {
          background: style.backgroundColor,
          borders: [style.borderTopColor, style.borderLeftColor, style.borderRightColor],
          radius: hover.borderTopLeftRadius,
          inset: [hover.top, hover.right, hover.bottom, hover.left],
        };
      }),
    ).toEqual({
      background: 'rgba(0, 0, 0, 0)',
      borders: Array(3).fill('rgba(0, 0, 0, 0)'),
      radius: '10px',
      inset: ['4px', '3px', '4px', '3px'],
    });
    expect(await detailsTab.getAttribute('aria-selected')).toBe('false');
    expect(await detailsTab.boundingBox()).toEqual(detailsBefore);

    const timingTab = page
      .getByRole('tablist', { name: 'Diagnostics views' })
      .getByRole('tab', { name: 'Timing' });
    const timingBefore = await timingTab.boundingBox();
    const readLabelOffset = () =>
      timingTab.evaluate((el) => {
        const range = document.createRange();
        range.selectNodeContents(el);
        const label = range.getBoundingClientRect();
        const tab = el.getBoundingClientRect();
        const hover = getComputedStyle(el, '::before');
        const hoverCenter =
          (tab.top + Number.parseFloat(hover.top) + tab.bottom - Number.parseFloat(hover.bottom)) /
          2;
        return (label.top + label.bottom) / 2 - hoverCenter;
      });
    const labelOffsetBefore = await readLabelOffset();
    await timingTab.hover();
    await expect
      .poll(() => timingTab.evaluate((el) => getComputedStyle(el, '::before').backgroundColor))
      .toBe(result.line.controlHover);
    expect(
      await timingTab.evaluate((el) => {
        const hover = getComputedStyle(el, '::before');
        return {
          background: getComputedStyle(el).backgroundColor,
          radius: hover.borderTopLeftRadius,
          inset: [hover.top, hover.right, hover.bottom, hover.left],
        };
      }),
    ).toEqual({
      background: 'rgba(0, 0, 0, 0)',
      radius: '6px',
      inset: ['3px', '2px', '3px', '2px'],
    });
    const labelOffsetAfter = await readLabelOffset();
    expect(Math.abs(labelOffsetAfter)).toBeLessThanOrEqual(1.5);
    expect(Math.abs(labelOffsetAfter - labelOffsetBefore)).toBeLessThanOrEqual(0.5);
    expect(await timingTab.getAttribute('aria-selected')).toBe('false');
    expect(await timingTab.boundingBox()).toEqual(timingBefore);
    await page.mouse.move(0, 0);
    await expect
      .poll(() => timingTab.evaluate((el) => getComputedStyle(el, '::before').backgroundColor))
      .toBe('rgba(0, 0, 0, 0)');

    expect(result.line.variant).toBe('line');
    expect(result.line.indicatorCount).toBe(1);
    expect(result.line.listHeight).toBe(32);
    expect(result.line.listWidth).toBeCloseTo(result.line.parentWidth, 0);
    expect(result.line.track).toBe('rgba(0, 0, 0, 0)');
    expect(result.line.triggerWidths[0]).toBeCloseTo(result.line.triggerWidths[1] ?? 0, 0);
    expect(result.line.triggerWidths[1]).toBeCloseTo(result.line.triggerWidths[2] ?? 0, 0);
    expect(result.line.indicator).toBe(result.line.accentInk);
    expect(result.line.indicatorHeight).toBeCloseTo(2, 0);
    expect(Math.abs(result.line.indicatorLeftDelta ?? 99)).toBeLessThanOrEqual(1);
    expect(result.line.indicatorWidthDelta).toBeCloseTo(0, 0);
    expect(result.line.activeText).toBe(result.line.accentInk);
    expect(result.line.activeWeight).toBeGreaterThanOrEqual(600);
  };

  for (const palette of palettes) {
    await selectPalette(page, palette);
    await assertColorsAndGeometry();
  }
  await page.emulateMedia({ colorScheme: 'light' });
  await expect(page.locator('html')).toHaveAttribute('data-color-mode', 'light');
  await assertColorsAndGeometry();
  const primaryList = page.getByRole('tablist', { name: 'Utility views' });
  const details = primaryList.getByRole('tab', { name: 'Details' });
  await details.click();
  expect(
    await details.evaluate((el) => ({
      outerRadius: getComputedStyle(el).borderTopLeftRadius,
      innerRadius: getComputedStyle(el).borderTopRightRadius,
      outerShoulder: getComputedStyle(el, '::before').content,
      innerShoulder: getComputedStyle(el, '::after').width,
      outerBorder: getComputedStyle(el).borderLeftColor,
    })),
  ).toEqual({
    outerRadius: '0px',
    innerRadius: '10px',
    outerShoulder: 'none',
    innerShoulder: '10px',
    outerBorder: 'rgba(0, 0, 0, 0)',
  });
  expect(
    await details.evaluate((el) =>
      Math.abs(
        el.getBoundingClientRect().top - (el.parentElement?.getBoundingClientRect().top ?? 0),
      ),
    ),
  ).toBeLessThanOrEqual(1);
  expect(
    await details.evaluate((el) =>
      Math.abs(
        el.getBoundingClientRect().left - (el.parentElement?.getBoundingClientRect().left ?? 0),
      ),
    ),
  ).toBeLessThanOrEqual(1);
  const runtime = primaryList.getByRole('tab', { name: 'Runtime' });
  const runtimeBefore = await runtime.boundingBox();
  await runtime.hover();
  await expect
    .poll(() =>
      runtime.evaluate((el) => {
        const hover = getComputedStyle(el, '::before');
        return hover.backgroundColor !== 'rgba(0, 0, 0, 0)' && hover.borderTopLeftRadius === '10px';
      }),
    )
    .toBe(true);
  await expect(details).toHaveAttribute('aria-selected', 'true');
  await expect(runtime).toHaveAttribute('aria-selected', 'false');
  expect(await runtime.boundingBox()).toEqual(runtimeBefore);
  await runtime.click();
  await page.emulateMedia({ forcedColors: 'active' });
  await expect
    .poll(() =>
      page.evaluate(() => {
        const active = document.querySelector<HTMLElement>(
          '[data-slot="tabs-list"][aria-label="Utility views"] [role="tab"][aria-selected="true"]',
        );
        if (!active) return false;
        const activeBg = getComputedStyle(active).backgroundColor;
        const activeColor = getComputedStyle(active).color;
        return (
          activeBg !== 'rgba(0, 0, 0, 0)' &&
          activeColor !== 'rgba(0, 0, 0, 0)' &&
          activeColor !== activeBg
        );
      }),
    )
    .toBe(true);
});

async function verifyScrollbarPalette(
  page: Page,
  palette: PaletteId,
  options: { withKeyboardAndDrag?: boolean; withLightAndForcedColors?: boolean } = {},
) {
  await page.goto('/');
  const grid = page.getByRole('grid');
  const viewport = page.locator('[data-track-table-viewport]');
  const scrollArea = page.locator('[data-slot="scroll-area"]:has([role="grid"])');
  const scrollbar = scrollArea.locator(
    '[data-slot="scroll-area-scrollbar"][data-orientation="vertical"]',
  );
  const thumb = scrollbar.locator('[data-slot="scroll-area-thumb"]');
  await expect(grid).toBeVisible();

  const expectHidden = async () => {
    await expect
      .poll(() => scrollbar.evaluate((element) => getComputedStyle(element).opacity))
      .toBe('0');
    await expect
      .poll(() => scrollbar.evaluate((element) => getComputedStyle(element).pointerEvents))
      .toBe('none');
  };
  const expectHoverVisible = async () => {
    await expect
      .poll(() => scrollbar.evaluate((element) => getComputedStyle(element).opacity))
      .toBe('1');
    await expect
      .poll(() => scrollbar.evaluate((element) => getComputedStyle(element).pointerEvents))
      .toBe('auto');
  };
  const expectActive = async () => {
    await expect
      .poll(
        () =>
          scrollbar.evaluate((element) => {
            const active =
              element.hasAttribute('data-scrolling') ||
              element.getAttribute('data-dragging') === 'true';
            const style = getComputedStyle(element);
            return active && Number.parseFloat(style.opacity) > 0 && style.pointerEvents === 'auto';
          }),
        { intervals: [10, 20, 40] },
      )
      .toBe(true);
  };
  const waitForScrollToSettle = async () => {
    await expect
      .poll(() => scrollbar.evaluate((element) => element.hasAttribute('data-scrolling')))
      .toBe(false);
  };

  // Observe the transient reveal before input, even if the test worker is delayed afterward.
  const expectScrollRevealObserved = async (scroll: () => Promise<void>) => {
    await scrollbar.evaluate((element) => {
      const state = { sawActiveReveal: false };
      let frame: number | null = null;
      const record = () => {
        if (state.sawActiveReveal || !element.hasAttribute('data-scrolling')) return;
        const style = getComputedStyle(element);
        if (Number.parseFloat(style.opacity) > 0 && style.pointerEvents === 'auto') {
          state.sawActiveReveal = true;
        } else if (frame === null) {
          frame = requestAnimationFrame(() => {
            frame = null;
            record();
          });
        }
      };
      const observer = new MutationObserver(record);
      observer.observe(element, { attributes: true, attributeFilter: ['data-scrolling'] });
      (
        window as unknown as {
          __scrollRevealObservation?: { state: typeof state; stop: () => void };
        }
      ).__scrollRevealObservation = {
        state,
        stop: () => {
          observer.disconnect();
          if (frame !== null) cancelAnimationFrame(frame);
        },
      };
    });
    try {
      await scroll();
      await expect
        .poll(
          () =>
            page.evaluate(() => {
              const obs = (
                window as unknown as {
                  __scrollRevealObservation?: { state: { sawActiveReveal: boolean } };
                }
              ).__scrollRevealObservation;
              return obs?.state.sawActiveReveal === true;
            }),
          { intervals: [10, 20, 40] },
        )
        .toBe(true);
    } finally {
      if (!page.isClosed()) {
        await page.evaluate(() => {
          const win = window as unknown as {
            __scrollRevealObservation?: { stop: () => void };
          };
          win.__scrollRevealObservation?.stop();
          delete win.__scrollRevealObservation;
        });
      }
    }
  };
  const readContrastColors = async () =>
    scrollArea.evaluate((area) => {
      const track = area.querySelector<HTMLElement>('[role="grid"]');
      const thumbElement = area.querySelector<HTMLElement>('[data-slot="scroll-area-thumb"]');
      const scrollbarElement = area.querySelector<HTMLElement>(
        '[data-slot="scroll-area-scrollbar"]',
      );
      if (!track || !thumbElement || !scrollbarElement) return null;
      return {
        thumb: getComputedStyle(thumbElement).backgroundColor,
        surface: getComputedStyle(track).backgroundColor,
        track: getComputedStyle(scrollbarElement).backgroundColor,
      };
    });

  await test.step(`select ${palette} and verify the menu closes`, async () => {
    await selectPalette(page, palette);
  });

  if (options.withLightAndForcedColors) {
    await test.step('preserve contrast and visibility in light mode', async () => {
      await page.emulateMedia({ colorScheme: 'light' });
      await expect(page.locator('html')).toHaveAttribute('data-color-mode', 'light');
      await viewport.evaluate((element) => {
        element.scrollTop = 0;
      });
      await page.mouse.move(0, 0);
      await expectHidden();
      const previousTop = await viewport.evaluate((element) => element.scrollTop);
      await viewport.hover();
      await expectScrollRevealObserved(async () => {
        await page.mouse.wheel(0, 320);
        await page.mouse.wheel(0, 320);
        await expect
          .poll(() => viewport.evaluate((element) => element.scrollTop), {
            intervals: [10, 20, 40],
          })
          .toBeGreaterThan(previousTop);
      });
      const colors = await readContrastColors();
      expect(colors).not.toBeNull();
      if (colors) expect(contrast(colors.thumb, colors.surface)).toBeGreaterThanOrEqual(3);
    });

    await test.step('retain visible scrollbar controls in forced colors', async () => {
      await page.emulateMedia({ forcedColors: 'active' });
      const mode = await page.evaluate(() => ({
        matches: matchMedia('(forced-colors: active)').matches,
        palette: document.documentElement.dataset.palette,
        colorMode: document.documentElement.dataset.colorMode,
      }));
      expect(mode).toEqual({ matches: true, palette, colorMode: 'light' });
      await expect
        .poll(() => scrollbar.evaluate((element) => getComputedStyle(element).opacity))
        .toBe('1');
      await expect
        .poll(() => scrollbar.evaluate((element) => getComputedStyle(element).pointerEvents))
        .toBe('auto');
      await expect
        .poll(() => thumb.evaluate((element) => getComputedStyle(element).backgroundColor))
        .not.toBe('rgba(0, 0, 0, 0)');
    });
    return;
  }

  await test.step('reveal the scrollbar on pane hover before scrolling', async () => {
    await viewport.evaluate((element) => {
      element.scrollTop = 0;
    });
    await page.mouse.move(0, 0);
    await expectHidden();
    await page.locator('[data-slot="track-browser-header"]').hover();
    await expectHoverVisible();
    expect(await viewport.evaluate((element) => element.scrollTop)).toBe(0);
    await page.getByRole('row', { name: /Aurora Landing/ }).hover();
    await expectHoverVisible();
    await page.mouse.move(0, 0);
    await expectHidden();
  });

  if (options.withKeyboardAndDrag) {
    await test.step('reveal the scrollbar through focused keyboard scrolling', async () => {
      await grid.focus();
      await expect(grid).toBeFocused();
      await expectHidden();
      const previousTop = await viewport.evaluate((element) => element.scrollTop);
      await expectScrollRevealObserved(async () => {
        await page.keyboard.press('PageDown');
        await page.keyboard.press('PageDown');
        await expect
          .poll(() => viewport.evaluate((element) => element.scrollTop), {
            intervals: [10, 20, 40],
          })
          .toBeGreaterThan(previousTop);
      });
      await waitForScrollToSettle();
      await expectHidden();
    });
  }

  await test.step('reveal the scrollbar during wheel scrolling and retain contrast', async () => {
    const previousTop = await viewport.evaluate((element) => element.scrollTop);
    await viewport.hover();
    await expectScrollRevealObserved(async () => {
      await page.mouse.wheel(0, 320);
      await page.mouse.wheel(0, 320);
      await expect
        .poll(() => viewport.evaluate((element) => element.scrollTop), {
          intervals: [10, 20, 40],
        })
        .toBeGreaterThan(previousTop);
    });

    const colors = await readContrastColors();
    expect(colors).not.toBeNull();
    if (colors) {
      expect(colors.track).toBe('rgba(0, 0, 0, 0)');
      expect(contrast(colors.thumb, colors.surface)).toBeGreaterThanOrEqual(3);
    }
  });

  if (options.withKeyboardAndDrag) {
    await test.step('preserve thumb drag and pointer-cancel cleanup', async () => {
      const thumbBox = await thumb.boundingBox();
      expect(thumbBox).not.toBeNull();
      if (!thumbBox) throw new Error('The overflowing Library thumb has no bounds.');
      const thumbX = thumbBox.x + thumbBox.width / 2;
      const thumbY = thumbBox.y + thumbBox.height / 2;
      await page.mouse.move(thumbX, thumbY);
      await page.mouse.wheel(0, 32);
      await page.mouse.wheel(0, 32);
      await expect
        .poll(() => scrollbar.evaluate((element) => element.hasAttribute('data-scrolling')))
        .toBe(true);
      await page.mouse.down();
      await page.mouse.move(thumbX, thumbY + 14);
      await expect.poll(() => scrollbar.getAttribute('data-dragging')).toBe('true');
      await expectActive();
      await waitForScrollToSettle();
      await expect
        .poll(() => scrollbar.evaluate((element) => getComputedStyle(element).opacity))
        .toBe('1');
      await expect
        .poll(() => scrollbar.evaluate((element) => getComputedStyle(element).pointerEvents))
        .toBe('auto');

      await page.mouse.up();
      await expect.poll(() => scrollbar.getAttribute('data-dragging')).toBeNull();
      await waitForScrollToSettle();
      await expectHoverVisible();
      await page.mouse.move(0, 0);
      await expectHidden();

      const cancelThumbBox = await thumb.boundingBox();
      expect(cancelThumbBox).not.toBeNull();
      if (!cancelThumbBox) throw new Error('The overflowing Library thumb has no bounds.');
      const cancelX = cancelThumbBox.x + cancelThumbBox.width / 2;
      const cancelY = cancelThumbBox.y + cancelThumbBox.height / 2;
      await page.mouse.move(cancelX, cancelY);
      await page.mouse.wheel(0, 32);
      await page.mouse.wheel(0, 32);
      await expect
        .poll(() => scrollbar.evaluate((element) => element.hasAttribute('data-scrolling')))
        .toBe(true);
      await page.mouse.down();
      await page.mouse.move(cancelX, cancelY + 14);
      await expect.poll(() => scrollbar.getAttribute('data-dragging')).toBe('true');
      await scrollbar.evaluate((element) =>
        element.dispatchEvent(new PointerEvent('pointercancel', { bubbles: true, pointerId: 1 })),
      );
      await expect.poll(() => scrollbar.getAttribute('data-dragging')).toBeNull();
      await page.mouse.up();
      await waitForScrollToSettle();
      await expectHoverVisible();
      await page.mouse.move(0, 0);
      await expectHidden();
    });
  } else {
    await test.step('retain the scrollbar while hovered and hide after leaving', async () => {
      await waitForScrollToSettle();
      await expectHoverVisible();
      await page.mouse.move(0, 0);
      await expectHidden();
    });
  }
}

for (const [paletteIndex, palette] of palettes.entries()) {
  test(`scrollbar visibility stays correct for the ${palette} palette`, async ({ page }) => {
    await verifyScrollbarPalette(page, palette, { withKeyboardAndDrag: paletteIndex === 0 });
  });
}

test('scrollbar visibility remains correct in light and forced colors', async ({ page }) => {
  await verifyScrollbarPalette(page, 'classic', { withLightAndForcedColors: true });
});
test('expanded Playback Profile fits at 800 by 560 and keeps Select inside the viewport', async ({
  page,
}) => {
  await page.setViewportSize({ width: 800, height: 560 });
  await page.goto('/');
  await page.getByRole('row', { name: /Blue Bird/ }).click();
  await page.getByRole('button', { name: 'Configure playback profile' }).click();
  const profile = page.getByRole('dialog', { name: 'Playback profile' });
  await profile.getByText('Advanced timing', { exact: true }).click();
  await expect(profile.getByLabel('FPS')).toBeVisible();
  await expect(profile.getByText('Frame duration')).toBeVisible();
  await expect(profile.getByText('Base hold duration')).toBeVisible();
  await expect(profile.getByText('Effective target hold')).toBeVisible();
  await expect(profile.getByRole('button', { name: 'Test playback (no input)' })).toBeVisible();

  for (const viewportSize of [
    { width: 800, height: 560 },
    { width: 1200, height: 760 },
    { width: 1366, height: 768 },
  ]) {
    await page.setViewportSize(viewportSize);
    const geometry = await profile.evaluate((element) => {
      const viewport = element.querySelector<HTMLElement>('[data-slot="scroll-area-viewport"]');
      if (!viewport) return null;
      const viewportRect = viewport.getBoundingClientRect();
      const controls = Array.from(
        element.querySelectorAll<HTMLElement>('button, summary, [role="combobox"]'),
      ).filter((control) => getComputedStyle(control).display !== 'none');
      return {
        viewport: {
          top: viewportRect.top,
          bottom: viewportRect.bottom,
          left: viewportRect.left,
          right: viewportRect.right,
          clientWidth: viewport.clientWidth,
          scrollWidth: viewport.scrollWidth,
          clientHeight: viewport.clientHeight,
          scrollHeight: viewport.scrollHeight,
        },
        scrollbars: element.querySelectorAll('[data-slot="scroll-area-scrollbar"]').length,
        controls: controls.map((control) => {
          const rect = control.getBoundingClientRect();
          return { top: rect.top, bottom: rect.bottom, left: rect.left, right: rect.right };
        }),
      };
    });
    expect(
      geometry,
      `${viewportSize.width}x${viewportSize.height} profile viewport`,
    ).not.toBeNull();
    if (!geometry) throw new Error('Playback Profile has no scroll viewport.');
    expect(geometry.viewport.scrollHeight).toBeLessThanOrEqual(geometry.viewport.clientHeight + 1);
    expect(geometry.viewport.scrollWidth).toBeLessThanOrEqual(geometry.viewport.clientWidth + 1);
    expect(geometry.scrollbars).toBe(0);
    for (const control of geometry.controls) {
      expect(control.top).toBeGreaterThanOrEqual(geometry.viewport.top - 1);
      expect(control.bottom).toBeLessThanOrEqual(geometry.viewport.bottom + 1);
      expect(control.left).toBeGreaterThanOrEqual(geometry.viewport.left - 1);
      expect(control.right).toBeLessThanOrEqual(geometry.viewport.right + 1);
    }
  }

  await page.setViewportSize({ width: 800, height: 560 });

  const baseHold = profile.getByRole('combobox', { name: 'Base hold' });
  await baseHold.click();
  const select = page.locator('[data-slot="select-content"]:visible');
  await expect(select).toBeVisible();
  const selectBox = await select.boundingBox();
  expect(selectBox).not.toBeNull();
  if (selectBox) {
    expect(selectBox.x).toBeGreaterThanOrEqual(0);
    expect(selectBox.x + selectBox.width).toBeLessThanOrEqual(800);
    expect(selectBox.y).toBeGreaterThanOrEqual(0);
    expect(selectBox.y + selectBox.height).toBeLessThanOrEqual(560);
  }
});

test('Settings scrollbar hover and popup isolation', async ({ page }) => {
  await page.setViewportSize({ width: 640, height: 320 });
  await page.goto('/');
  await page.getByRole('button', { name: 'Open settings' }).click();
  const settings = page.getByRole('dialog', { name: 'Settings' });
  await settings.getByRole('button', { name: 'Appearance', exact: true }).click();

  const scrollbars = settings.locator('[data-slot="scroll-area-scrollbar"]');
  const region = settings.locator('[data-slot="settings-content-scroll-region"]');
  const viewport = region.locator('[data-settings-content]');
  const scrollbar = region.locator('[data-slot="scroll-area-scrollbar"]');
  await expect
    .poll(() => viewport.evaluate((element) => element.scrollHeight > element.clientHeight))
    .toBe(true);
  await expect(scrollbar).toHaveCount(1);

  const expectAllHidden = async () => {
    for (const bar of await scrollbars.all()) {
      await expect(bar).toHaveCSS('opacity', '0');
      await expect(bar).toHaveCSS('pointer-events', 'none');
    }
  };

  // Category selection leaves the pointer over navigation. Establish an idle
  // baseline outside both scroll regions before asserting their visibility.
  await page.mouse.move(0, 0);
  await expectAllHidden();
  const before = await viewport.evaluate((element) => ({
    top: element.scrollTop,
    width: element.clientWidth,
  }));
  await viewport.hover();
  await expect(scrollbar).toHaveCSS('opacity', '1');
  await expect(scrollbar).toHaveCSS('pointer-events', 'auto');
  expect(
    await viewport.evaluate((element) => ({
      top: element.scrollTop,
      width: element.clientWidth,
    })),
  ).toEqual(before);

  await page.mouse.move(0, 0);
  await expectAllHidden();
  const categoryNavigation = settings.getByRole('navigation', { name: 'Settings categories' });
  await categoryNavigation.focus();
  await expect(categoryNavigation).toBeFocused();
  await expectAllHidden();

  // Keyboard activation isolates popup/focus behavior from pointer hover.
  const palette = settings.getByRole('combobox', { name: 'Dark palette' });
  await palette.press('Enter');
  await expect(page.locator('[data-slot="select-content"]:visible')).toBeVisible();
  await expectAllHidden();
});

test('Settings keeps all six category rows vertical and visible at compact supported sizes', async ({
  page,
}) => {
  const categoryNames = ['Playback', 'Appearance', 'Diagnostics', 'Updates', 'Donate', 'About'];
  for (const viewport of [
    { width: 800, height: 560 },
    { width: 640, height: 448 },
  ]) {
    await page.setViewportSize(viewport);
    await page.goto('/');
    await page.getByRole('button', { name: 'Open settings' }).click();
    const navigation = page
      .getByRole('dialog', { name: 'Settings' })
      .getByRole('navigation', { name: 'Settings categories' });
    const rows = categoryNames.map((name) => navigation.getByRole('button', { name, exact: true }));
    for (const row of rows) await expect(row).toBeInViewport();
    const rowTops = await Promise.all(rows.map((row) => row.boundingBox()));
    for (let index = 1; index < rowTops.length; index += 1) {
      expect(rowTops[index]?.y).toBeGreaterThan(rowTops[index - 1]?.y ?? 0);
    }
  }
});

async function setFeatureTheme(page: Page, theme: 'Light' | 'Dark') {
  await page.getByRole('button', { name: 'Open settings' }).click();
  const settings = page.getByRole('dialog', { name: 'Settings' });
  await settings.getByRole('button', { name: 'Appearance', exact: true }).click();
  await settings.getByRole('radio', { name: theme, exact: true }).click();
  await expect(page.locator('html')).toHaveAttribute('data-color-mode', theme.toLowerCase());
  await settings.getByRole('button', { name: 'Close settings' }).click();
  await expect(settings).toBeHidden();
}

async function verifyFeatureScrollViewport(page: Page, viewport: Locator, shouldOverflow: boolean) {
  const scrollArea = viewport.locator('xpath=..');
  const scrollbar = scrollArea.locator('[data-slot="scroll-area-scrollbar"]');
  const thumb = scrollbar.locator('[data-slot="scroll-area-thumb"]');
  await expect(scrollArea).toHaveAttribute('data-slot', 'scroll-area');

  const geometry = await viewport.evaluate((element) => ({
    clientHeight: element.clientHeight,
    scrollHeight: element.scrollHeight,
    clientWidth: element.clientWidth,
    scrollWidth: element.scrollWidth,
    nativeScrollbarWidth: getComputedStyle(element).scrollbarWidth,
    webkitScrollbarDisplay: getComputedStyle(element, '::-webkit-scrollbar').display,
    nestedViewports: element.querySelectorAll('[data-slot="scroll-area-viewport"]').length,
  }));
  expect(geometry.nativeScrollbarWidth).toBe('none');
  expect(geometry.webkitScrollbarDisplay).toBe('none');
  expect(geometry.scrollWidth).toBeLessThanOrEqual(geometry.clientWidth + 1);
  expect(geometry.nestedViewports).toBe(0);
  if (shouldOverflow) {
    expect(geometry.scrollHeight).toBeGreaterThan(geometry.clientHeight);
    await expect(scrollbar).toHaveCount(1);
    await expect(thumb).toHaveCount(1);
  } else {
    expect(geometry.scrollHeight).toBeLessThanOrEqual(geometry.clientHeight + 1);
    await expect(scrollbar).toHaveCount(0);
    return;
  }

  await page.mouse.move(0, 0);
  await expect
    .poll(() => scrollbar.evaluate((element) => getComputedStyle(element).opacity))
    .toBe('0');
  await expect
    .poll(() => scrollbar.evaluate((element) => getComputedStyle(element).pointerEvents))
    .toBe('none');

  await viewport.focus();
  const keyboardStart = await viewport.evaluate((element) => element.scrollTop);
  await page.keyboard.press('PageDown');
  await expect
    .poll(() => viewport.evaluate((element) => element.scrollTop))
    .toBeGreaterThan(keyboardStart);
  await expect
    .poll(() => scrollbar.evaluate((element) => element.hasAttribute('data-scrolling')))
    .toBe(true);

  await page.mouse.move(0, 0);
  await viewport.evaluate((element) => {
    element.scrollTop = 0;
  });
  const bounds = await viewport.boundingBox();
  expect(bounds).not.toBeNull();
  if (!bounds) throw new Error('Feature scroll viewport has no bounds.');
  await page.mouse.move(bounds.x + bounds.width / 2, bounds.y + bounds.height / 2);
  await page.mouse.wheel(0, 280);
  await expect.poll(() => viewport.evaluate((element) => element.scrollTop)).toBeGreaterThan(0);
  await expect
    .poll(() => scrollbar.evaluate((element) => getComputedStyle(element).opacity))
    .toBe('1');

  const thumbBounds = await thumb.boundingBox();
  expect(thumbBounds).not.toBeNull();
  if (!thumbBounds) throw new Error('Feature scrollbar thumb has no bounds while scrolling.');
  const thumbX = thumbBounds.x + thumbBounds.width / 2;
  const thumbY = thumbBounds.y + thumbBounds.height / 2;
  await page.mouse.move(thumbX, thumbY);
  await page.mouse.down();
  await page.mouse.move(thumbX, thumbY + 12);
  await expect.poll(() => scrollbar.getAttribute('data-dragging')).toBe('true');
  await expect
    .poll(() => scrollbar.evaluate((element) => getComputedStyle(element).opacity))
    .toBe('1');
  await page.mouse.up();
  await page.mouse.move(0, 0);
  await expect.poll(() => scrollbar.getAttribute('data-dragging')).toBeNull();
  await expect
    .poll(() => scrollbar.evaluate((element) => getComputedStyle(element).opacity))
    .toBe('0');
}

test('Playback Guide uses the shared viewport across wide, compact, theme, and forced-color states', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1366, height: 768 });
  await page.goto('/');
  await setFeatureTheme(page, 'Dark');
  const opener = page.getByRole('button', { name: 'Playback guide' });
  await opener.click();
  const guide = page.getByRole('dialog', { name: 'Playback guide' });
  const wideViewport = guide.locator('[data-playback-guide-viewport]');
  await expect(wideViewport).toHaveCount(1);
  await verifyFeatureScrollViewport(page, wideViewport, false);
  const darkThumbColor = await guide
    .locator('[data-slot="scroll-area"]')
    .evaluate((element) => getComputedStyle(element).getPropertyValue('--scrollbar-thumb').trim());
  await page.keyboard.press('Escape');
  await expect(guide).toBeHidden();
  await expect(opener).toBeFocused();

  await setFeatureTheme(page, 'Light');
  await page.setViewportSize({ width: 640, height: 320 });
  await opener.click();
  const compactGuide = page.getByRole('dialog', { name: 'Playback guide' });
  const compactViewport = compactGuide.locator('[data-playback-guide-viewport]');
  await expect(compactViewport).toHaveCount(1);
  await verifyFeatureScrollViewport(page, compactViewport, true);
  const lightThumbColor = await compactGuide
    .locator('[data-slot="scroll-area"]')
    .evaluate((element) => getComputedStyle(element).getPropertyValue('--scrollbar-thumb').trim());
  expect(lightThumbColor).not.toBe('');
  expect(lightThumbColor).not.toBe(darkThumbColor);

  await page.emulateMedia({ forcedColors: 'active' });
  const guideScrollbar = compactGuide.locator('[data-slot="scroll-area-scrollbar"]');
  await expect(guideScrollbar).toHaveCSS('opacity', '1');
  await expect(guideScrollbar).toHaveCSS('pointer-events', 'auto');
  await expectNoSeriousAccessibilityViolations(page);
  await page.keyboard.press('Escape');
  await expect(opener).toBeFocused();
});

test('Network Inspector uses the shared viewport and retains responsive scrolling and theme behavior', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1366, height: 768 });
  await page.goto('/?mockNetworkInspector=populated');
  await page.evaluate(() => window.localStorage.clear());
  await page.reload();
  await setFeatureTheme(page, 'Dark');
  await page.getByRole('button', { name: 'Open utility panel' }).click();
  const inspector = page.locator('#utility-inspector');
  await inspector.getByRole('tab', { name: 'Network' }).click();
  const network = inspector.getByRole('region', { name: 'Network Inspector' });
  await network.getByRole('button', { name: 'Start inspection' }).click();
  await expect(network.getByRole('status').first()).toHaveText('Observing');
  const viewport = network;
  const networkScrollArea = viewport.locator('xpath=..');
  await expect(viewport).toHaveAttribute('data-network-inspector-viewport', 'true');
  await verifyFeatureScrollViewport(page, viewport, false);

  await page.setViewportSize({ width: 640, height: 448 });
  await network.getByText('Show all observed TCP peers · 24').click();
  await verifyFeatureScrollViewport(page, viewport, true);
  const darkThumbColor = await networkScrollArea.evaluate((element) =>
    getComputedStyle(element).getPropertyValue('--scrollbar-thumb').trim(),
  );

  const retainedScrollTop = await viewport.evaluate((element) => element.scrollTop);
  await inspector.getByRole('tab', { name: 'Runtime' }).click();
  await inspector.getByRole('tab', { name: 'Network' }).click();
  await expect
    .poll(() => viewport.evaluate((element) => element.scrollTop))
    .toBeGreaterThanOrEqual(retainedScrollTop - 1);

  await setFeatureTheme(page, 'Light');
  const lightThumbColor = await networkScrollArea.evaluate((element) =>
    getComputedStyle(element).getPropertyValue('--scrollbar-thumb').trim(),
  );
  expect(lightThumbColor).not.toBe(darkThumbColor);
  await page.emulateMedia({ forcedColors: 'active' });
  const networkScrollbar = networkScrollArea.locator('[data-slot="scroll-area-scrollbar"]');
  await expect(networkScrollbar).toHaveCSS('opacity', '1');
  await expect(networkScrollbar).toHaveCSS('pointer-events', 'auto');
  await expectNoSeriousAccessibilityViolations(page);
});
