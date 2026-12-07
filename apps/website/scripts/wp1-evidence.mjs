/*
 * WP1 visual evidence capture.
 *
 * Captures baseline vs candidate screenshots for the routes and viewports the
 * refactor spec requires, plus geometry probes. Baseline is rendered from a
 * separate worktree at the baseline SHA; candidate from this checkout's dist.
 *
 * Usage:
 *   bun scripts/wp1-evidence.mjs --mode candidate --out <dir>
 *   bun scripts/wp1-evidence.mjs --mode baseline  --out <dir> --base-url <url>
 */
import { chromium } from '@playwright/test';
import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

const args = process.argv.slice(2);
const arg = (name, fallback) => {
  const index = args.indexOf(`--${name}`);
  return index === -1 ? fallback : args[index + 1];
};

const mode = arg('mode', 'candidate');
const outDir = arg('out', 'evidence');
const baseUrl = arg('base-url', '');

const SHOTS = [
  { id: 'home-en', route: '/', locale: 'en' },
  { id: 'home-vi', route: '/vi/', locale: 'vi' },
  { id: 'guides-en', route: '/guides/', locale: 'en' },
  { id: 'guides-vi', route: '/vi/guides/', locale: 'vi' },
  { id: 'article-en', route: '/guides/windows-setup/', locale: 'en' },
  { id: 'article-vi', route: '/vi/guides/windows-setup/', locale: 'vi' },
  { id: 'faq-en', route: '/faq/', locale: 'en' },
  { id: 'faq-vi', route: '/vi/faq/', locale: 'vi' },
];

const VIEWPORTS = [
  { w: 320, h: 568, tag: '320x568' },
  { w: 390, h: 844, tag: '390x844' },
  { w: 768, h: 1024, tag: '768x1024' },
  { w: 1024, h: 768, tag: '1024x768' },
  { w: 1366, h: 768, tag: '1366x768' },
  { w: 1440, h: 900, tag: '1440x900' },
];

const GEOMETRY_VIEWPORTS = [
  { w: 360, h: 800, tag: '360x800' },
  { w: 1920, h: 1080, tag: '1920x1080' },
  { w: 844, h: 390, tag: '844x390' },
];

const joinUrl = (base, route) => `${base.replace(/\/$/, '')}${route}`;

const browser = await chromium.launch();
const manifest = { mode, baseUrl, capturedAt: new Date().toISOString(), shots: [], geometry: [] };

try {
  await mkdir(outDir, { recursive: true });

  for (const shot of SHOTS) {
    for (const viewport of VIEWPORTS) {
      const context = await browser.newContext({
        viewport: { width: viewport.w, height: viewport.h },
        deviceScaleFactor: 1,
        reducedMotion: 'reduce',
      });
      const page = await context.newPage();
      await page.goto(joinUrl(baseUrl, shot.route), { waitUntil: 'networkidle' });
      await page.evaluate(() => document.fonts.ready);
      await page.waitForTimeout(120);

      const name = `${shot.id}-${viewport.tag}.png`;
      await page.screenshot({ path: join(outDir, name), animations: 'disabled' });
      const full = `${shot.id}-${viewport.tag}-full.png`;
      await page.screenshot({ path: join(outDir, full), animations: 'disabled', fullPage: true });

      const metrics = await page.evaluate(() => ({
        documentWidth: document.documentElement.scrollWidth,
        viewport: document.documentElement.clientWidth,
        documentHeight: document.documentElement.scrollHeight,
        headerHeight:
          document.querySelector('.site-header')?.getBoundingClientRect().height ?? null,
        h1Count: document.querySelectorAll('h1').length,
      }));

      manifest.shots.push({
        id: shot.id,
        route: shot.route,
        viewport: viewport.tag,
        name,
        full,
        metrics,
      });
      await context.close();
    }
  }

  for (const viewport of GEOMETRY_VIEWPORTS) {
    const context = await browser.newContext({
      viewport: { width: viewport.w, height: viewport.h },
      reducedMotion: 'reduce',
    });
    const page = await context.newPage();
    await page.goto(joinUrl(baseUrl, '/'), { waitUntil: 'networkidle' });
    await page.evaluate(() => document.fonts.ready);
    const geometry = await page.evaluate(() => {
      /*
       * The unified shell uses `.rail`. The baseline tree used `.container` and
       * its per-band layout wrappers, so fall back to those to make the
       * before/after comparison meaningful instead of reporting `none`.
       */
      const rail =
        document.querySelector('.rail') ??
        document.querySelector('.container') ??
        document.querySelector('.home-intro__layout') ??
        document.querySelector('main');
      const railBox = rail?.getBoundingClientRect();
      const bands = [...document.querySelectorAll('.home > *')]
        .filter((element) => element.tagName !== 'SCRIPT')
        .map((element) => {
          const box = element.getBoundingClientRect();
          return { cls: element.className, top: box.top, bottom: box.bottom };
        });
      return {
        railSelector: rail ? rail.className : null,
        rail: railBox ? { left: railBox.left, right: railBox.right, width: railBox.width } : null,
        bands,
        documentWidth: document.documentElement.scrollWidth,
        clientWidth: document.documentElement.clientWidth,
      };
    });
    manifest.geometry.push({ viewport: viewport.tag, ...geometry });
    await context.close();
  }

  /*
   * Interaction and preference states the spec calls out: menu open, selected
   * nav, hover/focus/pressed on the product selector, preview pending/error/
   * selected, FAQ open, forced colors and reduced motion.
   */
  const stateShots = [];
  const capture = async (name, setup, options = {}) => {
    const context = await browser.newContext({
      viewport: options.viewport ?? { width: 1440, height: 900 },
      forcedColors: options.forcedColors ?? 'none',
      reducedMotion: options.reducedMotion ?? 'reduce',
      javaScriptEnabled: options.javaScriptEnabled ?? true,
    });
    const page = await context.newPage();
    try {
      await setup(page);
      await page.evaluate(() => document.fonts.ready).catch(() => {});
      await page.waitForTimeout(options.settle ?? 150);
      await page.screenshot({ path: join(outDir, name), animations: 'disabled' });
      stateShots.push({
        name,
        status: 'captured',
        ...options,
        viewport: options.viewport ?? { width: 1440, height: 900 },
      });
    } catch (error) {
      /*
       * The baseline tree predates this shell, so a state that depends on the
       * unified selectors does not exist there. Record the skip instead of
       * failing the whole capture; the manifest states which state was captured
       * on which tree.
       */
      stateShots.push({
        name,
        status: 'skipped',
        reason: String(error?.message ?? error).split('\n')[0],
        ...options,
        viewport: options.viewport ?? { width: 1440, height: 900 },
      });
    } finally {
      await context.close();
    }
  };

  // Menu open on mobile.
  await capture(
    'state-menu-open-390x844.png',
    async (page) => {
      await page.goto(joinUrl(baseUrl, '/'), { waitUntil: 'networkidle' });
      await page.locator('.menu-toggle').click();
      await page.locator('.site-menu').waitFor({ state: 'visible' });
    },
    { viewport: { width: 390, height: 844 } },
  );

  // Selected nav on a guide route (desktop).
  await capture('state-nav-selected-1440x900.png', async (page) => {
    await page.goto(joinUrl(baseUrl, '/guides/how-it-works/'), { waitUntil: 'networkidle' });
  });

  // Product selector: hover, then focus.
  await capture('state-selector-hover-1440x900.png', async (page) => {
    await page.goto(joinUrl(baseUrl, '/'), { waitUntil: 'networkidle' });
    await page.locator('[data-product-view="1"]').hover();
  });

  await capture('state-selector-focus-1440x900.png', async (page) => {
    await page.goto(joinUrl(baseUrl, '/'), { waitUntil: 'networkidle' });
    await page.locator('[data-product-view="1"]').focus();
  });

  // Preview pending: hold the image response.
  await capture('state-preview-pending-1440x900.png', async (page) => {
    await page.route('**/desktop-song-detail-browser-preview-1366x768.png', () => {});
    await page.goto(joinUrl(baseUrl, '/'), { waitUntil: 'networkidle' });
    await page.locator('[data-product-view="1"]').click();
    await page.locator('[data-product-status]').waitFor({ state: 'visible' });
  });

  // Preview error: abort the image.
  await capture('state-preview-error-1440x900.png', async (page) => {
    await page.route('**/desktop-song-detail-browser-preview-1366x768.png', (route) =>
      route.abort(),
    );
    await page.goto(joinUrl(baseUrl, '/'), { waitUntil: 'networkidle' });
    await page.locator('[data-product-view="1"]').click();
    await page.locator('[data-product-status]').waitFor({ state: 'visible' });
    await page.waitForTimeout(200);
  });

  // Preview selected (detail view committed).
  await capture('state-preview-selected-1440x900.png', async (page) => {
    await page.goto(joinUrl(baseUrl, '/'), { waitUntil: 'networkidle' });
    await page.locator('[data-product-view="1"]').click();
    await page.locator('[data-product-view="1"][aria-pressed="true"]').waitFor();
  });

  // FAQ item open.
  await capture('state-faq-open-1440x900.png', async (page) => {
    await page.goto(joinUrl(baseUrl, '/faq/'), { waitUntil: 'networkidle' });
    const first = page.locator('.faq-item').first();
    const trigger = first.locator('summary');
    if (await trigger.count()) await trigger.click();
    else await first.locator('button').first().click();
    await page.waitForTimeout(200);
  });

  // Forced colors at desktop and mobile.
  await capture(
    'state-forced-colors-1440x900.png',
    async (page) => {
      await page.goto(joinUrl(baseUrl, '/'), { waitUntil: 'networkidle' });
    },
    { forcedColors: 'active' },
  );

  await capture(
    'state-forced-colors-390x844.png',
    async (page) => {
      await page.goto(joinUrl(baseUrl, '/'), { waitUntil: 'networkidle' });
    },
    { viewport: { width: 390, height: 844 }, forcedColors: 'active' },
  );

  // Motion enabled (transition path, not the reduced-motion branch).
  await capture(
    'state-motion-1440x900.png',
    async (page) => {
      await page.goto(joinUrl(baseUrl, '/'), { waitUntil: 'networkidle' });
      await page.locator('[data-product-view="1"]').click();
      await page.locator('[data-product-view="1"][aria-pressed="true"]').waitFor();
    },
    { reducedMotion: 'no-preference' },
  );

  // No-JavaScript path.
  await capture(
    'state-no-js-1440x900.png',
    async (page) => {
      await page.goto(joinUrl(baseUrl, '/'), { waitUntil: 'networkidle' });
    },
    { javaScriptEnabled: false },
  );

  manifest.stateShots = stateShots;
} finally {
  await browser.close();
}

await writeFile(join(outDir, `manifest-${mode}.json`), JSON.stringify(manifest, null, 2));
console.log(
  `captured ${manifest.shots.length} screenshots + ${manifest.geometry.length} geometry probes -> ${outDir}`,
);
