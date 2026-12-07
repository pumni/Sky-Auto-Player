/*
 * WP2 visual evidence capture from the production build.
 *
 * Serves the already-built `dist/` through `astro preview` and captures the
 * viewports the spec's §15 E evidence list asks for. Normal motion, fonts and
 * images loaded, scrollY = 0. Screenshots are written to the output directory.
 */
import { chromium } from '@playwright/test';
import { mkdir, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';

const outDir = resolve(process.argv[2] ?? '../../docs/evidence/website-refactor/wp2');
await mkdir(outDir, { recursive: true });

const browser = await chromium.launch();
const manifest = [];

const shoot = async (
  name,
  { route = '/', width = 1440, height = 900, fullPage = false, prep } = {},
) => {
  const context = await browser.newContext({
    viewport: { width, height },
    deviceScaleFactor: 1,
    reducedMotion: 'no-preference',
  });
  const page = await context.newPage();
  await page.goto(`http://127.0.0.1:4331/Sky-Auto-Player${route}`, { waitUntil: 'networkidle' });
  await page.evaluate(() => document.fonts.ready);
  await page.waitForFunction(() =>
    [...document.images].every((img) => img.complete && img.naturalWidth > 0),
  );
  await page.waitForTimeout(250);
  if (prep) await prep(page);
  const file = join(outDir, name);
  await page.screenshot({ path: file, fullPage, animations: 'disabled' });
  const geometry = await page.evaluate(() => {
    const box = (sel) => {
      const el = document.querySelector(sel);
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return {
        top: Number(r.top.toFixed(1)),
        left: Number(r.left.toFixed(1)),
        width: Number(r.width.toFixed(1)),
        height: Number(r.height.toFixed(1)),
      };
    };
    return {
      scrollY: Math.round(window.scrollY),
      viewportWidth: window.innerWidth,
      documentWidth: document.documentElement.scrollWidth,
      header: box('.site-header'),
      hero: box('#top'),
      figure: box('#product figure'),
      image: box('[data-product-image]'),
    };
  });
  manifest.push({ name, route, width, height, fullPage, ...geometry });
  await context.close();
};

// Home first viewport, both locales, both desktop sizes.
for (const [w, h] of [
  [1366, 768],
  [1440, 900],
]) {
  await shoot(`home-${w}x${h}-en.png`, { width: w, height: h, route: '/' });
  await shoot(`home-${w}x${h}-vi.png`, { width: w, height: h, route: '/vi/' });
}

// Home full page.
await shoot('home-full-1440-en.png', { width: 1440, height: 900, fullPage: true });
await shoot('home-full-1440-vi.png', { width: 1440, height: 900, fullPage: true, route: '/vi/' });

// Narrow viewports.
await shoot('home-390x844-en.png', { width: 390, height: 844, route: '/' });
await shoot('home-390x844-vi.png', { width: 390, height: 844, route: '/vi/' });
await shoot('home-320x844-en.png', { width: 320, height: 844, route: '/' });

// Guides hub 2x2, FAQ, one article — desktop and mobile.
await shoot('guides-hub-1440x900-en.png', { width: 1440, height: 900, route: '/guides/' });
await shoot('guides-hub-1440x900-vi.png', { width: 1440, height: 900, route: '/vi/guides/' });
await shoot('guides-hub-390x844-en.png', { width: 390, height: 844, route: '/guides/' });
await shoot('faq-1440x900-en.png', { width: 1440, height: 900, route: '/faq/' });
await shoot('faq-390x844-en.png', { width: 390, height: 844, route: '/faq/' });
await shoot('article-1440x900-en.png', {
  width: 1440,
  height: 900,
  route: '/guides/windows-setup/',
});
await shoot('article-390x844-en.png', { width: 390, height: 844, route: '/guides/windows-setup/' });

// The visible expanded Workbench screenshot itself, desktop and mobile.
await shoot('workbench-image-1366x768.png', {
  width: 1366,
  height: 900,
  route: '/',
  fullPage: false,
  prep: async (page) => {
    await page.locator('#product').scrollIntoViewIfNeeded();
    await page.waitForTimeout(200);
  },
});
await shoot('workbench-image-390x844.png', {
  width: 390,
  height: 844,
  route: '/',
  prep: async (page) => {
    await page.locator('#product').scrollIntoViewIfNeeded();
    await page.waitForTimeout(200);
  },
});

// Hover and focus on the full-size link.
await shoot('product-link-hover-1440x900.png', {
  width: 1440,
  height: 900,
  prep: async (page) => {
    await page.locator('[data-product-full-size]').hover();
  },
});
await shoot('product-link-focus-1440x900.png', {
  width: 1440,
  height: 900,
  prep: async (page) => {
    await page.locator('[data-product-full-size]').focus();
  },
});

// Mobile navigation open.
await shoot('nav-open-390x844.png', {
  width: 390,
  height: 844,
  prep: async (page) => {
    await page.locator('.menu-toggle').click();
    await page.locator('.site-menu').waitFor({ state: 'visible' });
  },
});

// Sticky header after scrolling (not a full-page capture).
await shoot('header-sticky-1440x900.png', {
  width: 1440,
  height: 900,
  prep: async (page) => {
    await page.evaluate(() => window.scrollTo(0, 2200));
    await page.waitForTimeout(300);
  },
});

await writeFile(join(outDir, 'manifest.json'), JSON.stringify(manifest, null, 2));
await browser.close();
console.log('captured', manifest.length, 'screenshots ->', outDir);
