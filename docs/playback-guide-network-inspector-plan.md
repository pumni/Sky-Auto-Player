# Experimental Internet Diagnostics — active leader work order

Branch `feat/playback-guide-network-inspector`, PR #725; E1 starts from Leader planning HEAD `0da858d9462e4e0b86e8f00078de687a8502ed33` and reviewed implementation base `1e55c35b99a728d1133727b7cab2e93e00debb01`. [Current specification](playback-guide-network-inspector-spec.md) overrides previous standard-only release scope. Historical WP3 evidence below is retained solely as evidence. **E1 feasibility is assigned; E2/E3 not assigned.** No product changes, merge, release, or independent architecture decisions.

## E1 — decisive data-first feasibility (one coherent package)
1. Review repository AGENTS, security, native ownership and current source, prior ETW test at d17de1e and EStats outcomes. Inventory already-owned APIs and supported test tooling; do not restore research directory or wholesale 1318-line retired harness. Prepare minimal explicitly test-gated Rust qualification using existing windows-sys, documented system network metadata provider, real-time unique owned session; if additional test-only API/features needed, narrow audit to explicit test gate and add negative product checks. Do not add external crates. No disk trace, payload, stacks, unrelated addresses, global logger takeover, stop other trace, network changes. Bounded session (<=30s), bounded buffers/events, immediately discard non-owned PID/tuples, RAII and join, timeout/error/panic cleanup, schema/version checks, drop counters. Reuse proven code from history only where justified; no duplicate production observer. Scope: owned loopback TCP/UDP v4/v6, one UDP bind communicating with two owned destinations. Verify actual event PID/port/byte order/source/destination/direction, metadata size semantics, process incarnation, lost event handling, no unowned session stops, handles/CPU/wall duration. No blanket elevation: prepare exact command and required owner authorization. One authorized elevated test-process attempt only, no CLI policy bypass. If blocked, handoff exact command for owner-run independent test; report NOT RUN, not failure. No production elevated helper or service authorized. If elevated succeeds, only after separate explicit permission observe manually launched Sky metadata in short bounded windows (foreground/background, room changes by owner, process restart, no game input automation, no raw addresses in public results). Distinguish observed endpoint from verified game server. Full actual Sky observation is an E1 evidence gate; if not authorized, report NOT RUN. Do not infer room identity from activity alone.
2. Endpoint measurement: existing ICMP Rust adapter and deterministic statistics; controlled owned peer/gateway qualification within exact current permission; no game endpoint probe or public endpoint without explicit target authorization, no scan/TCP connect to discovered servers, no proprietary game packet. Optional owned UDP echo test with known sequence/timestamps to validate true loss/RTT/variation on owned peers only; test-only, not a Sky protocol. Compare active ICMP reply/timeout/local error with owned peer ground truth; show exact metric semantics and minimum samples, route/source binding, IPv4/v6 separate. Read-only EStats already disabled; do not re-run same test or enable on Sky. If a materially useful TCP experiment exists, proposal only: owned flow, separate authorization before enabling collection, no product enable. Review official Sky/TGC sanctioned diagnostic/telemetry availability; if none documented, report unknown, no game file/memory/protocol inspection. Provide matrix of which metrics obtainable for same actual Sky endpoint, what is only proxy, what unavailable. No inferred UDP loss from event counts.
3. GeoIP: compare IPinfo Lite offline country/ASN vs GeoLite2 offline city/country/ASN. Verify actual license/attribution/redistribution/update/deletion obligations, data size and refresh process, MMDB reader dependency/security/footprint, IPv4/v6/private/reserved/missing IP behavior and confidence. Prefer country/ASN first; no secret/account acquisition or new dependency or database download/bundle without leader decision; use synthetic fixture for mapping semantics if useful. No user endpoint sent externally. Deliver one recommended source and documented cost, not competing implementations.
4. Architecture decision record: standard-user path vs optional separately launched privileged observer (test success does not establish deployability). Evaluate least-privilege process boundary, per-session consent, authenticated local IPC, non-elevated main app, signed binaries, child lifetime/orphan cleanup, resource caps, no permanent service/ACL changes. No implementation of privileged product in E1. Explain when endpoint-only ICMP proxy would satisfy or fail owner objective; propose concise truthful labels. Settings persistence/disable lifecycle and existing category/component owners identified, not implemented yet. Measure resources on owned scope; no actual playback coexistence claim, no ReceiveOnly/physical input without separately explicit scope. No new package or protected playback modifications.
5. Evidence handoff: exact revision, Windows/token state, commands, exit codes, event/provider/schema, observed metrics and counts by family, actual privilege result, sanitized Sky observation, drop/resource/cleanup evidence, licensing decision, GO/NO-GO matrix. Distinguish NOT RUN/denied/qualified and scope. Update this existing plan with findings; no raw traces/IPs/credentials. Retire failed experiments, test-only features and permissions unless leader explicitly retains supported qualifier; immutable Git history preserves previous experiments. Run relevant canonical lint/format/test/static/security checks, report exact CI status without waiting. One coherent push on same branch, no extra PR. If elevated run blocked, do not loop or expand scope; prepare owner-run command and return evidence. No automatic E2.

## E1 qualification record — 2026-12-17 local

This record supersedes the historical statements below about current E1 permissions and qualification. It reports source-reviewed and directly observed facts; it does not approve E2 or a product architecture.

### Source identity, authorization and commands

- Source began at planning HEAD `0da858d9462e4e0b86e8f00078de687a8502ed33` on the existing branch. Windows 11 Pro; the current shell token was medium-integrity and not an administrator. CLI approval policy was `never`. No elevation request, privilege change, group change, ACL change, or policy bypass was attempted.
- The owner authorized one elevated owned-peer developer test. The tool policy and medium token prevented it here. The ignored ETW test was **NOT RUN**, not failed. Do not repeat the earlier standard-user `StartTraceW` attempt: historical Win32 status 5 is already documented below. No ETW session or test datagram was created in this turn.
- The owner separately authorized one passive Sky session of at most 15 minutes, metadata only, without payload capture, probing, or gameplay automation. A standard-user read-only sample used three snapshots about two seconds apart (under ten seconds total); it did not start Sky or interact with gameplay. Exit code 0. The script kept raw tuples only in its transient PowerShell objects and emitted counts only:

```powershell
$ErrorActionPreference = 'Stop'
$started = Get-Process -Name Sky -ErrorAction SilentlyContinue | Select-Object -First 1
if ($null -eq $started) { 'SKY_OBSERVATION=NOT_RUN reason=process_not_present'; exit 0 }
$pidValue = [int]$started.Id
$startTime = $started.StartTime
$rows = @()
for ($sample = 1; $sample -le 3; $sample++) {
    $current = Get-Process -Id $pidValue -ErrorAction SilentlyContinue
    if ($null -eq $current -or $current.StartTime -ne $startTime) { $rows += [pscustomobject]@{sample=$sample; identity='changed'; tcpEstablished=0; tcpOther=0; tcpRemoteV4=0; tcpRemoteV6=0; udpBindV4=0; udpBindV6=0}; break }
    $tcp = @(Get-NetTCPConnection -OwningProcess $pidValue -ErrorAction SilentlyContinue)
    $udp = @(Get-NetUDPEndpoint -OwningProcess $pidValue -ErrorAction SilentlyContinue)
    $established = @($tcp | Where-Object State -eq 'Established')
    $remote = @($established | Where-Object { $_.RemoteAddress -notin @('0.0.0.0','::','127.0.0.1','::1') } | Select-Object RemoteAddress, RemotePort -Unique)
    $rows += [pscustomobject]@{
        sample=$sample; identity='same'; tcpEstablished=$established.Count; tcpOther=($tcp.Count - $established.Count)
        tcpRemoteV4=@($remote | Where-Object { $_.RemoteAddress -match '^\d+\.\d+\.\d+\.\d+$' }).Count
        tcpRemoteV6=@($remote | Where-Object { $_.RemoteAddress -match ':' }).Count
        udpBindV4=@($udp | Where-Object { $_.LocalAddress -match '^\d+\.\d+\.\d+\.\d+$' }).Count
        udpBindV6=@($udp | Where-Object { $_.LocalAddress -match ':' }).Count
    }
    if ($sample -lt 3) { Start-Sleep -Seconds 2 }
}
$final = Get-Process -Id $pidValue -ErrorAction SilentlyContinue
$stable = $null -ne $final -and $final.StartTime -eq $startTime -and @($rows | Where-Object identity -ne 'same').Count -eq 0
$summary = [pscustomobject]@{
    process='Sky.exe'; identityStable=$stable; sampleCount=@($rows | Where-Object identity -eq 'same').Count
    tcpEstablishedRows=($rows | Measure-Object tcpEstablished -Sum).Sum
    tcpOtherRows=($rows | Measure-Object tcpOther -Sum).Sum
    tcpRemoteV4Rows=($rows | Measure-Object tcpRemoteV4 -Sum).Sum
    tcpRemoteV6Rows=($rows | Measure-Object tcpRemoteV6 -Sum).Sum
    udpLocalBindV4Rows=($rows | Measure-Object udpBindV4 -Sum).Sum
    udpLocalBindV6Rows=($rows | Measure-Object udpBindV6 -Sum).Sum
    rawAddressesAndPorts='discarded'
}
'SKY_OBSERVATION=' + ($summary | ConvertTo-Json -Compress)
```

- Sanitized result: `identityStable=true`, three samples, nine Established IPv4 TCP rows total (three per sample), nine other TCP rows total, zero remote IPv6 rows, three IPv4 UDP local-bind rows (one per sample), zero IPv6 UDP binds. Raw addresses and ports were discarded. This is a short snapshot, not endpoint-change or room-identity evidence. It confirms standard-user process attribution of live TCP remote tuples on this host. `Get-NetUDPEndpoint` exposes local binds only; it supplied no remote UDP tuple.
- Compile-only command `cargo test --locked -p sky_native_adapters --test etw_qualification --no-run` — final run passed, exit 0. Earlier compile iterations returned exit 1 for missing test-only `Win32_System_Time`, duplicate `Default`, `GUID` comparison/field-name issues, and the width of the classic-header flag; those were corrected. The command never runs the ignored test. `cargo fmt --all` completed; final format/static/test/security results are recorded after the checks below.

### ETW qualification prepared, but not executed

`crates/sky_native_adapters/tests/etw_qualification.rs` is one ignored Windows integration test, gated both by `--ignored` and the exact environment value `SKY_ALLOW_SYSTEM_ETW_QUALIFICATION=I_AUTHORIZE_BOUNDED_TEST_TRACE`. It uses existing `windows-sys` only as a Windows dev-dependency with ETW/time features; no production adapter, desktop binary, manifest, capability, service, driver, or privilege code was added. The security audit allowlist names this exact test file and exact Win32 symbols; its negative test rejects ETW calls from product adapters and `sky_player`, and rejects provider registration/write APIs even in the fixture.

The test creates a uniquely named real-time `EVENT_TRACE_SYSTEM_LOGGER_MODE` session, enables `SYSTEM_IO_KW_NETWORK` through `SystemIoProviderGuid`, creates no ETL, and caps the session at 15 seconds, 20,000 callbacks, 16-KB buffers with a 2–4 buffer request. The callback matches the classic UDP event-class/decode GUID `UdpIpGuid` and classic-header flag; the enablement GUID and event-class GUID differ. It accepts only UDP send/receive event IDs 10/11 and 26/27; it reads the documented event `PID` first and discards other PIDs before querying `saddr`, `daddr`, `sport`, `dport`, and `size`. It exercises only loopback peers owned by the test process: one IPv4 sender to two bound IPv4 receivers, and one IPv6 sender to one bound IPv6 receiver; each tuple exchanges one known 8-byte datagram and reply. It never reads or stores packet payloads. It reports event version, tuple direction/attribution, `size` versus known application payload, ETW loss counters, process incarnation, wall time, process CPU, handle counts, and stop/close/join statuses. RAII cleanup stops only the session created by this test. The result is still **NOT RUN**; event counts, observed schema version, size relationship, losses, CPU, handle delta and cleanup statuses are all unknown.

Voluntary owner-run command, from a PowerShell window the owner has already opened elevated. It refuses to run unless that shell is already elevated and does not request elevation:

```powershell
if (-not ([Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator))) { throw 'Open an elevated PowerShell voluntarily; this command does not request elevation.' }
$env:SKY_ALLOW_SYSTEM_ETW_QUALIFICATION = 'I_AUTHORIZE_BOUNDED_TEST_TRACE'
cargo test --locked -p sky_native_adapters --test etw_qualification -- --ignored --exact test_only_system_io_udp_metadata_qualification --nocapture
$etwExit = $LASTEXITCODE
Remove-Item Env:SKY_ALLOW_SYSTEM_ETW_QUALIFICATION
if ($etwExit -ne 0) { exit $etwExit }
```

Microsoft documents system providers as requiring `EVENT_TRACE_SYSTEM_LOGGER_MODE`; `StartTraceW` documents controller privilege limits and additional system-logger restrictions. Non-administrator profiling would require `SeSystemProfilePrivilege` plus `EventAccessControl` grants on the session and provider GUIDs. No such changes are appropriate here. This test command is bounded and ready for separate owner execution, but success would qualify only owned loopback metadata; it would not establish product deployability or actual Sky UDP attribution.

### Attribution, metrics and feasibility matrix

Microsoft's System IO network provider documents UDP PID, packet size, source/destination addresses and ports. `SystemIoProviderGuid` enables that network keyword, while the classic UDP event record uses the `UdpIpGuid` decode/event-class GUID. IPv4 UDP send/receive IDs are 10/11; IPv6 IDs are 26/27 and add sequence/connection identifiers. The event payload's PID is the relevant process field; ETW warns the event-header PID/thread may not be the originating process for some network events. `GetExtendedUdpTable` returns endpoint/bind tables, not per-datagram remote tuples. Therefore the standard-user result above establishes TCP only; ETW is the documented candidate for UDP event attribution, but it is not qualified on this host and no actual Sky UDP peer was recorded.

| Data | Feasibility evidence | Status and limit |
| --- | --- | --- |
| Attributed remote TCP peers | Existing `GetExtendedTcpTable` path and the three standard-user `Sky.exe` snapshots attributed remote IPv4 TCP rows. | **GO** for standard-user TCP peer observation. A peer is not a verified room/game server. |
| Attributed remote UDP peers | Standard UDP owner tables expose the local bind only. System IO ETW documents per-event PID and remote tuple fields; the owned test compiles but was not run. | **NO-GO pending owner-run qualification**; actual Sky UDP remains NOT RUN. Even a successful event association does not identify room/server semantics. |
| Endpoint location/network owner | Offline IP database can map public IPs to estimated country/continent and ASN organization. No database or endpoint was downloaded/looked up. | **Conditional** on license/update approval. Show “estimated country” and “AS network owner”; never equate ASN with the host ISP or IP location with physical server/room location. |
| Current RTT, average and P95 | Current product code measures only the local gateway. It stores up to 900 samples per target for a 60-second window and probes at a two-second cadence with at most a 1,000-ms timeout. It calculates P50/P95 after five replies, but no arithmetic average. | **NO-GO for game RTT**. A user-authorized ICMP echo to a selected peer would be ICMP RTT, not game UDP RTT. |
| Loss | Existing gateway-only timeout rate is `timeouts / (replies + timeouts)` after at least five eligible attempts. Unreachable, error and cancellation are separate. | **NO-GO for game UDP loss**. ICMP timeout is nonresponse under that ICMP probe and can reflect filtering/rate limiting. ETW callback/buffer losses are observer losses, not network loss. |
| Latency variation | Current gateway statistic `P95 − P50` describes spread in the RTT distribution, not sequence variation. | A future same-target ICMP series can label `RTT variation` as the mean absolute difference between successive successful RTTs, only when the attempts are adjacent; do not bridge a timeout, identity change or source/route change. This is not one-way delay variation or game jitter. |
| Endpoint changes/history | Standard owner-table polling yields snapshots; ETW could timestamp observed UDP events. The three-snapshot observation did not retain identities for change analysis. | Feasible as bounded, timestamped peer history after source qualification; no connection volume/port/ASN/region inference of room identity. Reset statistics on peer, process incarnation, route or source changes. |
| True game transport RTT/loss/variation | No supported Sky telemetry or authorized echo protocol was established. ETW contains metadata and timestamps, not payload or application request/response meaning. | **NO-GO** without sanctioned application telemetry or an explicitly authorized measurement protocol. No metric may be inferred from gateway RTT, TCP retransmissions, packet size, event counts, or event loss. |

Metric semantics for any future narrow ICMP display: latest successful RTT with age; arithmetic mean and interpolated P95 over the same 60-second successful-sample window with at least five replies; show sample count; report ICMP timeout numerator and eligible reply-plus-timeout denominator after five eligible attempts; count unreachable/errors/cancel separately. Define RTT variation as mean absolute adjacent-success RTT difference and reset it across any failed/missing attempt or identity change. RFC 2681 defines round-trip delay, RFC 6673 round-trip loss, and RFC 5481 cautions that round-trip variation combines both directions and cannot stand in for one-way delay variation. These definitions do not make ICMP a game-transport measurement.

### Offline IP data, Rust integration and privacy

- **IPinfo Lite — preferred candidate for country/ASN-only scope if Leader accepts the license.** The database page observed on 2026-12-17 reported a 2026-12-14 snapshot, 3,516,312 lines and a 22.1-MB MMDB. Fields include network, ASN, AS name/domain, country and continent; it has no city field. IPinfo states daily refresh and publishes downloads under CC BY-SA 4.0 with attribution. A local MMDB lookup need not disclose the peer IP; downloads require a token and contact IPinfo/CDN, so update delivery would need a separately approved privacy/update design. Share-alike and redistribution obligations still need review. No account, token or database was obtained.
- **GeoLite2 — smaller country/ASN files and optional city, with stricter refresh/distribution operations.** MaxMind's 2026-10-07 MMDB sizes are Country 3 MB, ASN 8.5 MB, City 50 MB (about 11.5 MB country+ASN or 58.5 MB city+ASN). GeoLite Country/City updates are Tuesday and Friday; ASN updates weekdays. Download requires an account/license key. The EULA requires attribution, prompt update, and destruction of old databases within 30 days; it incorporates CC BY-SA terms and imposes duties when sharing data. MaxMind support permits app display with attribution, while redistribution/bundling should receive license review (and a commercial redistribution route exists). GeoLite does not guarantee precision; city is an estimate and must not identify a household or street. No account/key/database was obtained.
- **Rust:** MaxMind lists `maxminddb` and `geoip2` under unofficial Rust client APIs and explicitly says these APIs are unsupported by MaxMind. `maxminddb` reads MMDB, including GeoLite2; IPinfo's MMDB needs schema-specific decoding. No reader dependency was added. No database was downloaded; format compatibility, IPv4/IPv6 lookup, private/reserved/unmapped behavior, malformed-file limits, startup/memory footprint, and synthetic fixture mapping remain to be verified only after approval.
- **Privacy:** no Sky IP was printed, stored, sent to an IP lookup API, or used for external probing. Future lookup should be offline, skip private/reserved addresses, and expose only the selected endpoint's estimate with its source/update date. Vendor database refresh is distinct from address lookup and would disclose the client's download request to that vendor.

### Architecture and recommendation for Leader

The current standard-user architecture can continue to use the existing native owner-table path for TCP, with the existing App-owned React controller and shared Guide/design system preserved. Standard UDP binds do not provide remote UDP attribution. ETW test success would not justify elevating the main Tauri process. If Leader later approves a privileged product path, evaluate a user-started, per-session, signed and narrowly scoped observer process; keep the main app unelevated; use authenticated local IPC with strict process/pipe ACLs; bound duration, buffers and message schema; stop only sessions it created; and guarantee cancellation/orphan cleanup. No service, driver, autostart, account membership, privilege grant, ACL mutation, IPC, or production ETW was implemented.

**E1 recommendation: NO-GO for E2 as currently scoped.** TCP peer attribution is demonstrated, but actual remote UDP attribution has not been qualified, and no defensible game-transport RTT/loss/variation source is available. A narrower endpoint view could be reconsidered by Leader using standard-user TCP observations, estimated offline country/ASN, and—only if explicitly accepted and authorized—ICMP measurements clearly labeled as ICMP to a selected peer. The bounded ETW owner test is the next evidence step for UDP metadata; it cannot change the game-metric limitation. Leader retains all material GO/NO-GO, privilege, dependency and license decisions.

### E1 cleanup inventory

- Added only the ignored test target, its Windows dev-only `windows-sys` feature selection, and a symbol-specific static security allowlist plus negative product-boundary assertions. No lockfile, React, product source, app capability, Guide, EStats, payload reader, research directory, historical ETW harness, external dependency, GeoIP database, helper, service or driver was added or restored.
- Existing `GetExtendedUdpTable` production code and local-bind DTOs remain retired. The new qualifier is intentionally retained only to provide the exact separately authorized owner-run test; Leader decides whether it remains after evidence review. No attempted/failed native ETW run left a session or peer/socket artifact.

### Local verification results

- `cargo fmt --all -- --check` — exit 0.
- `git diff --check` — exit 0.
- `cargo xtask check static --skip-supply-chain` — final-source exit 0; all applicable static leaves passed, including documentation integrity, architecture and security. Coverage is partial only because this invocation explicitly skipped the supply-chain leaf. Security reported zero new baseline-covered findings; architecture retained 22 existing documented unsafe-boundary warnings.
- `cargo xtask audit supply-chain` — final-source exit 0. Cargo-audit passed with 11 allowed existing transitive warnings; cargo-vet passed with 2 partially audited and 534 exempted crates.
- `cargo test --locked -p sky_native_adapters` — exit 0; 48 passed, 2 ignored across 5 suites. The ignored ETW and gateway qualifications did not execute.
- `cargo clippy --locked -p sky_native_adapters --all-targets -- -D warnings` — exit 0, no issues.
- `cargo test --locked -p sky_native_adapters --test etw_qualification --no-run` — exit 0; Windows test target compiled only.
- Desktop/React checks and full `cargo xtask check all` were not run because no product/UI code changed. Hosted CI was not awaited; this handoff is local evidence at the package SHA recorded in the PR comment.

Official references: [StartTraceW privileges and system logger](https://learn.microsoft.com/windows/win32/api/evntrace/nf-evntrace-starttracew), [SystemTraceProvider session and EventAccessControl](https://learn.microsoft.com/windows/win32/etw/configuring-and-starting-a-systemtraceprovider-session), [System Providers](https://learn.microsoft.com/windows/win32/etw/system-providers), [classic event-class GUIDs](https://learn.microsoft.com/windows/win32/etw/publishing-your-event-schema-for-a-classic-provider), [IPv4 UDP ETW schema](https://learn.microsoft.com/windows/win32/etw/udpip-v1-typegroup1), [IPv6 UDP ETW schema](https://learn.microsoft.com/windows/win32/etw/udpip-typegroup2), [GetExtendedUdpTable](https://learn.microsoft.com/windows/win32/api/iphlpapi/nf-iphlpapi-getextendedudptable), [ETW loss fields](https://learn.microsoft.com/windows/win32/api/evntrace/ns-evntrace-event_trace_properties), [IPinfo Lite database metadata/license](https://ipinfo.io/developers/ipinfo-lite-database), [IPinfo Lite product/update claims](https://ipinfo.io/lite), [GeoLite EULA](https://www.maxmind.com/en/geolite/eula), [GeoLite update schedule](https://support.maxmind.com/knowledge-base/articles/download-and-update-maxmind-databases), [GeoLite 2026 database sizes](https://dev.maxmind.com/geoip/release-notes/2026-10-07-significantly-smaller-file-sizes-for-geolite-databases/), [MaxMind Rust client status](https://dev.maxmind.com/geoip/docs/databases/), [RFC 2681](https://www.rfc-editor.org/rfc/rfc2681), [RFC 6673](https://www.rfc-editor.org/rfc/rfc6673), [RFC 5481](https://www.rfc-editor.org/rfc/rfc5481).

## E2 — conditional production Experimental implementation (not dispatched)
Leader chooses GO only if actual peer attribution and meaningful same-peer latency/quality source are defensible, or owner explicitly accepts narrower measured scope. Approve exact privilege and data-license/dependency decisions first. Implement persisted default-off Experimental Settings, native OFF admission and retirement, one qualified observer, typed metrics/geo and compact UI; reuse existing controller/shared design system. Retire redundant standard dashboard/gateway runtime if no surviving purpose, not hide it. Test migration, direct IPC OFF, disable during pending start/probe, no worker/elevation while OFF, peer changes, native metric provenance, permissions, stale/drop states, screenshots. No route optimization or invented metrics. 
## E3 — integrated qualification and acceptance (not dispatched)
Actual supported Windows path, bounded resources and authorized performance comparison, exact-HEAD CI and visual evidence, docs/retirement audit. Owner accepts measured scope and any optional permission requirement; no auto merge/release.

---

## Historical WP3 evidence (superseded product scope; preserved for provenance)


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
