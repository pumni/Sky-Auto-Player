# SPEC — Lean Playback Engine: workload-driven simplification

**Status:** Binding Leader technical specification for this refactor; execution authority is limited to the current package dispatch. No merge, release or physical-input authorization.  
**Baseline:** `pumni/Sky-Auto-Player` commit `6aa35c8802fbb26b59c44c2eb43b85db4fdf5bba` (2026-12-08).  
**Companion:** `sky-lean-playback-implementation-plan.md`.  
**Language:** English, matching the repository engineering documents.

## 1. Problem and outcome

Sky Auto Player is a 15-key, fixed-pulse music player, not a general-purpose input framework. Its workload is low-rate, but deadline accuracy, input ownership and cleanup are important. This change reduces production complexity without changing the accepted musical and safety contracts. A smaller implementation with equivalent native and gameplay results is success; a latency gain is optional until measured.

The owner's experimental observation (60 FPS: holds below 16,667 µs increasingly miss notes) supports the existing FPS-derived hold heuristic; it is not a proof of the game's internal polling algorithm. Preserve the heuristic and user margin. Do not introduce a release-gap subsystem.

## 2. Evidence and scope

| Evidence | Result | Limit |
|---|---|---|
| Attached Renai Circulation JSON | SHA-256 `3628b099fcb08fac557d4da2b6226c263590e620c971b02d497aa3d98cb0ad96`, matches catalog entry; 2,202 notes, 1,085 onset groups, 14 keys, max chord 4, 125 ms minimum inter-onset and same-key interval, 66 repeats at that interval | Parsed attachment independently, not Rust engine or Windows execution |
| Pinned catalog inventory | 153 records, 79,174 physical onset groups, 130,844 repeats, 0 impossible and 0 zero-slack repeats at inventory policy; max chord 7; minimum slack 58,333 µs | Committed derived inventory, not a fresh run of the 153 source files |
| Inventory generation policy | 60 FPS, one-frame, **zero margin**, H=16,667 µs | Historical WP1 report states H=17,167 µs for its corpus summary; same aggregate slack appears in pinned inventory. Use inventory's explicit zero-margin policy; do not silently merge the two claims. |
| Same-key repeat lower bound | 75,000 µs inferred from minimum inventory slack + H; approx 68,182 µs at tempo 1.10; Hmax=53,001 µs, nominal slack ~15,181 µs | Analytical extrapolation; rerun canonical planner for actual supported settings, not a guarantee for arbitrary imports or runtime |
| Overlap evidence | 6 catalog rows with max_polyphony > max_chord_size; e.g. Doraemon -ukm (3 vs 1), Jingle Bells (4 vs 2), The Scientist (3 vs 1) | Inventory metrics; sufficient reason to retain overlapping chord support, not a fresh per-sheet decode |
| Prior PR #713 / WP5 | Synthetic paired D/E evidence did not establish robust source speedup; 1000 µs retained after 250/500/1000 µs comparison | Mock, not physical SendInput or gameplay |
| Current effective runtime policy | Production profile disables observer and packet ring by default; strict diagnostic and mock profiles enable observer | Do not claim default production is running the detailed observer; baseline live summaries and worker forensics are separate |

At default 60 FPS H=17,167 µs, Renai has nominal same-key slack 107,833 µs. In ideal isolated pulses it needs 2,170 calls and 4,404 INPUT records in ~246.5 s. Its fastest supported setting still has inter-onset gap about 113,636 µs, larger than Hmax. Real stalls can create overdue work even in sparse music.

Production settings remain: FPS `[30,60,90,120,144,165,240]`; hold `[1,1.25,1.5]` frames; tempo `[0.90,0.95,1.00,1.05,1.10]`; margin 0–3000 µs in steps of 100 (default 500). Do not broaden or narrow support; API internals accepting other inputs are not automatically new product features.

## 3. Binding invariants (MUST)

### Musical timing

- Absolute QPC timeline: `D_i = epoch + ceil(onset_us_i * frequency / 1e6)` with existing checked arithmetic and scaling/rounding. Prepare materializes QPC ticks once; no cumulative relative sleep drift.
- `T=ceil(1e6/FPS)`, `H=ceil(hold_frames*T)+margin`; `H_ticks` is ceil-converted once. `U_k=down_completion_qpc+H_ticks`. Up is eligible only at/after U_k; safety cleanup is a distinct path and may release earlier.
- Down onset order and intact chord semantics unchanged; preserve exact existing slot ordering within the Win32 packet, not an assumed JSON order. Preserve mapping, deduplication, legacy compatibility and supported versioned sheet planning.
- Keep 15 independent slot release deadlines, active mask and one chord cursor. Disjoint due Up and Down may share one packet, Up first; overlapping directions prohibited. A repeated key cannot be pressed until its previous Up commits. No G/minimum release gap, no phase synchronization, no new late-event/drop/catch-up policy. `I < H` remains rejected for physical plans; `I == H` remains valid with zero nominal slack.
- Preserve pause epoch rebase, pre-roll, modifier soft wait and independent due Up behavior. Do not replay attempted musical onsets after anomalies.

### Windows authority and physical side effects

- SendInput is the sole physical keyboard transport; preserve scan codes, key-up flag, signature, one raw call per musical attempt, initialized fixed packet storage, and evidence of requested/inserted counts. No alternative transport, hooks, injection, forced focus, privilege escalation or anti-cheat bypass.
- Keep fresh exact foreground HWND/PID and retained process-liveness proof, target/owner invalidation, final control, required lease and Down modifier checks, including fresh Up-only re-admission on mixed modifier rejection. WinEvent remains hint only. No claim of atomic foreground routing (TOCTOU remains).
- Journal in-flight obligation before syscall; preserve full/partial/zero/unknown and QPC-failure behavior, scheduler/journal commit ordering, unwind and bounded cleanup budgets; distinguish needs_up from needs_probe. Only journal-owned keys may be reconciled. Do not treat GetAsyncKeyState or SendInput return as game acknowledgment.
- Preserve single writer, worker join before recovery, quarantine, source/session/generation fences, power/suspend, explicit Resume after focus loss, fail-closed native timing/authority errors, and no physical transport for dry-run. Do not change safety policy just because workload is sparse.
- Keep fixed 1000 µs production pre-spin, minimum preroll 50 ms, QPC, high-resolution interruptible waiter, existing priority/QoS and dist/toolchain settings. Native qualification remains separately authorized and unresolved.

## 4. Required change A — Remove modeled executor simulation from production Prepare

### Current chain
`NativePlaybackService::prepare_with_cancel` (session/preparation.rs) compiles a schedule, materializes physical QPC plan and invokes timing advisory for the base and relevant variants. `timing_advisory.rs` runs ideal/reference/stress scenarios through the executor with assumed sender costs; results feed `GenerationTimingAdvisoryDto`, `DispatchModelScenarioDto`, `DispatchModelStatus`, generated TS, mock bridge and `TimingAdvisory.tsx`. This is diagnostic, not musical admission, but the UI really consumes it; it is not dead code.

### Target
- Remove production modeled scenario execution, its UI section, synthetic costs, model-specific statuses/work accounting/limits, and DTO fields whose only consumer is that model. Keep or move the small nominal advisory that reports per-variant canonical generation counts, H, I-H, repeat/zero-slack counts, and meaningful unavailable status. Do not conflate raw authored groups, canonical chord groups, note records and physical generations. Keep conversion-loss confirmation, risk/admission decisions and actual variant fingerprints.
- Preserve cancellation/source fencing, memory bounds for retained prepared plans, dry-run unavailable semantics, current recommendation policy and one canonical plan owner. Remove model-only capacity accounting but not real allocation budgets; no duplicate estimator kept for compatibility.
- Regenerate bindings using existing generator; update native serialization, mock, UI, tests, current docs and consumers in one vertical change. Historical fixtures/evidence stay immutable. If a real external consumer requires compatibility, record the product decision rather than silently breaking it. Model tests may be removed with the model; keep independent scheduler correctness tests, not a second simulator unless there is an actual developer consumer.

**Acceptance:** valid and invalid physical/dry-run decisions, canonical schedule masks/ticks, actual variant identity and admission behavior unchanged; latest-intent cancellation and no stale publish preserved; no production call to modeled scenarios; UI no longer reports imagined transport latency. Reduce Prepare work/complexity; do not claim SendInput latency gain from this change.

## 5. Required change B — Separate physical eligibility from diagnostic projection

### Current evidence
`executor.rs`: `select_at` determines masks and eligibility, `project_send_timing` computes nominal Up attribution, but `evaluate_at` always calls both for Send. `dispatch_loop.rs::prepare_dispatch_candidate` validates Up summary and optionally captures per-slot timing. Missing/mismatching summary causes dispatch failure before raw send. `dispatch_candidate` has a separate final admission/transport/scheduler-journal commit boundary. `worker.rs::PendingProductionForensics` already defers some work. `EffectiveRuntimePolicy` has observer/ring off by default for Production, so rewriting all observer code would not be a default-path speedup.

### Target
- Give executor one pure eligibility implementation yielding `Wait`, `Send`, `Finished`. The send intent carries actual masks, chord identity if needed, and authoritative not-before floors, with no nominal-Up diagnostic requirement for ordinary sending. Preserve typed QPC, checked arithmetic and actual floor evidence. Keep `select_at` or equivalent as the only selector; no duplicate scheduler or special sparse fast path.
- Move nominal attribution and rich observer projection away from deadline-to-syscall whenever it is not a required execution invariant. Capture minimal origin/floor evidence **before state mutation** where necessary (after Up commit its origin/deadline disappears). Derive richer observations after healthy commit or on existing observer path, and handle partial/error and cleanup evidence without reading cleared state. Mixed packets must retain independent Down and Up targets/floors; never use a combined minimum as Down lateness.
- Production requires no observer-only per-slot representation or telemetry success for a musically and physically valid send. Distinguish actual execution integrity failures (still terminal) from missing optional observation (explicit unavailable/dropped; not false zero). Strict diagnostic/qualification behavior must remain compatible or be explicitly migrated and requalified. Do not simply suppress errors in current qualification oracles.
- Keep in-flight journal before syscall and existing scheduler->journal commit ordering. Preserve `#[inline(never)]` auditable boundary until assembly audit migration is justified. Do not move fresh authority before waiting. No additional allocations, locks, blocking sends, formatting, syscalls or dynamic scheduling on healthy precision path.

**Acceptance:** deterministic baseline/candidate equivalence for complete healthy and injected fault sequences, same masks/order/eligibility/cursor/release outcomes, no allocation, no duplicate production selector. Observer-on/off behavior and qualification evidence semantics remain accurate. Native performance improvement is not assumed.

## 6. Conditional simplification C — Consolidate diagnostics, not blanket deletion

Default Production does not spawn the detailed observer or packet ring. The worker-side `ProductionHoldForensics` has 15 anchors and consumes sender timestamps without additional QPC, allocations or locks; retain its independent hold/transport evidence and essential live status by default. `observer.rs` has a bounded queue (64), per-slot pool and a 1 ms idle sleep in its diagnostic consumer. The latter is a possible diagnostic-mode inefficiency, not a default production bottleneck.

Before further deletion, inventory consumers in worker/snapshot/telemetry, shell DTO/diagnostics/presentation, generated bridge, acceptance binary, scripts and historical schema readers. Only delete a metric if it is not used for execution, safety, live UI, or current qualification—or migrate the real consumer explicitly. Keep required telemetry schema/version behavior and missing-data accounting; historical reports are never reinterpreted as current evidence. Raw trace/post-playback reduction is an optional replacement only if it can preserve all required evidence, bounded memory, non-blocking producer and explicit losses, with lifecycle/epoch/origin evidence. Do not add a second trace framework or duplicate ring alongside the existing one.

No forced removal of observer, health windows, forensics, or compatibility APIs in this iteration. Promote an identified deletion only if a complete vertical consumer migration is small and justified; otherwise leave unchanged. This prevents a new telemetry rewrite from becoming the next overengineering project.

## 7. Conditional simplification D — Preparation representation

`song/schedule.rs` uses BTreeSet, two HashMaps and BTreeMap, despite a 15-key domain. A single ordered grouping pass and fixed last-onset array can simplify preparation. This is not a runtime latency fix. First verify input ordering of every call to `build_schedule_from_scaled_onsets` (legacy and versioned planner), duplicate/source-index semantics, authored/canonical key ordering, rounding, error behavior, warnings, fingerprints and memory/cancellation contracts. Use a stable sort if ordering is not guaranteed; retain existing public DTO and key mapping, avoid a broad parser rewrite. Replace only redundant intermediate structures and preserve golden fixture outputs. Defer if benefit is small or representation changes spread across unrelated features.

## 8. Explicit non-goals

No sequential-only executor, sparse/dense dual backends, release-gap policy, adaptive timing, new scheduler framework, new thread-per-key, new queue for general dispatch, affinity/MMCSS/QoS/toolchain retuning, all-at-once lifecycle rewrite, input driver, extra production simulator, generalized performance framework or new public feature. No changes to song assets/settings/defaults. No blanket deletion of public standalone sleeper (prior audit found uncertain compatibility). No new physical benchmark or game execution without owner authorization.

## 9. Measurement and acceptance

1. Separate functional equivalence, source simplification, sender performance, Windows delivery and game note accuracy. A successful SendInput count is insertion evidence, not consumption. Windows input is queued; QPC is a clock, not a scheduling guarantee.
2. Use existing no-allocation, independent executor oracle, direct dispatch, startup, lease, cleanup/backoff, pause/resume, focus, modifier, suspend, partial/zero send, clock failure, quarantine, join, UI/IPC and assembly/architecture checks. Test H-1/H/H+1, disjoint overlap, mixed order, overdue work, no-wait/no-wake, focus A-B-A, interrupt while spinning/waiting, failure between transport and commit.
3. Run attached file and canonical corpus through existing planner; compare normalized musical plans and admission, not only counts. Sweep supported FPS/hold/tempo/margin endpoints plus any known boundary, no new permanent harness if existing fixture tools suffice. Record source/config/hash.
4. Native paired A/B on same Windows host, exact SHA/toolchain/dist build, same FPS and receiver/load, alternating run order. Existing harness first; owner-authorized project-owned receiver and gameplay separate. Report down authored lateness, pre-call minus actual eligibility, wait/wake lateness (only observed wakes), SendInput duration, hold-floor violations, interval error, note loss/duplication, CPU and game frame pacing; p50/p95/p99/max per run, optional p99.9 only with adequate samples, missing/dropped counts and paired ranges. Do not pool mixed Up/Down or impute zero. WPR/WPA CPU Usage (Precise) only if diagnosing actual scheduling stalls; not a new product dependency.
5. Proposed decision rule: zero functional/safety regressions; no early musical release, no unauthorized writer, no replay, no extra allocation. Compare sender/receiver metrics against baseline with tolerances chosen from repeatability before candidate runs. A smaller implementation with no material regression is accepted; if evidence is inconclusive, do not claim speedup. No invented absolute native latency SLA. Existing native G3 is OPEN; use established qualification gates, not a parallel gate system.

## 10. Source anchors and external references

All repository paths below use the baseline SHA above unless stated otherwise.
- [Playback contract](https://github.com/pumni/Sky-Auto-Player/blob/6aa35c8802fbb26b59c44c2eb43b85db4fdf5bba/docs/playback-engine.md), [verification](https://github.com/pumni/Sky-Auto-Player/blob/6aa35c8802fbb26b59c44c2eb43b85db4fdf5bba/docs/playback-verification.md), [PR #713](https://github.com/pumni/Sky-Auto-Player/pull/713), [WP5](https://github.com/pumni/Sky-Auto-Player/blob/6aa35c8802fbb26b59c44c2eb43b85db4fdf5bba/docs/evidence/lean-native-input-engine/WP5.md), [Dispatch07](https://github.com/pumni/Sky-Auto-Player/blob/6aa35c8802fbb26b59c44c2eb43b85db4fdf5bba/docs/evidence/lean-native-input-engine/Dispatch07.md).
- [Inventory](https://github.com/pumni/Sky-Auto-Player/blob/6aa35c8802fbb26b59c44c2eb43b85db4fdf5bba/docs/song-curation/inventory.json), [inventory generation policy](https://github.com/pumni/Sky-Auto-Player/blob/6aa35c8802fbb26b59c44c2eb43b85db4fdf5bba/docs/song-curation/README.md), [historical WP1 report](https://github.com/pumni/Sky-Auto-Player/blob/48b9a8d00455eb255c8196d0b6652f8e39534c41/docs/evidence/lean-native-input-engine/WP1.md#offline-corpus).
- [executor.rs](https://github.com/pumni/Sky-Auto-Player/blob/6aa35c8802fbb26b59c44c2eb43b85db4fdf5bba/crates/sky_dispatch_core/src/executor.rs), [dispatch_loop.rs](https://github.com/pumni/Sky-Auto-Player/blob/6aa35c8802fbb26b59c44c2eb43b85db4fdf5bba/crates/sky_player/src/engine/worker/dispatch_loop.rs), [packet_send.rs](https://github.com/pumni/Sky-Auto-Player/blob/6aa35c8802fbb26b59c44c2eb43b85db4fdf5bba/crates/sky_dispatch_win32/src/input/tracked/packet_send.rs), [effective_policy.rs](https://github.com/pumni/Sky-Auto-Player/blob/6aa35c8802fbb26b59c44c2eb43b85db4fdf5bba/crates/sky_player/src/engine/config/effective_policy.rs).
- [Prepare](https://github.com/pumni/Sky-Auto-Player/blob/6aa35c8802fbb26b59c44c2eb43b85db4fdf5bba/apps/desktop/src-tauri/src/native_runtime/playback/session/preparation.rs), [timing advisory](https://github.com/pumni/Sky-Auto-Player/blob/6aa35c8802fbb26b59c44c2eb43b85db4fdf5bba/apps/desktop/src-tauri/src/native_runtime/playback/timing_advisory.rs), [TimingAdvisory UI](https://github.com/pumni/Sky-Auto-Player/blob/6aa35c8802fbb26b59c44c2eb43b85db4fdf5bba/apps/desktop/src/components/player/TimingAdvisory.tsx).
- Microsoft: [SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput), [QPC](https://learn.microsoft.com/en-us/windows/win32/sysinfo/acquiring-high-resolution-time-stamps), [high-resolution timer](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-createwaitabletimerexw), [input queue semantics](https://devblogs.microsoft.com/oldnewthing/20140213-00/?p=1773), [WPA CPU analysis](https://learn.microsoft.com/en-us/windows-hardware/test/wpt/cpu-analysis).

**Limitations:** Git clone/network DNS unavailable in research runtime; source and inventory read via GitHub integration, not an exhaustive checkout/call graph. No code changed, Rust/Windows tests or physical qualification run by this research. Existing evidence is cited, not reproduced. Leader decision D01: remove the user-visible illustrative modeled advisory, including internal Rust/TS wire fields that exclusively serve it, in WP1. Preserve real nominal metrics and admission. This is an intentional internal product change within the owner's requested simplification. External compatibility ambiguity and any other material behavior/schema change must be escalated, not decided by the implementation agent. No claim that the old G3 is closed or that this plan improves measured latency.

## 11. Binding change control and deletion requirements

- D01: the model is deleted end-to-end, not moved behind a feature, renamed, left as an unused helper, or replaced by a new simulation. A test-only independent oracle that actually verifies scheduling behavior is distinct from a retired model; preserve it.
- D02: retain a single 15-slot Hold-only executor and one physical writer. No new timing policies, release-gap or fast-path fork. Preserve exact musical ordering, eligibility and error semantics, including zero-slack repeats.
- D03: production observer is already off by default; preserve existing essential counters and qualification evidence. For the dispatch work, separate required execution data from optional attribution without silently changing an error classified as safety/transport integrity. Leader must adjudicate uncertain classifications.
- D04: no permanent parallel architecture, legacy DTO alias, transitional wrapper without a live consumer, dead feature flag, unused dependency, suppression of dead-code warnings, disabled test, or abandoned experiment. Delete replaced implementation and migrate every live caller in the same package. Historical immutable evidence is not dead code. Public API whose external usage is uncertain is an escalation, not permission to delete.
- D05: source acceptance, native qualification and merge readiness are distinct. Review at pushed SHA immediately without waiting for hosted CI. Existing exact-HEAD checks/CI and authorization remain required for merge readiness. Neither agent merges/releases in this work order.
- D06: only Leader decides architectural alternatives, expanded scope, semantic changes, performance tolerance, compatibility, gate changes or whether to proceed. Implementation agent may choose routine local coding details within approved contract, not alter the contract. If blocked, finish unaffected authorized work and report with options. Do not self-authorize a later package.
- D07: no physical SendInput, ReceiveOnly launch, gameplay automation, forced focus, signing, credential handling, releases, or deployment under the initial source-only work order. Compile-only real-input acceptance checks are permitted. Existing AGENTS.md, SECURITY.md and release authority apply. Any native execution requires separate explicit owner authorization with scope/machine/receiver.
- D08: rollback by a normal revert commit on the single branch with Leader instruction, not by retaining old runtime code or force-pushing. No edits to owner worktree, no new branch, no unrelated changes to dependencies, compiler, settings, song assets or other features.

The plan and PR Conversation are the coordination surface; current owning docs must reflect implemented behavior at each package closeout. Historical documents retain their revision-bound meaning. At final closeout, archive these work orders via the established history convention if appropriate; do not establish another permanent active authority alongside playback-engine.md.
