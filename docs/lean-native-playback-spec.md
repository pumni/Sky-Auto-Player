# Lean Native Playback Core — normative design specification

Status: leader design v1, 2026-11-29. Implementation has not started.
Baseline: `0efe856d28e624853a96b83b4f0fb2b9bbc60027`.
Companion: [implementation plan](lean-native-playback-plan.md).
Scope: Windows 11 x64, Rust 1.99.1 (edition 2024), windows-sys 0.61.2, dist profile. Keep dependencies and lockfile unchanged unless leader approves an exception.

## 1. Authority and scope

The owner delegates architecture, behavioral contracts, tradeoffs, acceptance and sequencing to the leader agent. The CLI implementation agent implements approved packages, chooses routine local implementation details, writes tests, performs checks, gathers evidence and pushes commits. It must not independently change timing policy, safety/security invariants, public/wire behavior, concurrency/ownership architecture, qualification gates, dependency/toolchain pins or production constants. Report material discoveries and alternative designs to the leader before implementing them. Read root/scoped AGENTS.md and current contracts; resolve contradictions with leader, never silently override them.

No game-file modification, memory access, injection, input hooks, anti-cheat bypass, global input monitoring, undocumented input transport, privilege escalation or updater/release changes. Physical input tests require separate explicit owner authorization for machine, project-owned ReceiveOnly target and run scope under docs/playback-verification.md; no game as a test sink. The plan itself is not that authorization. No remote release/deployment/merge authority is granted. Do not alter historic evidence or weaken gates to obtain a pass.

## 2. Frozen musical and transport contract

- Absolute authored QPC timeline; checked ceil conversion before Arm; immutable flat onset plan, 15 fixed slots, strict cursor/chord order, one native writer. No replay of attempted onset.
- Hold-only: H = ceil(hold_frames * ceil(1_000_000 / FPS)) + timing margin. Retain current checked rounding semantics. Normal Up eligibility = successful Down completion QPC + H_ticks. No extra G, gap validator, adaptive hold, reorder, lateness compensation or speculative send. Safety cleanup is a distinct path and may shorten a hold.
- Keep current packet construction from pre-materialized scan-code templates into fixed-capacity stack storage; disjoint due Up/Down masks, Up prefix before intact Down chord; one SendInput call per healthy packet, no split or retry of musical onset. Preserve signature, scan-code flags, time=0, error handling, QPC samples, partial/zero insertion classification and fail-closed transport behavior. No normal-path allocation, synchronous logging or IPC per note.
- Retain exact foreground HWND/PID and retained process-liveness proof for ALL musical packets, modifier check for Down-bearing packets, supervisor lease proof for Down/Up/mixed, terminal controls/invalidation near syscall. Cached hints do not authorize input. Windows can switch foreground between check and SendInput; do not claim atomic routing or game consumption. Keep current least-privilege process handle and incarnation binding. Preserve modifier soft-wait/Up independence and timeout semantics.
- Freeze baseline runtime constants: fixed 1000 us pre-spin, 50 ms pre-roll, high-resolution one-shot timer + bounded spin, current MMCSS Games policy/fallback and thread QoS opt-out, process QoS Default, OS-managed affinity. Keep panic=unwind, overflow checks, dist profile. Change only in leader-approved, measured runtime package.

## 3. Focus and pause contract (intentional behavior change)

Replace automatic focus restoration with latched pause and explicit Resume. Worker is authoritative for playback phase; UI reports derived state. Keep existing public status/wire contracts unless leader approves migration (existing paused representation may carry waiting intent through compatible projection). Distinguish requested pause from acknowledged pause and clean journal from pending cleanup.

| Event / state | Required behavior |
|---|---|
| Playing + manual Pause | Freeze timeline once, block new musical dispatch, perform journal-limited cleanup under existing authority; acknowledge according to actual lifecycle |
| Playing + observed loss of exact foreground | Latch Pause immediately on observation; freeze timeline once; block new musical dispatch; retain residual when cleanup withheld |
| Focus restored without Resume | Remain paused; may resolve residual under current original authority, never emit musical Down |
| Resume request while paused, original target not foreground | Record explicit pending intent for current session/pause generation; wait for original target, no auto focus stealing |
| Pending Resume + valid foreground | Verify prerequisites, drain residual, instrument preflight, fresh revalidate control/lease/target and consume intent once; shift epoch and continue current cursor |
| New observed focus-loss edge after restoration/revalidation begins | Invalidate pending Resume intent; require new explicit request |
| Manual Pause while pending | Cancel intent; remain paused |
| Duplicate Resume | Idempotent; cannot resume a newer pause or different session |
| Stop/Skip/Panic/suspend/lease expiry/identity loss | Existing terminal precedence and cleanup; cancel all Resume intent; no retarget |
| Transport/QPC anomaly | Preserve current terminal policy; no replay |

Use session identity and a monotonically advancing pause/intent or equivalent generation fence. An already-background observation must not endlessly invalidate an intent intentionally waiting for its first return. Distinct observed loss after return must invalidate it, including during cleanup/final checks. A callback is asynchronous; preserve observed loss edges across coalescing (A→B→A), not merely latest HWND. Do not claim all physical focus transitions can be observed. Final fresh verification remains necessary. Clean paused worker must wait interruptibly, not spin or periodically arm timers merely to auto-resume. Stop/lease/suspend wake paths must remain prompt.

Clock: represent one continuous paused interval; freeze at first worker-observed pause sample, do not reset on overlapping reasons or pending intent; resume by checked epoch shift only after prerequisites succeed. Compute before mutating; preserve pre-roll and progress/telemetry compatibility. Do not rewind cursor or re-arm cancelled active generations. Retain reason attribution if needed for public telemetry but no second independent timeline authority.

Cleanup: keep existing bounded cleanup budgets, ownership, probe bracketing and terminal background best-effort policy exactly; focus return cleanup is NOT permission to resume. Preserve terminal failure if required evidence is unavailable. Do not broaden keys or change receiver authority. No automatic musical resume, no focus grace timer for auto-resume. Remove obsolete fields/functions/configs/tests and migrate consumers in the same package; do not leave old and new production paths in parallel.

## 4. Supervisor and admission

Use existing foreground watcher (EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT) as wake/invalidation hint. Replace unconditional supervisor sleep with a bounded event-driven wait using existing notifications where practical; wake for control, focus and completion, preserve heartbeat/lease/identity polling/retirement deadlines and watcher-failure polling fallback. Audit predicate publication, event reset and lost wake races; no additional polling thread or global input hook. Keep watchdog and packed lease semantics.

After Arm, immutable validated target binding, keyboard profile, plan and timing configuration are owned by worker. Prefer consolidating existing structs and private construction to adding typestate frameworks. Separate mutable invalidation/control state from immutable identity. Remove only provably redundant internal owner/stamp/Option checks; retain fresh external verification and cleanup proof. Keep early rejection and final race checks, current packet kind asymmetry, all test seams and assembly audit boundary (inline(never)) unless explicitly approved. No assumption that check/use is atomic.

Shared control classification: distinguish fast dispatch-blocked predicate from terminal cause classification; preserve existing precedence, reason codes, ordering and one-way terminal latches. Packed control word is experimental, not mandatory; prove concurrent writers and memory ordering, and keep only if useful. Do not merge power or lease into it merely to save loads. UI/diagnostic readers do not own transitions.

Telemetry: preserve all correctness counters, QPC boundaries, hold eligibility, required evidence and public/wire contracts. Move only presentation/derived projection/counter copying out of pre-call and per-packet work when proven safe. Baseline already defers unit conversion; do not duplicate it. Keep live publication cadence and failure evidence. No background telemetry framework or new dependency.

## 5. Finalization and ownership

Preserve single terminal finalizer and catch-unwind behavior. Journal before syscall; distinguish confirmed active, uncertain, failed release, in-flight and needs-probe. Do not rewrite masks just to save bytes. Only journal-owned keys may be released; no replay after anomaly, no clearing uncertain state from absence of evidence. Preserve bounded four-call worker drain, one background terminal best-effort Up policy, no repeated Up for probe-only, one raw Up per post-join recovery attempt, original authority before/after observation, and residual on Held/Inconclusive/drift. Preserve exact current scope/limits from owning contract.

Join before retirement or recovery handoff; terminal publication is not a join fence. Only clean verified release (or existing NotRequired proof) permits successor, otherwise quarantine persists with original residual. No concurrent recovery and worker; stale session callbacks cannot mutate successor. Keep existing journal representation, recovery and quarantine architecture baseline; simplify handoff only if independently justified and leader-approved. No unrelated join polling refactor.

## 6. Measurement and IME

Existing WinForms ReceiveOnly is correctness oracle; keep it and historic fixtures/profiles unchanged. Add test-only native Rust minimal receiver using project-owned Win32 window, fixed/preallocated buffer with bounded overflow detection, QPC observation at message dequeue/handler entry as appropriate, decode direction/scan/extended/VK/message/flags and optional extra info, export after run; no per-event allocations, mutex, periodic UI work, file I/O or consumer thread in minimal path. Record invalid observations, unexpected events and overflow; bounded settle/drain, no success for missing data. Maintain sender authority and fixture identity gates. Minimal receiver is a diagnostic comparator, not replacement acceptance oracle. New versioned protocol/profile for changed semantics, preserve historic readers. Do not add production crate or dependencies if existing test binary target suffices; leader resolves any new security surface or runner authority.

Measure D authored, W wake, S pre-call, C sender completion, R first/last receive, per-key/common hold and skew, missing/extra events, CPU/spin/wakeups, lifecycle latency. C-S is sender envelope, not pure kernel cost; R<C possible; QPC cross-thread ordering has tick uncertainty. No claim of Sky gameplay success from ReceiveOnly. IME run with missing events stays FAIL, not evidence of lost Windows events. Advisory only: target thread HKL at Arm/explicit Resume or user help; HKL is not proof of active IME, never silently change keyboard layout or block unsupported HKL. No new per-packet IME calls. Leader decides whether advisory UI is warranted after characterization.

## 7. Acceptance invariants

- Zero normal allocation, no early normal Up, no duplicate/replayed attempted onset, strict chord parity in uninterrupted runs, intact batches, no unexpected/missing events in valid controlled runs.
- Latched observed loss, no automatic resume, stale/pending intent cancellation, clean and residual pause cases, pre-roll and overlapping pause reasons, stop during wait/cleanup, no new musical sends after accepted terminal state. Preserve unavoidable OS race limits.
- Preserve zero/partial send, panic before/after syscall, post-send QPC failure, original owner invalidation, modifier and lease behavior, residual quarantine, join-before-successor and bounded recovery tests.
- Keep independent oracles, no new production allocations/dependencies/settings/parallel legacy paths, no deletion of historical evidence.
- Static and mock evidence are not native qualification. Performance thresholds fixed by leader BEFORE comparing candidates; no cherry-picking. Report failure, missing data and confidence limits. Final merge gate remains cargo xtask check all and required CI at exact final SHA, plus authorized applicable native evidence or owner/leader documented blocker; never mark skipped as passed.

## 8. Explicit non-goals

Release gap, gap-risk validation, adaptive hold/calibration, reordering, compensation, multi-threaded sender, all-mask cache, global input monitoring, hard affinity, realtime process priority, replacement raw sender, new state-machine framework, broad security changes, wholesale Prepare rewrite, arbitrary mask consolidation, dependency upgrades, gameplay testing as qualification.

## 9. References

Owning contracts: SECURITY.md, docs/playback-engine.md, docs/playback-verification.md, docs/ci-validation-topology.md, root/scoped AGENTS.md. Windows API limits: [SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput), [SetWinEventHook](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwineventhook), [QPC](https://learn.microsoft.com/en-us/windows/win32/sysinfo/acquiring-high-resolution-time-stamps); [Rust JoinHandle](https://doc.rust-lang.org/std/thread/struct.JoinHandle.html).
