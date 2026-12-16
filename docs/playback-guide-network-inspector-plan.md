# Playback Guide & Network Inspector — product correction and historical WP3 closeout record

Branch: `feat/playback-guide-network-inspector`. PR: [#725](https://github.com/pumni/Sky-Auto-Player/pull/725). WP3 was dispatched after review of source HEAD `d17de1efc5549a065c57ce789e858153120f91ed` and Leader's [final architecture decision](https://github.com/pumni/Sky-Auto-Player/pull/725#issuecomment-7763581089). WP2 feasibility is accepted. Production ETW is NO-GO. This file is a temporary handoff record; current product behavior belongs in `desktop-workbench.md`, `desktop-type-boundary.md`, `architecture.md` and `SECURITY.md`. Do not archive this order in HISTORY until Leader acceptance.

## Active assignment — WP3 product and design-system correction

Owner rejected information overload and inconsistent scrollbar reuse. Leader withholds product acceptance at `1312e98925020aaa4b88acfad3aad98ff444fbd9`. The [updated specification](playback-guide-network-inspector-spec.md) is the sole current scope for the corrective package; historical sections below describe earlier evidence, not active requirements. Deliver both surfaces and retire generic external diagnostic workflow and unused local inventory end-to-end, including native/DTO/IPC/controller/mocks/tests/docs. Preserve standard-only game attribution, bounded route lookup and optional uniquely attributed local gateway test; do not invent game ping or room identity. Inspect existing UI components and use shared ScrollArea in both surfaces. Keep native lifecycle and security gates. Capture actual mock-browser visual evidence through repository conventions and label provenance; no source-only visual acceptance. Report before/after removed features, data paths and code ownership, meaningful visual and functional regressions, native evidence or NOT RUN, exact SHA and CI. No new dependency or privileges, no ETW/EStats, no protected playback modifications, no release/merge. Address current CI failures with evidence, escalate any required dependency/security-policy change to Leader rather than waive it. One coherent package on existing branch; no wait for CI before handoff.

## Historical WP3 candidate scope (superseded by product correction below)

The supported standard-user Inspector observes Sky-owned TCP peers and UDP local binds from Windows owner tables, current adapter state, and read-only OS route context. A route query predicts the current route for the TCP row's actual local source and remote destination; it does not prove the route used by an existing flow. Separately authorized local/reference ICMP diagnostics describe only their selected targets. The product does not provide remote UDP peers, per-peer activity, room-server identity, game RTT/loss/jitter, protocol decoding, or a Sky server role. It does not request elevation, install a service/driver, read game memory, or probe observed game endpoints.

The Inspector remains excluded during Auto Player physical dispatch. This assignment did not authorize or perform ReceiveOnly or physical-input qualification. Do not claim monitoring/playback coexistence or broaden supported scope from these results.

## WP2 feasibility evidence retained

On the reviewed Windows 11 host, a standard-user `StartTraceW` feasibility attempt returned Win32 access denied (5) before starting a session or provider. No peer traffic was exchanged for that attempt and no trace file was created. The separately considered elevated retry was **NOT RUN** because the execution environment denied the `RunAs` request; no policy or privilege was changed. The standard-user result applies only to that host and attempt. It is not a general Windows permission claim or a production qualification.

The former ignored ETW qualification module, its test-only feature dependencies, experimental permission token, and source allowlist have been removed. No command or procedure for repeating the experiment is retained. The deleted source remains available in immutable Git history at [reviewed source in `d17de1e`](https://github.com/pumni/Sky-Auto-Player/blob/d17de1efc5549a065c57ce789e858153120f91ed/crates/sky_native_adapters/src/network/windows/etw_qualification.rs). The Leader decision records that production ETW is NO-GO and WP2 feasibility is accepted.

Historical TCP Path EStats feasibility found collection disabled for the owned IPv4 and IPv6 flows; RTT and retransmission values were unavailable. No Set/enable call was made. EStats code, feature references, and exceptions are retired. No ETW or EStats experiments were repeated for WP3.

## Integrated corrections

### Connected-tab geometry

Hosted Linux Chromium run #2421 measured a 640×448 Inspector tab list with 246px available width. The connected-tabs variant applied `group-data-[variant=connected]/tabs-list:px-3.5` at higher specificity than the Inspector's local `px-1.5`, leaving 15px padding including border. The Runtime tab had a 61.5625px label in a 78.65625px tab with 48.65625px content width, clipping the label; measured center offsets were 6.45px for Runtime and 6.63px for Network. Desktop offsets remained within 1.3px.

The correction scopes a 6px horizontal-padding override to the three Inspector tabs and leaves shared tab consumers and the existing 1.5px alignment limit unchanged. The browser check asserts computed padding, rendered text fit, and text centering. In local Windows Chromium, the canonical six-worker E2E run passed all 186 tests. At both 1366×768 and 640×448, all three labels fit in empty, selected, cleared, Runtime, and Network states; measured center offsets were 0px. At 640×448 the tab list was 246px wide and computed horizontal padding was 6px. This does not substitute for Linux Chromium evidence: the earlier hosted run #2421 failed on the reviewed pre-fix source, and the post-fix Linux run is not available locally. Its exact-HEAD hosted status is recorded in the PR handoff.

### Route API, cache, and freshness

`GetBestRoute2` receives the active adapter's validated LUID and family-specific interface index plus the observed TCP local source and remote destination. Results are accepted only when Windows returns that same interface and source. If no matching active local source adapter exists, route context is unavailable; the implementation does not guess. Default route summaries use the read-only `GetIpForwardTable2(AF_UNSPEC)` table, process at most 4096 entries, and release the API allocation with `FreeMibTable`.

The service owns one bounded endpoint-route cache, keyed by the existing TCP tuple/process identity and current adapter/route-set identity. It retains at most the 128 displayed endpoint rows. An entry is reusable as fresh for five seconds; an expired value remains only as a stale presentation value with its original capture time until refreshed or its identity is removed. The service performs at most 32 distinct source/destination lookups per endpoint cycle with a rotating start index. Cancellation, session expiry, or a missed heartbeat stops the batch before another native query and prevents publishing a partial batch. Adapter/default-route identity changes invalidate displayed route context and clear cached observations. DTOs carry the original route capture time and age; expired results project as stale rather than receiving a refreshed timestamp.

### Presentation and historical snapshots

The App-owned controller remains the single monitoring owner and the React view continues to subscribe through `useSyncExternalStore`. The primary view shows a short TCP peer list and puts only the remainder behind an accessible disclosure; the same peers are not repeated as local-detail cards. Unsupported game-network metrics are stated as unavailable, distinct from a measured zero. A stopped snapshot remains frozen historical state, including route capture time and age, until disposed; it cannot be presented as live data.

## WP3 verification record

Commands and measurements below are from the local WP3 source before handoff. Hosted CI is queried for the pushed exact HEAD and its current state is included in the PR handoff; pending checks are not waited on or counted as passes.

| Area | Command/evidence | Outcome |
| --- | --- | --- |
| Formatting and generated IPC | `cargo fmt --all`; `cargo xtask bindings generate`; `cargo xtask bindings check`; `git diff --check` | Each exited 0. Binding drift passed for no-default, default, and all-features; each selector suite ran 108 tests. Inventory: 109 DTO files and 112 total generated files. |
| Canonical local gates | `cargo xtask check all`; `cargo xtask check static` | `cargo xtask check all` exited 0. Static, Rust, and desktop groups completed with full local coverage. An initial run exposed two strict Clippy findings in the route cache; both were fixed before the passing run. The final `cargo xtask check static` after documentation edits also exited 0. Rust workspace phase included 390 passed/4 ignored `xtask` unit tests and 2 passed Windows credential CLI tests. Desktop no-default suite: 279 passed/4 ignored; default suite: 271 passed/4 ignored. Static checks reported 22 architecture-boundary warnings and 11 allowed dependency advisory warnings; the group passed. |
| Native Windows adapter | `cargo test --locked -p sky_native_adapters --lib` | Exit 0; 44 passed, 2 ignored. |
| Owned loopback route path | `cargo test --locked -p sky_native_adapters --lib production_owner_tables_attribute_owned_loopback_peers -- --nocapture` | Exit 0; 1 passed, 45 filtered. The test observes owned IPv4/IPv6 loopback peers and exercises the production route path; it sends no game-server traffic. |
| Rust cache, cancellation, freshness | `cargo test --locked --manifest-path apps/desktop/src-tauri/Cargo.toml -p sky_desktop_shell --lib --features tauri-test native_runtime::network::tests -- --test-threads=1` | Exit 0; 21 passed, 362 filtered. A first ad hoc invocation without the required `tauri-test` feature exited 1 during unrelated playback test-helper compilation (6 errors, 2 warnings); the corrected feature-qualified run passed. |
| Frontend checks | `bun run check` from `apps/desktop` (also run by `cargo xtask check all`) | Exit 0; tooling 18/18, Vitest 617/617 across 55 files, production Vite build succeeded. The build emitted the existing >500 kB main-chunk warning. |
| Browser E2E | `bun run test:e2e` (canonical six-worker run); `bun run test:e2e -- --workers=2` | Both exited 0; 186/186 each. Geometry passed at 1366×768 and 640×448 across five Inspector states; the 640×448 tab list measured 246px, horizontal padding 6px, all labels fit, and offsets were 0px. |
| Playback suite-load investigation | `cargo test --locked --manifest-path apps/desktop/src-tauri/Cargo.toml -p sky_desktop_shell --lib --all-features armed_preroll_pause_projects_paused_and_accepts_explicit_resume -- --test-threads=1`; `cargo xtask check all` | Isolated command exited 0; 1 passed, 383 filtered. The target also passed in both desktop feature suites: 279 passed/4 ignored (no-default) and 271 passed/4 ignored (default). The earlier intermittent failure did not reproduce. No playback source or assertion changed; no cause is inferred. |
| Hosted CI / Linux Chromium | Exact-HEAD PR status, queried at handoff | The previously failing Linux run #2421 covered the pre-fix reviewed HEAD. Post-fix Linux Chromium was not run locally; report the exact pushed-HEAD hosted state in the PR handoff. |

### Observer resource measurements

A temporary ignored Rust harness exercised the production `SystemNetworkBackend` collector in three paired local idle/active phases, then was removed. The temporary test invocation and console capture were not retained; no reusable measurement harness remains. The harness performed eight one-second snapshots in each eight-second active phase, then stopped and joined the worker. Two trials observed five seconds after stop; the third waited 12 seconds for heartbeat expiry, then observed five seconds after expiry. The 12-second interval exceeds the documented 10-second heartbeat timeout. The route policy bounded each endpoint cycle to 32 distinct lookups across at most 128 displayed rows. Across the three active repetitions, the observer projected 42 TCP row samples, 0 UDP bind samples, and 36 route-context rows; live addresses were not retained.

PowerShell sampled the test process and host CPU at one-second resolution. Memory values are MiB. These are individual short host samples, not a benchmark or a frame-time measurement.

| Phase | Duration | Machine CPU average / p95 | Private bytes median / max | Working set median / max | Max threads / handles |
| --- | ---: | ---: | ---: | ---: | ---: |
| Trial 1 idle | 7 s | 0.018% / 0.126% | 1.72 / 1.72 | 9.53 / 9.53 | 5 / 147 |
| Trial 1 active | 8 s | 0% / 0% | 1.91 / 1.93 | 13.39 / 13.41 | 6 / 176 |
| Trial 1 after stop | 5 s | 0% / 0% | 1.87 / 1.87 | 13.53 / 13.53 | 5 / 171 |
| Trial 2 idle | 8 s | 0.016% / 0.128% | 1.87 / 1.87 | 13.54 / 13.54 | 5 / 171 |
| Trial 2 active | 8 s | 0.016% / 0.129% | 1.94 / 1.95 | 13.57 / 13.58 | 6 / 176 |
| Trial 2 after stop | 5 s | 0% / 0% | 1.95 / 1.95 | 13.59 / 13.59 | 7 / 173 |
| Trial 3 idle | 8 s | 0% / 0% | 1.95 / 1.95 | 13.59 / 13.59 | 7 / 173 |
| Trial 3 active | 8 s | 0% / 0% | 2.00 / 2.00 | 13.62 / 13.62 | 8 / 178 |
| Trial 3 waiting for expiry | 12 s | 0.032% / 0.128% | 1.91 / 2.00 | 13.58 / 13.62 | 8 / 178 |
| Trial 3 after expiry | 5 s | 0% / 0% | 1.85 / 1.85 | 13.57 / 13.57 | 4 / 175 |

Stop and heartbeat expiry both joined the worker and cleared the active session. The short post-stop CPU windows sampled 0% at one-second resolution; remaining process memory is expected because the test process stayed alive. CPU readings below 0.13% of the whole machine are near sampling resolution and host noise, so these measurements do not establish a meaningful CPU delta or a performance guarantee. No physical input, ReceiveOnly qualification, ICMP probe, external endpoint probe, game-server traffic, or Auto Player dispatch was used.

## Cleanup inventory

Removed from the product source: `crates/sky_native_adapters/src/network/windows/etw_qualification.rs`; its test-only `windows-sys` ETW/time features; its test-only permission token and security allowlist. Preserve the deleted implementation only through immutable Git history. No research directory is restored. Retain the positive narrow allowlist and negative tests for route-table reads and forbidden ETW/EStats/mutation APIs. The temporary ignored resource-test scaffolding and its stdout/stderr captures were deleted after measurement; the 22-file WP3 diff contains no measurement harness. No endpoint values were saved. The PR handoff records exact-HEAD CI status and the remaining Linux Chromium limitation.
