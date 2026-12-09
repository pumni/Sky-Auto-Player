# Implementation plan — Lean Playback Engine

**Status:** Leader-controlled implementation plan. Immutable B0 `6aa35c8802fbb26b59c44c2eb43b85db4fdf5bba`; companion [SPEC](sky-lean-playback-spec.md) is normative. Sole branch `refactor/workload-driven-playback-simplification`. Only WP1 (P0 + P1 together) is initially AUTHORIZED by the Leader dispatch in the coordination PR; subsequent packages LOCKED. No merge, release or physical input. Do not disturb owner worktree.

## Approach

Keep the number of packages small: baseline/equivalence, remove modeled Prepare, decouple precision diagnostics, verify. Conditional cleanup only where there is a real deletion; avoid establishing another permanent review/evidence framework. Each implementation commit must be independently testable. No new runtime backend or second permanent executor. Use existing tooling; no new dependency unless separately justified.

## P0 — Baseline and deletion/consumer inventory

1. Confirm current `main`, clean target worktree, actual pinned Rust/Bun, lock and manifest; if baseline differs, review delta and update spec explicitly. Read `docs/playback-engine.md`, `playback-verification.md`, architecture/security contracts and PR #713 closeout. Native G3 remains OPEN, not inherited as pass.
2. Run existing source-only checks and `cargo xtask song-audit inventory --output-dir <external-dir>`. Record exact SHA, config, toolchain, commands/exits, skipped/ignored cases. Compare attachment SHA and catalog source. Enumerate same-key intervals, adjacent chord gaps and overlap for actual planner outputs at supported tempo/FPS/hold/margin bounds. Preserve inventory schema unless necessary; transient script/analysis preferred to another permanent production subsystem.
3. Search all consumers (e.g. `rg -n 'GenerationTimingAdvisoryDto|DispatchModelScenarioDto|DispatchModelStatus|timing_advisory|analyze_timing_variant|project_send_timing|UpSlotTimingSummary|ProductionHoldForensics|PendingProductionForensics|ObserverRuntime|production_forensics_available' crates apps scripts docs xtask .github`). Include generated bindings, public exports, fixture/schema readers and capacity accounting. Mark each consumer: execution/safety, live UI, qualification, historical, or removable; note if external API compatibility uncertain.
4. Freeze baseline golden inputs/outputs via current production paths, canonical bitmask/ticks and failure transitions. Include Renai and overlapping examples, same-key H-1/H/H+1, Up/Down mixed, long rest, zero/partial/inconclusive transport, timing errors and lifecycle. Reuse `executor_properties`/existing `ProductionDispatchTestHarness`. Baseline instrumentation cost is not real SendInput evidence.

**Exit:** reproducible source-only baseline; list of actual consumers and deletion candidates; Leader D01 authorizes removal of modeled UI as the intended product simplification; no modification to public timing support. Any failed baseline tests remain recorded; do not weaken tests or relabel G3.

## P1 — Remove production modeled Prepare simulation (first vertical change)

**Main files:** `apps/desktop/src-tauri/src/native_runtime/playback/timing_advisory.rs`, `session/preparation.rs`, `session/prepare_capacity.rs`, `commands/dto/playback.rs`, native tests, `apps/desktop/src/components/player/{TimingAdvisory,PlaybackAdmission}.tsx`, generated TS, `mockBridge.ts`, affected UI tests, docs.

- Trace base/recommended/dry-run variants and retain correct canonical plan identity, source/cancellation and actual capacity checks.
- Replace modeled advisory with existing or minimal nominal summary, keeping meaningful unavailable/dry-run and conversion loss semantics. Eliminate scenario cost simulation, model statuses, scenario-specific work estimates and their real UI/IPC consumers together. Keep simple I-H analysis; retain model code only in tests if an independent real correctness consumer needs it, otherwise delete. Do not replace it with an alternate model.
- Regenerate typed bindings with existing generator; update mock and actual UI; do not hand-edit generated files. Migrate model-only internal DTO contracts intentionally (Leader D01), historical evidence unchanged.
- Preserve prepared IDs, fingerprints, decision semantics, settings/generation fences, cache budgets and cancellation. No fallback to stale model results.

**Tests:** existing preparation cancellation/recommendation, start_prepare, DTO/binding and UI admission tests; valid/invalid physical and dry-run variants; same compiled musical output and admission. Compare Prepare time/allocations before/after if feasible; no claimed dispatch gain. Run owning native and frontend checks and document removed symbols/consumers.

**Rollback:** revert vertical change if actual musical plan or admission behavior changes unintentionally. No compatibility shim unless actual consumer needs one and owner approves.

## P2 — Decouple dispatch intent from optional diagnostic projection

**Main files:** `crates/sky_dispatch_core/src/executor.rs`, `crates/sky_player/src/engine/worker/dispatch_loop.rs`, `worker.rs`, `worker/dispatch/{observation,observer,hold_forensics}.rs` and only necessary related tests/exports. No required raw transport rewrite.

1. Identify actual scheduling fields vs nominal reporting fields. `select_at` remains single authority for due masks/floors. Expose minimal execution decision (typed QPC, required floors, chord index/identity) through existing API or smallest cohesive refactor. Do not maintain a separate production selection algorithm.
2. Before mutating slot origins/deadlines, preserve minimal evidence needed to reconstruct observations. Move nominal projection behind observer need or after send/commit when safe, preserving independent Up and Down origins, mixed Up-prefix admission and error paths. Avoid diagnostic-only precondition failures in ordinary production while retaining real structural/safety failure checks. Preserve public behavior or explicitly migrate consumers; retain qualification observer oracles.
3. Keep all final authority checks and `#[inline(never)]` audit contract; keep initialized packet buffer, raw sender and journal in-flight/commit order. Do not pre-stage a speculative packet across wait or move authority checks earlier to save time. No allocations or extra synchronization in healthy path.
4. Preserve existing lightweight production hold forensics and terminal counters; only remove duplicate calculations after checking current qualification consumers. Production observer/ring already off—do not add a new raw buffer by default. If diagnostic-only errors change outcome semantics in strict qualification, document and require explicit approval; do not swallow evidence errors.

**Tests:** existing independent executor property oracle; production-direct dispatch and no-allocation (including mixed), actual QPC floor and exact onset order; modifier blocks Down while due Up proceeds; same-key repeat requires successful Up; partial/zero/clock failures and panic between journal and commit; observer on/off, queue overflow, explicit missing attribution, terminal cleanup with unresolved journal. Compare baseline/candidate healthy packet masks and deadline behavior plus error/lifecycle results using identical synthetic timestamps. Native performance remains unproven until P3.

**Stop condition:** if moving diagnostic work requires a second complex scheduler, replay framework or broad telemetry schema rewrite, revert that experiment; retain current selector and deliver P1 alone. Keep candidate small and reviewable.

## Optional small changes (only after P1/P2 correctness)

- Preparation: replace redundant BTreeSet/HashMaps/BTreeMap with ordered grouping/fixed last-onset array where caller order and output equivalence can be demonstrated. Preserve existing parser semantics, dedup, stable ordering, checked rounding, golden outputs and source identities. Do not combine with changing risk/admission policy.
- Diagnostics: prune demonstrably unconsumed production projections or diagnostic-only duplication across Rust/TS. For observer polling or raw trace reorganization, require actual diagnostic mode evidence/consumer need and migration plan. Prefer no change if it adds infrastructure. No obligation to hit a line-count target.
- Lifecycle: no rewrite; consolidate a duplicated helper only if same invariant, same owner and independent tests preserved. Do not reduce supervisor/lease/focus checks, release budget or join fence based on timing slack.

Each optional change separate and revertible; omit by default if not necessary to reach SPEC goals.

## P3 — Verification and acceptance

### Source-only (run before physical qualification)
Use repository's current documented commands; examples at baseline:

```powershell
node scripts/rust-pin.mjs verify
cargo fmt --all -- --check
cargo xtask check rust
cargo test --locked --manifest-path Cargo.toml -p sky_player --features test-support --test rt_dispatch_no_alloc -- --test-threads=1
cargo check --locked --manifest-path Cargo.toml -p sky_player -p sky_dispatch_win32 --all-targets --features sky_player/real-input-acceptance
cargo xtask check desktop
pwsh -NoProfile -File scripts/test_qualify_dispatch_core_contracts.ps1
cargo xtask check all
git diff --check
```

`cargo check` with real-input feature is compile-only. Existing static/architecture/assembly/security/supply-chain/desktop binding checks remain canonical. Check test counts and exit codes; no zero-test false green; preserve ignored test rationale. If existing exact-source gates must be updated because diagnostic representation changed, revise only the moved contract and retain independent behavioral oracle. Do not weaken safety to pass a source guard. No claim of full gate pass if only subsets ran.

### Native (separately authorized, existing qualification route)
- Baseline and candidate exact SHA/binary hashes; identical `dist`, same Windows build, QPC frequency, hardware, priority, pre-spin, power settings and receiver. Alternate paired A/B and B/A sessions. Use repeatability to predeclare regression tolerances. Existing project-owned receiver and native acceptance workload first; no automatic game focus/input in unattended CI.
- Workloads: Renai 1× default, selected overlapping catalog song, supported worst hold/tempo setting, existing mixed/zero-slack safety fixtures; quiet and bounded load. Controlled receiver observes event/state sampling separately. Owner-supervised authorized game testing compares lost/duplicate notes and timing/frame pacing. Avoid making FPS setting equal to proof of sampling or game acknowledgment.
- Per-run p50/p95/p99/max: down pre-call minus authored onset; sender pre-call minus actual eligibility; wake error for actual wakes; SendInput duration; hold violations; interval error; CPU/receiver frame pacing; sample counts/missing/drop; p99.9 only with enough observations. Do not combine Up-only with Down, or treat no-wake as zero. Analyze paired differences/ranges; if large noise, no gain claim. Reuse existing telemetry/acceptance; WPR/WPA only if investigating unresolved bottleneck.
- Existing native G3 remains OPEN until established qualification runbook is satisfied. Do not invent replacement gate or call it closed because the source is simpler. Source-only closeout may be useful but distinct from release readiness.

## Definition of done

| Requirement | Evidence |
|---|---|
| Hold-only, FPS and production options unchanged | Plan equivalence / config tests |
| No modeled scenario in production Prepare | Source/consumer search, updated bindings/UI and tests |
| Single scheduler, diagnostic-only projection no longer gates ordinary healthy physical eligibility | Code review, deterministic tests and no-allocation |
| No change in authority, journal, cleanup, lifecycle, native timing requirements | Independent existing fault/race tests and documented audit |
| Smaller product complexity | Deleted model/unused fields/callers; no parallel replacement implementation |
| Performance non-regression | Same-host paired native evidence under agreed tolerances; otherwise NOT RUN / inconclusive |
| Game correctness | Authorized receiver/game evidence; no claims if missing |
| Final exact source verification | Canonical check all and exact artifact/source provenance; old evidence not substituted |

## Minimal handoff and change control

One brief report per implemented vertical commit/package: baseline/candidate SHA, changed/deleted responsibilities, callers migrated, commands/exit/test count, expected vs actual behavior, unresolved risks, native/receiver/game status, rollback instructions. Record real raw evidence references when available; no new evidence framework or duplicate qualification process. Preserve owner work and historical reports. No merge/release authorization implicit in this document.

**Binding decision:** P0/P1 form one vertical WP1, not two separate review stops. P2 requires Leader acceptance of WP1 and a subsequent explicit dispatch. Optional work is locked unless Leader authorizes it.

## Leader execution schedule (binding; takes precedence over section labels above)

| Package | Scope | State on initial dispatch | Review boundary |
| --- | --- | --- | --- |
| WP1 | P0 baseline + P1 complete Prepare/model retirement | AUTHORIZED | One coherent package including Rust, IPC, UI, docs, tests, deletion audit and evidence |
| WP2 | P2 execution/diagnostic split + justified adjacent deletion | LOCKED | Single end-to-end dispatch package with independent equivalence/fault/no-allocation and qualification-consumer migration |
| WP3 | P3 final source verification, whole-branch deletion audit, integration and evidence; native qualification planning | LOCKED | Exact final source, full canonical check all, status and rollback; native execution only on separate explicit owner authorization |

No review per file, subtask or intermediate commit. Push coherent milestones to the same branch; report at the package boundary and stop. A failed/blocked required test is evidence to report, not permission to waive. CI may still be running when review starts. No automatic package progression. Leader can reject, revise or cancel a candidate; no runtime dual implementation as fallback.

### WP1 immediate work order — deliver all A–D together

**A. Baseline and regression fixtures.** Use a clean dedicated worktree (or the owner's already-authorized clean branch checkout); preserve all unrelated user changes. Fetch the branch and confirm B0 ancestry. Read scoped AGENTS.md, actual source and current contracts. Capture B0 toolchain/lock/catalog identity, source-only checks and authoritative inventory. Use existing song-audit and planner; report all 153 catalog rows and representative attached/catalog Renai hash if available, supported endpoints including Hmax and max tempo, exact canonical output/admission comparison for valid and invalid cases. Do not claim full sweep if unavailable. Reconcile zero-margin inventory vs historical WP1 H mismatch explicitly. Reuse independent golden fixtures and add only focused tests or temporary nonshipping comparison scripts; no permanent benchmark infrastructure. Run baseline checks before candidate where practical; record existing failures and distinguish them.

**B. Implement vertical removal.** Remove ideal/reference/stress simulation from every Prepare variant, model-only caps and estimator, model statuses/costs/fields, UI display, mock logic and obsolete tests. Keep canonical nominal I-H summary with per-variant fingerprint, H and generation identity, unavailable/not-analyzed semantics and dry-run status. Preserve conversion loss, risk decisions, current recommendation rules, physical validation I<H, prepared ID/cache and actual memory budgets, source/generation/settings cancellation and publication. Use existing binding generator, migrate native serialization/IPC and TS consumers together. No new DTO for the same model, compatibility path or alternate simulator. Do not refactor executor or transport in WP1. If external wire compatibility is uncertain, identify concrete consumer and stop affected change for Leader resolution, rather than retaining both implementations.

**C. Verification and evidence.** Run owning native/frontend tests, cancellation/source supersession, all plan variants, generated binding drift, independent planner/scheduler and no-alloc checks, canonical cargo xtask check all on final relevant WP1 source if available. Report exact commands, exit codes and test counts, skips/ignored, source SHA, any blocked tools. Run format/lint with pinned tools and git diff --check. Compare Prepare outputs (not just counts), elapsed time if measurable and removed production paths; no physical sender timing claim. Keep old historical reports and independent safety tests intact. Change tests whose asserted *retired model* no longer exists; keep or strengthen tests of retained behavior. If a source audit references removed model symbols, migrate its actual invariant with evidence; no broad gate relaxation. Do not change dependency locks or install/handle signing credentials.

**D. Deletion closeout.** Search baseline and candidate across crates, apps, xtask, scripts, docs, CI, Cargo/Bun manifests, generated files, exports, fixtures, public/wire consumers. For every removed mechanism, give symbol/path, old callers, new owner or deleted consumers, exact candidate search command and remaining hits with classification. Include code newly orphaned by the deletion (imports, functions, types, fields, feature gates, constants, UI strings, CSS, tests and dependencies). No suppression, empty shim, cfg-off old architecture or duplicate source of truth. Preserve unrelated public APIs, source-owned security checks and historical evidence. Update current playback-engine/owning UI docs and route map if needed. Demonstrate no live model-specific references. If residual references are justified, distinguish history from live use; obtain Leader decision on live compatibility rather than unilaterally retaining it.

### Mandatory package handoff (one PR Conversation comment)

- Package ID and status: SUBMITTED / BLOCKED (not self-accepted); PR and sole branch.
- B0, parent accepted SHA, tested candidate SHA/tree, pushed HEAD, and explain any report-only delta. Git status and owner worktree preservation.
- What changed, before/after call graph, behavior retained and intentional UI/wire changes, complete deletion/consumer ledger and exact search output summary. List changed files grouped by responsibility, not a line-count target.
- Test/format/lint commands, exits/counts, ignored/skipped and failure details; corpus/fixture equivalence and actual evidence links or bounded sanitized report. No private paths, tokens, keys or raw sensitive data in public repository. No fabricated benchmarks. Distinguish model/mock, native receiver, gameplay and CI status.
- Open risks, decisions needed with alternatives and recommendation, rollback commit range, requested next package (not authorization). Report whether native/ReceiveOnly/gameplay ran (initially NOT RUN).
- Push first, post comment immediately even if CI pending, stop. Tell owner exact PR URL + HEAD SHA so Leader can independently read diff and verify source/evidence in a new conversation turn.

### Leader review method

Leader checks exact head/parent/diff and changed files against work order, independently opens critical implementation and tests, searches for old symbols and migrated consumers, checks evidence and test reachability, verifies source/test SHA and CI status without waiting, and issues one ACCEPTED / CHANGES REQUIRED / BLOCKED verdict with next authorized work (if any) in PR Conversation. Source acceptance never implies native qualification or merge. For WP2 the Leader will explicitly settle the minimal Send intent fields, diagnostic capture boundary and the treatment of any current strict-observer diagnostic error before authorizing code. If the split is more complex than baseline, stop/revert the proposed split rather than create a second scheduler. Optional parser/lifecycle/telemetry projects remain locked unless concrete benefit and deletion scope justify them. For final native work, owner must explicitly approve the exact scope and tolerances after reviewing baseline repeatability; do not use prior PR #713's source-only closeout as qualification.
