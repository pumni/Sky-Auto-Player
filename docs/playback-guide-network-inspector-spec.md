# Playback Guide & Network Inspector — product simplification specification

Status: Leader corrective order after owner product/UI feedback, 2026-12-16. Reviewed implementation HEAD `1312e98925020aaa4b88acfad3aad98ff444fbd9`. WP3 engineering handoff received; product acceptance withheld. This document supersedes the earlier UI inventory, long Guide copy, generic diagnostic-probe workflow and their associated acceptance requirements. Historical WP1–WP3 evidence is preserved at the [reviewed revision](https://github.com/pumni/Sky-Auto-Player/blob/1312e98925020aaa4b88acfad3aad98ff444fbd9/docs/playback-guide-network-inspector-plan.md). See the current plan. No merge or release authorization.

## 1. Product intent and scope

This is a player-facing Sky connection inspector, not a Windows network administration console. Take inspiration from the clarity of game-route products (ExitLag/GearUP), not their routing/privilege architecture or unverified metrics. Primary questions: Is Sky running? What remote connections can actually be attributed to Sky? Which local connection/interface is used for the observed source? Is a meaningful measured quality indicator available? What action can the player take? Every visible value must answer a useful question; absence of evidence must not become a screen of empty cards.

Standard user only. Windows owner tables qualify observed TCP peers, not room-server identity or remote UDP peers. No game RTT/loss/jitter is currently qualified: do not label a local gateway or reference ICMP as game ping, select a room server by port/count/order, infer geography, or invent quality scores. No arbitrary target probing, automatic game endpoint probes, routing optimization, driver/service/helper, elevation, ETW/EStats restoration, payload capture, game memory access, protocol decoding, network changes, external lookup or telemetry. No game traffic emitted by passive observation. Keep physical Auto Player dispatch exclusion until independently qualified; Sky itself running/foreground is not a blocker. Owner retains reduced-scope release decision. If this scope is insufficient for player value, report that explicitly rather than inflate UI.

## 2. Playback Guide — exact compact English copy

Retain the existing titlebar BookOpen action immediately after Reload library, shared Dialog and opener allowlist. Title: **Playback Guide**.

Intro: "Music clear for you but not for others? Try these settings."

**1. PC performance**
"Meet Sky’s recommended PC requirements and keep the game at a stable 60 FPS."
Link: "Steam system requirements".

**2. Network stability**
"Use Ethernet if possible. Avoid heavy uploads or downloads while playing. Test your connection before playback."
Three compact external actions: "FAST.com — Speed", "Cloudflare — Latency & jitter", "Waveform — Bufferbloat".
One subdued line: "These tests do not measure the Sky server."

**3. Recommended playback settings**
Three compact label/value rows: "Game FPS 60", "Target FPS 60", "Timing Margin 0 ms".
One subdued line: "Best settings in my testing so far. Multiplayer synchronization is still under investigation; results may vary."

Remove hardware-spec dump, repeated qualifications, long margin explanation and duplicated paragraphs from modal; detailed timing semantics stay in owning documentation. No auto-apply and no changes to actual playback defaults (500 µs margin), hold, tempo or playback engine. Preserve exact four URLs: https://store.steampowered.com/app/2325290/ ; https://fast.com/ ; https://speed.cloudflare.com/ ; https://www.waveform.com/tools/bufferbloat . Keep other existing opener entries unchanged. Use semantic shared controls, concise transient opener error, focus restore, Escape, keyboard and offline behavior. No additional settings or new navigation.

## 3. Network Inspector — compact product contract

Keep third Inspector tab, existing connected-tab geometry and selection behavior. One visible Start/Stop inspection control with short status (Idle / Observing / Sky not detected / Stopped / Unavailable, etc., truthful to native state). No monitoring before explicit Start. Retain existing stop-on-tab/collapse/hide/exit and fail-closed lifecycle. At normal docked size the summary should be usable without scrolling; at compact size it may scroll using the shared viewport. No persistent preferences.

Default view:
- Sky status and a concise count of observed remote TCP peers (not "server count"). Show at most one or two representative rows only if useful; no arbitrary selected "current game server". A compact disclosure lists all observed remote TCP peers as short IP:port + state rows, with interface/route context associated with the actual source if known. No duplicate cards/list and no separate local TCP/UDP inventory. If multiple interfaces, represent that without guessing. No PID, incarnation, local ephemeral ports, interface indexes, raw timestamps or repeated age paragraphs. Only meaningful stale/historical/partial status. Technical metadata may remain internal only if needed for safety/correctness; do not keep unused DTO fields.
- A single short limitation line: "Game server ping, loss and jitter unavailable." A contextual accessible info disclosure/tooltip may explain that TCP peers are observed and the room/UDP peer is not identified. No repeated unavailable metric tiles, protocol lectures or security prose.
- Optional small "Local connection test" action as the ONLY secondary diagnostic, using the existing Rust ICMP path only when one eligible gateway of an attributed source/interface is unambiguously resolved. Explicit user start/stop, clearly identified local gateway target, no external IP field, no arbitrary public target, no automatic test. Do not choose a different adapter/gateway silently. If ambiguous or unsupported, concise unavailable reason, no configuration wizard. Show compact measured local RTT (ms), timeout rate and RTT spread with short labels and sufficient sample semantics; no loss/jitter conflation. No chart unless separately approved; remove current timeline and unnecessary per-sample frontend payload if no remaining consumer. Retain enough Rust history for valid rolling statistics and failure handling. No local test may target an observed game endpoint. End local test on route/identity change or retirement; no implicit restart.
- Existing Guide action if appropriate, no duplicated instructions.

Remove the generic external diagnostic workflow end-to-end, not merely collapse it: input, authorization checkbox, form state, controller actions, Rust action variants/external runtime series, generated DTOs, mock data, test-only expectations and permissions that no longer serve a surviving path. Remove local adapter inventory UI and raw local TCP/UDP rows; retain collector data only if used for process attribution, endpoint identity, routing/validation or another actual supported consumer. Retire UDP table collection if it serves only the removed local-bind display and has no surviving policy consumer; preserve necessary identity/address validation and negative security tests. Simplify route/probe caches and DTOs to what the product consumes while keeping native caps, cancellation, freshness, safe error handling and zero fabricated metrics. No new packages, parallel architecture, or leftover hidden debug panel.

## 4. Design-system and modern React gate

Both surfaces MUST reuse existing `components/ui/scroll-area.tsx` (ScrollAreaRoot, Viewport, Content, Scrollbar, Thumb) following SongDetailsView and existing dialog examples. One scrolling viewport per surface; no raw overflow-y-auto/native scrollbar as replacement, no new scrollbar CSS. Align scroll restoration and focus selectors with the actual shared viewport; remove superseded DOM query/RAF/state paths. Match project typography, compact density, spacing, theme tokens, shared Button/Select/Tooltip/Dialog/StatusBadge conventions. Reuse before creating any component, inspect existing source and `docs/ui/README.md` visual evidence workflow. No unrelated global redesign. Stable application-owned controller + useSyncExternalStore, render-derived state, no duplicate mutable owners, no unnecessary manual memoization; Rust owns stats/validation/Windows effects. Preserve strict typed IPC, generated binding checks, lease/stop acknowledgement, stale generation fencing, no post-stop work and safe playback admission. Keep any error or warning actionable and concise.

## 5. Acceptance and evidence

Source acceptance AND visual acceptance required. Existing `docs/ui/README.md` is the authority for capture provenance; use current manifest only if desktop tree matches. Use existing opt-in browser capture infrastructure and PR artifacts for focused review captures, not new permanent screenshot directories. Provide exact revision/source tree, viewport, theme, mock/native label; capture both Guide and Network in default/empty, active Sky, populated/long IPv6, local test measured/mock, error/stopped and compact states. Include 1366x768 and 640x448 plus 640x320 Guide where supported, light and representative dark; verify other palettes/forced colors via existing tests. Inspect actual screenshots before submitting, no source-only visual claim. Extend existing design-system finishing tests to new shared scroll viewports: no native scrollbar, idle hidden, wheel/keyboard/drag reveal, no nested scroll, no-overflow, theme/forced colors, focus restore and scroll retention. Preserve 1.5px connected tab label geometry and no clipping. Keep tests meaningful; replace retired feature tests, not weaken remaining invariants. Run canonical checks and exact hosted gates; no waiting before handoff. Document supported scope honestly; owner decides release. No physical/ReceiveOnly qualification without existing explicit authorization.
