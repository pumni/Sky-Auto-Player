# Sky Auto Player Pages

Static Astro site for the Sky Auto Player project, published under the `/Sky-Auto-Player/` GitHub Pages base path.

## Local development

Run from this directory:

    bun install --frozen-lockfile
    bun run dev

## Quality gates

    bun run format
    bun run format:check
    bun run lint
    bun run check
    bun run test:unit
    bun run build
    bun run verify:dist
    bun run verify:seo
    bun run test:e2e

The production build is written to `dist/`. Functional tests cover routing, metadata, accessibility, responsive layout, the product view selector, playback behavior, and static fallbacks.

## Shared site foundation

One stylesheet entry, `src/styles/site.css`, declares the single cascade order in the project — `reset, tokens, theme, base, layout, patterns, components, utilities` — then pulls in Tailwind CSS v4's theme and utility generators and the hand-written layers. Tailwind Preflight is deliberately omitted; the project keeps its own reset. Utility generation scans only `src/components/ui/**/*.tsx` (`source(none)` plus one explicit `@source`), so Astro markup stays on the shared recipe classes.

`src/styles/tokens.css` is the one semantic source of truth. Raw palette values appear once; semantic roles map onto them and are the only names component styles use. Its `@theme inline` block exposes just the roles that Tailwind utilities consume, so `bg-card` compiles to `background-color: var(--card)` and no literal value is duplicated. It also declares the metric-matched `Inter Fallback` face described below.

Astro component styles belong to the `components` layer. Shared layout primitives (`.rail`, `.section`, `.page-heading`, `.section-heading`) live in `layout.css`; shared controls and patterns (`.btn`, `.link-inline`, `.link-card`, `.card`, `.badge`, `.callout`, `.disclosure`, `.nav-link`, `.skip-link`, `.prose`) live in `components.css`. There is one rail: a single 1280px maximum with 16/24/32px gutters, and one section rhythm, `--section-gap` (40–56px below 1024px, 64–96px above).

The shared header and footer are rendered by `BaseLayout` on every route, in one markup model: the same three-column bar and the same `.site-menu` element, which is `display: contents` on desktop and becomes the disclosure panel below the breakpoint. No link is duplicated between modes. Navigation chrome copy is typed in `src/data/navigation.ts` and localized there for both locales; homepage copy stays in `src/data/home.en.ts` and `src/data/home.vi.ts`. Keep both locale shapes aligned and check product claims against their owning desktop, security, and distribution contracts.

Only the Home product view selector is a React island (`@astrojs/react`, `client:load`). It is a shadcn/ui Base UI `ToggleGroup` source component in `src/components/ui/toggle-group.tsx`, and it is the only place Tailwind utility classes are authored. Guide and FAQ routes ship no React runtime.

### Font loading and fragment stability

`font-display: swap` paints a fallback face until Inter arrives. `tokens.css` declares a metric-matched `Inter Fallback` face (`local()` Arial/Helvetica/Liberation Sans at `size-adjust: 106.44%`) and puts it directly after Inter in `--font-body`. Matching advance widths keeps pre-swap line breaking, so the swap does not change the height of content above a fragment target and scroll anchoring leaves the scroll position alone. Without the face, a no-JavaScript deep link such as `/guides/windows-setup/#adding-songs` settled 53px above its clearance; with it the link settles at the 80px scroll padding in 5/5 cold runs. The face adds no font asset and no second typeface.

## Homepage

`src/components/home/HomePage.astro` composes the Home bands in order: the product-first Hero and preview in one shared opening, the feature explanations, playback demonstration, getting started, and installation, safety and help. The visible targets `#top`, `#product`, `#playback`, `#how-it-works`, `#formats`, `#technical`, `#timing-model`, and `#faq-preview` remain stable.

The product view selector is a single-select segmented control. The visible view changes only after the requested image has successfully loaded; the committed view stays visible while a new preview loads; slow requests show a localized status; failed requests, including initial load failure, surface an accessible status plus retry and direct image links; reselecting the committed view cancels a pending request. The static markup ships the default image and direct links, and the control row's height is reserved so hydration does not shift the preview. The playback demonstration and its browser behavior share the fixed three-event model in `src/data/playback-demo.ts`; it has one timeline, one elapsed display, one key grid, and user-triggered controls. Its static markup remains useful without JavaScript.

The page scroll container owns fragment clearance through `scroll-padding-block-start`, which follows the compact and sticky header breakpoint. Same-document fragment focus is handled once in `BaseLayout`, so a target that receives focus also lands below the sticky header. The header script owns the disclosure: it sets `data-nav-viewport` from the media query, and when the viewport crosses into desktop while focus is on the menu control it moves focus to the first navigation link. The static header keeps CSS-only navigation.

The guide architecture figure uses one ordered list for the visual flow and its text equivalent, including the process boundary.

Product images are browser mock previews of published stable desktop source, not native Tauri captures or gameplay evidence. They use example data and are named `desktop-*-browser-preview-1366x768.png`; the screenshot source and method are recorded below. The older `docs/ui` capture manifest names a different desktop tree and was not reused.

### Homepage screenshot provenance

| Asset                                                                         | View              | Resolution |
| ----------------------------------------------------------------------------- | ----------------- | ---------- |
| `public/assets/images/desktop-library-browser-preview-1366x768.png`           | Library           | 1366 × 768 |
| `public/assets/images/desktop-song-detail-browser-preview-1366x768.png`       | Song detail       | 1366 × 768 |
| `public/assets/images/desktop-settings-playback-browser-preview-1366x768.png` | Playback settings | 1366 × 768 |

The previews were captured from published stable tag `v4.5.0` at source commit `17c3e72729bd03c1f1a46be534494d7f887a1ea8` (desktop tree `e3464e35d84b67325634f7a65de108c69f4a9954`). In a detached worktree, the desktop Vite and Playwright Chromium visual evidence harness used its deterministic browser mock bridge at 1366 × 768. The views show the sample library, Blue Bird with Inspector Details open, and the Playback page of Settings. The capture exercised browser UI only.

## Release destinations

The website directs stable installer requests to the official GitHub Releases Latest page. Project release policy designates stable releases as Latest and keeps prereleases out of Latest. The footer and crawler index link to the Releases collection for history. Astro builds these destinations into static HTML and the SoftwareApplication download URL without a release snapshot or network lookup.
