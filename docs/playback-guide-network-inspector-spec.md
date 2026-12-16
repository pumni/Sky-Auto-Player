# Playback Guide & Network Inspector — feature specification

Status: WP2 feasibility accepted; WP3 implementation and local qualification are complete for handoff from reviewed HEAD `d17de1efc5549a065c57ce789e858153120f91ed`. Leader acceptance remains pending. Production ETW is NO-GO. This is a temporary work order, not a permanent architecture contract. See the [WP3 plan](playback-guide-network-inspector-plan.md) and the [Leader architecture decision](https://github.com/pumni/Sky-Auto-Player/pull/725#issuecomment-7763581089). Archive this order by immutable revision in HISTORY only after Leader acceptance.

## 1. Product intent and boundaries

The Guide explains playback and network-stability recommendations without promising remote improvement or changing playback defaults. The optional Network Inspector provides standard-user diagnostics from Windows owner tables, adapter inventory, read-only route context, and separately authorized local/reference ICMP probes.

Supported standard-user observations are Sky-owned TCP remote peers and UDP local binds. The Inspector does not expose remote UDP peers, per-peer traffic activity, room-server identity, game RTT/loss/jitter, or protocol-derived claims. A TCP route is an OS prediction for the observed local source and remote destination; it does not establish the route used by an existing flow. Keep unavailable results distinct from observed zero values.

Do not access game memory, tamper with files, install hooks/injection/debuggers, bypass anti-cheat, decode game protocols, capture packet payloads, probe observed game endpoints, request elevation, install a driver/service/helper, alter routes/DNS/registry, upload telemetry, or change network settings. Never publish live endpoint addresses. Preserve the existing playback engine, defaults, user data, signing, and release authority. Do not restore the deleted research directory.

Manual gameplay is not part of WP3 qualification. Auto Player physical dispatch remains mutually exclusive with monitoring. ReceiveOnly or physical-input qualification requires separate explicit owner authorization under `docs/playback-verification.md` and is not authorized by this assignment.

## 2. Guide (P0)

Add a 34px ghost BookOpen icon action in AppTitleBar immediately after Reload library and before Settings; accessible name and tooltip "Playback guide". Use existing Base UI Dialog primitives, app theme/tokens, modal focus containment, Escape and close control, restore focus to trigger, vertically scrollable body and bounded viewport height. No additional window, page, settings tab or backend settings command. Preserve titlebar drag/no-drag, search, update availability and window controls at supported minimum size. App owns modal lifetime and shortcut exclusion; do not layer independent modal owners. Guide is always available after normal bootstrap; offline readable; no automatic link navigation or prefetch. Links open system browser through platform/externalLinks.ts; handle opening failure non-destructively. Preserve current settings/updater modal behavior and compact nonmodal Inspector behavior.

Approved English copy (minor typography only):

Title: Playback Guide

Intro: "If your music sounds clear on your own device but less clear to other players, try the following recommendations."

1. Ensure stable PC performance. "Aim to meet Sky's recommended system requirements on Steam and maintain a stable 60 FPS. Lower graphics settings if necessary. Meeting the recommended hardware requirements does not guarantee stable performance." Link: Official Steam system requirements. Optional compact reference: Intel Core i5-8400 / AMD Ryzen 5 1600; GTX 1060 / Radeon RX 580; 8 GB RAM; at least 2 GB VRAM; Vulkan 1.3 drivers. Steam is authority; app still requires Windows 11.
2. Check your Internet connection. "Connection stability matters as well as speed. Check latency, latency under load, jitter and probe loss. Use Ethernet if possible and avoid heavy uploads or downloads while performing. Run speed tests before playback." FAST.com (speed and loaded/unloaded latency; Show more info); Cloudflare Speed Test (latency, jitter and probe loss); Waveform Bufferbloat Test (latency under load). "These tests measure their own destinations, not the Sky game server."
3. Try the recommended playback settings. "Based on my testing, these settings have provided the best listening experience so far: In-game FPS: 60; Target FPS in Sky Auto Player: 60; Timing Margin: 0 ms." "Timing Margin adds extra key-hold time and can help compensate for some timing instability; it cannot fix network latency or guarantee note registration during long frame stalls. Use 0 ms as a starting point when the game maintains stable 60 FPS." "I am continuing to investigate how Sky synchronizes music between players. Results may vary." No promises of remote improvement, no auto-apply, no change to default margin 500 us, hold/tempo, or prepared session behavior.

Exact additional opener URLs: https://store.steampowered.com/app/2325290/ ; https://fast.com/ ; https://speed.cloudflare.com/ ; https://www.waveform.com/tools/bufferbloat . Preserve existing donation/GitHub entries and explicit allowlist equality tests; no wildcard or arbitrary URL bridge. No runtime dependency for icons/assets. Use local text, no fetched icons.

## 3. Network Inspector

Keep the Inspector as the third peer view after Details and Runtime, available without song selection or a running game. Preserve the existing workbench layout and view-selection semantics. The App owns one monitoring controller; React subscribes with `useSyncExternalStore`. Keep lifecycle and native state in Rust. Do not add a second controller, persisted monitoring preference, chart dependency, or duplicate remote-connection cards.

At compact widths, show a short primary TCP peer list and place only remaining peers behind an accessible disclosure. Keep local TCP endpoints, UDP owner-table local binds, adapters, and route summaries in supporting detail. Use semantic text for empty, partial, stale, not observed, and unavailable states; do not represent missing game metrics as zero. Preserve the existing 1.5px label-alignment tolerance. At 640×448, the Inspector's three connected tabs use a scoped symmetric 6px horizontal padding override because the connected-tab variant otherwise wins over the local padding rule and clips the labels.

Separately authorized local/reference ICMP probes require explicit target selection and must describe only that target. Do not automatically probe observed game endpoints or infer game quality from diagnostic targets. No ICMP or external target is exercised for WP3 qualification unless explicitly covered by the runbook authorization.

After native stop acknowledgement, retained snapshots are historical and frozen: sample timestamps, ages, route timestamps/ages, and probe state remain as last observed; no control may represent a stopped probe as active. Dispose clears the retained snapshot. Late asynchronous replies cannot replace a newer generation. Native ownership expires after the documented heartbeat timeout even if the webview disconnects. Stop and shutdown join the worker without delaying playback safety cleanup.

## 4. Native route and freshness contract

Rust owns lifecycle, cache, cancellation, freshness, and projection. `sky_native_adapters` owns the Windows API calls; the desktop shell owns IPC and typed DTO projection. Generate TypeScript bindings from Rust using `cargo xtask bindings generate` and verify with `cargo xtask bindings check`.

For each observed TCP source/destination pair, `GetBestRoute2` receives the validated LUID and family-specific interface index of the currently active adapter owning the source, together with the actual local source and remote destination. Accept route metadata only if the API returns that interface and source. If the local source cannot be tied to a current adapter, report unavailable without guessing. Build adapter default-route summaries from the bounded, read-only `GetIpForwardTable2(AF_UNSPEC)` result and free its allocation with `FreeMibTable`; do not mutate routing state.

Maintain one service-owned endpoint-route cache bounded to the displayed endpoint limit. Key entries by the existing process-incarnation/TCP tuple and current adapter/route identity. Entry age begins at the native lookup and is reusable as fresh for five seconds; keep an expired value only as a stale presentation value with its original capture time until refreshed or its identity is removed. Limit native route lookups to 32 distinct source/destination pairs per endpoint cycle and rotate the starting row for fairness. Check cancellation and session heartbeat before every native lookup and before publishing the batch. Adapter/default-route changes invalidate displayed predictions immediately and clear cached entries. Route DTOs retain original capture time and age; stale data must not be relabeled as fresh.

Keep Windows effects behind the exact source-scoped `windows-sys` allowlist and negative tests. No ETW/TCP EStats imports, experimental permissions, or route mutation APIs are permitted. The historical WP2 evidence and retirement record are in the [WP3 plan](playback-guide-network-inspector-plan.md); the deleted experiment is recoverable only from immutable Git history.

## 5. Lifecycle and data handling

Use the existing three IPC methods (`network_start`, `network_snapshot`, `network_stop`) and strict DTOs. Keep one worker/session, a session identifier and generation, one in-flight frontend poll, bounded output, and a 10-second worker heartbeat expiry. Do not hold service locks across native IO or join. Recheck identity before committing samples. Stop must cancel route batches and probes, join the worker, and prevent post-stop activity. Monitoring failure must not block playback safety cleanup.

Keep endpoint and route values in memory only. Do not log or export live addresses, persist raw observations, attach them to crash reports, or send them to third parties. Bound the endpoint list and reason strings. Capture times are for user interpretation; monotonic clocks determine freshness. A stopped snapshot remains historical until disposed and must not receive new samples.

## 6. Evidence and acceptance

The owning workbench, type-boundary, architecture, and security contracts define ongoing product behavior. WP3 verification and cleanup evidence must report exact commands, exit codes, test counts, measured Windows data, hosted CI status at exact HEAD, and explicit NOT RUN items in the plan and PR handoff.

Geometry verification asserts computed horizontal padding, text fit, and centered labels at the compact and desktop viewports, retaining the 1.5px center limit. The local Windows Chromium run passed, but does not substitute for Linux Chromium evidence; the post-fix Linux result is the hosted status for the exact pushed HEAD reported in the PR handoff. Native route qualification uses owned loopback peers and read-only routing APIs; those calls query only local OS routing state and send no traffic. It does not require gameplay.

The playback test `armed_preroll_pause_projects_paused_and_accepts_explicit_resume` is investigated as a suite-load issue without modifying protected playback code or weakening its assertions. Physical-input and ReceiveOnly tests are outside this qualification unless separately authorized for the exact machine, receiver, and scope under the native runbook. No hosted CI wait is required before source handoff; pending exact-HEAD checks must be reported as pending, not passed.

References: [Steam](https://store.steampowered.com/app/2325290/), [FAST](https://fast.com/), [Cloudflare](https://speed.cloudflare.com/), [Waveform](https://www.waveform.com/tools/bufferbloat), [UDP owner table](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getextendedudptable), [GetBestRoute2](https://learn.microsoft.com/en-us/windows/win32/api/netioapi/nf-netioapi-getbestroute2), [GetIpForwardTable2](https://learn.microsoft.com/en-us/windows/win32/api/netioapi/nf-netioapi-getipforwardtable2), [FreeMibTable](https://learn.microsoft.com/en-us/windows/win32/api/netioapi/nf-netioapi-freemibtable). Repository owners: desktop-workbench.md, desktop-type-boundary.md, architecture.md, SECURITY.md, playback-verification.md.
