# Native Playback Lifecycle Simplification & Windows Input Reliability

**Sky Auto Player — Technical Specification v1.0**  
**Date:** 2026-12-02 · **Status:** Proposed implementation contract; research-gated policy changes  
**Repository:** [pumni/Sky-Auto-Player](https://github.com/pumni/Sky-Auto-Player)  
**Reviewed source baseline:** [`55b8884115ecfd9cd756ff08715b2af7d29938a4`](https://github.com/pumni/Sky-Auto-Player/commit/55b8884115ecfd9cd756ff08715b2af7d29938a4)  
**Platform:** Windows 11, `x86_64-pc-windows-msvc`, Rust/Cargo 1.99.1, locked dependencies.  
**Suggested repository path:** `docs/specs/native-playback-lifecycle-simplification-v1.md` (adapt to repository convention).

## 1. Executive decision

Preserve the completion-anchored, Hold-only, single-worker engine. Improve lifecycle responsiveness without changing musical semantics, and investigate input transport and focus-loss hazards through controlled evidence rather than speculative runtime policy. This specification is not permission to launch physical input tests or to change the production release policy. No build or native experiment was executed in preparing it.

| Package | Deliverable | Authorization |
|---|---|---|
| WP1 | Interruptible cleanup backoff; deterministic regression tests | Implementable now |
| WP2 | Focus-loss release characterization using controlled receivers | Research only; separately approved physical execution |
| WP3 | Windows transport/IME profiling and evidence report | Research only; separately approved physical execution |
| WP4 | Narrow, behavior-preserving simplification and semantic documentation | Audit now; implement only proven changes, separate commits |

WP1 is the first production change. WP2 and WP3 are not prerequisites to implement WP1, but native qualification may remain outstanding until an approved Windows host is available. A later policy change requires a separately reviewed decision record. Do not block WP1 on unrelated research or expand it into a rewrite.

Normative terms: **MUST/MUST NOT** are acceptance requirements; **SHOULD** is the preferred design, with documented exceptions; **MAY** permits an implementation choice. Examples are illustrative, not mandatory type or function names. Where the pinned source and a proposed change conflict, preserve baseline semantics except where this specification explicitly authorizes change.

## 2. Baseline and rationale

Source references below resolve against the reviewed SHA; line numbers are navigation aids, not a stable API. Before editing, record actual HEAD/tree, check the working tree and repository instructions, and reconcile any drift. Do not overwrite unrelated work, reset branches, or silently use a newer source snapshot. This specification does not assert that the reviewed SHA is the present branch tip.

| Source (relative to repository root) | Observed behavior |
|---|---|
| `crates/sky_dispatch_core/src/plan.rs:244–270`, `executor.rs:699–775` | Hold-only repeat admission (`I >= H`); 15-slot sequential cursor and active release deadlines |
| `crates/sky_player/src/engine/worker/dispatch_loop.rs:946–1036, 1037–1540, 2180–2345` | Evaluate, wait, re-evaluate, prepare, fresh admission, single transport, scheduler/journal commit |
| `crates/sky_dispatch_win32/src/input/packet.rs`, `raw.rs` | Stack-backed prepared `INPUT`, scan codes, Up-before-Down, one `SendInput` call |
| `crates/sky_player/src/engine/worker/admission.rs:341–427, 489–615, 651–849` | Fresh process/foreground authority, modifiers and lifecycle gates; separate cleanup admission |
| `crates/sky_dispatch_win32/src/input/tracked/mod.rs:83–90`, `tracked/cleanup.rs:218–327` | Retry delays 15/50/100 ms; production uses `std::thread::sleep` |
| `crates/sky_dispatch_win32/src/event.rs:52–150` | Existing auto-reset `OwnedEvent`, generation hint and bounded `wait_timeout` |
| `crates/sky_player/src/engine/worker/dispatch_loop.rs:1690–2150` | Explicit pause/resume; cleanup on exact foreground return even without Resume; event wait while paused |
| `crates/sky_player/src/engine/worker/cleanup.rs:220–285`, `cleanup/finalize.rs:120–155` | Scheduler cancellation only after reconciled cleanup; one persistent terminal release owner |
| `docs/playback-engine.md:285–350`, `docs/playback-verification.md:100–155, 553–575` | Residual semantics, bounded recovery, native execution authorization and exploratory measurements |

Historical evidence (not a result of this work): ReceiveOnly runs at `ffaec3266d9f11d82db8ed86bfe2a8d6fda429bd` on 2026-11-26, one Ryzen 5 5500U/Windows 11 host, 60 FPS, H=17,167 µs, 100 ms cadence, 150 onsets per width, fixed 1 ms spin. The documented ENG-US runs reported:

| Width | Sender lateness p50/max (µs) | Down SendInput duration p50/max (µs) | Receiver Down skew p50/max (µs) |
|---:|---:|---:|---:|
| 1 | 28.8 / 264.5 | 347.6 / 723.5 | N/A |
| 5 | 30.1 / 207.7 | 1435.5 / 2338.1 | 261.4 / 2626.9 |
| 15 | 29.5 / 457.2 | 3391.4 / 4545.1 | 2393.9 / 5091.2 |

The active-IME width-15 run failed: 3,362/4,500 events observed before closure, 1,138 unobserved (upstream location unknown); `VK_PROCESSKEY` appeared. This is a hypothesis generator, not proof that a particular IME caused loss. The successful runs are exploratory WndProc observations, not Sky acceptance or a rare-tail study. They suggest that healthy-path micro-optimization is unlikely to be the highest-value immediate change. They do not establish that scheduler tails are insignificant under load.

## 3. Non-negotiable invariants and exclusions

**I1 — Musical semantics.** Preserve authored onset order, chord integrity, bitmask slot mapping, existing Hold-only admission and completion-anchored H. No minimum release gap, retrigger timer, adaptive hold, reordering, automatic dropping, new catch-up or lateness termination policy. Existing behavior at `I == H` remains valid. The user's workload does not justify a release-gap feature. Do not conflate that decision with proof of arbitrary receiver behavior.

**I2 — Transport.** Preserve scan-code `SendInput`, prepared fixed-capacity packets, current packet ordering, one raw call per normal admitted packet, and no replay of attempted ambiguous musical Down. Normal musical Up must not start before its completion-anchored eligibility floor; safety Up is a lifecycle exception. Do not batch different authored onsets merely to reduce syscall count.

**I3 — Authority.** Preserve immutable session HWND/generation/PID/process identity, fresh final foreground checks, modifier gate, supervisor lease, target invalidation, startup/terminal ordering, and single physical sender ownership. Foreground checks are observations, not atomic routing guarantees; `SendInput` cannot address a specific HWND. No forced foreground activation on pause/recovery.

**I4 — Journal.** Preserve conservative reservation before transport, scheduler commit and journal commit ordering, `needs_up` versus `needs_probe`, original release authority, and bounded terminal/recovery budgets. Release only journal-obligated instrument slots, never all keyboard keys or user modifiers. Probe-only residual must never trigger another raw Up solely because observation is Held or inconclusive. Do not erase residue on worker exit or fabricate clean retirement.

**I5 — Lifecycle.** Pause freezes musical time, blocks newly admitted musical Down and preserves explicit generation-bound Resume. Cleanup may occur before Resume on exact foreground return. A clean paused worker has no periodic wait or spin. Focus loss before final admission is a rejection; a race after the last observation cannot be eliminated by public SendInput. Do not promise zero input leakage in every OS interleaving.

**I6 — Complexity and performance.** No additional production thread, global keyboard hook, DLL injection, driver, undocumented syscall, new runtime dependency, user-facing policy setting, or healthy-path allocation/Win32 call for these packages. Preserve fixed production spin, MMCSS/priority, QoS, preroll and timing defaults. No `PostMessage`, `BlockInput`, `AttachThreadInput`, automatic layout switching or privilege elevation as a workaround. Existing foreground WinEvent watcher remains.

**I7 — Evidence semantics.** `SendInput` count measures insertion, not game receipt. `GetAsyncKeyState` measures observable asynchronous state, not source ownership or game acknowledgment; zero can also be failure in certain desktop/access circumstances. A transport-confirmed Up and foreground-qualified observation are reconciliation evidence, not a Windows queue fence. Preserve conservative residual handling. No added arbitrary sleeps or repeated probes claiming stronger guarantees.

## 4. WP1 — Interruptible cleanup backoff

### 4.1 Problem and scope

The current reducer waits 15, 50 and 100 ms after failed/incomplete cleanup rounds, potentially sleeping a total of 165 ms before the fourth round. The interval excludes API work, scheduler delay and subsequent recovery. Fresh per-attempt admission still occurs after sleep; the issue is delayed observation and handling of lifecycle changes, not proven unsafe sending during backoff. Stop already upgrades a resumable drain; do not reimplement that mechanism. A signal that leaves the next retry admissible does not justify shortening the delay, so terminal completion is not guaranteed to become faster.

Modify the existing shared tracked cleanup reducer, not the musical wait loop. Wire the worker's existing lifecycle `OwnedEvent` through the pause/resume/in-loop cleanup callers and, where safely live through finalization, the terminal finalizer. Post-join recovery is a one-call path and has no retry wait to optimize. Keep test-only/non-worker callers compatible without introducing a second sender or a second reducer. If terminal event lifetime cannot be demonstrated, retain existing terminal backoff and document the limited scope; do not invent a new event/thread just to claim coverage.

### 4.2 Required behavior (WP1-R1 through R10)

| ID | Requirement |
|---|---|
| R1 | Replace worker retry sleep with a finite event wait using the existing interrupt and a fixed monotonic deadline per backoff round. First attempt remains immediate. |
| R2 | Retain 15/50/100 ms configured minimum backoffs. A signal alone MUST NOT authorize a raw retry or probe early. Recompute remaining duration after each wake; never restart the full interval on unrelated wakes. |
| R3 | On a signal, promptly re-sample lifecycle and cleanup authority via the existing reducer. If resumable cleanup must defer for focus only, take the existing typed `FocusWithheld` path. Other authority/transport errors remain terminal; later focus loss cannot erase them. |
| R4 | Terminal request (Stop/Skip/Panic/suspend/lease expiry) remains sticky and upgrades the current drain; do not launch an independent drain or authorize a new retry solely because the mode changed. Existing background-terminal eligibility is retained, not broadened. |
| R5 | Re-sample authority and terminal mode after the wait and immediately before each raw Up and around each probe. Do not reuse pre-wait foreground, owner or budget decisions. |
| R6 | Preserve current limits: at most four raw Up calls within a worker terminal lifetime as qualified by its existing counters, bounded rounds per drain, at most one allowed background terminal raw Up within its existing budget, and one raw Up per post-join recovery attempt. No budget reset on interruption or terminal upgrade. Preserve consumed counts and prior send evidence through all exits. |
| R7 | A probe-only round may wait and re-probe, but never constructs or sends a new Up. Do not treat an unrelated interrupt as a failed probe or a new round. |
| R8 | Wait failure must be distinguishable from timeout and signal, preserve residual and first fault, and never admit musical Resume. A bounded terminal safety attempt must remain possible under existing authority and budgets even if QPC/event timing is unavailable. |
| R9 | Zero new work for zero-obligation cleanup. No busy-spin, periodic polling, healthy-path overhead or lost wake that can indefinitely stall a pending terminal request. |
| R10 | Preserve public pause-generation, terminal result, retirement barrier and diagnostic schema unless a separately reviewed minimal schema change is necessary. No misleading success after unresolved cleanup. |

### 4.3 Reference algorithm and implementation guidance

Use one private bounded-wait adapter and the existing reducer; prefer passing a borrowed event or a small callback to preserve platform/test boundaries. A clock seam plus a wait seam in tests is sufficient; no public generic scheduling framework is required. A cleanup-local monotonic deadline (`Instant` with checked arithmetic, or existing checked QPC when appropriate) must not impose a QPC prerequisite on terminal Up transport. If a deadline cannot be trusted, use the bounded failure route below. Do not use wall-clock time, spin, or a new high-resolution timer for millisecond backoff.

```text
prepare original obligation and budgets
for each existing cleanup round:
    if not first round:
        deadline = monotonic_now + existing_delay
        loop:
            refresh lifecycle and authority using existing reducer rules
            if authority prohibits continuing: preserve evidence and exit/defer
            if monotonic_now >= deadline: break
            wait = existing lifecycle event.wait_timeout(remaining)
            if wait failed: use the bounded failure route; never report timeout
            # signal OR timeout: re-read current state, not the wake reason alone
    refresh authority, mode and remaining budgets
    perform existing eligible Up-only attempt and/or qualified probe
    reconcile using the existing evidence reducer
    if clean: return existing qualified outcome
return existing residual outcome
```

The pseudo-code does not replace current ordering of authority, error attribution, journal mutation or counters. Ensure a signal already pending before wait is consumed safely; auto-reset event notifications may coalesce. The atomic control/pause state is authoritative. Recheck generation/control before blocking and after wake, and preserve the next worker loop's ability to observe pending control even if its event was consumed in cleanup. Do not reset the event to clear stale signals. A flood of non-material wakes must not extend a deadline or produce unbounded retries; monotonic progress and bounded round count govern completion.

**Wait failure route:** record the first failure, refuse resumable success/Resume and keep all obligations and used budgets. Use the existing terminal handoff, or finish the same drain in terminal mode with a bounded remaining-delay fallback where authority permits. If needed, use the legacy bounded sleep for the remaining delay; when remaining duration cannot be established, conservatively wait at most the original round delay once (not on every failed wait). Fresh terminal authority is mandatory. No automatic new background authority or retry allowance. A successful terminal cleanup may establish release reconciliation but must not erase the lifecycle wait failure. If authority or resources prevent safe cleanup, quarantine the residual using existing retirement/recovery. Implementation must document the actual error propagation path and demonstrate this scenario; do not make cleanup itself depend on successful QPC sampling.

### 4.4 Code touch points

- `sky_dispatch_win32/src/input/tracked/cleanup.rs`: keep the single reducer, replace only the retry waiting boundary and re-evaluate its admission/budget decisions after waking.
- `sky_dispatch_win32/src/input/tracked/mod.rs`: retire or retain `release_retry_sleep` only where fallback/test callers require it. Do not introduce a second retry engine.
- `sky_dispatch_win32/src/event.rs`: reuse `OwnedEvent::wait_timeout`; no changes unless a demonstrated defect requires them.
- `sky_player/src/engine/worker/{dispatch_loop.rs,cleanup.rs,cleanup/finalize.rs,orchestration.rs}`: narrow event plumbing and error propagation; do not rewrite dispatch or resume logic.
- Existing tracked cleanup tests and worker lifecycle tests; update the test wait seam so simulated time/signals prove actual ordering, not just a sleep counter.

### 4.5 WP1 acceptance tests

| Case | Required assertions |
|---|---|
| Zero obligation / first-attempt success | Zero backoff waits; identical send/probe/outcome |
| No signal, all rounds used | Logical attempt times >= 0, 15, 65, 165 ms respectively (excluding work); no more than existing raw/round budgets |
| Signal at 1 ms into each delay | Lifecycle state re-read before delay expires; no early retry; fixed deadline retained |
| Presignal, repeated/coalesced signals, signal at wait arm or deadline | No lost terminal state, extra round, early retry or indefinite wait |
| Stop/Skip/Panic/suspend/lease expiry during backoff | Current drain upgrades or exits as required; sticky terminal state; no new musical Down; cumulative budget preserved |
| Focus loss before Up, between Up/probe, after probe; rapid loss-return-loss | Exact residual retained; typed focus-only deferral only when otherwise qualified; no accidental Resume |
| Identity/process loss or non-focus authority error while waiting | No unauthorized raw call; original failure retained |
| Probe-only Held/inconclusive | No Up replay; bounded re-probes; no false clean state |
| Background terminal | Existing one-call limit and residual semantics, no background probe claiming origin release |
| Wait error / clock fault / unwind | No loss of journal or evidence; bounded terminal fallback; no Resume; correct finalizer/recovery handoff |
| Clean paused + subsequent Resume/Stop | No periodic wake; event notification works after cleanup consumed earlier event; explicit Resume remains required |
| Successor session | Retirement barrier, no overlapping sender, no unresolved obligation discarded |

Reuse and extend `input/tests/cleanup.rs` tests (including `stop_upgrades_a_pause_drain_without_resetting_its_bounded_sender`, background and focus-only cases), `engine/tests/supervisor_retirement.rs` clean/dirty paused tests and existing fault injection. Use fake clock/event for deterministic deadline/order assertions; separately exercise real event wake on Windows with controlled no-send seams. Do not make hard wall-clock assertions dependent on quiet CI scheduling. Native latency target: report the signal-to-first-revalidation distribution and compare with sleep baseline; suggested engineering target p95 <= 10 ms on quiet host when a signal arrives with >= 30 ms remaining. It is not a universal Windows guarantee or a terminal completion deadline. Terminal completion that still requires a minimum wait is not counted as a regression solely for respecting the wait.

## 5. WP2 — Focus-loss release study (no production policy change)

### 5.1 Question and baseline

Is immediate, bounded journal-obligated Up after focus loss safer for the person and receiver than current deferred release? A successful send may affect the new foreground or collide with a physically held key; the old receiver may never observe the Up. Windows input ownership is not per sender. Current production stays deferred on resumable focus pause and reconciles automatically upon exact foreground return. Terminal background Up remains its existing bounded best-effort path; it does not clear the original `needs_up` obligation.

Use two project-owned, instrumented receiver windows A and B, not the game or arbitrary applications. Use a test-only variant, explicit owner authorization on an isolated interactive Windows desktop, known key scope, no other user activity except scripted/supervised physical-key scenarios, a manual abort procedure, finite duration, and guaranteed cleanup/quarantine reporting. Existing runner restrictions and approval gates MUST remain intact. If the harness cannot safely represent the experiment, stop at PlanOnly and report the missing capability. Do not relax game-target rejection or run unattended input injection.

### 5.2 Experiment protocol

Compare A (existing defer) against B (one best-effort Up-only batch of current `needs_up` after observed loss). B is a research variant, not permission to extend runtime authority. Keep the same onset, H, chord mask, host, layout, receiver and focus-transition stimulus; vary policy only. Include 1 and 5 keys; 15 only if needed to stress residual behavior. Start with repeated matched trials and counterbalance order; preserve every run, including aborted/inconclusive rows. Receiver A and B log QPC timestamps for focus, key messages and receiver-maintained key state. Independent bounded `GetAsyncKeyState` sampling can characterize observable Windows state; do not call it physical ownership or game state. Instrumentation belongs to the test harness, not production. Use the existing trace identity/tag where available and distinguish injected from intentionally user-produced evidence where the harness can do so; no production hook.

| Scenario | Observe |
|---|---|
| Lose focus while no key is owned | No safety Up in either variant |
| Lose focus during a held chord; return quickly or after 1/10 s | A/B event routing, state duration, residual, cleanup upon return without Resume |
| Remain unfocused until Stop | Background effect, terminal result, budget, residual and successor blocking |
| Focus moves twice before cleanup | No musical Down after rejection; observed vs actual routing separately |
| User holds same instrument key in B | Evidence of unintended release/interference; no assumption that journal grants exclusive ownership |
| Focus changes during Up or probe | Transport evidence versus receiver evidence; no false clean claim |
| A closes or identity changes | Existing authority fail-closed semantics; no replacement target |
| Real or simulated system suspend | Label synthetic notifications separately; do not infer real OS suspend behavior from mocks |

Log `needs_up` age and `needs_probe` age separately; include time of loss observation, pause latch, worker handling, each safety Up start/return, receiver observations, re-focus and cleanup completion. Count unmatched/duplicate Up in each receiver, unintended Down, observed autorepeat, unobserved events, physical-user interference and unresolved journal. Report exact sample counts and tail distributions. An unobserved Up is not proof of OS loss.

**Decision gate:** immediate-release promotion is blocked unless (a) evidence demonstrates materially shorter unresolved/down-state exposure, (b) no observed unintended Down or new unsafe user-key interference in the approved scenarios, (c) the destination/duplicate-Up tradeoff is explicitly understood and accepted, (d) journal/retirement/Resume remain conservative, (e) repeat runs on relevant environments support the conclusion. Zero observed violations does not prove impossibility. Pre-register criteria and sample count; if evidence is mixed or inconclusive, retain defer. A timeout-based auto-Stop or new release policy requires a separate spec amendment and approval; do not add a setting or provisional timeout in WP1.

## 6. WP3 — Windows transport characterization

Reuse `docs/playback-verification.md`, native acceptance runner and ReceiveOnly analyzer rather than create another qualification framework. Separate historical branch-bound pilot tooling from the current supported runbook; do not unlock obsolete scripts or bypass approved manifest hashes. First run deterministic no-send checks and PlanOnly; physically execute only with separate owner approval for the exact machine, receiver, source/binary and scope.

| Study | Variables | Primary outcome |
|---|---|---|
| T1 | Width 1/5/15, ENG US, quiet and contention | Sender lateness, call duration, receiver skew and event completeness |
| T2 | Same width/cadence, confirmed receiver-thread HKL, composing IME vs ENG US | Layout/IME-associated latency, `VK_PROCESSKEY`, completeness; no automatic layout change |
| T3 | Existing observer off/on when supported | Instrumentation overhead, dropped trace records, CPU |
| T4 | Only if measured need: spin 250/500/1000 µs or existing priority variants, one variable at a time | Tail timing vs worker CPU/receiver responsiveness |
| T5 | Existing dense/near-minimum/HOL workloads and modifier hold | Burst/backlog characterization only; no new lateness policy |

T1/T2 first; stop expansion if these answer the question. T3–T5 are optional research, not a requirement to create new runtime modes. Existing documented production settings stay fixed for paired regression runs. Use same exact workload and profile, AB/BA pairing, lockfile/toolchain/build/observer parity, matching host/load/power configuration, and counterbalanced order. Record receiver HKL before sending (not only post-run), OS build, CPU, power, layout/IME state, background load, QPC frequency, binary hashes, source SHA/tree, artifact hashes, observer losses and run disposition. Use existing approved 15 s/6-pair qualification where the actual profile defines it; do not silently replace mandatory profiles with an abbreviated pilot. A small pilot is exploratory only.

### 6.1 Measurement contract

All same-host timestamps use the same QPC domain; retain raw ticks and checked conversions. Let D be authored target, E physical eligibility, W worker wake, S sender pre-call, C completion, R receiver observation. Report signed S−D, S−E, S−W, C−S, R−S and R−D separately; W may be unavailable for already-due work. R−C can be negative and is not a standalone proof of queue wait. Pair per-key Down/Up observations by known stream identity; report per-key observed hold, common chord hold and chord skew, not just sender H. Do not treat WndProc receipt as audio or game polling. Report p50/p95/p99/max, sample counts, deadline misses, incomplete streams, CPU and spin. Report p99.9 only with adequate tail support; keep per-run and paired statistics, avoid pooling incompatible conditions. Observer drops or incomplete streams invalidate completeness claims; do not hide failed runs.

Use WPR/WPA CPU Usage (Precise) to distinguish Running, Ready and Waiting intervals; inspect context-switch stacks and DPC/ISR when relevant. Capture a targeted spike and a matched quiet case. Keep ETW on/off instrumentation distinguishable, avoid claiming the entire API duration is kernel execution, and do not infer causality from a single association. Do not add production tracing just because an existing metric is unavailable; test-only instrumentation is preferred. Keep report artifacts external and preserve the repository's authorization/provenance checks.

### 6.2 Performance acceptance for WP1/WP4

Existing static/no-allocation checks and current qualification contract must pass. For native comparisons use an exact pre-change control plus candidate on the same host. If the supported profile binds a different immutable baseline, run that profile as specified and report the pre-change comparison separately; never substitute SHA or lock hashes. Preserve applicable existing per-profile tolerances (the documented PlaybackCoreLifecycle timing/safety margin is 500 µs; do not transfer it to unrelated profiles). No new healthy-path allocation, syscall or thread. No worse correctness/safety result. Report paired tails and CPU with the profile's criteria; any inconclusive/regressed metric blocks claims of improvement and requires explanation or rework. Do not use the historical width pilot as the candidate's passing benchmark.

## 7. WP4 — Behavior-preserving simplification

Audit, then make small separately reviewable changes; zero removals is an acceptable outcome if no redundancy is proven. Priority: duplicated terminal anomaly branches in `dispatch_candidate`, legacy waiter/sleeper/compatibility call sites, repeated non-fresh work in cleanup/resume, misleading evidence naming/documentation. A reducer extraction is justified only if it removes actual duplicate behavior without adding policy variants, public state or allocations. Distinct fresh authority samples and distinct failure ordering are not redundant just because they call the same function.

For every proposed deletion/extraction record path/symbol, all production/test/feature/bench consumers, existing invariant, before/after control flow, tests, and measured impact if performance is claimed. Check `cfg`, feature combinations, test-support, native acceptance and dist; do not delete test-only qualification tools merely because production does not call them. Preserve `needs_up`/`needs_probe` and journal masks, scheduler vs transport separation, original fault priority, terminal QPC fallback, and existing startup/retirement barriers. Prefer documentation clarifying that physical-state names refer to asynchronous observation over broad renames that break diagnostics or public DTOs. No schema migration or cosmetic repository-wide rename in this effort.

## 8. Verification and evidence gates

Run from the correct checked-out source tree using the pinned toolchain, adapting commands only if repository conventions changed. These are commands from the reviewed runbook or narrow crate tests, not executed in this review. Inspect feature/test prerequisites first. No command below authorizes physical input.

```powershell
rustc --version
cargo --version
cargo fmt --all -- --check
cargo test --locked -p sky_dispatch_win32 --lib -- --test-threads=1
cargo test --locked -p sky_player --lib -- --test-threads=1
cargo test --locked --manifest-path Cargo.toml -p sky_player --features test-support --test rt_dispatch_no_alloc -- --test-threads=1
cargo check --locked --manifest-path Cargo.toml -p sky_player -p sky_dispatch_win32 --all-targets --features sky_player/real-input-acceptance
cargo xtask check rust
cargo xtask check static --skip-supply-chain
```

Audit whether the narrow crate tests require additional existing features; do not weaken the runbook. If shell-facing plumbing changes, run the documented shell `check`, `test --lib --all-features -- --test-threads=1`, and `clippy --lib --all-features -- -D warnings` against `apps/desktop/src-tauri/Cargo.toml`. For merge readiness follow `cargo xtask check all` and the current qualification runbook; confirm any command cannot launch unauthorized native input before executing. Use `scripts/test_qualify_dispatch_core_contracts.ps1` and appropriate `qualify_dispatch_core.ps1 ... -PlanOnly` with exact manifests per the runbook. Report native status separately: `NOT RUN`, `PASS`, `FAIL`, or `INCONCLUSIVE`. PlanOnly is not PASS for native execution.

| Gate | Requirement |
|---|---|
| G0 Scope | Actual HEAD/tree and drift review; no unrelated changes; I1–I7 mapped to tests |
| G1 Static | Formatting, compile, lint and no-allocation checks; no healthy path changes beyond proven necessity |
| G2 Deterministic | WP1 R1–R10 and scenario matrix; existing lifecycle/journal/transport tests pass |
| G3 Native | Separately authorized, exact manifest and profile; receiver safety and paired non-regression; report unavailable evidence honestly |
| G4 Policy | WP2/WP3 evidence and owner-reviewed decision required before any release/timing policy change; no automatic promotion |
| G5 Simplification | Each WP4 patch has a behavior-equivalence argument and tests; rollback isolated |

Do not declare merge-ready or production-qualified if a required gate is not run. Source-only implementation can be delivered as such; record blockers without manufacturing results. Explicitly distinguish synthetic fault injection from actual OS behavior and receiver evidence from gameplay evidence. Preserve failed artifacts for review.

## 9. Delivery order and reporting contract for coding agents

1. Reconcile baseline; inspect repository instructions, current tests and feature graph. Report exact files and proposed narrow patch. No code for WP2 policy, WP3 timing changes or WP4 broad cleanup in WP1.
2. Implement WP1 in a small isolated change; test deterministic interleavings before physical runs. Document wait failure fallback, event lifetime, budget preservation, and remaining terminal/recovery behavior. Update `docs/playback-engine.md` and verification runbook only as needed.
3. Produce WP2 experiment plan and WP3 measurement plan using existing harness; preserve owner approval gates. Obtain separate authorization before physical runs. Return findings and a decision record: adopt, reject, or defer; no default changes without amended scope.
4. Implement WP4 only after consumer/invariant audit; independent commits/PRs. Rollback by reverting the isolated patch, not by switching runtime flags or changing user settings.
5. Final report: exact revision/tree, touched files, diff summary, requirements/test mapping, commands and exit codes, evidence artifact paths/hashes, per-gate verdicts, known regressions/uncertainties, policy decisions, and rollback instructions. Explicitly list tests not run. No unrelated dependency bump or lockfile churn.

**Definition of done:** WP1 correctness and response behavior demonstrated; unchanged music/transport contracts; approved performance regression criteria met before production qualification; WP2/WP3 conclusions backed by evidence or marked unresolved; WP4 only proven simplifications; no scope expansion. The work is complete even if experiments recommend retaining all existing production policies. It is not complete merely because a new implementation is shorter or has a better median.

## 10. References and limits

- [Reviewed repository tree](https://github.com/pumni/Sky-Auto-Player/tree/55b8884115ecfd9cd756ff08715b2af7d29938a4), [playback engine contract](https://github.com/pumni/Sky-Auto-Player/blob/55b8884115ecfd9cd756ff08715b2af7d29938a4/docs/playback-engine.md), [verification runbook](https://github.com/pumni/Sky-Auto-Player/blob/55b8884115ecfd9cd756ff08715b2af7d29938a4/docs/playback-verification.md).
- Microsoft Learn: [SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput), [Keyboard Input Overview](https://learn.microsoft.com/en-us/windows/win32/inputdev/about-keyboard-input), [GetAsyncKeyState](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getasynckeystate), [LowLevelKeyboardProc](https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelkeyboardproc), [SetWinEventHook](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwineventhook).
- Microsoft Learn: [SetEvent](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-setevent), [WaitForSingleObject](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitforsingleobject), [high-resolution timestamps](https://learn.microsoft.com/en-us/windows/win32/sysinfo/acquiring-high-resolution-time-stamps), [CPU analysis](https://learn.microsoft.com/en-us/windows-hardware/test/wpt/cpu-analysis), [WPR/WPA troubleshooting](https://learn.microsoft.com/en-us/troubleshoot/windows-server/support-tools/support-tools-xperf-wpa-wpr).

Microsoft documentation constrains the API contract; it does not establish Sky's internal receiver strategy, exact event delivery, or host-specific performance. This proposal is a static source-based specification, not a Windows runtime result. The user supplied the decision to omit release gap based on their music workload; the entire library was not independently scanned. The 10 ms quiet-host response target is a proposed engineering target, not a measured result. No source was changed by this specification.
