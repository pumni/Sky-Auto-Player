# Lean Native Input Engine — implementation plan and Leader dispatch

Status: **WP1/WP1-R ACCEPTED; WP2 CLOSED (retain existing foreground/admission architecture); WP3 ACCEPTED (Rust-native `OwnedHandle`); WP4 CLOSED (retain production fixed 1000 us spin, current priority/QoS and dist configuration); WP5 ACTIVE — Dispatch 05 WP5-R implementation and verification submitted for Leader review; WP6 feasibility/preparation only, native execution locked.** This status is bound to [Leader Dispatch 05](https://github.com/pumni/Sky-Auto-Player/pull/713#issuecomment-7500481287); [Dispatch 05 evidence](evidence/lean-native-input-engine/Dispatch05.md) records the correction, final audit and bounded WP6 compatibility proposal. Dispatch 05 implementation source=`13286006b4bc1c8a9402a283812dc042b215ff9e`, tree=`8e3632eee52bee33287f2651a8c64533b00a1ceb`; the final report commit and checked HEAD are in the PR handoff. No production tuning or spin threshold selection is authorized. No self-approval. Companion [SPEC v1.0](lean-native-input-engine-spec.md) remains binding. One branch `refactor/lean-native-input-engine`, one draft PR to main. Detached read-only baseline worktrees are allowed. Leader reviews exact pushed SHA, not CI status or CLI's self-report alone. Push coherent commits and one complete handoff without waiting for CI. Do not alter main, force push, rebase published history, merge or release.

## 1. Delivery strategy

Work packages are complete vertical slices across all required crates, desktop consumers, tests, scripts and owning docs. No file-count restrictions, no per-file authorization, no micro-task ceremony. Each package ends with working integration, tests, format/lint, deletion audit, reproducible evidence, a pushed commit and one PR handoff. Subsequent package requires Leader's explicit PR comment. On CHANGES_REQUIRED fix all findings in current package and push. On BLOCKED state exact cause, preserve evidence and finish independent work; do not invent a policy. Leader may combine later packages if evidence warrants.

| Package | Whole outcome | State |
| --- | --- | --- |
| WP1 | Immutable baseline + compiler-only migration + complete nonphysical critical-path baseline and corpus slack characterization | ACCEPTED |
| WP2 | Evidence-led admission/foreground simplification end-to-end, or documented no-change decision | CLOSED — retain existing architecture |
| WP3 | Rust-native ownership/data/dispatch work elimination, observer and lifecycle integration | ACCEPTED — Rust-native `OwnedHandle` ownership |
| WP4 | Fixed spin / codegen / Windows scheduling controlled experiments and selected simplification only | CLOSED — retain production 1000 us, current priority/QoS and dist configuration |
| WP5 | Whole-system integration and deletion audit; final static/nonphysical qualification | ACTIVE — Dispatch 05 WP5-R correction submitted for Leader review |
| WP6 | Owner-approved new native ReceiveOnly qualification and final readiness review | FEASIBILITY/PREPARATION ONLY — execution locked; separate owner approval required |

No WP2 change is authorized; the existing foreground/admission architecture is retained. Dispatch 03 authorizes the WP3 ownership modernization and only the bounded fixed-spin measurements described below. The experiments report results and recommendations; they do not select or apply a production threshold. Do not add profiles or permanent benchmark frameworks. WP1 baseline covers the earlier proposed WP0/WP1/WP2 research setup as one coherent package.

## 2. WP1 — binding immediate work order

### A. Checkout, provenance and compiler migration

Read root/scoped AGENTS.md, SPEC, current docs/playback-engine.md, song-planning.md, playback-verification.md, rust-toolchain-policy.md, docs/INDEX.md, CI topology, SECURITY.md and affected source/tests. Report any conflict. Fetch origin and verify B0, plan HEAD and single branch. Inspect git status and local compiler first. Owner reports Rust updated locally; GitHub B0 still pins 1.99.1. Do not reset, stash without permission, overwrite, or silently mix existing user changes. If local compiler pin already modified, reconcile only the known intended pin with owner changes preserved; if conflicting/unrelated dirty state blocks safe checkout, report and use separate clean worktree where possible. Keep original worktree intact.

Record B0 and branch SHA/tree, Cargo.lock hash, rustup show, rustc -Vv, cargo -V, target, edition/MSRV, actual environment overrides, Windows version, CPU/logical cores, QPC frequency, power/AC state (no device serials/private identifiers). Use B0 detached worktree and separate build dirs for baseline; reproduce 1.99.1 if installed or install official pin without altering user's unrelated defaults. If unavailable mark baseline blocked, not fabricated.

Change only canonical rust-toolchain.toml pin to 1.100.1, after verifying installed toolchain is exact stable for supported target. Do not use floating stable or override scripts; a different version needs Leader decision. Preserve MSRV 1.99, Cargo.lock byte hash, dependency versions, edition/target, production profile, CI/security and immutable historical pins. Inspect toolchain assertions and build provenance; fix only genuine current compatibility break in a separate labeled commit with explanation, not baseline tuning. Run canonical node scripts/rust-pin.mjs verify and cargo xtask check all with new pin; record all groups even if blocked. Review Windows-specific standard-library changes including TLS timer teardown, handle/RAII lifecycle, and new rustc/Clippy diagnostics; fix genuine warnings idiomatically without suppression or weaker gates. Build and verify exact native desktop artifact through documented lane; no signing/publishing/deployment. Report compiler-only commit C0 and any separate compatibility commits. Preserve baseline evidence and build hashes; compiler upgrade is not itself proof of runtime gain.

### B. Full source/call graph and elimination inventory

Trace actual healthy production path from Prepare to Armed, scheduler/wait/wake, candidate, final admission, journal/SendInput, commit, next deadline, lifecycle cleanup and retirement. List specific functions, caller/callee, state ownership and thread, QPC/FFI call count per Down/Up/mixed, allocations, synchronization/atomic/RMW, feature gates, and distinction between cold/healthy/diagnostic/error paths. Inspect the actual B0 source plus migration diff; do not copy prior chat assumptions. Include:
- sky_dispatch_core executor/plan/time; sky_player engine worker/admission/dispatch_loop/wait/health/observer/telemetry/session; sky_dispatch_win32 input/focus/window_identity/foreground_watcher/event/clock/timer/mmcss; desktop session monitor and recovery consumers.
- Verify instrument preflight cache hits; full process image/time checks only supervisor vs retained process liveness final gate; supervisor wake/20ms progress/100ms fallback and whether notification Condvar/wait_for_hint has active production consumers. Inspect public APIs and cfg combinations, not just grep count.
- Inventory repeated immutable validation, clock conversions, optional diagnostics before send and after send, packet template copying, queue/Arc ownership, unsafe raw HANDLE wrappers, legacy helpers and possible obsolete consumers. Include exact symbols/paths, reason to retain or candidate for removal, proof required, expected benefit (latency, CPU, memory, correctness, maintainability), risks, and dependencies. Do NOT perform production refactor in WP1.
- Document existing direct wake evaluation and removed staging/G/adaptive spin/process QoS; no resurrection. Audit timing metric definitions and reachability. Correct factual documentation drift only if clear and isolated from contract change.
- Offline corpus slack audit using owner-local supported song files if available: count and distribution per SPEC; use existing parser/metrics where possible, not new runtime scanner; no new gap runtime. No songs/raw private paths in Git. If no corpus accessible report NOT MEASURED.

### C. Nonphysical measurement and minimal reusable instrumentation

Use existing production-shaped harnesses, no-allocation tests, analysis and telemetry. First inventory what already exists (paths, commands, output schema and limitations). Add only narrowly scoped test/bench functionality with an actual current consumer if necessary. No second engine, no runtime feature that changes dispatch semantics, no native qualification profile proliferation. Do not modify archived scripts/evidence or hidden approval checks. Any instrumentation uses test-only feature or existing observer, bounded storage, actual QPC and explicitly tagged timestamps; no added shipping per-packet probes. Separate observer off/on. Existing no-allocation and reachability invariants remain.

Required nonphysical experiments:
1. Scheduler pure evaluation + commit cost with 1/5/15 key, due Up, mixed, repeat I=H and H+1ms, sparse, late wake, long idle and 100/1k/10k plans. Count evaluations, builds, allocations, CPU/wall, memory; no fake Windows latency.
2. Actual Windows API microbench on project-owned controlled window with NO SendInput: F1–F6 as SPEC §5. Healthy Down/Up/mixed separately, separate rejection semantics, actual gate reached (mock transport), retained real process handle, no fake foreground unless explicitly labeled synthetic; if active target not safely available, report limitation and use controlled mock for logic only. No forced focus or keyboard capture. Measure standalone group cost and actual gate span. Include QPC probe cost, warm and idle/cold, quiet and bounded reproducible load. Note foreground check query != atomic routing guarantee.
3. Full worker nonphysical path: same authored plan and controls, mock transport cost explicitly labeled (zero and representative synthetic cost only if existing seam supports); measure wake, post-wake evaluate/build, final admission, commit, post-send metrics and next-boundary lateness. Real waitable timer + QPC where supported; report mocked timestamps separately. Measure spin/CPU and no periodic wake while paused.
4. Compare B0 old pin vs C0 new pin on identical workload with same observer state, locked dependencies, build profile, host and separate outputs. If a new measurement harness cannot be built on B0, isolate a common test-only external harness or report non-comparability. Never call candidate binary baseline. Compare run-to-run variance, actual stage spans, and allocation counts. No speed claim from assembly alone.
5. Controlled fault/reachability matrix with production orchestration: exact/early/late wake, due Up/mixed, same-key block, focus loss and A→B→A hint, target/process mismatch, modifier held/mixed fallback, pause/resume/stop/skip/panic/suspend/lease, zero/partial/ambiguous/timing failure, panic before/after syscall seam, cleanup and join/retirement. Reuse existing tests, strengthen missing reachable coverage only if necessary.

Protocol: warmup equal, >=6 alternating AB/BA pairs per feasible key comparison (record order and seed); set workload geometry and load before run, record raw integer tick data and frequency, sample counts, nearest-rank p50/p95/p99/max per condition/run, p99.9 only if >=10000 observations with uncertainty; summarize paired per-run quantile differences and dispersion, no pooling heterogeneous widths or calculating a delta by subtracting unrelated population quantiles. At least 1000 measured operations per microbenchmark condition/run where feasible; avoid tight-loop cache-hot-only conclusions. Include CPU time, timer arms, spin, allocations, observer drops and size/memory when meaningful. If large matrix impractical, run primary comparisons first (widths 1/5/15 quiet, actual gate groups, sparse/dense worker, one repeat/mixed case), report missing rows and reason; no false pass. Preserve raw logs/CSV outside repo, publish compact aggregates and representative samples with SHA256 and reproducible commands. No physical SendInput or ETW capture without separate approval.

### D. WP1 verification commands and handoff

Use repository root canonical pinned commands; inspect test entrypoints before running (no ignored or real-input tests, no physical receiver invocation). Current verification docs are authoritative. Record exact command, exit, test totals, skipped/ignored, reasons, baseline vs introduced issues. Suggested required commands:

    node scripts/rust-pin.mjs verify
    cargo fmt --all -- --check
    cargo xtask check rust
    cargo test --locked --manifest-path Cargo.toml -p sky_player --features test-support --test rt_dispatch_no_alloc -- --test-threads=1
    cargo test --locked --manifest-path xtask/Cargo.toml audits::security::tests -- --test-threads=1
    cargo check --locked --manifest-path Cargo.toml -p sky_player -p sky_dispatch_win32 --all-targets --features sky_player/real-input-acceptance
    cargo test --locked --manifest-path apps/desktop/src-tauri/Cargo.toml -p sky_desktop_shell --lib --all-features -- --test-threads=1
    cargo clippy --locked --manifest-path apps/desktop/src-tauri/Cargo.toml -p sky_desktop_shell --lib --all-features -- -D warnings
    pwsh -NoProfile -File scripts/test_qualify_dispatch_core_contracts.ps1
    cargo xtask check all
    git diff --check

Do not execute an unsafe test solely because a broad test command was suggested: verify its documented nonphysical scope, report excluded cases, preserve gate definitions. Do not claim check static --skip-supply-chain substitutes for full check. If required tooling unavailable, report blocker. Run cargo fmt to fix formatting if needed, then check. Include production/no-default-features dist lint and all-feature lint via existing gates. No changing CI policy. Do not rerun unchanged expensive checks after a report-only commit unless relevant source changed; bind evidence to exact tested tree/source.

Deliver concise revision-bound docs/evidence/lean-native-input-engine/WP1.md (or one compact report in PR if repository evidence policy prefers), with measured source/commit and artifact hashes, call graph, table F1–F6, timing breakdown, compiler comparison, corpus summary, all missing evidence, ranked candidate decisions and deletion inventory. No binary/raw ETL/private logs committed. If report commit changes HEAD, identify measured code commit and report-only diff. Push coherent milestones and report at exact HEAD in draft PR. No waiting for CI. Stop at WP1 boundary. Leader reviews code and evidence before unlocking WP2. Native ReceiveOnly: NOT RUN. Gameplay: NOT RUN. G3: OPEN unless separately qualified.

## 3. Closed WP2 — retain foreground/admission architecture

Dispatch 03 closed WP2 with a retain decision. Preserve all SPEC authority invariants and the existing foreground/admission architecture. No focus/watcher/engine admission/desktop monitor/recovery redesign is authorized in this package. The retained handle zero-time liveness check and fresh HWND/PID query remain in place.

## 4. Authorized WP3 — Rust-native ownership whole slice

Dispatch 03 authorizes the resource-ownership slice from the measured inventory: standard owned handles for Win32 closeable resources, borrowed handles for API calls, cfg(nonwindows) and test seams, plus existing observer and supervisor consumers. Keep one sender; no new dependencies/allocator, no semantic policy change, no speculative staging, no blanket inline or unsafe unchecked optimizations. Verify close exactly once across startup failure, unwind, worker join, timer/event/thread resource lifetime; do not wrap pseudo-handles in OwnedHandle. Observer-off production and diagnostic-on measured separately. No unrelated data layout, queue, tick, or packet redesign. Use source-level deletion audit and same-pin comparison, all callers/tests/contracts updated. No abandoned scaffolding.

## 5. Bounded WP4 — fixed-spin nonphysical experiment

Use the accepted WP3 candidate and the existing test-only override to measure fixed 250, 500, and 1000 us, with the no-override production-fixed 1000 us control. Use the bounded quiet/load, width-1 sparse and width-15 dense/sparse/mixed cases, balanced repeated runs, actual high-resolution timer, and existing production-like wait path. Record signed S-D/W-D tails, wake error, worker CPU/spin time, timer arms, interrupts, paused idle and observer-on/off. Do not choose or apply a production threshold. No adaptive calibration, process QoS/affinity/registry/HPET/realtime, MMCSS variant, PGO, Fat LTO, ETW/WPA, or new runtime policy. No full WP1-R campaign rerun. Preserve raw historical evidence and report all runs and limits.

## 6. Locked WP5 — integration and permanent deletion audit

Integrate all accepted packages, compare exact B0 and compiler-only control with final relevant tree; repeat required safety, no-allocation, regression, lint-format, supply-chain, desktop packaged provenance and CI at exact final head. Include pre/post call graph, symbol deletion manifest, entire tracked-tree grep audit (Rust, desktop, tests, scripts, CI and docs), feature matrix, migration of every consumer; no dead code or old architecture left in production. Distinguish historical fixtures/reproducibility from unused live code. No test weakened. Remove temporary lab helpers unless Leader approves real consumer; archive completed plans via immutable Git links in HISTORY.md only after Leader closeout, update owning docs/INDEX if necessary. Final gate cargo xtask check all; CI not a prerequisite to review but is required for final readiness. No self-merge. Native remains separate.

## 7. Locked WP6 — native qualification and final review

Before any real input: propose NEW bounded matrix using existing project-owned ReceiveOnly receiver/harness, not closed WP1 or retired Issue #708 profiles. Bind exact host/boot/session, source/tree/lock/compilers/binary hashes, receiver process/window identity, allowed keys, ENG US/noncomposition confirmed by owner, workload and ordered AB/BA runs, diagnostics state, safety conditions and abort rules. No auto gameplay, game hooks/memory reads, no forced focus or layout change; no personal input capture. Separate explicit owner approval under SECURITY.md and runbook required before executing each approved campaign; PlanOnly is not authorization. Compare same host and workload, receiver entry timing, skew, per-key/common hold, exact counts/order, no unauthorized sends, failure and cleanup. Capture ETW only approved scope. Stop on unexpected target/input/ownership, preserve all invalid results, no unauthorized retries. Quantify limits, never infer actual Sky receiver behavior from mock/ReceiveOnly. G3 remains OPEN if qualification absent. Leader issues final ACCEPT / CHANGES_REQUIRED / BLOCKED on exact SHA; Owner decides merge/release separately.

## 8. Handoff / Leader review template (each WP)

Post ONE top-level draft PR comment, not a scatter of file comments. No need to wait for CI.

    Package: WP1 (or current authorized package)
    Status: READY_FOR_LEADER_REVIEW | BLOCKED
    Branch: refactor/lean-native-input-engine
    B0 / comparison baseline SHA + tree:
    Tested candidate SHA + tree:
    Pushed exact HEAD (report-only delta if any):
    PR URL:
    Clean status / existing user changes:
    Toolchain/target/lock/binary/provenance:
    Scope completed / excluded:
    Before-after architecture/call graph:
    Changed files grouped by behavior:
    Deletion manifest: mechanism | old symbols | migrated callers | grep command | residual references | rationale
    Verification: exact commands / exit / pass-fail-skipped / logs or compact summaries
    Benchmark: raw artifact location + hashes / matrix / all pairs / sample counts / quantiles / CPU / allocations / failures
    Evidence limits (mock/native/receiver/game, instrumentation, host):
    Decisions required: alternatives, measured facts, affected contract, recommendation (not chosen)
    Risks / requested next package:
    Native ReceiveOnly: NOT RUN unless expressly approved and executed
    Live Sky gameplay: NOT RUN
    CI: actual state (informational at review)

Leader reviews exact pushed HEAD/diff and affected actual source, tests/consumer reachability, evidence and deletion search, not merely summary. Verdict ACCEPT (only authorized scope; next dispatch explicit), CHANGES_REQUIRED (binding correction list), BLOCKED (decision/measurement/authorization missing). New relevant code push invalidates prior review for changed scope. Owner brings PR URL + exact SHA back to Leader chat; no assumption of autonomous background monitoring. Final merge authority Owner.

## 9. Historical WP1 CLI instruction — superseded

The earlier WP1 instruction above is historical and was completed and accepted. The current authorization is Dispatch 03 below; it supersedes the prior WP2–WP6 lock statuses and the stop-at-WP1 instruction.

## 10. Dispatch 03 — completed implementation package

Execute sections A–E of the binding [Leader review](https://github.com/pumni/Sky-Auto-Player/pull/713#issuecomment-7492373493) as one integrated WP3/WP4 work package on the accepted R0 source. Replace manual Win32 handle ownership with standard Rust owned handles across relevant constructors, wrappers, lifecycle consumers and tests; preserve API errors, `GetLastError` timing, exactly-once release, handle rights, thread confinement and all playback semantics. Gate test-only exports, remove the sentinel identity seam, and delete the retired adaptive estimator while retaining the `WaitGuardMode::Frozen` parser and adaptive rejection. Correct the mislabeled benchmark metric and append a historical interpretation correction without editing raw records. Build verified optimized `dist` binaries from R0 and candidate with identical harness bytes, then run the bounded source comparison and fixed-spin matrix. Complete deletion/consumer audits, regression and required verification gates. Physical input, ReceiveOnly, gameplay and ETW remain unauthorized. Push coherent commits and post one exact-SHA handoff without waiting for CI. WP5–WP6 remain locked.

Dispatch 03 implementation and bounded nonphysical measurements were completed
and accepted under Leader Review 03. Its revision-bound report and campaign
summaries are archived at the immutable Dispatch 03 source SHA in
[HISTORY.md](HISTORY.md). Dispatch 04 below is the current integrated work
package; it closes WP4 and authorizes WP5 while limiting WP6 to planning.

## 11. Dispatch 04 — prior WP5 integration and evidence closeout

Execute sections A–E of [Leader Review 03 / Dispatch 04](https://github.com/pumni/Sky-Auto-Player/pull/713#issuecomment-7497154969) as one package on baseline `03c0bef132fe2c9bbc39c22146d13e718b9e9d95`. Finalize the OwnedHandle/resource lifecycle audit, isolate the exact process-handle-count assertion from concurrent tests, and run the authorized retained-child fixture in the unmodified canonical gate. Correct deadline terminology and derive paired D/E metrics from existing raw artifacts only; do not rerun the campaign. Remove campaign-only code and evidence after checking every source, test, script, docs, feature and CI consumer; retain independent correctness and lifecycle oracles. Keep all production contracts and the accepted 1000 us/current priority/QoS/dist configuration.

Run the complete canonical verification, security/supply-chain and packaged unsigned native provenance checks. Prepare a bounded WP6 ReceiveOnly qualification proposal using existing tooling and runbook; do not execute native input. Push coherent commits on this branch and post one exact-SHA handoff without waiting for CI. WP5 remains active pending Leader review. WP6 execution remains locked; physical SendInput, ReceiveOnly, gameplay and ETW remain unauthorized. No self-approval, merge, release or force push.

Leader Dispatch 05 returned WP1–WP4 CLOSED/ACCEPTED within their evidence scope and WP5 PARTIAL ACCEPT / CHANGES REQUIRED. The binding correction and added feasibility limits are in §12. Dispatch 04 evidence and historical artifacts remain immutable.

## 12. Dispatch 05 — WP5-R correction and WP6 feasibility/preparation

Execute sections A–E of [Leader Dispatch 05](https://github.com/pumni/Sky-Auto-Player/pull/713#issuecomment-7500481287) as one integrated package on the reviewed `d090f32ffb4e0a0aca97ba314fc0606137c146e2` source. Use the existing `EffectiveRuntimePolicy.production_wait` decision for startup spin selection. Production backend always records `ProductionFixed` at exactly 1000 us in test-support builds, including legacy/default policy inputs; mock `ProductionFixed` also selects 1000 us, and 20,000 us remains limited to explicit legacy mock-test policy. Do not add a resolver, override, or runtime setting. Keep the independent startup, cancellation, no-allocation, resource-lifecycle and correctness oracles.

Complete the consumer/deletion audit and canonical nonphysical verification. Prepare an unsigned packaged provenance result without production signing material. Evaluate existing qualification scripts against Rust 1.100.1, the root lockfile and final dist artifacts; provide a candidate-only compatibility proposal with exact source, tree, toolchain, artifact and runner identities. Do not repin/reopen historical profiles or execute their gates. The proposed three-session candidate characterization is not G3 qualification and requires separate Owner authorization.

WP6 is feasibility and nonphysical preparation only. Do not launch the harness or receiver, execute ReceiveOnly, send physical input, enter gameplay, capture ETW or implement an execution unlock. Preserve immutable historical reports and hashes. Push coherent commits to this branch and post one complete exact-SHA handoff on PR #713 without waiting for CI. Native execution, merge and release remain locked.
