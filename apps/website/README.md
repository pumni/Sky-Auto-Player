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

The production build is written to `dist/`. Functional tests cover routing, metadata, accessibility, responsive layout, the single static Workbench figure, playback behavior, and static fallbacks.

## Shared site foundation

One stylesheet entry, `src/styles/site.css`, declares the single cascade order in the project — `reset, tokens, base, layout, patterns, components, utilities` — then pulls in the hand-written layers. There is no utility generator and no component framework runtime: the retired React island, Base UI `ToggleGroup`, and Tailwind theme/utility scanning were removed with the feature they served.

`src/styles/tokens.css` is the one semantic source of truth. Raw palette values appear once; semantic roles map onto them and are the only names component styles use, so no literal value is duplicated. It also declares the metric-matched `Inter Fallback` face described below.

Astro component styles belong to the `components` layer. Shared layout primitives (`.rail`, `.measure`, `.section`, `.page-heading`, `.section-heading`) live in `layout.css`; shared controls and patterns (`.btn`, `.link-inline`, `.link-card`, `.card`, `.badge`, `.callout`, `.disclosure`, `.nav-link`, `.skip-link`, `.prose`) live in `components.css`. There is one global rail — a single 1280px maximum with 16/24/32px gutters — and one deliberate nested `--rail-product` (1200px) measure that the Home product story shares. One section rhythm, `--section-gap`, applies throughout (40–56px below 1024px, 64–96px above).

The shared header and footer are rendered by `BaseLayout` on every route, in one markup model: the same three-column bar and the same `.site-menu` element, which is `display: contents` on desktop and becomes the disclosure panel below the breakpoint. No link is duplicated between modes. Navigation chrome copy is typed in `src/data/navigation.ts` and localized there for both locales; homepage copy stays in `src/data/home.en.ts` and `src/data/home.vi.ts`. Keep both locale shapes aligned and check product claims against their owning desktop, security, and distribution contracts.

No route ships a React runtime, hydration island, or utility-class generator. The Home product figure is static Astro markup; guide and FAQ routes are static as well. Functional JavaScript is limited to the inline navigation disclosure and the playback demonstration.

### Font loading and fragment stability

`font-display: swap` paints a fallback face until Inter arrives. `tokens.css` declares a metric-matched `Inter Fallback` face (`local()` Arial/Helvetica/Liberation Sans at `size-adjust: 106.44%`) and puts it directly after Inter in `--font-body`. Matching advance widths keeps pre-swap line breaking, so the swap does not change the height of content above a fragment target and scroll anchoring leaves the scroll position alone. Without the face, a no-JavaScript deep link such as `/guides/windows-setup/#adding-songs` settled 53px above its clearance; with it the link settles at the 80px scroll padding in 5/5 cold runs. The face adds no font asset and no second typeface.

That match holds for regular weight only: bold Inter is about 3.7% wider than bold Arial, so a **bold** heading can still reflow on the swap. Below 640px the hero accent phrase is given its own line to avoid font-dependent wrapping between the title fragments. Cold-load fragment clearance remains a browser regression check, not a guarantee of identical font metrics.

## Homepage

`src/components/home/HomePage.astro` composes the Home bands in order: a centred Hero, the single Workbench screenshot with its feature explanations, playback demonstration, getting started, and installation, safety and help. The visible targets `#top`, `#product`, `#playback`, `#how-it-works`, `#formats`, `#technical`, `#timing-model`, and `#faq-preview` remain stable.

The product showcase is a plain Astro figure: exactly one `<img>`, one `<figcaption>`, and one full-size link. The descriptive heading, caption and provenance form one left-aligned text group below the image, with the full-size action alongside on wide screens and below on narrow screens. The frame has no redundant inset. It has no selector, no hydration, no pending/error/retry state machinery, and no fallback gallery. The image ships explicit intrinsic `width`/`height` (1366 × 768), `loading="eager"`, `fetchpriority="high"`, and `object-fit: contain`, so the native markup and the direct link work without JavaScript. The playback demonstration and its browser behavior share the fixed three-event model in `src/data/playback-demo.ts`; it has one timeline, one elapsed display, one key grid, and user-triggered controls. Its static markup remains useful without JavaScript.

The playback band groups its dry-run note with the headline and vertically centres the copy beside the instrument panel (capped at 640px) in the 5/7 desktop split. Only the leading padding of playback contributes to the section rhythm; QuickStart owns the next transition, so the gap is not doubled. The getting-started band uses three equal-width numbered columns from 1024px and stacked ordered rows below, followed by one shared formats strip grouping the extensions next to their label. Playback and getting-started headings use the shared section typography without redundant eyebrow labels; the account-risk warning explicitly describes the Terms of Service conflict and lack of safety guarantees. The pre-download chapter puts installer guidance and account risk side by side from 768px, then the two shared support link cards, and ends with a single centred release CTA. All of these sections share the same nested measure; no extra layout or JavaScript mechanism is needed.

The page scroll container owns fragment clearance through `scroll-padding-block-start`, which follows the compact and sticky header breakpoint. Same-document fragment focus is handled once in `BaseLayout`, so a target that receives focus also lands below the sticky header. The header script owns the disclosure: it sets `data-nav-viewport` from the media query, and when the viewport crosses into desktop while focus is on the menu control it moves focus to the first navigation link. The static header keeps CSS-only navigation.

Guides, guide articles and FAQ use the same 1200px inner measure as the Home product chapters, inside the shared header/footer rail. The two indexes share one heading rhythm. Guide cards and Home support cards share the link-card recipe. Article contents and FAQ topics share the native contents disclosure and navigation styles; on desktop the grid item itself is sticky, and only the link list scrolls when it exceeds the viewport. FAQ questions have a stable full-row hover and focus surface. The shared navigation marks the current section with an inset indicator distinct from hover.

The guide architecture figure uses one ordered list for the visual flow and its text equivalent, including the process boundary.

Product images are browser mock previews of published stable desktop source, not native Tauri captures or gameplay evidence. They use example data; the current Home capture is one expanded-Workbench screenshot named `desktop-workbench-expanded-browser-preview-1366x768.webp`, and its source and method are recorded below. The older `docs/ui` capture manifest names a different desktop tree and was not reused.

### Homepage screenshot provenance

| Asset                                                                           | Content                                                                                                                                         | Resolution | Bytes  |
| ------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- | ---------- | ------ |
| `public/assets/images/desktop-workbench-expanded-browser-preview-1366x768.webp` | One Workbench window: Library Navigator (expanded), Track Browser, docked Inspector on Details for Blue Bird, title bar and Player Dock visible | 1366 × 768 | 40,128 |
| `public/assets/images/desktop-library-browser-preview-1366x768.png`             | Library view (legacy, compatibility/source only)                                                                                                | 1366 × 768 | 56,925 |
| `public/assets/images/desktop-song-detail-browser-preview-1366x768.png`         | Song detail view (legacy, compatibility/source only)                                                                                            | 1366 × 768 | 70,517 |
| `public/assets/images/desktop-settings-playback-browser-preview-1366x768.png`   | Playback settings view (legacy, compatibility/source only)                                                                                      | 1366 × 768 | 92,280 |

The Home capture comes from published stable tag **`v4.7.0`** at source commit `55b8884115ecfd9cd756ff08715b2af7d29938a4` (desktop tree `14b9d30bfb2395097d978bfc5946bb5fe58bf7cf`). It was taken in a detached worktree checked out at that tag, using the desktop Playwright Chromium visual-evidence harness against its deterministic browser mock bridge — no desktop source edits, no native input, no game interaction.

- Capture state: `localStorage['sky.ui.workbench.v5'] = {"version":5,"navigatorPreference":"expanded","expandedNavigatorWidth":240,"utilityWidth":320,"utilityOpen":true}`; URL `/?mockPlaybackDurationMs=120000&mockStartDelayMs=10`; Blue Bird selected; Inspector Details tab; Playback idle ("Selected"); pointer parked at `(0, 0)`.
- Tool / command: `node scripts/run-e2e.mjs tests/e2e/tmp-workbench-capture.spec.ts --reporter=line` from `apps/desktop` in the worktree (owned Vite server; `PLAYWRIGHT_BASE_URL` set by the harness).
- Viewport: 1366 × 768 at DPR 1. Single rendered UI state; no collage, montage, or stitched panes.
- Verified geometry: document scroll size exactly 1366 × 768, title bar 40px tall at `y=0`, navigator 240px, track browser 790px, Inspector 320px docked at `x=1042`, Player Dock 76px tall at `y=688`, graphite palette, dark colour mode, zero open dialogs.
- Format: lossless WebP, encoded from the captured PNG with `sharp` and verified pixel-identical to the source before publication. Only format optimisation was applied — no cropping, resizing, or pixel rearrangement.
- Provenance: browser mock with sample data, not a native screenshot; all three panes are open in the one window.

## Release destinations

The website directs stable installer requests to the official GitHub Releases Latest page. Project release policy designates stable releases as Latest and keeps prereleases out of Latest. The footer and crawler index link to the Releases collection for history. Astro builds these destinations into static HTML and the SoftwareApplication download URL without a release snapshot or network lookup.
