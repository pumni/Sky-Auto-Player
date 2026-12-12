# Website unified design system — WP1 evidence

Revision-bound record for the integrated website refactor (WP1). It reports what
was measured, where the artifacts are, and what remains unverified. It does not
authorize merge, deployment or release.

| Identity | SHA | Role |
| --- | --- | --- |
| Baseline | `97b92f91497dc01eaa62ad26b2f70631431b8517` | Parent commit; source findings and baseline rendering |
| Refactor source | `aef25c05836dd3359799a04b128aed69e1e50679` | One commit: the whole unified design system, shell, Home island and test migration |
| Fix source | `e0fde0b5` | Font-independent article measures (see "Cross-engine defect found and fixed") |
| Branch | `refactor/website-unified-design-system` | Assigned branch (spec §1) |

Baseline was rendered from a separate detached worktree at the baseline SHA, so
baseline source was never modified. Candidate artifacts were captured from
`dist` built at the fix source above, which is the reviewed head. Branch is two
commits ahead of baseline and had no divergence from `origin/main` at capture.

## Environment

| Item | Value |
| --- | --- |
| OS | Windows 11 (win32) |
| Bun | 1.4.4 (`bun-windows-x64`, repo pin via `.bun-version`) |
| Node | v24.21.0 |
| Astro | 7.4.7 |
| @playwright/test | 1.64.1 |
| Chromium | `chromium-1248` (bundled `chromium_headless_shell-1248`) |
| Firefox / WebKit | `firefox-1555` / `webkit-2370` |
| Build mode | `astro build` production static; served by `astro preview` |
| Network / CPU profile | local loopback, no throttling, same host for baseline and candidate |

## Reproduced gates

All at the reviewed head, in `apps/website` unless stated.

| Command | Result |
| --- | --- |
| `bun scripts/verify-bun-pin.mjs` (repo root) | PASS — Bun 1.4.4 matches `.bun-version` and the site `packageManager` mirror |
| `bun install --frozen-lockfile` | PASS — 423 installs across 513 packages, no changes |
| `bun run format` | PASS — no file rewritten |
| `bun run format:check` | PASS — all files match Prettier |
| `bun run lint` | PASS — `eslint .` clean |
| `bun run check` | 0 errors, 0 warnings, 1 hint (pre-existing `src/content.config.ts` zod `.url()` deprecation, 57 files) |
| `bun run test:unit` | 10 pass, 0 fail, 93 expect() calls |
| `bun run build` | PASS — 18 pages |
| `bun run verify:dist` | PASS — 18 canonical routes, 17 static files |
| `bun run verify:seo` | 0 errors, 0 warnings |
| `bun run test:e2e` | **117 passed, 0 failed** (fresh build, all four specs) |
| `cargo xtask check static` (repo root) | PASS — `group-static execution=passed coverage=complete`, all 21 leaves |
| `cargo xtask check rust` (repo root) | PASS (`exit=0`) on re-run — see the flake note |
| `cargo xtask check all` (repo root) | **Exit 1** at `desktop-no-default-tests`; see below |

### The one non-green gate, and why it is not this change

`cargo xtask check all` failed once at leaf `desktop-no-default-tests`:

```
native_runtime::tests::playback_integration::terminal_release::
monitor_starts_post_join_recovery_after_stop_retirement_and_later_focus_return
panicked at apps\desktop\src-tauri\src\native_runtime\tests\playback_integration\terminal_release.rs:1167
assertion failed: hook.wait_for_startup_checkpoint(Duration::from_secs(5))
268 passed; 1 failed; 4 ignored
```

Evidence that this is a load-sensitive flake in untouched desktop code:

- The diff touches only `apps/website/**` and `docs/evidence/**`; no desktop file changed.
- The test passed alone (`--exact`): 1 passed.
- The identical leaf command (`--no-default-features --features tauri-test --test-threads=2 --skip export_bindings_`) passed immediately afterwards: 268 passed, 0 failed.
- `cargo xtask check rust`, which includes this leaf, then passed with `exit=0`.

The assertion is a 5-second startup-checkpoint wait — the shape of a
timing-sensitive test under concurrent build load. It is reported as a flake, not
as a pass. Merge readiness still requires a green `check all` at the exact head;
`static` and `rust` are green.

## Removal ledger

Every retired symbol was searched across the whole repository (1,323 tracked text
files, excluding `node_modules`, `dist`, `.astro`, `test-results`,
`playwright-report`, `target`, `.bench-worktree`). Remaining matches are the
specification text, retired-contract comments in the migrated tests, and the
baseline-comparison branch of the evidence harness — each explained below.

| Retired | Where it lived | Residual references | Disposition |
| --- | --- | --- | --- |
| `site-header--home`, Home-only header markup | `SiteHeader.astro` | spec §120 only | Deleted; one header model for all 18 routes |
| `site-home` body class | `BaseLayout.astro` | spec §20/§63/§120 | Deleted |
| `home-language` control | `SiteHeader.astro`, `BaseLayout.astro` | 2 test comments, spec §98/§120 | Deleted; replaced by `.locale-link` inside `.site-menu` on every route |
| `isHome` shell conditionals | `SiteHeader.astro`, `BaseLayout.astro` | spec §20/§120 | Deleted |
| `nav.overview` / `nav.howItWorks` | `home.types.ts`, `home.en.ts`, `home.vi.ts` | spec §120 | Deleted from the type and both locales; chrome copy now typed in `data/navigation.ts` |
| `.locale-switch__option` (docs-only switcher) | `SiteHeader.astro` | 1 test comment, spec §98 | Deleted; one locale link |
| Playfair Display font + `@fontsource-variable/playfair-display` | `package.json`, `BaseLayout.astro`, notices | **0** in `package.json`/`bun.lock`; spec §34 | Removed via `bun remove`; notice removed; measured FAQ font transfer −38,404 B |
| `--font-display` and the display type scale | `tokens.css` | 0 | Replaced by the single `--type-*` UI scale |
| Old palette aliases `--night-0..4`, `--ink-0..2`, `--gold-1/2`, `--sky-1` | `tokens.css` | 0 | Replaced by the `--graphite-*` / champagne raw scale feeding semantic roles |
| Old role names `--color-page`, `--color-text-*`, `--color-action*`, `--color-surface-*`, `--color-interactive-*`, `--color-focus`, `--color-info`, `--color-error`, `--color-text-on-action`, `--line-default` | `tokens.css` | 0 | Replaced by shadcn-aligned roles (`--background`, `--foreground`, `--primary`, …) |
| `--container-max`, `--section-default`, `--section-compact`, `--gutter` | `tokens.css`, `layout.css` | 0 | Replaced by `--rail-max`, `--section-gap`, `--gutter-inline` |
| `--radius-xs/sm/md`, `--duration-*`, `--ease-out` | `tokens.css` | 0 | Replaced by the 8/12/16 radii and one motion set |
| `.container` rail | `layout.css` | a desktop test's DOM `aria` query (unrelated), evidence-harness baseline branch | Replaced by `.rail` |
| Bespoke hero / download / button / guide / FAQ state styles | `components.css`, per-component `<style>` | 1 test comment names `.guide-page__cta` | Replaced by `.btn`, `.card`, `.link-card`, `.badge`, `.callout`, `.disclosure` |
| Old product-selector markup/script | `ProductShowcase.astro` | 0 | Replaced by the `ProductPreview.tsx` Base UI island |
| `.home-intro__layout`, `.product-showcase__features` | `layout.css`, `components.css` | 1 test comment | Deleted; Home bands share `.rail` and `--section-gap` |
| `site-actions`, `header-download--*` variants | `SiteHeader.astro`, `components.css` | 0 | Deleted |
| Per-page rails / gutters / font overrides | `GuideLayout.astro`, `layout.css` | 0 | Deleted; one rail everywhere |
| Probe scripts and logs (`probe-*`, `*.log`) | `apps/website/` | 0 | Deleted; `check` returned to its single pre-existing hint |
| Duplicate language groups | `SiteHeader.astro`, `SiteFooter.astro` | 0 | One `.locale-link` per shell |

### Justified residual references

- The immutable [website refactor specification at B0](https://github.com/pumni/Sky-Auto-Player/blob/b0e741d8b793b9fdb0e271396d1f88a2749f5cae/docs/website-refactor-spec.md)
  names the retired symbols in §20, §34, §63, §98 and §120. It was the
  leader-owned specification and was read-only here.
- Four test files keep short "Retired contract:" comments naming
  `.home-language`, `.locale-switch__option`, `.home-intro__layout`,
  `.product-showcase__features` and `.guide-page__cta`. These are the required
  old→new mapping in source form; they are comments, not live selectors.
- The archived [`wp1-evidence.mjs`](https://github.com/pumni/Sky-Auto-Player/blob/28d8577e8738a78bc4b2406217c9eba895ee1941/apps/website/scripts/wp1-evidence.mjs)
  probes `.container` and `.home-intro__layout` only in
  its baseline fallback chain, because the baseline tree has no `.rail`. It is
  measurement code for the before/after comparison, not production CSS.

### Public identifiers deliberately retained

18 canonical routes and the 2 `/faq.html` aliases, base `/Sky-Auto-Player`,
trailing slashes, all eight Home anchor IDs, guide heading anchors, FAQ IDs,
JSON-LD, sitemap, robots, `llms.txt`, the verification file, and every file in
`public/`. An asset audit found 16 public assets, **0 unreferenced** and **0** over
the 400,000 B budget, so nothing was deleted on the assumption it was dead.

## Old → new test mapping

Tests were migrated, not rewritten wholesale: 13 → 13 in `navigation.spec.ts`,
40 → 40 in `accessibility.spec.ts`, 6 → 6 in `site-contracts.spec.ts`, 2 → 2
(parameterized) in `locale-switch-contrast.spec.ts`, 10 → 10 in
`site-foundation.test.mjs`. No test was deleted, skipped, or given a looser
tolerance.

| File | Old assertion | New assertion | Why |
| --- | --- | --- | --- |
| `navigation.spec.ts` | "Home language switch stays outside the menu and documentation retains the release action" — Home had no header Download, no nav pair, locale control outside the disclosure | "every route exposes the same header roles, destinations and disclosure model" — brand, Guides/FAQ pair, GitHub, locale and Download on **every** route | The unified shell removes Home-only header variants (spec §98) |
| `navigation.spec.ts` | — | "the header nav marks the active section without duplicating aria-current" | New normative check: exactly one `aria-current` per page |
| `navigation.spec.ts` | `.site-nav` as the disclosure target; `.brand` as focus target; `.home-language` as the outside focusable | `#site-menu` panel; `.site-header__brand`; `.site-footer__brand` | Panel is the disclosure; locale moved inside it |
| `navigation.spec.ts` | Home-only in-page nav anchors as the test entry point | Same hash/focus assertions entered through real Home CTAs and in-page links | Spec §98 requires the entry-point change while keeping hash/focus oracles |
| `accessibility.spec.ts` | "Home band spacing… hold at responsive widths" — four bespoke band gaps | "Home bands share one rail and section rhythm stays within spec ranges" — measured against `.rail` bounds and the 40–56 / 64–96 px `--section-gap` ranges | Rhythm is now one normative token |
| `accessibility.spec.ts` | — | "FAQ and guide pages use the shared page heading and one content rail" | New normative check for the unified heading |
| `accessibility.spec.ts` | Selector drawn as a 2px underline | Selected state compared against the committed sibling and accent surface, with `aria-pressed` | Base UI ToggleGroup selected indicator |
| `accessibility.spec.ts` | Pending load drawn as a dashed 2px bottom border | Pending asserted on `data-product-status` and the dashed `--control-border` control, plus retry focus | Island state machine |
| `accessibility.spec.ts` | Guide pages carried a bespoke `.guide-page__cta` | Guide CTA asserted through the shared `.btn` role/accessible name | Shared variants |
| `site-contracts.spec.ts` | "stable download actions and release history have distinct destinations" asserted Home had **no** `.header-download` | One `.site-header .header-download` on every route, identical `stableReleaseUrl`, distinct from history | Unified header Download |
| `locale-switch-contrast.spec.ts` | `.home-language` (Home) and `.locale-switch__option[aria-current]` (docs) contrast | `.site-header .locale-link` and `.site-header .header-download` contrast ≥ 4.5 on `/`, `/vi/`, `/faq/`, `/vi/faq/` | One locale control; contrast preserved at 4.5, not lowered |
| `site-foundation.test.mjs` | cascade/fallback ordering on `--color-page`/`--night-0`/`--color-action` | Same ordering check on `--graphite-950`/`--background`/`--primary`, reading the order from `site.css` | Token rename, same invariant |
| `site-foundation.test.mjs` | Source scan matched `.astro|css|js|mjs|ts` | Adds `tsx`, and treats `@theme inline` exports as reachable consumers | The island and Tailwind utilities are real consumers |

Unchanged oracles: playback assertions (`Phrase complete`, `Note: D2`, `1.2 s`,
3px marker, `aria-valuenow` 0→2600), the 18-route and alias contracts, axe
configuration, viewport sets, and every fixed tolerance.

## Cross-engine defect found and fixed

The committed suite is Chromium-only. The required targeted Firefox/WebKit smoke
found a **real defect the Chromium suite could not see**.

Guide article width limits were declared in `ch`. A `ch` is the advance of "0" in
the active face, so the article column resized when the Inter webfont swapped in
— after the browser had already scrolled to a fragment target. Firefox scrolls
once against the pre-swap layout, so a no-JavaScript deep link landed 52 px above
its clearance, and the scroll position jumped 1222 → 1274 across the swap.

Measured at 1440×900, JavaScript disabled, ten cold runs per engine:

| Version | Firefox | Chromium |
| --- | --- | --- |
| Before (`aef25c05`) | **0/10** reached clearance, `scrollY` 1274 every run | 10/10, `scrollY` 1221 |
| After (`e0fde0b5`) | **10/10**, `scrollY` 1221 every run | 10/10, `scrollY` 1221 |

The fix replaces each `ch` limit with the exact length the same value resolved
to with Inter active (`72ch` → 45.422 rem, `70ch` → 44.16 rem, `65ch` → 48.75 rem,
`30ch` → 60 rem at 48 px/650, `62ch` → 37.852 rem, `52ch` → 56 rem), so rendering
with the font loaded is unchanged while the geometry stops depending on font
arrival. Baseline was correct in both engines, which is why this is reported as
a defect introduced by the refactor and fixed inside it.

Cross-engine smoke at the fix source, 20 checks per engine:

| Engine | Result |
| --- | --- |
| Chromium | 20/20 |
| Firefox | 20/20 |
| WebKit | 20/20 |

Checks: one `h1`, no horizontal overflow, 1280 rail cap, unified header roles,
locale target, header Download, product-selector commit, docs heading anchor, no
external script source or React island on docs, no-JS deep-link clearance, no-JS
nav presence, 320 px menu open without overflow and Escape to close, axe clean on
`/` and `/faq/`, and no console errors or 404s.

## Performance

Method: archived [`wp1-perf.mjs`](https://github.com/pumni/Sky-Auto-Player/blob/28d8577e8738a78bc4b2406217c9eba895ee1941/apps/website/scripts/wp1-perf.mjs),
a fresh browser context per run (cold cache),
`waitUntil: 'load'` plus `document.fonts.ready`, then a 2.5 s window observing
layout shift and LCP from page start. 5 cold runs for Home EN/VI, 3 for docs.
Gzip is `zlib` level 9 on text resources; fonts and images are counted raw
because they are already compressed. All values are bytes.

All `B→C` cells are baseline → candidate. CLS and LCP are given as
`baseline → candidate` medians so the change in vitals is visible, not just the
candidate value.

| route | runs | JS gzip (B→C) | JS files | CSS gzip (B→C) | HTML (B→C) | font (B→C) | requests | CLS (B→C) | LCP (B→C) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| home-en | 5/5 | 0 → 78,170 | 0 → 3 | 9,296 → 9,220 | 35,131 → 43,345 | 58,508 → 58,508 | 8 → 11 | 0.0012 → 0.0077 | 236 → 172 ms |
| home-vi | 5/5 | 0 → 78,170 | 0 → 3 | 9,296 → 9,220 | 36,801 → 45,102 | 143,576 → 143,576 | 9 → 12 | 0.0003 → 0.0076 | 248 → 192 ms |
| guides-en | 3/3 | 0 → 0 | 0 → 0 | 5,096 → 5,628 | 14,855 → 17,756 | 58,508 → 58,508 | 6 → 6 | 0.0001 → 0.0000 | 140 → 76 ms |
| article-en | 3/3 | 0 → 0 | 0 → 0 | 6,837 → 7,575 | 17,628 → 20,331 | 58,508 → 58,508 | 7 → 7 | 0.0028 → 0.0000 | 152 → 124 ms |
| faq-en | 3/3 | 0 → 0 | 0 → 0 | 5,096 → 5,628 | 28,829 → 35,703 | 96,912 → 58,508 | 7 → 6 | 0.0005 → 0.0136 | 136 → 80 ms |

Byte and request metrics produced one value across all runs, so their median
equals min and max. CLS and LCP vary run to run — per-run values, with min and
max, are in the JSON.

### Review thresholds (spec §10)

| Threshold | Measured | Verdict |
| --- | --- | --- |
| Docs initial CSS gzip increase > 10 % **and** > 10 KiB | guides +532 B (+10.44 %), article +738 B (+10.79 %), faq +532 B (+10.44 %); all far under 10 KiB | Within — the percentage crosses 10 %, the absolute trigger does not |
| Docs initial JS increase > 10 % and > 10 KiB | **0 B** on every docs route; 0 script files | Within |
| Home initial JS gzip increase > 100 KiB | +78,170 B = **+76.34 KiB** | Within — the one authorized product island |
| CWV lab targets LCP ≤ 2.5 s, CLS ≤ 0.1 | Candidate LCP 76–192 ms, CLS ≤ 0.0136. Layout shift rose on Home (0.0012 → 0.0077 EN) and FAQ (0.0005 → 0.0136) but stays an order of magnitude under 0.1; Home LCP fell 236 → 172 ms | Within (lab values, see limitations) |
| HTML/image hard budgets | Largest HTML 43,345 B vs 200,000 B; no image over 400,000 B | Within |
| React JS on docs | 0 script files, 0 external script `src`, no React island marker | Holds |

The docs CSS increase is the Tailwind theme/utility layer and shared shell now
arriving on every route. It is reported, not "optimized" by removing shared
functionality; neither review trigger is crossed.

### Cold-run Home JS breakdown

`home-en` loads 3 script files totalling 245,357 B raw / 78,170 B gzip: the Astro
hydration runtime, the React client runtime, and the island bundle. Guide and FAQ
routes load none of them.

## Screenshots

Archived [`wp1-evidence.mjs`](https://github.com/pumni/Sky-Auto-Player/blob/28d8577e8738a78bc4b2406217c9eba895ee1941/apps/website/scripts/wp1-evidence.mjs)
captures, for both trees, 8 route/locale combinations ×
6 viewports × (viewport + full page), plus geometry at 3 additional viewports and
12 interaction/preference states.

| Set | Files | Notes |
| --- | --- | --- |
| Route screenshots | 48 viewport + 48 full page | Home, Guides hub, Windows setup article, FAQ in EN and VI at 320×568, 390×844, 768×1024, 1024×768, 1366×768, 1440×900 |
| Geometry | 3 | 360×800, 1920×1080, 844×390 |
| States | 12 | menu open, selected nav, selector hover/focus, preview pending/error/selected, FAQ open, forced colors ×2, motion, no-JS |

Geometry at the reviewed head — one rail at every width:

| Viewport | Rail bounds | Rail width | Document width | Client width |
| --- | --- | --- | --- | --- |
| 360×800 | 16 … 329 | 313 | 345 | 360 |
| 1920×1080 | 313 … 1593 | 1280 | 1905 | 1920 |
| 844×390 | 24 … 805 | 781 | 829 | 844 |

16 px gutters at 360, a centred 1280 rail at 1920, 24 px gutters at 844 — one
rail everywhere. No route had horizontal document overflow at any viewport, and
every route had exactly one `h1`.

Baseline, for comparison: 20 … 325 (305 px) at 360, 313 … 1593 (1280 px) at 1920,
37 … 792 (755 px) at 844 — a narrower gutter scale and a different per-band
composition.

State screenshots exist for the candidate tree. The baseline tree predates the
unified selectors, so states that depend on them (menu open, selector
hover/focus/pending/error/selected, motion) are recorded as *skipped* with the
reason in `manifest-baseline.json` rather than silently omitted; selected nav,
FAQ open, forced colors and no-JS were captured on both trees.

**Screenshots are not committed.** They are ~20 MB of PNGs per tree; a binary
commit would contradict the evidence guidance in spec §13. They are available to
the owner for upload, and the manifests and raw performance JSON are provided
here.

## Known limitations

1. `cargo xtask check all` is not green at this head: one load-sensitive desktop
   timing test failed once, then passed alone, passed in its exact leaf on rerun,
   and passed inside `cargo xtask check rust`. Not caused by this diff
   (website-only), but not claimed as a pass.
2. LCP, CLS and layout-shift values are lab values from a single cold navigation
   per run in one browser on one host. They are not field data and not INP.
3. Baseline interaction states that depend on the new selectors cannot exist on
   the baseline tree; they are recorded as skipped, not simulated.
4. The docs CSS gzip increase crosses the 10 % percentage line while staying
   thousands of bytes under the 10 KiB absolute trigger; both numbers are given
   so the leader can judge, rather than reporting only the favourable one.
5. Screenshots live outside git and must be uploaded by the owner for review.
6. The committed E2E suite still declares one Chromium project. The Firefox and
   WebKit coverage above is a one-off smoke, as §13 asks, not a permanent second
   project; adding one would change CI cost and was not authorized here.
7. Layout shift increased relative to baseline on Home (0.0012 → 0.0077 EN,
   0.0003 → 0.0076 VI) and FAQ (0.0005 → 0.0136). Absolute values remain well
   under the 0.1 target and Home LCP improved; the increase comes from the new
   shared shell and the island's reserved control row. It is reported rather than
   tuned below the measurement noise of a single-host lab run.

## Raw artifacts

Bundled next to this file:

- `wp1-perf-baseline.json` — 5/3 cold runs at `97b92f91`, per route and per run.
- `wp1-perf-candidate.json` — the same measurement at the reviewed head.
- `wp1-evidence-baseline.json`, `wp1-evidence-candidate.json` — screenshot and
  geometry manifests for both trees, including every state's status and reason.
