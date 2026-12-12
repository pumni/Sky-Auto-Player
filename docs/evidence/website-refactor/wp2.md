# WP2 — visual correction and single expanded Workbench screenshot

Branch `refactor/website-unified-design-system`, implementing
[spec §15 A–E](https://github.com/pumni/Sky-Auto-Player/blob/b0e741d8b793b9fdb0e271396d1f88a2749f5cae/docs/website-refactor-spec.md#15-leader-amendment-v12--visual-correction-and-single-expanded-workbench-screenshot).

Website only. No desktop source, dependency, test or asset was modified, and no
native input or gameplay capture was performed.

## What changed

| Area | Change |
| --- | --- |
| Product showcase | Hydrated React island replaced by one static Astro `<figure>`: one `<img>`, one `<figcaption>`, one full-size link. No selector, pending/error/retry state, fallback gallery, hydration or hidden duplicate. |
| Home capture | One screenshot of one Workbench window with Library Navigator (expanded), Track Browser and docked Inspector all open, plus title bar and full Player Dock. Single rendered state, no collage. |
| Image asset | Lossless WebP, 40,128 B, 1366 × 768, at a base-aware public path. Byte-identical pixels to the source PNG. |
| Home composition | Compact centred hero; wide 1120–1200px nested product measure; two-column feature pair; 5/7 playback with support copy grouped in the header and no tinted band; three equal step columns at ≥1024; compact trust panel with account safety as one full-width row. |
| Guides hub | Four categories in a 2 × 2 outer grid at ≥1024, one column below, each owning full-width guide rows (no nested two-column sub-grid). |
| Dependencies | Removed `ProductPreview.tsx`, `toggle-group.tsx`, `cn.ts`, `@astrojs/react`, React, React DOM, React types, Base UI, Tailwind, the Vite Tailwind plugin, `@theme inline` and `@source` scanning. Semantic tokens, `.btn`/`.link-card`/`.disclosure` recipes, reset/layer order, single rail, navigation data, Inter and native accessibility are kept. |
| Font stability | `Inter Fallback` is metric-matched at regular weight only; a narrow-viewport headline break is pinned so its height is identical across the font swap. Documented in `tokens.css` and the website README. |

## Screenshot provenance

- Source: published stable tag **`v4.7.0`**, commit `55b8884115ecfd9cd756ff08715b2af7d29938a4`, desktop tree `14b9d30bfb2395097d978bfc5946bb5fe58bf7cf`.
- Method: desktop Playwright Chromium visual-evidence harness against its deterministic browser mock bridge, in a detached worktree at that tag. No desktop edits, no native input.
- State: `localStorage['sky.ui.workbench.v5'] = {"version":5,"navigatorPreference":"expanded","expandedNavigatorWidth":240,"utilityWidth":320,"utilityOpen":true}`; URL `/?mockPlaybackDurationMs=120000&mockStartDelayMs=10`; Blue Bird selected; Inspector Details; playback idle; pointer parked at `(0,0)`.
- Viewport: 1366 × 768 at DPR 1. Verified geometry: document scroll 1366 × 768, title bar 40px at `y=0`, navigator 240px, track browser 790px, Inspector 320px docked at `x=1042`, Player Dock 76px at `y=688`, graphite palette, dark mode, zero dialogs.
- Format: lossless WebP encoded from the captured PNG and verified pixel-identical before publication. Format optimisation only — no cropping, resizing or rearrangement.
- Provenance: browser mock with sample data, **not** a native screenshot or gameplay evidence.

Full detail in [apps/website/README.md](../../../apps/website/README.md).

## Measured fold geometry (production preview, fonts and images loaded)

| Viewport | Hero top | Figure top | Image top | Image visible | Visible fraction |
| --- | --- | --- | --- | --- | --- |
| 1440 × 900 | 97 | 406.6 | 477.7 | 422.3px | 63.6% |
| 1366 × 768 | 97 | 405.1 | 475.3 | 292.7px | 44.0% |
| 1024 × 768 | 97 | 394.4 | 463.4 | 304.6px | 58.5% |

Spec §15 C asks for the frame to start within roughly 400 CSS px at 1366 × 768
and for "~50–60% where practical". 1440 × 900 and 1024 × 768 meet it. At
1366 × 768 the frame starts at 405px and 44% of the screenshot is visible: the
hero is already at the spec's stated floors (32px top padding, 12px local
rhythm, 56px headline, 18–19px lead) and the remaining 768px height is the
constraint, not avoidable padding. Both CTAs and the full platform/risk note are
above the fold. Reported rather than met by shrinking text or hiding risk, which
§15 C forbids.

## Verification actually run

From `apps/website`, on the committed source:

- `bun run format:check` — clean.
- `bun run lint` — clean.
- `bun run check` — 0 errors, 0 warnings, 1 pre-existing hint (`src/content.config.ts:61` `z.string().url()` deprecation, present before this work).
- `bun run build` — 18 pages built.
- `bun run verify:dist` — passed, 18 canonical routes, 18 static files.
- `bun run test:unit` — 10 passed, 103 assertions.
- `bun run test:e2e` — 115 passed.

Not run, per §15 E ("do not wait for CI or rerun all expensive benchmarks"):
`cargo xtask check all`, full performance comparison, cross-engine matrix. These
are post-visual-acceptance steps.

## Production evidence

Captured from the built `dist/` through `astro preview`, normal motion, fonts and
images loaded, `scrollY = 0` unless noted. Sticky behaviour is evidenced by a
scrolled viewport capture, not by a full-page image.

| File | Content |
| --- | --- |
| `home-1366x768-en.png`, `home-1366x768-vi.png` | Home first viewport, both locales |
| `home-1440x900-en.png`, `home-1440x900-vi.png` | Home first viewport, both locales |
| `home-full-1440-en.png`, `home-full-1440-vi.png` | Home full page |
| `home-390x844-en.png`, `home-390x844-vi.png`, `home-320x844-en.png` | Narrow widths |
| `guides-hub-1440x900-en.png`, `guides-hub-1440x900-vi.png`, `guides-hub-390x844-en.png` | Guides hub 2 × 2 and narrow |
| `faq-1440x900-en.png`, `faq-390x844-en.png` | FAQ desktop and mobile |
| `article-1440x900-en.png`, `article-390x844-en.png` | Windows setup article desktop and mobile |
| `workbench-image-1366x768.png`, `workbench-image-390x844.png` | The visible expanded Workbench screenshot itself |
| `product-link-hover-1440x900.png`, `product-link-focus-1440x900.png` | Full-size link hover and focus |
| `nav-open-390x844.png` | Mobile navigation open |
| `header-sticky-1440x900.png` | Header pinned at `top: 0` after scrolling to 2200px |

`manifest.json` records the measured geometry for every capture. Screenshots are
**not committed**, matching the WP1 evidence convention: a binary commit of this
size contradicts the evidence guidance in spec §13. They are staged in the
session's temporary directory for the owner to upload, and this manifest plus the
geometry is committed in their place.

## Shell checks (spec §15 D)

- Header is `top: 0` at `scrollY = 0` and remains `top: 0` at `scrollY = 2200`,
  so it is genuinely sticky in production and there is no dev toolbar.
- Sticky was not disabled.
- `documentWidth` equals the viewport at every captured width; the 15px
  difference on desktop rows is the scrollbar gutter, not overflow.

## Test migration

Retired selector/preview contracts were replaced by static ones in
`tests/e2e/accessibility.spec.ts`: one image with the WebP `src` and
`1366 × 768` intrinsics, `loading="eager"`, `fetchpriority="high"`, localized
alt naming the three panes, localized caption and provenance text, one
`[data-product-full-size]` link matching the image `src`, no
`[data-product-view]`/`[data-product-status]`/`role="group"`/buttons, contained
1366:768 aspect at seven widths, no React island or React/JSX/client bundle on
any canonical route, and a no-JS path that still renders the image, caption,
provenance and full-size link. `site-foundation.test.mjs` now asserts the
retired Tailwind entry is absent and the product data uses `shot`. The
independent route and image-budget oracles in `verify-dist.mjs` are preserved and
extended to the new asset.

## Known limitations

1. 1366 × 768 shows 44% of the screenshot rather than the ~50% suggestion; §15 C
   prioritizes legibility and visible risk over fold geometry, so the
   disclosures were not shrunk. Reported, not hidden.
2. Screenshots live outside git and must be uploaded by the owner for review.
3. The remaining font-swap drift on some intermediate widths (e.g. 375px, 414px
   EN) is pre-existing on the baseline tree, where it is equal or larger, and is
   not introduced here. 390px, 1024px and 1440px are clean.
4. Only Chromium was exercised, consistent with the existing committed E2E
   project. Cross-engine coverage remains a post-acceptance step.
