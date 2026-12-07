import { test, expect } from '@playwright/test';
import type { Page } from '@playwright/test';

const origin = process.env.PLAYWRIGHT_BASE_URL;
if (!origin) {
  throw new Error(
    'PLAYWRIGHT_BASE_URL is required. Run tests through "bun run test:e2e" or provide an explicit PLAYWRIGHT_BASE_URL.',
  );
}

async function contrastRatio(page: Page, selector: string) {
  return page.locator(selector).evaluate((element: HTMLElement) => {
    const style = window.getComputedStyle(element);
    const context = document.createElement('canvas').getContext('2d', {
      willReadFrequently: true,
    });
    if (!context) throw new Error('Canvas 2D is unavailable for computed-color measurement');

    const channels = (color: string) => {
      context.clearRect(0, 0, 1, 1);
      context.fillStyle = color;
      context.fillRect(0, 0, 1, 1);
      return Array.from(context.getImageData(0, 0, 1, 1).data)
        .slice(0, 3)
        .map((channel) => channel / 255);
    };
    const luminance = (color: string) =>
      channels(color)
        .map((channel) =>
          channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4,
        )
        .reduce((sum, channel, index) => sum + channel * [0.2126, 0.7152, 0.0722][index], 0);
    const foreground = luminance(style.color);
    const background = luminance(style.backgroundColor);
    const lighter = Math.max(foreground, background);
    const darker = Math.min(foreground, background);
    return (lighter + 0.05) / (darker + 0.05);
  });
}

/*
 * Retired contract: the Home-only language control (`.home-language`) and the
 * documentation-only locale switcher (`.locale-switch__option`). The unified
 * shell exposes one `.locale-link` on every route, so contrast is measured on
 * that single control in both locales and on both page families.
 */
test.describe('computed contrast in the localized global shell', () => {
  for (const route of ['/', '/vi/'] as const) {
    test(route + ' locale link and release action have readable text', async ({ page }) => {
      await page.goto(origin + route);
      const localeLink = page.locator('.site-header .locale-link');
      await expect(localeLink).toBeVisible();
      expect(await contrastRatio(page, '.site-header .locale-link')).toBeGreaterThanOrEqual(4.5);
      await expect(page.locator('.site-header .header-download')).toBeVisible();
      expect(await contrastRatio(page, '.site-header .header-download')).toBeGreaterThanOrEqual(
        4.5,
      );

      await page.goto(origin + route + 'faq/');
      await expect(page.locator('.site-header .locale-link')).toBeVisible();
      await expect(page.locator('.site-header .header-download')).toBeVisible();
      expect(await contrastRatio(page, '.site-header .locale-link')).toBeGreaterThanOrEqual(4.5);
      expect(await contrastRatio(page, '.site-header .header-download')).toBeGreaterThanOrEqual(
        4.5,
      );
    });
  }
});
