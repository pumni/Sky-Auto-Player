import { test, expect } from '@playwright/test';

const routes = [
  '/',
  '/faq/',
  '/vi/',
  '/vi/faq/',
  '/guides/',
  '/vi/guides/',
  '/guides/how-it-works/',
  '/guides/sheet-formats/',
  '/guides/windows-setup/',
  '/guides/timing-engine/',
  '/guides/security-boundaries/',
  '/guides/troubleshooting/',
  '/vi/guides/how-it-works/',
  '/vi/guides/sheet-formats/',
  '/vi/guides/windows-setup/',
  '/vi/guides/timing-engine/',
  '/vi/guides/security-boundaries/',
  '/vi/guides/troubleshooting/',
];

const guideRoutes = [
  { en: '/guides/how-it-works/', vi: '/vi/guides/how-it-works/' },
  { en: '/guides/security-boundaries/', vi: '/vi/guides/security-boundaries/' },
];

const stableReleaseUrl = 'https://github.com/pumni/Sky-Auto-Player/releases/latest';

test.describe('navigation and route contracts', () => {
  for (const route of routes) {
    test(`${route} renders with stable canonical metadata`, async ({ page }) => {
      const response = await page.goto(`/Sky-Auto-Player${route}`);
      expect(response?.status()).toBe(200);
      await expect(page.locator('main h1')).toBeVisible();

      const canonical = await page.locator('link[rel="canonical"]').getAttribute('href');
      expect(canonical).toBe(`https://pumni.github.io/Sky-Auto-Player${route}`);

      const alternates = await page
        .locator('link[rel="alternate"]')
        .evaluateAll((links) => links.map((link) => link.getAttribute('href')));
      expect(alternates.every((href) => href && !href.includes('//Sky-Auto-Player/'))).toBe(true);
      expect(alternates).toContain(
        `https://pumni.github.io/Sky-Auto-Player${route.startsWith('/vi') ? route.slice(3) || '/' : `/vi${route}`}`,
      );
    });
  }

  for (const pair of guideRoutes) {
    for (const [locale, route] of Object.entries(pair)) {
      const lang = locale as 'en' | 'vi';
      test(`${route} guide page has breadcrumb and H1`, async ({ page }) => {
        const response = await page.goto(`/Sky-Auto-Player${route}`);
        expect(response?.status()).toBe(200);
        await expect(page.locator('article h1')).toBeVisible();
        // Breadcrumb must have 3 items: Home / Guides / [title]
        const breadcrumb = page.locator('.breadcrumb__list li:not(.breadcrumb__item--separator)');
        await expect(breadcrumb).toHaveCount(3);
        // Canonical must match route
        const canonical = await page.locator('link[rel="canonical"]').getAttribute('href');
        expect(canonical).toBe(`https://pumni.github.io/Sky-Auto-Player${route}`);
        // hreflang must include the opposite locale
        const alternates = await page
          .locator('link[rel="alternate"]')
          .evaluateAll((links) => links.map((link) => link.getAttribute('href')));
        const opposite = lang === 'en' ? pair.vi : pair.en;
        expect(alternates).toContain(`https://pumni.github.io/Sky-Auto-Player${opposite}`);
      });
    }
  }

  test('locale switching preserves the current page (FAQ)', async ({ page }) => {
    await page.goto('/Sky-Auto-Player/faq/');
    await page.locator('.site-header .locale-link').click();
    await expect(page).toHaveURL(/\/Sky-Auto-Player\/vi\/faq\/$/);

    await page.locator('.site-header .locale-link').click();
    await expect(page).toHaveURL(/\/Sky-Auto-Player\/faq\/$/);
  });

  /*
   * Retired contract: the previous Home-only header exposed in-page anchors
   * (#how-it-works, #product) in its navigation. The unified shell carries only
   * Guides and FAQ, so the same hash/focus assertions now enter through the
   * real Home CTAs and in-page links.
   */
  for (const locale of ['/', '/vi/']) {
    test(`${locale} desktop hash navigation stays accessible before route navigation`, async ({
      page,
    }) => {
      await page.setViewportSize({ width: 1280, height: 900 });
      await page.goto(`/Sky-Auto-Player${locale}`);
      const nav = page.locator('.site-nav');

      await page.locator('.hero__secondary').click();
      await expect(page).toHaveURL(/#how-it-works$/);
      await expect(page.locator('#how-it-works')).toBeFocused();
      await expect(nav).toBeVisible();
      await expect(nav).not.toHaveAttribute('aria-hidden', 'true');
      expect(await nav.evaluate((element) => (element as HTMLElement).inert)).toBe(false);

      await nav.locator('a[href$="/guides/"]').click();
      await expect(page).toHaveURL(/\/guides\/$/);
      await expect(page.locator('.site-nav')).toBeVisible();
      expect(
        await page.locator('.site-nav').evaluate((element) => (element as HTMLElement).inert),
      ).toBe(false);
    });
  }

  for (const locale of ['/', '/vi/']) {
    test(`${locale} mobile hash navigation leaves focus on the destination`, async ({ page }) => {
      await page.setViewportSize({ width: 390, height: 844 });
      await page.goto(`/Sky-Auto-Player${locale}`);
      const toggle = page.locator('.menu-toggle');
      const panel = page.locator('#site-menu');
      const nav = page.locator('.site-nav');

      await toggle.click();
      await expect(toggle).toBeFocused();
      await expect(nav).toBeVisible();
      // The in-page anchor is a Home CTA, not a nav entry; close via the menu
      // control and follow the CTA so focus behaviour is observed for real.
      await toggle.click();
      await expect(toggle).toHaveAttribute('aria-expanded', 'false');
      await page.locator('.hero__secondary').click();

      await expect(page).toHaveURL(/#how-it-works$/);
      await expect(page.locator('#how-it-works')).toBeFocused();
      await expect(toggle).toHaveAttribute('aria-expanded', 'false');
      await expect(panel).toHaveAttribute('aria-hidden', 'true');
      expect(await panel.evaluate((element) => (element as HTMLElement).inert)).toBe(true);
      await expect(toggle).not.toBeFocused();
    });
  }

  for (const locale of ['/', '/vi/']) {
    test(`${locale} mobile disclosure keeps natural keyboard traversal and Escape restores the toggle`, async ({
      page,
    }) => {
      await page.setViewportSize({ width: 390, height: 844 });
      await page.goto(`/Sky-Auto-Player${locale}`);
      const skipLink = page.locator('.skip-link');
      await expect(skipLink).toHaveCSS('opacity', '0');
      await skipLink.focus();
      await expect(skipLink).toBeFocused();
      await expect(skipLink).toHaveCSS('opacity', '1');

      const toggle = page.locator('.menu-toggle');
      const panel = page.locator('#site-menu');
      const nav = page.locator('.site-nav');

      await expect(toggle).toHaveAttribute('aria-expanded', 'false');
      await expect(panel).not.toBeVisible();

      await toggle.click();
      await expect(toggle).toHaveAttribute('aria-expanded', 'true');
      await expect(nav).toBeVisible();
      await expect(toggle).toBeFocused();
      await page.keyboard.press('Tab');
      await expect(nav.locator('a').first()).toBeFocused();
      await page.keyboard.press('Tab');
      await expect(nav.locator('a').nth(1)).toBeFocused();
      await page.keyboard.press('Shift+Tab');
      await expect(nav.locator('a').first()).toBeFocused();
      await page.keyboard.press('Shift+Tab');
      await expect(toggle).toBeFocused();
      await expect(toggle).toHaveAttribute('aria-expanded', 'true');
      await page.keyboard.press('Shift+Tab');
      await expect(page.locator('.site-header__brand')).toBeFocused();
      await expect(toggle).toHaveAttribute('aria-expanded', 'false');

      await toggle.click();
      await page.keyboard.press('Escape');
      await expect(toggle).toHaveAttribute('aria-expanded', 'false');
      await expect(panel).toHaveAttribute('aria-hidden', 'true');
      await expect(panel).not.toBeVisible();
      await expect(toggle).toBeFocused();
      expect(await panel.evaluate((element) => (element as HTMLElement).inert)).toBe(true);
    });
  }

  for (const locale of ['/', '/vi/']) {
    /*
     * Retired contract: `.home-language` used to sit outside the disclosure, so
     * an outside *focusable* click could be that control. The unified shell
     * keeps the locale link inside the panel, so the outside focusable target is
     * the footer brand link instead.
     */
    test(`${locale} mobile outside pointer preserves focusable targets and restores focus for nonfocusable targets`, async ({
      page,
    }) => {
      await page.setViewportSize({ width: 390, height: 844 });
      await page.goto(`/Sky-Auto-Player${locale}`);
      const toggle = page.locator('.menu-toggle');
      const panel = page.locator('#site-menu');

      await toggle.click();
      const outsideFocusable = page.locator('.site-footer__brand');
      await outsideFocusable.evaluate((element) => {
        element.addEventListener('click', (event) => event.preventDefault(), { once: true });
      });
      await outsideFocusable.click();
      await expect(panel).toHaveAttribute('aria-hidden', 'true');
      await expect(outsideFocusable).toBeFocused();
      expect(await panel.evaluate((element) => (element as HTMLElement).inert)).toBe(true);

      await toggle.click();
      const outsideTarget = page.locator('.site-footer__identity p');
      await outsideTarget.scrollIntoViewIfNeeded();
      const outsideBox = await outsideTarget.boundingBox();
      expect(outsideBox).not.toBeNull();
      await page.mouse.move(
        outsideBox!.x + outsideBox!.width / 2,
        outsideBox!.y + outsideBox!.height / 2,
      );
      await page.mouse.down();
      await page.mouse.up();
      await expect(panel).toHaveAttribute('aria-hidden', 'true');
      await expect(toggle).toBeFocused();
      expect(await panel.evaluate((element) => (element as HTMLElement).inert)).toBe(true);
    });
  }

  for (const locale of ['/', '/vi/']) {
    test(`${locale} modified navigation clicks keep the disclosure open`, async ({ page }) => {
      await page.setViewportSize({ width: 390, height: 844 });
      await page.goto(`/Sky-Auto-Player${locale}`);
      const toggle = page.locator('.menu-toggle');
      const panel = page.locator('#site-menu');
      await toggle.click();

      const modifiedClick = await page.evaluate(() => {
        const link = document.querySelector<HTMLAnchorElement>('.site-menu a[href*="github.com"]');
        if (!link) throw new Error('GitHub navigation link was not found');
        document.addEventListener('click', (event) => event.preventDefault(), { once: true });
        const event = new MouseEvent('click', {
          bubbles: true,
          cancelable: true,
          button: 0,
          ctrlKey: true,
        });
        const uncanceled = link.dispatchEvent(event);
        return { ctrlKey: event.ctrlKey, defaultPrevented: event.defaultPrevented, uncanceled };
      });
      expect(modifiedClick).toEqual({ ctrlKey: true, defaultPrevented: true, uncanceled: false });
      await expect(page).toHaveURL(new RegExp(`/Sky-Auto-Player${locale.replaceAll('/', '\\/')}$`));
      await expect(toggle).toHaveAttribute('aria-expanded', 'true');
      expect(await panel.evaluate((element) => (element as HTMLElement).inert)).toBe(false);
    });
  }

  for (const locale of ['/', '/vi/']) {
    test(`${locale} mobile rapid toggles, reduced motion changes and history restoration remain coherent`, async ({
      page,
    }) => {
      await page.setViewportSize({ width: 390, height: 844 });
      await page.emulateMedia({ reducedMotion: 'reduce' });
      await page.goto(`/Sky-Auto-Player${locale}`);
      const toggle = page.locator('.menu-toggle');
      const panel = page.locator('#site-menu');
      const nav = page.locator('.site-nav');

      await toggle.click();
      await expect(toggle).toBeFocused();
      await page.emulateMedia({ reducedMotion: 'no-preference' });
      await expect(toggle).toHaveAttribute('aria-expanded', 'true');
      await expect(nav).toBeVisible();
      expect(await panel.evaluate((element) => (element as HTMLElement).inert)).toBe(false);
      await toggle.click();
      await toggle.click();
      await expect(toggle).toHaveAttribute('aria-expanded', 'true');
      await expect(nav).toBeVisible();
      await expect(toggle).toBeFocused();
      expect(await panel.evaluate((element) => (element as HTMLElement).inert)).toBe(false);

      await nav.locator('a[href$="/guides/"]').click();
      await expect(page).toHaveURL(/\/guides\/$/);
      await page.goBack();
      await expect(page).toHaveURL(new RegExp(`/Sky-Auto-Player${locale.replaceAll('/', '\\/')}$`));
      await expect(toggle).toHaveAttribute('aria-expanded', 'false');
      await expect(panel).toHaveAttribute('aria-hidden', 'true');
      expect(await panel.evaluate((element) => (element as HTMLElement).inert)).toBe(true);
      await page.goForward();
      await expect(page).toHaveURL(/\/guides\/$/);
      await expect(page.locator('.menu-toggle')).toHaveAttribute('aria-expanded', 'false');
      expect(
        await page.locator('#site-menu').evaluate((element) => (element as HTMLElement).inert),
      ).toBe(true);
    });
  }

  for (const locale of ['/', '/vi/']) {
    test(`${locale} resize transfers focus to visible navigation and preserves a focused link`, async ({
      page,
    }) => {
      await page.setViewportSize({ width: 390, height: 844 });
      await page.goto(`/Sky-Auto-Player${locale}`);
      const toggle = page.locator('.menu-toggle');
      const panel = page.locator('#site-menu');
      const nav = page.locator('.site-nav');

      await page.emulateMedia({ reducedMotion: 'reduce' });
      await toggle.focus();
      await page.setViewportSize({ width: 1280, height: 900 });
      await expect(toggle).not.toBeVisible();
      await expect(nav.locator('a[href]').first()).toBeFocused();
      expect(await panel.evaluate((element) => (element as HTMLElement).inert)).toBe(false);
      await expect(panel).not.toHaveAttribute('aria-hidden', 'true');

      const focusedLink = nav.locator('a[href]').nth(1);
      await focusedLink.focus();
      await page.setViewportSize({ width: 390, height: 844 });
      await expect(toggle).toBeVisible();
      await expect(focusedLink).toBeFocused();
      await expect(toggle).toHaveAttribute('aria-expanded', 'true');
      expect(await panel.evaluate((element) => (element as HTMLElement).inert)).toBe(false);

      await page.setViewportSize({ width: 1280, height: 900 });
      await expect(focusedLink).toBeFocused();
      expect(await panel.evaluate((element) => (element as HTMLElement).inert)).toBe(false);
      await page.setViewportSize({ width: 390, height: 844 });
      await expect(focusedLink).toBeFocused();
      await expect(toggle).toHaveAttribute('aria-expanded', 'true');

      await page.emulateMedia({ reducedMotion: 'no-preference' });
      // Cross the breakpoint repeatedly without waiting for transitions between resizes.
      for (const width of [1280, 390, 1280, 390, 1280, 390]) {
        await page.setViewportSize({ width, height: 844 });
      }
      await expect(focusedLink).toBeFocused();
      await expect(toggle).toHaveAttribute('aria-expanded', 'true');

      const unrelated = page.locator('.hero__primary');
      await unrelated.focus();
      await page.setViewportSize({ width: 1280, height: 900 });
      await expect(toggle).toBeHidden();
      await expect(unrelated).toBeFocused();
      await page.setViewportSize({ width: 390, height: 844 });
      await expect(toggle).toBeVisible();
      await expect(unrelated).toBeFocused();
      await expect(toggle).toHaveAttribute('aria-expanded', 'false');
      expect(await panel.evaluate((element) => (element as HTMLElement).inert)).toBe(true);
    });
  }

  /*
   * Retired contract: "Home language switch stays outside the menu and
   * documentation retains the release action" (no Download on Home, no nav
   * link pair, locale control outside the disclosure). The unified shell shows
   * the same brand, Guides/FAQ pair, GitHub, locale and Download on every route.
   */
  test('every route exposes the same header roles, destinations and disclosure model', async ({
    page,
  }) => {
    for (const route of routes) {
      await page.setViewportSize({ width: 1280, height: 900 });
      await page.goto(`/Sky-Auto-Player${route}`);

      const header = page.locator('.site-header');
      await expect(header.locator('.site-header__brand')).toBeVisible();
      await expect(header.locator('.site-nav')).toBeVisible();
      await expect(header.locator('.site-nav a')).toHaveCount(2);
      await expect(header.locator('.icon-link')).toHaveAttribute(
        'href',
        'https://github.com/pumni/Sky-Auto-Player',
      );

      const headerDownload = header.locator('.header-download');
      await expect(headerDownload).toHaveText(/Download|Tải xuống/);
      await expect(headerDownload).toHaveAttribute('href', stableReleaseUrl);

      /*
       * The visible code names the language the reader is currently in; the
       * target language is carried by `hreflang` and the accessible name.
       */
      const localeLink = header.locator('.locale-link');
      const currentLocale = route.startsWith('/vi') ? 'vi' : 'en';
      const expectedLocale = currentLocale === 'en' ? 'vi' : 'en';
      await expect(localeLink).toHaveAttribute('lang', currentLocale);
      await expect(localeLink).toHaveAttribute('hreflang', expectedLocale);
      const expectedHref =
        expectedLocale === 'vi'
          ? `/Sky-Auto-Player/vi${route === '/' ? '/' : route}`
          : `/Sky-Auto-Player${route.slice(3) || '/'}`;
      await expect(localeLink).toHaveAttribute('href', expectedHref);

      // Closed shell at narrow widths is brand plus a single disclosure control.
      await page.setViewportSize({ width: 320, height: 700 });
      await expect(header.locator('.menu-toggle')).toBeVisible();
      await expect(header.locator('.site-nav')).not.toBeVisible();
      await expect(header.locator('.menu-toggle')).toHaveAttribute('aria-controls', 'site-menu');
      await header.locator('.menu-toggle').click();
      await expect(header.locator('.site-nav')).toBeVisible();
      await expect(header.locator('.header-download')).toBeVisible();
      await expect(header.locator('.locale-link')).toBeVisible();
      await header.locator('.menu-toggle').click();
      await expect(header.locator('.site-nav')).not.toBeVisible();
    }
  });

  test('the header nav marks the active section without duplicating aria-current', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height: 900 });

    await page.goto('/Sky-Auto-Player/');
    await expect(page.locator('.site-nav [aria-current="page"]')).toHaveCount(0);
    await expect(page.locator('.site-nav [data-section-active="true"]')).toHaveCount(0);

    for (const [route, link] of [
      ['/guides/', 'Guides'],
      ['/guides/timing-engine/', 'Guides'],
      ['/faq/', 'FAQ'],
    ] as const) {
      await page.goto(`/Sky-Auto-Player${route}`);
      const current = page.locator('.site-nav a[aria-current="page"]');
      // The hub and the FAQ are the exact page; an article is only section-active.
      await expect(current).toHaveCount(route === '/guides/timing-engine/' ? 0 : 1);
      await expect(page.locator('.site-nav a[data-section-active="true"]')).toHaveText(link);
    }
  });

  test('locale switching preserves the guide article route in both languages', async ({ page }) => {
    await page.goto('/Sky-Auto-Player/guides/how-it-works/');
    /*
     * The visible code names the language the reader is in, so `lang` is the
     * current locale and `hreflang` is the destination. Select the destination.
     */
    await page.locator('.site-header .locale-link[hreflang="vi"]').click();
    await expect
      .poll(() => new URL(page.url()).pathname)
      .toBe('/Sky-Auto-Player/vi/guides/how-it-works/');

    await page.locator('.site-header .locale-link[hreflang="en"]').click();
    await expect
      .poll(() => new URL(page.url()).pathname)
      .toBe('/Sky-Auto-Player/guides/how-it-works/');
  });
});
