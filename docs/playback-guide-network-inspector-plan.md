# Playback Guide and Network Inspector — WP3 product/design-system correction

Branch: feat/playback-guide-network-inspector · PR [#725](https://github.com/pumni/Sky-Auto-Player/pull/725). Planning HEAD: `efbd8cf3ccd5b45626987d38854e1c5c6677e6a7`. Current authority: [product contract](playback-guide-network-inspector-spec.md). This record replaces the superseded product and verification narrative. Historical WP1–WP3 evidence remains at reviewed source revision [1312e989](https://github.com/pumni/Sky-Auto-Player/blob/1312e98925020aaa4b88acfad3aad98ff444fbd9/docs/playback-guide-network-inspector-plan.md); it is provenance, not current qualification.

## Supported product scope

This is a standard-user, Sky-first connection inspector. It reports attributed remote TCP peers and the source/interface route context returned by Windows. Those observations do not identify the multiplayer room server, remote UDP peers, per-peer activity, geography, or Sky transport RTT/loss/jitter. No game metric is inferred from TCP state or a local gateway test.

Inspection begins only after Start. One App-owned controller publishes through `useSyncExternalStore`; Rust retains authority over native collection, route validation/freshness, action admission, aggregate statistics, cancellation, generation fencing and stop acknowledgement. Stopping freezes an explicitly historical snapshot and removes all test actions. The current temporary exclusion during Auto Player physical dispatch remains. No monitoring-during-dispatch, ReceiveOnly or physical-input qualification is claimed.

Windows endpoint route queries use the observed TCP source and destination with the validated adapter LUID and family-specific interface index. A returned route is accepted only for the matching interface and source. Missing or ambiguous identity stays unavailable. Default routes use the bounded read-only `GetIpForwardTable2(AF_UNSPEC)` result and release its allocation with `FreeMibTable`. The worker owns one cache capped at 128 displayed endpoints; a cycle resolves at most 32 distinct routes with rotating fairness. Results older than five seconds are stale without receiving a new observation time. Adapter/route identity changes invalidate them; cancellation/expiry prevents partial publication and stops the worker.

The only optional diagnostic is an explicitly started local-gateway ICMP test, offered when one fresh gateway/interface is unambiguously tied to an attributed Established TCP peer. It cannot accept an arbitrary address or target an observed peer; identity or route changes stop it. Rust owns the bounded rolling window and reports local median RTT, timeout rate and RTT spread only. One authorized native run against this machine’s active IPv4 default gateway is documented below. It does not qualify game-server metrics, in-game route quality, physical dispatch coexistence or ReceiveOnly behavior.

## Playback Guide

The titlebar action retains the shared Dialog and exact allowlisted destinations. It presents the approved compact copy:

- Intro: “Music clear for you but not for others? Try these settings.”
- PC performance: “Meet Sky’s recommended PC requirements and keep the game at a stable 60 FPS.” Link: “Steam system requirements”.
- Network stability: “Use Ethernet if possible. Avoid heavy uploads or downloads while playing. Test your connection before playback.” Links: “FAST.com — Speed”, “Cloudflare — Latency & jitter”, “Waveform — Bufferbloat”. Qualification: “These tests do not measure the Sky server.”
- Recommended playback settings: Game FPS 60, Target FPS 60, Timing Margin 0 ms. Qualification: “Best settings in my testing so far. Multiplayer synchronization is still under investigation; results may vary.”

The Guide does not change playback settings, defaults, timing, hold, tempo or the playback engine. Detailed timing semantics remain in the playback contract.

## Before/after retirement inventory

| Ownership/path | Reviewed candidate at 1312e989 | Corrected product |
| --- | --- | --- |
| Network presentation | Long technical narrative; adapter and local TCP/UDP inventories; repeated peer cards; PID, local ports, indexes, capture ages and repeated unavailable metrics; arbitrary target form and consent controls; two diagnostic series and a chart | Sky status, attributed remote TCP peer count, at most two representative rows and one accessible all-peers disclosure with source/interface route context; one concise unavailable-game-metrics line; optional local gateway action only |
| React action/state | External target/consent form and dual probe intent/results presentation | One gateway action intent in the existing session controller; no generic external target or second state owner; historical actions are absent |
| Rust collection and IPC | UDP local-bind collection/DTO rows; arbitrary external probe action/series and per-sample payloads; unused inventory DTO fields | TCP peer collection retained for attribution and route validation; compact endpoint/route context and gateway aggregate only; bounded cache and lifecycle gates retained |
| Generated bridge inventory | Adapter/address/interface/process/UDP and per-sample/outcome DTO exports | Removed NetworkAdapterDto, NetworkAddressDto, NetworkInterfaceStatus, NetworkProbeOutcome, NetworkProbeSampleDto, NetworkProcessDto and NetworkUdpDto files/exports; remaining bindings refreshed |
| Mock, tests and docs | Fixtures/assertions for inventories, external target authorization, chart/sample history and long technical copy | Mock validates the gateway binding contract; focused product/lifecycle tests and shared-scroll-area browser coverage; current scope is in owning architecture, security, type-boundary and workbench contracts |
| Permissions and capabilities | ETW test-only wiring was already removed in the prior retirement | No new permission or privilege. Retain supported network start/snapshot/stop commands and exact Guide opener allowlist; no permission remains solely for arbitrary external testing |

The Windows UDP owner-table reader (`GetExtendedUdpTable`) and local-bind projection are retired. Process identity and TCP row data remain internal where needed for attribution, incarnation checks, route binding or target rejection. The ETW qualification source/features/test permission and EStats experiment were retired before this correction; this package does not restore them or add alternate collection. No research directory, service, driver, dependency or broad capability was added.

## Retained sanitized feasibility evidence

The standard-user `StartTraceW` feasibility attempt recorded Win32 access denied (5) before a session/provider started. No peer traffic was exchanged and no trace was created. The elevated retry was NOT RUN because the execution environment denied RunAs; no policy, privilege or account setting changed. This is one host/attempt result, not a universal Windows restriction. Production ETW remains NO-GO. The deleted qualification source is reachable only through immutable history at [d17de1e](https://github.com/pumni/Sky-Auto-Player/blob/d17de1efc5549a065c57ce789e858153120f91ed/crates/sky_native_adapters/src/network/windows/etw_qualification.rs).

Prior read-only TCP Path EStats observations found collection disabled for owned IPv4 and IPv6 flows; no RTT/retransmission value was available and no enable/set call was made. EStats is not a product path. Prior short observer resource readings and their sampling limits remain in the immutable [1312e989 plan](https://github.com/pumni/Sky-Auto-Player/blob/1312e98925020aaa4b88acfad3aad98ff444fbd9/docs/playback-guide-network-inspector-plan.md). They are historical only: one-second whole-machine CPU samples and a deleted temporary harness do not establish a meaningful CPU delta, benchmark, or current performance guarantee.

## Route geometry correction

The 640×448 connected Inspector list is 246 px wide. The shared connected-tab selector’s 14 px padding had higher specificity than the local Inspector `px-1.5`, leaving 15 px including the border. Runtime text measured 61.5625 px in a 48.65625 px content box and was clipped; its text offset was 6.453125 px and Network’s was 6.63 px. The Inspector-specific matching selector now yields 6 px horizontal padding without changing shared consumers or the 1.5 px centering tolerance. Browser verification keeps the existing geometry assertion and checks rendered text width as well as its center.

## Design-system and screenshot evidence

Both surfaces use the existing shared ScrollArea and one viewport. They use existing Dialog, Button, StatusBadge and semantic controls, theme tokens and a compact information hierarchy. The design-system E2E gate covers wide no-overflow states; compact Guide/Network overflow; no native or nested scrolling; hidden idle thumb; wheel, keyboard and thumb-drag reveal; dark/light token changes; forced colors; Guide focus return; Network scroll retention; and serious accessibility violations.

Actual deterministic browser captures are committed under [current UI evidence](ui/current/vqc/README.md). The manifest records the desktop source commit/tree, viewport, theme and mock state. These captures show Chromium browser renders through the mock bridge, not native Tauri/WebView2, Windows route qualification, ICMP results or gameplay. The source was committed before capture so the manifest names the exact source tree.

## Security advisory

The reviewed CI advisory was GHSA-rfgr-cjwv-66j6, node-semver range-parsing ReDoS. The two transitive lockfile paths are desktop eslint-plugin-react-hooks/@babel/core (semver 6.3.1 → 6.3.2, compatible with ^6.3.1) and website sharp (semver 7.8.5 → 7.8.6, compatible with ^7.8.5). Only the two app lockfiles changed; manifests and unrelated dependencies did not. See the [advisory](https://github.com/advisories/GHSA-rfgr-cjwv-66j6).

## Final verification and handoff

### Source and visual evidence

The committed desktop capture source is [`0faa101e9a6c092233428d5a5654dc659aac9cd5`](https://github.com/pumni/Sky-Auto-Player/commit/0faa101e9a6c092233428d5a5654dc659aac9cd5), desktop tree recorded in [`manifest.json`](ui/current/manifest.json). The existing `bun run ui:refresh` workflow completed with exit code 0: one capture scenario passed, producing six canonical screenshots and 49 targeted VQC screenshots. The manifest binds them to that source and tree.

Inspected the actual images for the [Guide in dark](ui/current/vqc/playback-guide-dark-1366x768.png), [Guide in light](ui/current/vqc/playback-guide-light-1366x768.png), [compact scrolled Guide](ui/current/vqc/playback-guide-compact-scrolled-640x320.png), [idle Network dashboard](ui/current/vqc/network-idle-1366x768.png), [active Network dashboard in dark](ui/current/vqc/network-populated-1366x768.png) and [light](ui/current/vqc/network-populated-light-1366x768.png), [compact Network overview](ui/current/vqc/network-populated-compact-640x448.png), [expanded IPv6 peers and route context](ui/current/vqc/network-populated-compact-scrolled-640x448.png), [mock local-gateway measurements](ui/current/vqc/network-measured-compact-640x448.png), [mock local-gateway error](ui/current/vqc/network-error-compact-640x448.png), and [stopped historical state](ui/current/vqc/network-stopped-compact-640x448.png). These are Chromium renders through the deterministic mock bridge, not Tauri/WebView2 or native collection evidence.

### Verification

- `cargo xtask check all` — passed with exit code 0 after the product and browser corrections. It covered repository static checks, Rust formatting/Clippy/workspace tests, both desktop feature-mode test suites, desktop type/lint/format/tooling/unit/build checks, all 188 Playwright tests, native desktop feature Clippy/checks, and three generated-binding profiles. The native adapter suite includes 41 passed and one explicitly ignored local-gateway qualification; the separate authorized gateway run below exercised that test. Each binding profile passed 101 selector tests with no drift (102 DTOs, 105-file inventory).
- From `apps/desktop`, `bun run check` — passed: 55 Vitest files, 607 tests; tooling suite 18/18; TypeScript, lint, formatting, and browser build passed. Existing build output includes its normal large-chunk advisory.
- From `apps/desktop`, `bun run test:e2e` — 188/188 passed at six workers. The connected-tab regression covers the 640×448/246 px viewport and exact text geometry. Guide and Network shared-scroll tests cover compact/wide sizes, theme states, keyboard/wheel/drag behavior, restoration, forced colors, focus, no horizontal overflow, and serious accessibility violations. The prior suite-load playback failure was a short fixture duration shared by its auto-started successor; only test durations and song-identity waits changed. Production playback code and assertions were not weakened.
- `cargo fmt --all -- --check` — passed, exit code 0. `git diff --check` — passed before evidence commit.
- `bun run ui:refresh` from `apps/desktop` — passed, exit code 0, one capture scenario; six canonical and 49 targeted images.
- Native Windows qualification command, with `SKY_NETWORK_QUALIFICATION_GATEWAY` set only for the command to this machine’s active IPv4 default gateway: `cargo test --locked -p sky_native_adapters --lib explicitly_authorized_gateway_native_icmp_qualification -- --ignored --nocapture` — passed, exit code 0, 1 passed and 41 filtered. The route query succeeded; all five local ICMP attempts replied, with zero timeouts, unreachable results, or errors. Windows reported median RTT 0.0 ms and RTT spread 0.0 ms at the API’s millisecond resolution. This is one local gateway result, not a game-server metric or route-quality claim. The production owner-table loopback test also passed; it attributed locally created IPv4/IPv6 TCP rows to the test process.
- GHSA-rfgr-cjwv-66j6 was addressed within the two authorized lockfiles: desktop `semver` 6.3.1 → 6.3.2 and website `semver` 7.8.5 → 7.8.6. Manifests and unrelated packages were unchanged. `cargo audit` and the repository security gate passed; Cargo audit still reports the repository’s existing allowed unmaintained-dependency warnings.

### Qualification limits and cleanup

The Windows result covers one machine, its IPv4 default route, five local gateway attempts, and a native owner-table loopback fixture. No live Sky process/session was required for that test, and IPv6 gateway ICMP, broader adapter/route diversity, or in-game endpoints were not exercised. No product CPU/RSS benchmark was run: the retained historical one-second whole-machine samples are not a valid process-level baseline. Current resource evidence is the enforced bound of 128 endpoint-route entries, at most 32 distinct route queries per cycle, a five-second route freshness window, and cancellation before partial publication; these are limits, not an empirical CPU/memory guarantee.

The superseded arbitrary target and consent flow, per-sample/chart presentation, UDP local-bind collection, unused adapter/address/process/interface/UDP and sample/outcome DTOs, related mock/test fixtures, ETW test-only feature/permission wiring, and EStats experiment remain retired. Seven generated DTO files/exports were removed; the retained IPC supports only explicit inspector lifecycle and the bounded local-gateway action. No ETW source was restored, no EStats was enabled, and no driver, service, privilege, network change, dependency, or alternate controller was added. The deleted ETW feasibility implementation and sanitized evidence remain available only through immutable reviewed history [d17de1e](https://github.com/pumni/Sky-Auto-Player/blob/d17de1efc5549a065c57ce789e858153120f91ed/crates/sky_native_adapters/src/network/windows/etw_qualification.rs).

No physical input, ReceiveOnly session, or gameplay automation ran. Monitoring remains excluded during Auto Player physical dispatch; no coexistence qualification is claimed. Hosted CI is queried against the exact pushed package head and reported in the PR handoff without waiting on pending checks. The owner retains reduced-scope acceptance and all merge/release authority.

## WP3 final correctness and UX correction

This entry records the focused corrections requested in the Leader review on PR #725. It supersedes the unresolved presentation and gateway-eligibility findings only; accepted Guide layout, shared ScrollArea, reduced product scope, and React session ownership remain in place.

### Finding resolution

- **Native gateway authority:** Rust now derives `NetworkGatewayEligibilityDto` from fresh adapter, endpoint, and per-endpoint route observations. It validates every raw attributed Established TCP row before display deduplication, including process incarnation, unique adapter/source/default gateway, route freshness and family-specific interface index, complete endpoint identity, truncation, and gateway-versus-observed-peer address. The renderer receives the native eligibility and submits only its eligibility ID or a Stop intent. Rust revalidates at action admission, queued application, before each send, and before publishing each measurement. The React `resolveGatewayCandidate`, `NetworkProbeIdentity`, `probeIdentity`, and eligibility-change synchronization/auto-stop path are retired.
- **Status meaning:** `endpointObserved` separates idle/waiting from an observed empty list. A zero peer count is shown only for a measured, complete empty result; an unobserved or truncated list is unknown. The UI distinguishes waiting, collecting, observing, unavailable/stale identity, stopped, and last-observed history. Historical views omit local-test results and actions, while Stop remains available for a live probe if eligibility disappears.
- **Concise presentation:** Remote peers are deduplicated by address and port for display, with two representative rows and one disclosure for the remainder. The shared interface and game-metric limitation appear once; per-peer source/route details appear only in the disclosure without repeating the common interface. This is display-only deduplication and does not reduce the raw rows used by Rust policy.
- **Guide links:** A new external-link attempt clears an earlier failure; the existing request-ID fence prevents an older result from overwriting a newer attempt. A successful retry also clears its error.
- **Preserved scope:** Strict IPC still rejects unknown start-action fields. Native cancellation, route checks, generation fencing, lifecycle acknowledgements, and existing activity exclusion remain. No dependency, privilege, playback-engine change, or retired diagnostics path was added. External diagnostics, UDP inventory, ETW, and EStats remain retired.

### Revision-bound visual evidence

`bun run ui:refresh` from `apps/desktop` passed against desktop source commit [`bf3db1325cd9d4b497588993d133f53e98399cbe`](https://github.com/pumni/Sky-Auto-Player/commit/bf3db1325cd9d4b497588993d133f53e98399cbe). It emitted six canonical captures and 49 targeted captures. [The manifest](ui/current/manifest.json) records desktop tree `1c840639fc595227a0e77fc9ff37a0000b74220a` and the deterministic Chromium/mock environment. The capture checks the stopped state as “Stopped” / “Last observed” and verifies that historical local-test controls are absent.

Reviewed evidence includes the [Guide in dark](ui/current/vqc/playback-guide-dark-1366x768.png), [Guide in light](ui/current/vqc/playback-guide-light-1366x768.png), [compact scrolled Guide](ui/current/vqc/playback-guide-compact-scrolled-640x320.png), [idle Network state](ui/current/vqc/network-idle-1366x768.png), [compact populated Network state](ui/current/vqc/network-populated-compact-640x448.png), [expanded peers and route context](ui/current/vqc/network-populated-compact-scrolled-640x448.png), [mock measured state](ui/current/vqc/network-measured-compact-640x448.png), [mock error state](ui/current/vqc/network-error-compact-640x448.png), and [stopped historical state](ui/current/vqc/network-stopped-compact-640x448.png). All images are browser mock renders; they are not native Windows/Tauri or local-gateway qualification.

### Checks and limits

- `cargo fmt --all -- --check`, `cargo xtask bindings generate`, focused Network/Guide Vitest (39 tests), and focused native Network tests (25 tests) passed.
- `cargo xtask check desktop-native` passed, including native desktop feature checks and all three generated-binding profiles with no drift. `cargo xtask check desktop` with `SKY_DESKTOP_SKIP_BROWSER=1` passed its desktop checks (611 Vitest tests, tooling 18/18, TypeScript, lint, formatting, and build).
- The browser-enabled canonical run did not finish green under the available runner load. The first run had 184/188 E2E cases pass, including an outdated stopped-state scroll expectation that was corrected. A later two-worker full run passed 187/188; its sole failure was the reduced-motion overlay interruption test, which passed when rerun alone. Focused connected-tab, palette/theme, and corrected Network cases passed 4/4. The final `bun run ui:refresh` capture scenario passed 1/1. All 188 browser cases passed in a full or isolated run, but there was no single all-green full-suite run.
- `cargo xtask check static` passed after the evidence update, including `docs-integrity`. `git diff --check` passed before committing the capture and plan changes.
- No native local-gateway or physical/ReceiveOnly qualification was run for this correction. The committed captures use mock data and do not establish native timing or gameplay/network-quality evidence. Reviewed CI #2424 belongs to the specified baseline revision, not this final correction head.

### WP3 retirement inventory

| Retired path | Surviving owner/evidence |
| --- | --- |
| React gateway/route eligibility resolver and duplicated route identity state | Rust candidate resolution, eligibility ID, strict action admission, revalidation before send/publication, and native stale/conflict/truncation/peer/incarnation tests |
| Frontend eligibility-change probe synchronization and automatic stop path | Existing native stop safety plus explicit user Stop intent; Stop remains visible for an active live probe |
| Duplicate peer rows, repeated route labels, and repeated game-metric limitation | Display-only peer dedupe, one representative list/disclosure, common interface once, and independent raw-row native eligibility checks |
| Misleading idle zero and historical local-test section/results | `endpointObserved`, truncation-aware count rendering, observed-empty test, collecting-state test, and stopped/historical capture assertion |
| Sticky Guide external-link error after retry | Retry/success clearing with request-ID ordering test |
| Former arbitrary target/consent, external diagnostics, UDP inventory, ETW, and EStats mechanisms | Remain retired per the existing inventory above; this correction restores none of them |
