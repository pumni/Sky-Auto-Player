# Native Input Lifecycle Reliability — WP2 & WP3 Research Readiness (Nonphysical)

**Status:** TEMPORARY PROGRAM ARTIFACT (archive/remove in WP5) · **Native Physical Execution:** `NOT RUN`  
**Branch:** `refactor/native-input-lifecycle-reliability` · **PR:** #709 (draft) · **Issue:** #708  
**Pre-WP1 Baseline SHA:** `84f58605f4ac5fe036f51e57951f26ef571ed282`  
**Binding Contracts:** [native-input-lifecycle-spec.md](native-input-lifecycle-spec.md), [native-input-lifecycle-implementation-plan.md](native-input-lifecycle-implementation-plan.md), [playback-engine.md](playback-engine.md), [playback-verification.md](playback-verification.md)

> [!IMPORTANT]
> This document prepares nonphysical PlanOnly protocols, capability inventories, approval checklists, and no-send measurements for WP2 and WP3. It is **not** permission to execute physical `SendInput`, launch a physical acceptance receiver/harness, pass `-OwnerApprovedReceiveOnlyRun`, run against Sky, or change production release/timing policy. Separate exact Owner authorization and a new Leader execution order are required before any physical run.

---

## 1. Host Environment & Provenance Snapshot

Captured read-only on the local Windows implementation host (no physical input):

| Field | Observed Value |
|---|---|
| OS | Microsoft Windows 11 Pro `10.0.26300` Build `26300` |
| CPU | AMD Ryzen 5 5600 6-Core Processor (`6C / 12T`) |
| Power Scheme | `381b4222-f694-41f0-9685-ff5bb260df2e` (Balanced) |
| QPC Frequency | `10,000,000` Hz (`100 ns/tick`) |
| Rust / Cargo | `rustc 1.99.1 (58cf8f9c3 2026-10-13)` / `cargo 1.99.1 (5f94df478 2026-08-27)` |
| `Cargo.lock` SHA-256 | `353efa596b45926e2642ce5359a7bb79bbae231d6463ee1f8ec6bdac48ec0ead` (identical at `84f58605` and HEAD) |
| Preloaded HKLs (`HKCU\Keyboard Layout\Preload`) | `00000409` (ENG-US), `0000042a` (Vietnamese); active receiver-thread HKL and IME composition state are `UNKNOWN` until captured via `GetKeyboardLayout(tid)` before any authorized native run |
| ETW / WPT Tools | `wpr.exe` present at `C:\WINDOWS\system32\wpr.exe`; `wpa.exe` and `xperf.exe` not on PATH (Windows Performance Toolkit / ADK required for GUI WPA analysis) |

---

## 2. WP2 — Focus-Loss Release Study Readiness (SPEC §5)

### 2.1 Actual Receiver, Runner, and Approval-Boundary Inventory

| Component | Path | Current Capability | Security / Approval Boundary |
|---|---|---|---|
| WinForms ReceiveOnly sink | `scripts/native_acceptance_sink.ps1` | Single-window `ReceiveOnly` or `InertFocusProbe`; WndProc `WM_KEYDOWN`/`WM_KEYUP`/`WM_SYSKEYDOWN`/`WM_SYSKEYUP` logging (`SchedulerQueuedV3Compat3`, schema v3), `ReadyFile`, `EventLog`, `ObserverSummaryFile`, `ManualFocusOnly`. | Project-owned non-game window only; `game_target = false`; `input_policy = receives_only`. |
| Minimal Rust receiver | `crates/sky_dispatch_win32/examples/lean_receive_only.rs` | Single-window `lean-receive-only-v1` diagnostic timing receiver (`--features test-support --example lean-receive-only`); QPC receipt logging + binary SHA-256 provenance. | Test-support example only; excluded from `dist` production binaries. |
| Native acceptance runner | `crates/sky_player/src/bin/rt_native_acceptance.rs` | Drives `NativeDispatchSession` against one bound `ReceiveOnly` HWND/PID (or minimal receiver for `ChordWidthPilotV1`); rejects game targets; enforces `OwnerApprovedReceiveOnlyRun` via PowerShell orchestrator. | Built only with `--features real-input-acceptance`; `candidate-b-up-diagnostic` retired and hard-rejected. |
| Case orchestrator | `scripts/run_native_acceptance_case.ps1` | Manages single `ReceiveOnly` sink + optional `InertFocusProbe`, manifest hash checks, `-PreflightOnly`, and `-OwnerApprovedReceiveOnlyRun` contradiction guards. | Rejects `-PreflightOnly` + `-OwnerApprovedReceiveOnlyRun`; rejects game targets. |

### 2.2 Capability Gap and Deferred Policy Comparison

The existing sink can log native key messages in either role, but the inert legacy focus probe has UTC-only observations rather than same-QPC key/focus attribution and per-key state. The live runner therefore lacks synchronized two-receiver attribution for the SPEC §5 comparison.

Policy comparison is `DEFERRED / NOT RUN`. Production retains its existing deferred-release behavior. Immediate background Up, timeout-based Stop, and Policy B are deferred; no alternate input policy, sender, CLI flag, or physical collision experiment is part of this release. The deferred policy can leave `needs_up` pending while focus is absent; current evidence does not establish a bounded age for that obligation. Revisit only for a concrete user-facing requirement and a separate Leader decision.

### 2.3 Deferred PlanOnly Protocol Inventory

- **Policy comparison:** `DEFERRED / NOT RUN`. Production retains deferred release on resumable focus pause and the existing bounded terminal cleanup. No immediate background Up or Policy B implementation is authorized.
- **Future study sizing (planning only):** Widths `1` and `5` (width `15` only if needed to stress residual behavior); exploratory **5 paired trials** per feasible scenario/width, **AB/BA alternating** order; preserve every row including aborted/inconclusive trials; **no policy promotion from a single host**. This sizing is not execution authorization.
- **Matched trial matrix:**

| ID | Scenario | Widths | Focus Stimulus | Primary Observations |
|---|---|---:|---|---|
| WP2-S1 | Lose focus with zero owned keys | 1, 5 | Focus A -> B | Confirm 0 safety Ups in both A and B |
| WP2-S2 | Lose focus during held chord; short return (~200 ms) | 1, 5 | A -> B (200 ms) -> A | Routing to A vs B, `needs_up`/`needs_probe` age, cleanup on return without Resume |
| WP2-S3 | Lose focus during held chord; 1 s / 10 s absence | 1, 5 | A -> B (1 s / 10 s) -> A | Held-state duration, autorepeat in A/B, unmatched/duplicate Up in B |
| WP2-S4 | Remain unfocused until Stop | 1, 5 | A -> B -> Stop | Background 1-Up limit, residual quarantine, successor blocking |
| WP2-S5 | Rapid A-B-A-B focus transition | 1, 5 | A -> B -> A -> B | No musical Down after rejection; observed vs actual routing |
| WP2-S6 | Focus change at Up / probe boundary | 1, 5 | A -> B during Up/probe | Transport evidence vs receiver evidence; no false clean claim |
| WP2-S7 | Target A closes or identity changes | 1, 5 | Close A | Fail-closed authority; zero replacement target |
| WP2-S8 | Supervised physical-key collision in B | 1 | Operator holds same key in B | Unintended release / interference in B (supervised only; never unattended) |

- **Evidence schema (per trial row):**
  - Separate `needs_up_age_us` and `needs_probe_age_us`; QPC timestamps for focus-loss observation, pause latch, worker handling, each safety Up start/return, Receiver A & B WndProc `WM_KEYDOWN`/`WM_KEYUP` + `WM_SETFOCUS`/`WM_KILLFOCUS`, re-focus, and cleanup completion.
  - Independent bounded `GetAsyncKeyState` observations labeled explicitly as asynchronous Windows state (never physical ownership or game acknowledgment).
  - Counts: unmatched/duplicate Up in A and B, unintended Down, autorepeat events, unobserved events, physical-user interference, unresolved journal mask, and disposition (`PASS`/`ABORTED`/`INCONCLUSIVE`).
- **Immediate stop conditions:** Any unintended Down, unexpected destination/physical conflict outside scripted WP2-S8, incomplete target identity, or loss of operator abort control. Characterize Up routing honestly rather than claiming `SendInput` can isolate destination HWNDs.

### 2.4 Future Owner-Authorization Checklist (WP2)

Before any physical WP2 run, the Owner must explicitly authorize in writing:
1. Exact Windows host identity (hostname/OS build) and isolated interactive desktop session (no concurrent user activity except supervised WP2-S8).
2. Exact project-owned Receiver A and Receiver B binaries/scripts and their SHA-256 hashes (game targets strictly forbidden).
3. Restricted key scope (only the 15 mapped instrument scan codes; no modifiers or OS shortcut keys).
4. Maximum trial duration (`<= 30 s` per trial) and manual abort procedure (immediate operator Stop/ESC kill + residual quarantine inspection).
5. Exact candidate/control source SHA, tree SHA, `Cargo.lock` SHA-256, and external artifact directory outside the repository tree.

---

## 3. WP3 — Windows Transport Characterization & No-Send Measurement (SPEC §6)

### 3.1 Checked-In Native Profile Eligibility Audit

All existing checked-in qualification profiles are branch-pinned to historical lineage branches and/or frozen lock/baseline hashes. Per Dispatch 03, historical pins are **not** modified and unsupported profiles are recorded as `BLOCKED`:

| Profile | Pinned Branch / Baseline / Lock | Eligibility on `refactor/native-input-lifecycle-reliability` | Disposition |
|---|---|---|---|
| `PlaybackCoreLifecycle` (V1) | `refactor/playback-core-lifecycle` / `2544daa1` | Branch lineage mismatch | `BLOCKED` |
| `PlaybackCoreLifecycleV2` | `refactor/playback-remove-release-gap` / `1d00c3b7` | Branch lineage mismatch | `BLOCKED` |
| `PlaybackCoreLifecycleV3` | `refactor/playback-remove-release-gap` / `4bc4a840` / lock `baaf6e57...` | Branch lineage & lock mismatch | `BLOCKED` |
| `PlaybackCoreLifecycleV4` | `refactor/lean-native-playback-core` / `7eacf87d` (`PreflightOnly`) | Branch lineage mismatch | `BLOCKED` |
| `ChordWidthPilotV1` | `refactor/completion-anchored-pulse-engine` / `e7293877` / lock `9b9ba6c0...` | Branch, baseline & lock mismatch | `BLOCKED` |
| `CompletionAnchoredPulseV1` | `refactor/completion-anchored-pulse-engine` | Branch lineage mismatch | `BLOCKED` |
| `DispatchSessionRedesignM3` | `refactor/dispatch-session-redesign` / `d0f65e7c` | Branch lineage mismatch | `BLOCKED` |
| `DispatchCleanupM3` | `refactor/dispatch-runtime-cleanup` / `2277ac34` | Branch lineage mismatch | `BLOCKED` |
| `LeanNativePlaybackWp1V1` | Historical WP1 lineage | Branch lineage mismatch | `BLOCKED` |

- **Contract test suite run:** `pwsh -NoProfile -File scripts/test_qualify_dispatch_core_contracts.ps1` passed the Rust observer protocol test (`native_reader_accepts_powershell_v3_compat3_fixture_and_rolling_window`) and all checks up to line 1971, where it exited `1` solely because the historical local branch ref `refs/heads/refactor/playback-remove-release-gap` is not present locally.

### 3.2 Pre-WP1 vs Candidate Provenance Parity

- **Pre-WP1 baseline:** `84f58605f4ac5fe036f51e57951f26ef571ed282` (`Cargo.lock` SHA-256 `353efa596b45926e2642ce5359a7bb79bbae231d6463ee1f8ec6bdac48ec0ead`).
- **Candidate:** Current `refactor/native-input-lifecycle-reliability` HEAD (`Cargo.lock` SHA-256 identical; `rust-toolchain.toml` `1.99.1` identical; authored onset/chord schedule, Control A admission, Hold-only `I >= H`, completion-anchored `H`, fixed `1000 µs` spin, QoS/MMCSS defaults all unchanged).
- **Future native comparison rule:** Compare detached read-only worktree at `84f58605f4ac5fe036f51e57951f26ef571ed282` vs candidate HEAD using external target/artifact roots, identical `dist` profile, identical observer mode, and matching `AB/BA` alternation without creating extra branches or modifying historical profiles.

### 3.3 Proposed Future Native Transport Matrix (NOT RUN)

- **T1 (Width & Load):** Widths `1`, `5`, `15`; `150` onsets / `15 s` cadence (`100 ms` spacing, `60` FPS, `H = 17,167 µs`, `500 µs` timing margin); ENG-US (`0x0409`); Quiet and matched CPU contention (`scripts/cpu_contention_load.ps1`); **6 AB/BA pairs** where mandatory profile applies (any smaller exploratory pilot labeled separately).
- **T2 (Layout / IME):** Same width/cadence; ENG-US (`0x0409`) vs confirmed composing IME (e.g., Vietnamese `0x042a` with verified pre-send receiver-thread HKL via `GetKeyboardLayout(tid)` and explicit IME composition state; zero automatic layout switching).
- **Measurement contract (same-domain QPC):** Report signed `S−D`, `S−E`, `S−W`, `C−S`, `R−S`, `R−D`, per-key observed hold, common chord hold, chord skew, `p50`/`p95`/`p99`/`max`, sample counts, deadline misses, observer drops, and incomplete streams (preserving all failed/incomplete runs).

### 3.4 Targeted ETW / WPR / WPA Capture Procedure (Receiver + Sender Only, Not Game)

1. Verify `wpr.exe` (`C:\WINDOWS\system32\wpr.exe`) on an elevated/authorized host; keep `.etl` outputs strictly in an external directory outside the repository.
2. Start targeted CPU precise capture immediately before a matched quiet run and a matched spike/contention run:
   - `wpr -start CPU -filemode`
3. Execute the authorized ReceiveOnly run (with ETW-on vs ETW-off runs explicitly tagged so instrumentation overhead is distinguishable).
4. Stop and save externally:
   - `wpr -stop <external-artifact-root>\wp3-<case>-<run_id>.etl`
5. Analyze in WPA (`CPU Usage (Precise)` — Running, Ready, Waiting intervals; context-switch stacks; DPC/ISR attribution). Do not install hooks or add production tracing.

### 3.5 Nonphysical Event-Wait Versus Sleep-Proxy Measurement (Executed)

Measured on one quiet Windows 11 host using the real Win32 `OwnedEvent::wait_timeout` and mock no-send `TrackedKeyState` emitter (`crates/sky_dispatch_win32/src/input/tests/cleanup_backoff.rs::measure_no_send_cleanup_signal_to_revalidation_100_pairs`), **100 AB/BA pairs**, QPC `10,000,000` Hz. This is a primitive/proxy comparison: the candidate arm measures event-wait-to-revalidation, while the comparison arm is a standalone `sleep(50 ms)` proxy. It does not execute the pre-WP1 reducer or binary and is not a source-paired WP1 regression. The prior trace does not record wait-arm, signal, or deadline timestamps, so remaining-time eligibility cannot be independently established from its rows.

| Arm | Recorded Samples | p50 (µs) | p95 (µs) | p99 (µs) | max (µs) |
|---|---:|---:|---:|---:|---:|
| Candidate (WP1 `OwnedEvent::wait_timeout`) | 100 | `17` | `25` | `126` | `500` |
| Standalone sleep proxy (`std::thread::sleep(50ms)`) | 100 | `44,896` | `45,205` | `45,384` | `45,429` |

- **Observed values:** candidate event-wait p95 `25 µs`; standalone sleep-proxy p95 `45,205 µs`. No product speedup ratio or timing guarantee is claimed.
- **Sanitized raw CSV:** [`wp3-no-send-event-wait-vs-sleep-proxy.csv`](evidence/test-verification/wp3-no-send-event-wait-vs-sleep-proxy.csv)
- **CSV SHA-256:** `79b4a4c9fe5bcd6cbd301e69f8e1c32646501d9d9b8a29d37165c0623fbf63ac` (200 rows plus header; original numeric samples preserved, arm labels corrected to `sleep_proxy`, machine path omitted).
- The source-paired native pre-WP1/candidate comparison remains open and requires later explicitly authorized execution. This trace is not qualification evidence.

### 3.6 NativeInputLifecycleV1 Current-Lineage Qualification

The profile uses the existing qualification path for profile identity and
immutable baseline pins, external `dist` builds, role manifests, provenance,
authored-stream parity, planning, reporting and case execution. Its exact
control is pre-WP1 revision `84f58605f4ac5fe036f51e57951f26ef571ed282`, tree
`2fe9fe3473f18936bb6497005f53e11201018dd2`, with root `Cargo.lock` SHA-256
`353efa596b45926e2642ce5359a7bb79bbae231d6463ee1f8ec6bdac48ec0ead`.
Candidate evidence must bind the clean pushed tip of
`refactor/native-input-lifecycle-reliability` and its verified remote tip.

The frozen maximum matrix has three widths, two load cells and six alternating
AB/BA pairs per width/load cell: 36 pairs / 72 timed role sessions, plus 14
safety rows. The proposed first supervised stage is the width-1 Quiet AB pair
and `stop-cleanup` once per role, exactly four rows. PlanOnly and case
preflight do not launch a receiver or harness and leave timing and safety
`PLANNED_NOT_OBSERVED`.

The integrated entry is default-denied. Actual execution requires an exact
external plan and receipt, separately hash-bound source/binary/manifest/runner
artifacts for both roles, current machine/session identity, exact case/stage
and scope, and independently fetched ordered Owner approval followed by a
Leader execution order in Issue #708. It rechecks the clean pushed tip and
receiver identity at admission and before sender launch. The owner-approved
sink is project-owned ReceiveOnly and manually foregrounded; the entry does
not request activation. Any campaign cap stops new row admission between
synchronous rows and leaves active-row cleanup to the existing graceful path.

Dispatch 06 does not execute any physical row. Canary remains locked pending
the exact Owner approval and subsequent Leader order. Final remains blocked
because the frozen `focus-loss` cases require automated focus activation,
which the manual-foreground contract forbids. No alternate focus route is
approved. Historical profile names, fixtures, pins and approval contracts
remain unchanged.

### 3.7 Frozen acceptance criteria and diagnostic availability

Each healthy timed row must show 150 authored onsets and exactly `300 × width`
ReceiveOnly events, with no missing, duplicate, unpaired or out-of-scope
events, observer loss, anomalous send, or unreconciled cleanup obligation. The
case evidence validator checks the sender's per-key Up floor against the
matching Down `SendInput` completion plus configured H=17,167 µs. ReceiveOnly
per-key/common hold and chord skew are reported separately; they are receiver
arrival observations, not sender-H proof. Safety rows retain their
scenario-specific stop, pause, lease and cleanup oracles.

Only complete matched pairs are compared. The report preserves per-session
p50/p95/p99/max, paired deltas and dispersion for available metrics, with raw
counts and timestamp definitions. Worker/process CPU and spin remain distinct
session totals; unavailable or incomplete spin is reported unavailable, never
zero. The approved p95/p99 delta cutoffs are review triggers only for
comparable distributions. They are not automatic pass, non-inferiority or
promotion criteria. Correctness/completeness failures, substantial outliers,
or a repeated trigger require Leader review; no timing tuning is authorized.

The earlier no-send event-wait versus sleep-proxy CSV remains an accessible,
sanitized primitive/proxy measurement. Its numeric rows do not form a
source-paired native benchmark and make no product speedup or qualification
claim. Native timing, physical safety and game behavior remain `NOT RUN` until
separately authorized and reviewed.

### 4.1 Bounded architecture and dead-code audit

The existing reducer and borrowed lifecycle-event waiter remain live and are retained. Search of `crates/sky_dispatch_win32/src` and `crates/sky_player/src` found no surviving `release_retry_sleep` implementation or production caller; `CleanupBackoffWaiter`, its fixed-deadline monotonic marks, worker interrupt plumbing, and one-attempt post-join recovery all have current production consumers. The cleanup backoff seam is test-support-only and is referenced by reducer and worker tests. Terminal finalizer paths have distinct ownership and error-reporting duties, so no duplicate cleanup implementation was removed.

No demonstrably obsolete private production remnant in the authorized A–C changes was found for deletion. No additional compatibility wrapper, parallel implementation, artificial reference, or warning suppression was introduced. Larger removal candidates are **none**; the live legacy observer and historical qualification tools have explicit consumers and provenance and are retained.

The two defensive proven-raw-zero cleanup error branches are reachable when
their private state invariants are violated: focused mock-only coverage
advances the scheduler cursor before the attempted Down is consumed, and
separately marks the attempted key as failed in the tracking journal. Both
assert the branch-specific primary diagnostic and that tracked cleanup was
requested. These injected states are reachability checks, not evidence that
either inconsistency occurs in ordinary production flow.
