/*
 * WP1 performance measurement.
 *
 * Measures a production build served over HTTP: transferred bytes by resource
 * type, request count, and the per-route JS/CSS payload, over N cold runs.
 *
 * Usage:
 *   bun scripts/wp1-perf.mjs --base-url <url> --runs 5 --out <file.json>
 */
import { chromium } from '@playwright/test';
import { writeFile } from 'node:fs/promises';
import { gzipSync } from 'node:zlib';

const args = process.argv.slice(2);
const arg = (name, fallback) => {
  const index = args.indexOf(`--${name}`);
  return index === -1 ? fallback : args[index + 1];
};

const baseUrl = arg('base-url', '');
const outFile = arg('out', 'perf.json');

const ROUTES = [
  { id: 'home-en', route: '/', runs: 5 },
  { id: 'home-vi', route: '/vi/', runs: 5 },
  { id: 'guides-en', route: '/guides/', runs: 3 },
  { id: 'article-en', route: '/guides/windows-setup/', runs: 3 },
  { id: 'faq-en', route: '/faq/', runs: 3 },
];

const joinUrl = (base, route) => `${base.replace(/\/$/, '')}${route}`;
const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
};

const browser = await chromium.launch();
const report = { baseUrl, capturedAt: new Date().toISOString(), routes: [] };

try {
  for (const entry of ROUTES) {
    const runs = [];
    for (let run = 0; run < entry.runs; run++) {
      // A fresh context per run keeps the cache cold.
      const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
      const page = await context.newPage();
      const byType = {};
      let requests = 0;

      page.on('response', async (response) => {
        requests += 1;
        const type = response.request().resourceType();
        let body = Buffer.alloc(0);
        try {
          body = await response.body();
        } catch {
          body = Buffer.alloc(0);
        }
        byType[type] = byType[type] ?? { count: 0, bytes: 0, gzipBytes: 0 };
        byType[type].count += 1;
        byType[type].bytes += body.length;
        // Text resources transfer compressed; images and fonts are already packed.
        if (
          ['script', 'stylesheet', 'document', 'fetch', 'xhr'].includes(type) &&
          body.length > 0
        ) {
          byType[type].gzipBytes += gzipSync(body, { level: 9 }).length;
        } else {
          byType[type].gzipBytes += body.length;
        }
      });

      await page.goto(joinUrl(baseUrl, entry.route), { waitUntil: 'load' });
      await page.evaluate(() => document.fonts.ready);

      /*
       * Layout shift and LCP as the browser reports them. CLS accumulates
       * unexpected shifts for the page's lifetime; LCP is the largest painted
       * element seen. Both are observed from page start, not after load, so the
       * values describe the real entry experience. These are lab values from one
       * cold navigation, not field data and not INP.
       */
      const vitals = await page.evaluate(
        () =>
          new Promise((resolve) => {
            const shifts = [];
            const observations = { lcp: 0, lcpElement: null };
            new PerformanceObserver((list) => {
              for (const entry of list.getEntries()) {
                if (!entry.hadRecentInput) shifts.push(entry.value);
              }
            }).observe({ type: 'layout-shift', buffered: true });
            try {
              new PerformanceObserver((list) => {
                const entries = list.getEntries();
                const last = entries[entries.length - 1];
                if (last) {
                  observations.lcp = last.startTime;
                  observations.lcpElement = last.element?.tagName ?? null;
                }
              }).observe({ type: 'largest-contentful-paint', buffered: true });
            } catch {
              observations.lcp = null;
            }
            setTimeout(
              () =>
                resolve({
                  cls: shifts.reduce((total, value) => total + value, 0),
                  lcp: observations.lcp,
                  lcpElement: observations.lcpElement,
                  shiftCount: shifts.length,
                }),
              2500,
            );
          }),
      );

      runs.push({ requests, byType, vitals });
      await context.close();
    }

    const bytesOf = (type, field = 'bytes') => runs.map((run) => run.byType[type]?.[field] ?? 0);
    const countOf = (type) => runs.map((run) => run.byType[type]?.count ?? 0);
    const stats = (values) => ({
      median: median(values),
      min: Math.min(...values),
      max: Math.max(...values),
    });

    report.routes.push({
      id: entry.id,
      route: entry.route,
      runs: entry.runs,
      requests: stats(runs.map((run) => run.requests)),
      htmlBytes: stats(bytesOf('document')),
      scriptBytes: stats(bytesOf('script')),
      scriptGzipBytes: stats(bytesOf('script', 'gzipBytes')),
      scriptFiles: stats(countOf('script')),
      styleBytes: stats(bytesOf('stylesheet')),
      styleGzipBytes: stats(bytesOf('stylesheet', 'gzipBytes')),
      fontBytes: stats(bytesOf('font')),
      imageBytes: stats(bytesOf('image')),
      cls: stats(runs.map((run) => run.vitals?.cls ?? 0)),
      lcpMs: stats(runs.map((run) => run.vitals?.lcp ?? 0)),
      raw: runs,
    });
  }
} finally {
  await browser.close();
}

await writeFile(outFile, JSON.stringify(report, null, 2));
for (const route of report.routes) {
  console.log(
    `${route.id.padEnd(12)} req=${String(route.requests.median).padStart(2)} ` +
      `html=${String(route.htmlBytes.median).padStart(6)}B ` +
      `js=${String(route.scriptBytes.median).padStart(7)}B/${String(route.scriptGzipBytes.median).padStart(6)}B gz ` +
      `(${route.scriptFiles.median} files) ` +
      `css=${String(route.styleBytes.median).padStart(6)}B/${String(route.styleGzipBytes.median).padStart(5)}B gz ` +
      `font=${String(route.fontBytes.median).padStart(6)}B ` +
      `cls=${route.cls.median.toFixed(4)} lcp=${route.lcpMs.median}ms`,
  );
}
