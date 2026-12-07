# Lean Native Input Engine — binding engineering specification v1.0

Status: Leader-issued, implementation subject to the companion work order. This is a temporary branch-scoped specification, not a parallel permanent product contract. English is used for implementation contracts to match the repository. Owner retains final authority.

- Repository: pumni/Sky-Auto-Player
- Implementation branch: refactor/lean-native-input-engine
- Immutable initial source B0: 69627bab0dcfde51e5be8d6ca85f3a6a3bd856b4 (main at dispatch)
- B0 production pin: Rust 1.99.1; target x86_64-pc-windows-msvc; edition 2024; MSRV 1.99.
- Owner reports local Rust updated; actual local version, working-tree modifications and artifact provenance must be measured, not assumed. Target pin for this work: 1.100.1, conditional on installed stable verification; a different pin requires Leader decision.
- Companion: [Implementation plan](lean-native-input-engine-implementation-plan.md).

## 1. Mandate and decision rights

Deliver a smaller, auditable native playback implementation with measured improvements where possible, not a rewrite, not a new framework, not a contest for the smallest synthetic latency. Optimize actual sender timing, tail variability and resource consumption while preserving musical behavior, target safety, lifecycle and maintainability. Negative or null performance results are valid evidence and may lead to retaining the baseline. No requirement to invent an optimization.

Owner approves scope, physical test authorization and final merge/release. Leader alone selects architectural alternatives, thresholds, policies, significant interfaces, dependency/toolchain decisions, evidence validity, and package acceptance. CLI implements authorized vertical packages, chooses local idiomatic details (private names, small equivalent code transformations, test organization), collects evidence and proposes alternatives. It may not silently change contracts, choose a winner, relax a gate, modify scope or self-approve. If ambiguity matters, report it with alternatives and continue independent authorized work. Repository historical documents are evidence, not authority for new actions.

Follow root/scoped AGENTS.md, SECURITY.md, docs/INDEX.md, playback-engine.md, song-planning.md, playback-verification.md, rust-toolchain-policy.md, CI validation topology and CONTRIBUTING.md. Current owning contracts take precedence over historical designs. Update owning docs with approved behavior changes; do not leave two competing permanent contracts.

## 2. Evidence and research basis

B0 source audit:
- crates/sky_dispatch_core/src/plan.rs: onset-only plan, same-key interval >= H.
- executor.rs:706–791 selects due independent Ups and intact current chord; 916–1014 commits successful Down with completion + H; bounded 15-slot mask.
- crates/sky_player/src/engine/worker/dispatch_loop.rs:964–1054 prepares immediate candidate; 1055 onward final admission/transport/commit; 2148–2413 direct post-wake evaluation. No speculative packet staging across waits.
- worker/admission.rs:214–291 atomic controls/hints/modifiers; 341–427 retained owner verification; 468–480 cached instrument preflight; 651–849 final gate.
- crates/sky_dispatch_win32/src/focus.rs:218–328 HWND comparison then PID query only on match; focus/window_identity.rs final check uses retained handle zero-time wait, not GetProcessTimes; full continuity is supervisor work. focus/foreground_watcher.rs out-of-context event hint, direct loss latch and wake; audit redundant notification consumers, not assume unused.
- input/packet.rs fixed initialized INPUT prefix from templates; input/raw.rs single SendInput; input/tracked/packet_send.rs in-flight journal. Up before Down for disjoint mixed packet.
- wait/hybrid.rs interruptible high-resolution relative timer then QPC spin; config.rs fixed 1000 us production; no production calibration or adaptive threshold; process QoS Default. Observer off by default (qualification/strict diagnostic can enable).
- desktop native_runtime/playback/session.rs monitor: foreground hint, 100 ms exact fallback, 100 ms full identity continuity, 20 ms progress cadence, native event wait (dry-run sleep is separate). Distinguish supervisor cost from sender cost.
- sky_player/tests/rt_dispatch_no_alloc.rs contains production-shaped no-allocation test harness; these tests alone do not prove actual Windows input consumption.

Historical evidence (do not treat as current qualification): docs/playback-verification.md ChordWidthPilotV1 at ffaec3266d9f11d82db8ed86bfe2a8d6fda429bd, quiet Ryzen 5 5500U Windows 11 host, H=17167 us, 100 ms cadence, 150 onsets. Width 1/5/15 median S-D 28.8/30.1/29.5 us; C-S 347.6/1435.5/3391.4 us; receiver Down skew 0/261.4/2393.9 us. C-S is wall-clock envelope, not syscall CPU time. D1 active IME failed with 1138 of 4500 events unobserved; causation and game behavior not established. WP1 minimal vs WinForms campaign permanently INCOMPLETE (33 valid rows, 16 complete pairs; no tuning winner); no retries. Issue #708/Dispatch 07 archived experimental profile at c8390ed8; 86 PlanOnly rows are not native execution; G3 OPEN. Hold-only PR #686 explicitly removed G and speculative staging. Do not resurrect archived profiles or alter immutable evidence to make new runs pass.

External basis:
- https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput — serialized insertion, UIPI, existing key state; no target HWND or receiver acknowledgement.
- https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getasynckeystate — high-bit state, zero may be unavailable; not physical hardware ownership or receiver acknowledgement.
- https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getforegroundwindow
- https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getwindowthreadprocessid
- https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwineventhook — out-of-context queued callbacks; not a synchronous authorization.
- https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitforsingleobject
- https://learn.microsoft.com/en-us/windows/win32/sysinfo/acquiring-high-resolution-time-stamps
- https://learn.microsoft.com/en-us/windows-hardware/test/wpt/cpu-analysis — Running/Ready/Waiting and readying stacks distinguish preemption from executed work.
- https://doc.rust-lang.org/rustc/profile-guided-optimization.html
- https://doc.rust-lang.org/cargo/reference/profiles.html
- https://doc.rust-lang.org/releases.html

## 3. Frozen production invariants (MUST)

### 3.1 Musical time

H remains existing validated fixed hold formula and ceiling QPC conversion. Absolute authored onset = epoch + authored ticks. Musical Down never before authored onset; musical Up never before successful Down completion + H ticks. Safety Up can intentionally violate H only under existing cleanup contract. Same-key nominal interval >= H; equality valid. Up commit before overlapping next Down. No new G/cooldown, gap state, gap gate, user setting, catch-up rewrite, drop, reorder, split chord, tempo adjustment, adaptive hold, speculative future packet or implicit epoch rebase. Offline corpus slack study may quantify risk without changing runtime behavior or persisted schema. Preserve strict cursor and independent due Ups, disjoint mixed Up-before-Down, one transport attempt per musical packet, no intentional delay for batching. Slot/profile order unchanged.

### 3.2 Authority and lifecycle

One native writer owns scheduler + physical journal. Immutable session HWND/PID/owner incarnation retained handle, fresh exact foreground HWND/PID and liveness check at final gate, modifier check for Down-bearing packets (five current VK observations), bounded lease and final control/target/power checks all remain. Cached foreground is only an early reject/wake hint. A target HWND match is not sufficient alone. Do not claim atomic binding between foreground check and SendInput; document unavoidable TOCTOU. Keep mixed-to-Up-prefix fresh admission, modifier timeout, independent Up, explicit Pause/Resume, Stop/Skip/Panic, suspend, owner invalidation and supervisor expiry semantics. Up-only still requires authority/lease, independent of modifiers. Focus loss between notes must be observed even when worker is asleep; event loss fallback remains. No automatic focus stealing, layout switching or new input interception. Preserve immutable target and existing UI/public wire behavior.

### 3.3 Transport, ownership and recovery

SendInput scan-code backend only; fixed 15-slot bounded stack payload, correct initialized INPUT count/cbSize and existing profile mapping. No new rights, direct undocumented syscall, keyboard hooks, game process inspection, driver, PostMessage substitute, anti-cheat bypass. No musical raw retry or replay on zero/partial/ambiguous/error/timing failure. Journal in-flight before syscall; exact count/error and QPC evidence; scheduler commit and physical journal commit under one writer. Preserve distinction between logical schedule and physical release obligations, proven raw zero handling, partial anomaly terminal behavior, unwind safety, bounded cleanup attempts/backoff, permitted background terminal Up budget and quarantine. No observer owns correctness, no recovery before worker join. Preserve all current cleanup/retirement conditions. Send count is not received count; GetAsyncKeyState no Held observed is not receiver acknowledgement. No broadening of native qualification permissions.

### 3.4 Resources and architecture

Keep tick-domain typed clocks, checked arithmetic, bounded fixed-slot executor, immutable prepared plan, single writer, event + high-resolution timer, interruptible spin. No new allocations or blocking locks in healthy dispatch, no new recurring wakes while clean paused, no worker per key, async runtime in hot path, new global timer-resolution request, registry/HPET/affinity changes, realtime priority, process QoS experiments. Existing fixed spin 1000 us and current MMCSS/thread QoS are control; only Leader can select changed fixed threshold after evidence. No compiler-driven unsafe shortcuts, blanket lint suppression or weakened tests. Preserve panic=unwind, overflow checks and supported CPU baseline. No new dependency by default.

## 4. Target architecture and candidate limits

Keep existing crates and production path. Optimize measured work, not names or file count.

A. Rust compiler-only upgrade: edit canonical rust-toolchain.toml, leave Cargo.lock and MSRV unchanged. Check actual rustc -Vv, Cargo, pin verifier, TLS/RAII teardown, full pinned checks and packaged provenance. Separate compiler from source changes. No cargo update. Record compiler/regression differences and do not edit immutable historical pins.

B. Measurement before optimization: reuse existing production harness/receiver and observer evidence; small test-only instrumentation if missing. Map per-packet stages and calls. Do not create a parallel production backend, giant new qualification DSL or permanently retain experimental scripts without consumer.

C. Foreground/admission: maintain fresh proof; seek duplicated immutable reads, unneeded work or notification mechanisms only after proving call sites and race semantics. Audit Condvar/wait_for_hint vs OwnedEvent including test and public consumers. Retained process liveness remains unless Leader separately changes the contract (not authorized). Correct stale comment about final GetProcessTimes. Inspect modifier five-query cost; no keyboard hook or cached-state substitution. Compare before/after number of actual API calls and healthy-path behavior.

D. Rust-native simplification: evaluate owned/borrowed Windows handle types, safe lifetime boundaries, typestate only if reducing actual complexity; immutable state, cache layout, tick conversion, packet template copying, diagnostic attribution and commit bookkeeping. Keep checked arithmetic, test feature isolation and fixed bitmask. OwnedHandle is a candidate for resource safety, not a promised latency win. Observer queue replacement requires proof of topology and measurable diagnostic need; production observer off, so no presumed benefit. Do not introduce custom allocator, SIMD, custom atomics, SPSC, PGO or new abstractions merely to use language features.

E. System/codegen: use baseline dist Thin LTO, one codegen unit, O3. Instrumentation-based PGO, Fat LTO and fixed spin comparison are experiments only after approved measurements. Native CPU target is lab only, never distributed. Build flags, portability, security metadata and unwind unchanged unless Leader explicitly decides. No new runtime policy switch to retain losing candidates.

## 5. Performance measurement contract

Define D authored onset (or Up floor), W observed wake, E eligibility evaluated, P packet prepared, M modifiers complete, L lease proof, F fresh authority/last gate complete, S pre-call QPC, C completion QPC, K scheduler+journal commit, R_i receiver handler entry. Measure signed S-D, W-D (when actual wait/wake exists), P-E, gate duration and subspans, S-F, C-S, K-C, R_i-S, R_i-C signed, chord first/last and skew max(R_i)-min(R_i), per-key/common hold, counts, losses and cleanup. Do not manufacture W for already-due work, equate call completion to game delivery, subtract unrelated percentiles, or treat CPU time as elapsed time. Preserve raw ticks/frequency and provenance. Timestamp probes alter workload; compare instrumentation off/on, measure QPC overhead and avoid adding per-event production probes. Quantile intervals refer to actual per-event durations; report population and signed values. P99.9 only with >=10000 relevant observations per arm/condition and report uncertainty (otherwise NOT MEASURABLE). Max descriptive, not proof of hard deadline.

Nonphysical API microbench on project-owned foreground window: F1 GetForegroundWindow, F2 + PID, F3 + retained process zero-time liveness, F4 + five modifier queries, F5 actual final gate, F6 actual candidate-to-pre-call mock boundary. Include Down/Up/mixed, mismatch/reject correctness separate from healthy timings, warm and idle/cold sampling, real QPC, no SendInput. Report standalone groups and actual gate spans; do not add medians or infer kernel internals. ETW/WPA separate runs only approved capture scope; classify Running/Ready/Waiting, DPC/ISR/context switches and correlation with C-S; no capture of private inputs, no game instrumentation.

For comparisons use pinned B0 vs C0 (compiler-only) then same-toolchain last accepted baseline vs candidate. Same host/OS build/CPU/power state, receiver, input layout/noncomposition, build flags, workload geometry, diagnostics mode, warm-up and seeds; alternate AB/BA (>=6 pairs when feasible), publish every run and failure, predeclare invalidation, no trimming tails. Widths 1/5/15, 100 ms sparse, dense independent, disjoint mixed, I=H/H+1ms same-key synthetic, long idle, 100/1k/10k chord plans, quiet and reproducible CPU load. Corpus summary offline only: N files, valid/invalid/unsupported, repeats, min and distribution I-H, zero slack, no upload of user songs. No game-specific sampling claims without evidence. Physical ReceiveOnly workload subset and exact run counts to be separately approved; historical closed campaigns are not reusable execution plans.

Use two evidence lanes: observer-off shipping-shaped path for resource/performance, observer-on diagnostic path for attribution. Report CPU thread/process, spin time, wait arms, allocations, observer drops, memory/size/startup as appropriate. Nonphysical benchmark claims cannot stand in for native SendInput or receiver performance. Model or mocked cost clearly labeled.

## 6. Acceptance / rollback

Hard gates: equivalent authored stream/normalized deterministic trace and lifecycle/error obligations, exact packet counts/order, no early musical send/Up, no new allocations or periodic wakes, no new unsafe authority, no regressions in existing regression/independent oracles. No test skipped/suppressed to obtain green. All required local verification and exact-head CI for merge readiness (not prerequisite to Leader review). No release or merge without Owner.

Proposed comparison decision guardrails set by Leader: repeated paired median regression >5% or p99 >10% is an investigation flag, not a pass/fail theorem; compare absolute deltas and baseline repeatability, all runs, load and width; any meaningful worsened tail or correctness regression blocks adoption until resolved. A performance-motivated change needs repeatable improvement outside noise on a named metric with no material harm elsewhere; a simplification-only change may be accepted with equivalent behavior and no material performance regression, showing reduced mechanisms/unsafe surface/maintenance cost. No invented absolute latency SLA. Exact native threshold/worst-case decisions deferred until WP2 data and separate authorized plan. Inconclusive results retain baseline; unsupported lab-only experiments removed. Roll back through explicit revert on same branch, not history rewrite. No performance claims from a PlanOnly or single-run comparison.

## 7. Mandatory deletion audit

Every implementation package includes deletion and consumer migration, not a last-minute cleanup. Enumerate before/after call graph, removed symbols/types/fields/config flags/feature branches/private wrappers/test seams/docs/scripts, all migrated callers and exact git grep/rg searches across tracked Rust/TS/PowerShell/CI/docs. Search semantic aliases and feature combinations; explain every remaining match (historical fixture, independent oracle, active contract, etc.). No parallel legacy implementation, compatibility alias for retired private APIs, abandoned TODO/scaffolding, unused dependency, blanket allow(dead_code)/allow(unused), cfg trick or weakening assertion. Historical evidence stays immutable; preserve public identifiers unless Leader explicitly approves migration. Production lint separate from all-features lint; both required. Test-only experiment either retained with a real approved consumer or deleted, including generated helper code. Audit dead semantic pub code not detected by compiler. Final work package repeats whole-branch audit and archives temporary work orders by immutable links in HISTORY.md per docs/AGENTS.md; do not delete active plan before Leader closeout.

## 8. Authorization boundary

Only nonphysical work (mock, dry-run, source checks, read-only Win32 state queries against controlled project-owned window, build-only, PlanOnly) is authorized by initial dispatch. Actual SendInput, real-input acceptance including ignored tests, native ReceiveOnly and physical benchmark require separate explicit Owner approval identifying machine/boot/session, exact binary/source/receiver, allowed instrument keys, workload/run matrix and stop conditions; no automatic gameplay or game receiver, no game hooks, no raw personal input capture. No override of existing SECURITY.md/runbook. ETW capture only separately approved scope; unavailable evidence is BLOCKED/NOT RUN, not PASS. No remote changes outside the single branch/draft PR, no force push, no merge/release/deploy, no credentials, updater/signing/CI policy changes. No background monitoring promise; Owner returns exact pushed HEAD and PR handoff for Leader review.
