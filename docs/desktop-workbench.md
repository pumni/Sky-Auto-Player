# Desktop Workbench

The app shell presents the Library Navigator, Track Browser, Inspector, and fixed Player Dock.
`apps/desktop/src/app/App.tsx` renders `<Workbench />` and `<PlayerBar />` as siblings inside the
`data-app-shell` root. `Workbench.tsx` contains the Library Navigator, Track Browser, Inspector, and
their separators only. `PlayerBar.tsx` owns the framed 76 px Player Dock (80 px shell row including the 4 px bottom gutter) outside the Workbench subtree.
The Inspector presents Song Details, Runtime Diagnostics, and Network Inspector in docked and
compact layouts. The title bar keeps Playback Guide between Reload library and Settings; the
offline Guide dialog is owned by `App.tsx` and opens its four exact external destinations only
through the opener bridge.

## Frontend ownership

`apps/desktop/src/app/App.tsx` owns the app-shell composition: it renders `AppTitleBar`, `<Workbench />`,
and `<PlayerBar />` as sibling children inside `[data-app-shell]`.
`apps/desktop/src/components/workbench/Workbench.tsx` composes the Library Navigator, Track Browser,
Inspector, and their separators only. `apps/desktop/src/components/player/PlayerBar.tsx` owns the framed
76 px Player Dock (80 px shell row with 4 px inset and bottom gutter) and is outside the Workbench subtree.
`apps/desktop/src/components/workbench/workbenchGeometry.ts` is the pure geometry owner;
`MIN_TRACK_BROWSER_WIDTH` is the single 420 px source passed to the workbench as
`--min-track-browser-width`. The separator is 4 px wide and is measured from its rendered element.
`apps/desktop/src/components/workbench/useWorkbenchLayout.ts` connects
measured viewport changes and separator input to the geometry policy.
`apps/desktop/src/components/workbench/useWorkbenchMotion.ts` owns the explicit pane collapse/expand
transition lifecycle (`190 ms` `cubic-bezier(0.2, 0, 0, 1)` Web Animations API on `flexBasis`),
validating start/target geometry against
`solveWorkbenchGeometry`, reversing cleanly from current rendered widths, anchoring compact rails
to their outer edges, handing off pointer drag from live rendered width, preserving Details,
Runtime, and Network view/scroll context, and cancelling synchronously on pointer drag, keyboard
resize, viewport/revision changes, reduced motion, theme application, or unmount without per-frame
React state or preference writes.
`apps/desktop/src/components/workbench/workbenchDragPolicy.ts` keeps resize rebasing and in-session
topology decisions transient. `apps/desktop/src/components/workbench/useWorkbenchPreferences.ts`
loads and updates the UI layout, while `apps/desktop/src/state/workbenchPreferences.ts` validates and
persists the existing v5 preference contract.

Pointer moves update live geometry without writing preferences. Pointer release and explicit
keyboard resize commits persist the final bounded widths. Viewport-driven collapse, overlay
presentation, and temporary widths do not become saved preferences.

`apps/desktop/components.json` records the shadcn Base UI registry configuration (`base-vega` style).
The source-owned primitives in `apps/desktop/src/components/ui/` use Base UI; `apps/desktop/src/styles/globals.css`
is the single imported Tailwind CSS v4 entry and semantic token owner. Composition and feature
styles use Tailwind utilities and shared component variants. Semantic `data-slot` and ARIA
attributes provide stable UI ownership and browser-test anchors; CSS classes are not a public API.

Production action controls use the shared `Button` variants: `default` for primary actions,
`outline` or `secondary` for supporting actions, `ghost` for quiet icon/navigation actions, and
`destructive` for irreversible confirmations. Native window-caption buttons remain platform
controls with their existing hit targets. The Player Dock uses a framed 76 px surface (4 px shell
inset and bottom gutter) with equal flexible side columns around a centered transport column capped
at 600 px or 45 vw, an inline elapsed/progress/total timeline row, and inline status/risk badges. At compact widths it
keeps song title, playback status, test-mode label, timeline, and centered transport visible while
removing the decorative note glyph. The test-mode label uses “Test mode” in both wide and compact layouts; confirmed active sessions
announce “Test mode: no keyboard input is sent.” while prepared dry-run intent announces
“Prepared for Test mode: no keyboard input will be sent.” The timeline uses the semantic
control-hover track color.

Playback confirmation (`PlaybackAdmission.tsx`) preserves native decision order, primary CTA
(`use_recommended` when offered, otherwise `proceed`), initial focus, and `Not now` cancellation,
using neutral note-registration warning copy and `aria-describedby`-linked per-option descriptions.
Graphite 2.0 defines dual Dark and Light semantic tokens in `globals.css`, applying mode switches
instantly (`0ms`) via a transient `data-theme-applying` attribute in `applyAppearance.ts`.

The Library's empty Playlists action uses an outline while Built-in Songs are available and a filled
primary style when that source is unavailable. Its help text stays short and explains the playlist's
purpose. The Track Browser heading stays fixed at 36 px tall with 14/20 px title typography and 12 px count
across all pane widths, and track rows remain 40 px tall via the shared `trackTableGeometry.ts` contract.
The Inspector uses a single 36 px top-flush connected-tab header (`Details`, `Runtime`, and `Network`) with 10 px
inner convex corners and concave shoulders, and an open bottom seam. The first tab starts at the
outer frame without a leading inset; when selected, the pane owns its outer left edge and corner,
so there is no redundant left shoulder or parallel left border. Connected tabs reserve a 1 px top
and side border, transparent when unselected and matching the Inspector frame when selected
(normal or overlay border role according to presentation). Unselected tabs use a neutral rounded
10 px inset hover surface (4 px vertical, 3 px horizontal), without drawing a connected frame
or changing selection or hit geometry. Connected labels use the same semibold weight in both
states; frame and foreground express selection without changing intrinsic label width.
Connected tabs use equal flexible widths and allow labels to shrink within their targets. Inspector
labels use a scoped 6 px horizontal inset so the actual text fits the 640×448 Chromium fallback
viewport while preserving the shared connected-tab styling in other consumers.

The Network tab lazily mounts one vertical viewport using the shared `ScrollArea` primitive. One
application-owned `NetworkInspectorSession` controller owns its stable external-store snapshot and
native session independently of React subscribers; the view integrates it with
`useSyncExternalStore`. Monitoring starts only after the user activates Start inspection. The
controller polls snapshots at one second and requests native retirement when the tab changes, the
pane collapses or closes, the WebView becomes hidden, or the app shuts down. It keeps the session ID
until Rust acknowledges stop and offers retry after a failed acknowledgment. After an acknowledged
stop, the last snapshot remains available as historical state and local-test actions disappear. A
new explicit start replaces it. The native worker expires a disconnected session after ten seconds
without a heartbeat.

The standard-user dashboard presents Sky observation state, a count of unique attributed remote TCP
peers, up to two representative rows, and a compact disclosure for all peers with source/interface
route context where available. It does not present local TCP or UDP inventories, process IDs, local
ephemeral ports, interface indexes, capture timestamps, repeated age text, or per-sample probe
records. A single limitation states that game-server ping, loss, and jitter are unavailable. TCP
owner-table results do not identify the Sky room server or remote UDP peers.

The only secondary diagnostic is an explicitly started local gateway test. It is offered only when
a fresh route for an attributed established TCP peer resolves one gateway and interface. Rust binds
the action to that source and peer, revalidates route and identity before sends, and stops on route,
adapter, peer, session, or heartbeat changes. The worker-owned route cache is limited to 128 endpoint
rows, refreshes at most 32 distinct routes per endpoint cycle, and treats values older than five
seconds as stale. Cancelled batches are not published. Rust computes rolling 60-second median RTT,
timeout rate, and RTT spread; median and spread require five successful samples, while timeout rate
requires five eligible attempts. These values describe only the local gateway, not Sky gameplay.

Sky may remain foreground during observation, but Auto Player physical dispatch and Network
inspection remain mutually exclusive. Monitoring during physical dispatch has not been qualified.
Rust owns collection, route freshness, validation, statistics, action admission, cancellation, and
retirement. The worker compares monotonic elapsed time with Windows awake-time to discard a session
after suspend/resume, so suspended intervals cannot become network loss samples.

Playback Guide remains in the title bar immediately after Reload library and before Settings. Its
shared Dialog and ScrollArea present the approved compact PC performance, network stability, and
playback-settings copy; the four existing external destinations still open only through the
allowlisted opener bridge.

Secondary Runtime views (`Performance`, `Timing`, `Events`) use a compact 32 px `line` tab strip with
an inset 6 px rounded neutral hover surface above the independent selection underline. Symmetric 3 px
vertical insets and a fixed 16 px line height center the label within the hover surface; the full tab
remains the hit target. Both hover treatments respect reduced motion and forced colors.
Library and collapsed Inspector rails share
the 48 px rail geometry with 40 px targets, 24 px glyphs centered at 24 px, a stable leading Library
toggle anchor and persistent primary-item Tooltip DOM identity, and a close-fitting neutral 1 px selected
outline. Primary Library labels and song counts retain their DOM and grid positions but switch
paint visibility and accessibility exposure together at the collapsed-state boundary. Visible text
uses full opacity throughout pane motion; collapsed text is not painted and the button retains its
explicit accessible name. The animated pane width provides the visual transition without fading text
through insufficient contrast. All shared layout dimensions project from `workbenchGeometry.ts` via CSS custom properties.
Selected rows keep the selection surface and accent rail; playing rows keep a distinct playing
surface, music glyph, and accent title. When one row is both selected and playing, the selected
surface/rail and the playing glyph remain visible together, and hover preserves each row's state.

Ordinary dropdown menus default to non-modal Base UI behavior so focus can leave the menu and
outside controls remain usable. Modal Dialog and Alert Dialog backdrops use the neutral semantic
scrim. Overlay entrances and exits transition opacity/scale/translate through Base UI's lifecycle;
the custom compact Inspector becomes inert and `aria-hidden` while its exit transition completes.
Reduced-motion mode removes overlay movement and the Inspector unmounts without a timer.
`Ctrl+I` toggles the Inspector and `Ctrl+,` opens Settings when no modal is active and focus is
outside editable controls. Both shortcuts are also shown in their corresponding control tooltips.

`apps/desktop/src/components/settings/SettingsPanel.tsx` owns the unified Settings modal (`--card`
shell, `--surface` inset content canvas, 164 px category navigation, focus management, content
scroll reset on category switch, and conditional pending/error status region without a permanent
persistence footer). `apps/desktop/src/components/settings/SettingsCategoryContent.tsx` routes to
the six cohesive category owners (`PlaybackSettings.tsx`, `AppearanceSettings.tsx`,
`DiagnosticsSettings.tsx`, `UpdateSettings.tsx`, `DonateSettings.tsx`, and `AboutSettings.tsx`),
sharing `SettingsLayout.tsx`, `paletteMetadata.ts`, `AutoPlaySwitch.tsx`, and
`TimingMarginControl.tsx`. Playback uses a shared `computePlaybackHoldTiming` helper with
`PlayerTools.tsx`, Appearance uses a controlled `RadioGroup` of compact 40 px icon tiles for Theme
(`System`, `Light`, `Dark`) with a single shared Windows-appearance note plus the existing `Dark
palette` Select and an active-token mini-workbench preview, Diagnostics presents flat switches
(`Playback telemetry`, `Verbose diagnostics`) linked to one shared truthful note, Updates shares
`deriveUpdatePresentation` with `UpdateDialog` to separate pending handoff (`Preparing update…`)
from confirmed native updater states and opens `UpdateDialog` without duplicate checks, and About
presents build metadata in a responsive definition list.
`apps/desktop/src/components/utility/DiagnosticsView.tsx`
composes Diagnostics, with `apps/desktop/src/components/utility/diagnosticsPresentation.ts` and the
focused playback, readout, event, timing, and performance components owning presentation of their
respective data. These UI splits do not change the canonical Zustand store, typed bridge, native
settings schema, or native diagnostics authority.

The Donate Settings category stacks Ko-fi and PayPal support rows on all widths and places the
VietQR code beside bank transfer details at content widths of 440 px and above via container query.
Ko-fi, PayPal, and GitHub links open in the system browser via the scope-limited Tauri opener
capability.

The MBBank VietQR is an offline PNG at
`apps/desktop/public/donate-vietqr-mbbank.png`, generated with NAPAS QRIBFTTA account-transfer
payload: bank BIN `970422`, account `0857288363`, currency VND, and memo
`Sky Auto Player Donate`. It has **no fixed amount**. The code was successfully decoded after
resizing to its displayed 200px size, and the CRC-16 was validated. This is not proof that the
bank account belongs to the displayed recipient; the user must verify `Nguyen Duc Hoa`
with a real bank app before releasing the change. The QR is purely static; there is no
external QR API request, backend payment tracking, or new persisted setting.
The Donate Settings panel displays the static VietQR image alongside the bank, account, and
transfer-note summary without clipboard copy buttons. The previous MoMo QR asset and PSP
information are removed from the current branch tree.

## Inspector presentation

The Inspector remains docked when the measured workbench width can retain the Navigator rail
(56 px for Classic, 48 px for Graphite), the 420 px minimum Track Browser, standard workbench
gutters, and at least 280 px of Inspector content. The existing geometry solver determines that
capacity. When those constraints do not fit, the Inspector becomes a temporary right-side overlay
over the workbench content. Its width is computed from the measured
CSS workbench width and available space, and is not a persisted pane preference. Classic caps the
responsive overlay at 400 px. Graphite targets 45% of the measured width, bounded to 288–352 px,
then caps that target to the available width; at very narrow widths the available-width cap can
make the actual overlay narrower than 288 px. The overlay stays inside the workbench row, above the
Track Browser, and clear of the Player Dock.

## Desktop minimum and responsive fallback

The Tauri main window minimum is configured as 800×560 logical pixels. The Inspector is docked at
that minimum. The overlay below 764 CSS pixels remains a responsive fallback; the current native
minimum prevents reaching that width by ordinary desktop resizing. E2E cases below 800×560 use
Playwright's Chromium viewport emulation and verify responsive behavior only, not a supported native
window size or live Windows geometry.

At 125% Windows display scaling, 800 logical pixels map to about 1000 physical pixels. A Playwright
`deviceScaleFactor` of 1.25 only emulates browser device scale and does not model the native window
minimum or establish live DPI behavior.

The overlay is non-modal. It is a labelled `region`, does not dim the application, does not trap
focus, and does not cover the title bar or Player Dock. The user can continue to use visible Track
Browser rows underneath or beside it. Selecting a row updates the open Song Details view and leaves
the Inspector open. Pointer interaction outside the Inspector does not dismiss it automatically.

The Player Dock utility toggle, the Inspector Close button, and Escape close the Inspector. Escape
works while focus is inside the Inspector or elsewhere in the application, unless another focused
control has already handled that key. Opening the compact overlay from the Player Dock moves focus
to the selected Inspector tab. Automatic dock/overlay transitions caused by window resizing do not
move focus. Close and Escape restore focus to the utility toggle when it is still connected. There
is no focus trap.

## Preferences and scrolling

The saved docked Inspector width remains in the existing v5 preference range of 280–440 px. The
Navigator expanded width and the Inspector open/closed preference are also persisted as before.
Responsive presentation and temporary geometry are computed from measured CSS width; resizing or
changing DPI does not write those preferences. Docked separators remain available to pointer and
keyboard users; the overlay has no resize separator.

The geometry contract keeps the Track Browser at least 420 px, track rows at 40 px, and the framed
Player Dock at 76 px (80 px shell row with 4 px gutter). The active Workbench layout and CSS variable values are measured by unit and browser
E2E tests; pane geometry must remain within the viewport, including when a separator reaches its
clamped bounds.
The registered Navigator and Inspector width properties use `inherits: false`; live resizing writes
them directly to their pane elements so nested rows and content do not inherit pane geometry.

Ordinary overflowing panels use the source-owned `components/ui/scroll-area.tsx` wrapper around
Base UI's native scroll viewport and custom scrollbar parts. Each active content panel has one
scroll viewport; the Details and Runtime tabs own independent viewports, and Runtime's
Performance, Timing, and Events tabs each own one viewport beneath their fixed tab list. The
library, Settings navigation/content panes, playback popovers and update dialogs use the same
component. Hovering an overflowing scroll region reveals its scrollbar before scrolling; Workbench
panes extend that activation area to their fixed headings. The scrollbar remains visible during
actual scrolling or thumb drag and hides after the pointer leaves and scrolling/dragging settles.
Shared scrollbars fade in over 80 ms and fade out over 180 ms, with transitions removed for reduced
motion. Forced-colors mode keeps an overflow scrollbar visible so the scroll position remains
discoverable. Thumb colors use neutral theme-derived roles, not foreground text colors. There is
no per-region scroll timer or app-wide native scrollbar override. The Songs heading, count and heading actions scroll in the same Base UI
viewport as the virtualized rows. The 32 px column header sticks to its top edge; pagination stays
outside the viewport. The semantic grid owns keyboard focus and row indices, while the viewport
owns scrolling and its visible focus outline. TanStack Virtual uses the viewport and measured
heading height plus column height as its scroll margin, subtracting that margin from row-frame
offsets and reserving sticky-header scroll padding. Empty states retain the heading. Both rail
toggle controls use a centered 32 × 28 px target in the existing 36 px heading; 40 px navigation
tiles and the 24 px icon anchors stay unchanged. Select and menu popups keep their native
library-managed scrolling, revealing the native thumb on hover or visible keyboard focus without
changing scrollbar width. Touch and forced-colors keep platform defaults for native scrollbars.

Runtime metrics, timing plots, events, and trace export remain available in either presentation.
The Inspector ends above the Player Dock, which keeps its own independent geometry and controls.

The Inspector summarizes readiness as pending, unavailable, ready, review, or blocked. Unknown or
missing compatibility/timing data never becomes ready; conversion consent and timing-risk review
keep separate explanations. Quiet success and pending states use plain labels, while review and
blocked states use stronger semantic treatments. The underlying generated sheet DTO, full risk
guidance, and native start gates remain authoritative.

## Sheet compatibility and playback preparation

Song Details reports the selected sheet's format, schema, track roster, target pitch, and conversion
losses. Flat legacy sheets keep the existing key and schedule path. Supported versioned Composed
and Recorded sheets are prepared from their authoritative decoded events; an unsupported or
malformed versioned source stays blocked even if it also contains a legacy `songNotes` projection.

Versioned sheets default to **Merge playable tracks** and the source song pitch. The target pitch
is an explicit mapping choice for the Sky Piano, not an automatic transposition; when the source
pitch is used, Details labels it as an assumption and reminds the player to tune the in-game Piano.
Multi-track sheets also offer **Single track** with the source track's stable ID. The details list
unpitched or unresolved notes, notes outside the selected Piano range, omitted tracks, authored
sustain that the one-shot Piano cannot reproduce, and distinct source onsets collapsed by tempo
rounding.

Selecting Play for a lossy plan first shows a review proposal without a prepared plan ID. The
player must accept the listed conversion losses, and the app prepares the same source bytes,
selection, and timing configuration represented by that proposal. Changing the selected song,
track mode, target pitch, catalog generation, playback settings, or source bytes invalidates stale
analysis or preparation. Native start checks the source hash again before playback begins.

Conversion consent and physical playback admission are separate. After lossy conversion is
accepted, the existing timing-risk confirmation, focus, integrity, and input gates still apply.
The app cannot inspect the in-game Piano's tuning, and these controls do not change native timing,
focus verification, or Windows `SendInput` behavior.

## Playback Pause and focus return

Losing Sky's foreground latches Pause. Restoring focus does not restart notes; use Resume to continue
the same session after the worker verifies the original target and completes any pending cleanup.
Resume can wait while Sky is in the background, and the transport shows **Waiting for Sky** while
that request is pending. Pause stays available until Resume is acknowledged and cancels the pending
request. Each Resume carries the pause generation visible when the user acted; a stale generation
is rejected. Status, acknowledgments, and playback events project the generation and pending Resume
state so an ordinary Paused snapshot cannot clear the request while the worker waits for focus.
On frontend reload, startup status reconciliation restores an accepted native Resume request.

## Palette and semantic color roles

Native settings schema 10 owns `appearance_mode` (`system`, `light`, or `dark`) independently from
the persisted dark `palette` ID. A missing config file starts as System with Graphite; a legacy
config without the mode migrates to Dark and preserves its normalized palette. Invalid persisted
modes normalize to Dark, and invalid patch values are rejected atomically. Appearance-only patches
do not invalidate prepared playback.

In System mode, `App.tsx` resolves the effective mode from the native Tauri window theme and live
theme events. Browser and mock runs use `prefers-color-scheme`. The effective value is applied to
`html[data-color-mode]` and `color-scheme`; the selected dark palette stays persisted while Light is
active. The stylesheet-driven startup screen follows the media preference before React loads. On
the normal startup path, a packaged window is revealed after bootstrap settings and the initial
native theme are applied. A bounded 2.5-second fail-open can reveal the startup screen earlier if
bootstrap or the native theme getter remains pending; a legacy Dark profile can briefly show the
pre-bootstrap Windows app color preference until its settings arrive. The native Tauri window
background remains fixed at RGB `(18, 19, 20)` and may show through before WebView content paints.

Graphite remains the default dark palette with persisted ID `graphite`; Settings calls it
**Graphite (Default)**. The other five persisted palette IDs remain selectable. `data-palette` and
`data-color-mode` select overrides in the one frontend stylesheet, `apps/desktop/src/styles/globals.css`.
Light is a mode override and does not add a palette ID.
The Appearance preview uses those active semantic tokens and visibly reports the active Light/Dark
mode separately from the saved dark palette; the preview does not duplicate a hardcoded palette.

The Sky Graphite 2 default uses `--accent-ink` and `--ring` `#9AA8FF`; primary action fill,
hover, and pressed colors are `#8E9DFF`, `#A3B0FF`, and `#7888F0`, with `#11131A` as the primary
foreground. Its neutral content canvas (`--surface` `#121314`) sits slightly darker than surrounding
chrome (`--card` `#191A1B`), and its selected and playing surfaces remain distinct (`#303132` and
`#202326`). The semantic graph separates surface, text, action, focus, input boundary, selection,
playing, control state, and success/warning/danger roles. Tailwind's `@theme inline` maps utilities
to those CSS properties; its `dark` variant follows `data-color-mode`. There are no `--workbench-*`
color aliases.

Graphite Dark and shared Light use `--card` for the app-shell backdrop and workbench gutters.
The 40 px Title Bar is transparent without a full-width bottom border in these appearances,
so the chrome reads as one surface. Pane borders, content canvas, caption controls and the
Player Dock separator remain unchanged. Other dark palettes and forced-colors mode retain
their existing shell and Title Bar styling.

Light keeps the saved dark palette while resolving its own tokens. Its action fill, hover, and
pressed colors are `#3C54CF`, `#3248BA`, and `#293DA3`, with white primary foreground; its white
content canvas (`--surface` `#FFFFFF`) sits lighter than surrounding chrome (`--card` `#F7F7F8`),
and its neutral selected (`#E4E5E7`) and playing (`#EDF0F4`) surfaces remain distinct. The six dark
palettes and Light appearance are checked against the semantic role pairs in
`apps/desktop/tests/e2e/theme-accessibility.spec.ts`.

## Hybrid window caption

The Windows desktop shell keeps `decorations: false` and the application-owned 40 px Title Bar.
`WindowCaptionControls.tsx` renders three 46 px caption buttons; `platform/windowControls.ts`
uses the official Tauri window API for minimize, close, keyboard maximize/restore, and resize-driven
state synchronization. Search and application actions remain separate, interactive controls.

`apps/desktop/src-tauri/src/windows_caption.rs` owns the existing Win32 child hit target over the
maximize/restore button. The target returns `HTMAXBUTTON` for native Windows Snap Layout and
posts maximize/restore to the parent window; the HTML button remains available for keyboard use
and when native installation fails. Do not install a second caption overlay or replace this
mechanism with an additional plugin. Preserve the existing HWND lifecycle and teardown ownership.
The overlay's horizontal edges are rounded independently from the right-hand client edge at the
current window DPI, not from a repeatedly rounded button width. Native mouse activation requires an
owned press and a release within the overlay; cancellation or capture loss clears the press. Capture
is scoped to the active caption interaction and released before posting the window command. The
keyboard fallback does not depend on native mouse capture.

Browser tests cover DOM geometry and keyboard activation, not Windows Shell integration.
Before approving native caption changes, verify a packaged Windows 11 build at 100%, 125%, 150%,
and 200% scaling: hover for the system Snap Layout (with Windows Snap settings enabled), choose a
layout, click maximize/restore once, cancel by dragging outside, reject an orphan release, activate
via Enter/Space, resize and move between monitors,
and verify Minimize, Close, Search, Settings and Reload still work. Record the exact tested build
and distinguish these native observations from mock and browser checks.

## Global Search

`apps/desktop/src/components/chrome/GlobalSearch.tsx` owns the title-bar search composite. It keeps
`type="search"`, the labelled searchbox, one custom accessible Clear button, and the existing
search action/store authority. `globals.css` hides WebKit's native search cancel button only under
`[data-slot='global-search']`. The custom button appears only for a nonempty draft. Clearing cancels
the pending 120 ms typed debounce, immediately requests the empty query when the committed
query is nonempty, and restores focus to the input whether or not the optional title-bar ref is passed.
The store publishes the committed query synchronously before awaiting the bridge and owns request
generation fencing. The component owns only the uncommitted draft and debounce; query or scope
changes cancel queued typing, and request completion never writes the draft.

The search composite uses the shared decorative `--border` at rest and `--overlay-border` on
hover or focus within. The magnifier and visible search placeholder/value identify the control
independently of the decorative perimeter. Normal appearance tests must verify rendered search
icon contrast of at least 3:1 and text/placeholder contrast of at least 4.5:1. Focus within retains
the 2 px `--ring` outline with the existing offset and at least 3:1 contrast against adjacent chrome,
rather than a second bright border. Forced colors retain system CanvasText boundaries and Highlight
focus. Generic input controls retain `--input` and their existing contrast requirements. This
search-specific contract follows WCAG 2.2 SC 1.4.11's distinction between essential indicators and
decorative boundaries; it is not a general exemption for input borders.

Text contrast checks use 4.5:1 and essential non-text/focus checks use 3:1. The browser tests also
check distinct selected/playing row surfaces, forced-colors focus, and reduced-motion overlay
behavior. They use Chromium media emulation and computed styles; they do not sample every screenshot
pixel or prove Windows High Contrast or packaged WebView2 behavior.

## Regression and evidence contract

- `apps/desktop/src/state/store.test.ts` covers latest-intent request fencing, catalog generation changes, bounded
  page caching, Like/membership invalidation, selected-song identity, full-source playback, and
  session retirement races. `apps/desktop/tests/e2e/library.spec.ts` covers 100-result page boundaries,
  page 101 navigation, virtualization, and playback across pages.
- `apps/desktop/src/components/utility/SongDetailsView.test.tsx`,
  `apps/desktop/src/state/store.test.ts`, and
  `apps/desktop/tests/e2e/sheet-compatibility.spec.ts` cover source pitch assumptions, supported and
  unsupported schemas, track selection, exact loss consent, stale detail fencing, and invalidation.
  Native detail/prepare parity, loss consent, source rewrite rejection, and the independent physical
  risk gate are covered by
  `apps/desktop/src-tauri/src/native_runtime/tests/playback_integration/start_prepare.rs`.
- Historical browser mock captures for legacy ready, multitrack loss proposal and acceptance,
  unsupported schema, and source pitch assumption are archived at immutable commit
  `41ef5335f4f4a357c7160b782b00b0d576586ec2` in
  [`Issue #567 WP-C UI evidence`](https://github.com/pumni/Sky-Auto-Player/blob/41ef5335f4f4a357c7160b782b00b0d576586ec2/docs/evidence/issue-567-wp-c/README.md). Browser mock screenshots do
  not establish native Windows focus or gameplay-input behavior.
- `apps/desktop/tests/e2e/playback.spec.ts` and
  `apps/desktop/tests/e2e/playback-recovery.spec.ts` cover transport geometry, start and retirement
  races, recovery, and dry-run versus physical labels.
- `apps/desktop/src/components/utility/UtilityPane.test.tsx` covers utility tab selection, keyboard tab
  movement, the lazy Diagnostics mount, and close focus restoration.
- `apps/desktop/src/components/workbench` unit tests plus `apps/desktop/tests/e2e/workbench-layout.spec.ts`,
  `apps/desktop/tests/e2e/workbench-resize.spec.ts`, `apps/desktop/tests/e2e/workbench-motion.spec.ts`,
  cover pane geometry, explicit reversible pane transitions, interruption handling, focus/scroll
  preservation, pointer/keyboard resize, focus/ARIA state, responsive topology, and preference v5
  persistence. Cross-feature smoke assertions formerly grouped in a single regression test remain
  in the focused library, playback, settings, and diagnostics browser tests.
- `apps/desktop/tests/e2e/settings-diagnostics.spec.ts`,
  `apps/desktop/tests/e2e/theme-accessibility.spec.ts`,
  `apps/desktop/tests/e2e/update-modal-geometry.spec.ts`, and focused workbench, playback, library,
  and scrollbar browser tests cover modal accessibility, Diagnostics truthfulness, all six palettes,
  Light and Graphite rendering, focus and semantic color roles, forced-colors, reduced motion, and
  responsive behavior. `apps/desktop/tests/manual/visual-evidence.spec.ts` captures the published
  current UI scenes; it is excluded from routine Playwright discovery and remains available through
  the existing `ui:refresh` provenance workflow.
- Current Base UI focus-guard evidence and its negative controls are described in
  [`desktop-type-boundary.md`](desktop-type-boundary.md); the historical suite migration is indexed
  from [`HISTORY.md`](HISTORY.md).

Browser tests use the mock bridge. The 640×448 overlay cases are responsive browser fallbacks,
not supported native sizes. Packaged WebView2 resize/startup measurements and their baseline
comparison, when available, are recorded separately in
[`issue-563-package-d evidence`](https://github.com/pumni/Sky-Auto-Player/blob/41ef5335f4f4a357c7160b782b00b0d576586ec2/docs/evidence/issue-563-package-d/README.md); neither browser mocks nor
packaged dry runs send gameplay input or establish in-game behavior.
