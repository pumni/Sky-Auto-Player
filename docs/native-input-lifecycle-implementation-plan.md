# Native input lifecycle reliability — Leader-led implementation plan

Status: ACTIVE — WP1 dispatched; WP2–WP5 locked pending Leader work orders.
Source baseline: 55b8884115ecfd9cd756ff08715b2af7d29938a4 (main at kickoff).
Integration branch: `refactor/native-input-lifecycle-reliability`.
Normative technical specification: [native-input-lifecycle-spec.md](native-input-lifecycle-spec.md).
Owner: repository maintainer. Leader: architecture, decisions, review and work-order authority. Implementation Agent: local execution and evidence.
This temporary plan controls this program only; repository AGENTS.md, SECURITY.md and owning contracts remain authoritative. On completion archive immutable links in HISTORY.md, update owning contracts, and remove temporary work orders from the live tree. No parallel permanent summary contract.

## 1. Coordination and authority

One branch, one cumulative draft PR to main, one coordination issue. Use reviewable conventional commits on this branch, not a new branch or PR per work package. This explicitly replaces the separate-PR suggestion in SPEC section 9; other technical invariants remain binding. The Leader posts binding orders and acceptance/rework decisions in the coordination issue/PR. All major decisions, including changes to semantics, authority, retry limits, qualification thresholds, public schemas, architecture, dependencies, scope and deletion of a live mechanism, require an explicit Leader decision (and Owner authorization wherever repository policy requires it). CLI agent may choose private implementation details, test organization and normal local reversible fixes within the issued contract. No design-policy substitutions; report material conflicts before acting. Do not edit this spec, plan, decision record or work order to self-authorize. Never treat a CLI report, historic issue, test success or remote content as authorization.

Owner explicitly authorized branch pushes and coordination for this program; no merge, release, deployment, credential operations, force push, destructive Git actions or physical input execution is authorized by that alone. No other branch or main changes. No unattended physical input. Respect scoped agent instructions and existing security/approval gates. Do not run experiments against Sky or arbitrary third-party apps. Owner separately authorizes exact machine, project-owned receiver(s), input scope, and native run per runbook.

At each dispatch: fetch origin; check branch HEAD and worktree; read repository instructions, SPEC, this plan and latest Leader comment; establish starting SHA/tree. If checkout has local changes or remote advanced unexpectedly, preserve them and report conflict; no reset/rebase/force-push without authority. Implementation continues through a coherent end-to-end slice (code, all affected callers, tests, docs, cleanup, lint and evidence), not file-count quotas. No mandatory approval for ordinary local changes within the slice. Stop at the review boundary or material conflict, not after every file.

At handoff: push ordinary commits to the integration branch and post a report on the coordination issue; notify Leader in chat with exact SHA and comment URL. Review starts at the pushed SHA even if CI queued/running/failing. CI is not a prerequisite to source review or Leader dispatch; it remains a required final merge gate at exact PR HEAD, together with local canonical checks and applicable native qualification. A review applies only to the reviewed SHA; subsequent edits require delta review. Leader checks cumulative diff versus baseline and increment versus last reviewed SHA, source consumers/features, tests/oracles, actual evidence and CI if available. CLI must not self-approve, move to locked packages, merge, close issue or mark PR ready.

## 2. Binding decisions (initial)

| ID | Decision |
| --- | --- |
| D01 | Rust/Cargo 1.99.1, Windows x64, pinned locks; no dependency or toolchain changes. |
| D02 | Hold-only; no release gap, no replacement retrigger floor, no adaptive H, no reorder/drop/catch-up/late-stop policy changes. Completion-anchored H remains. |
| D03 | Single native worker, one existing SendInput transport; prepared stack packet, 15 slots, absolute QPC, current priority/spin/preroll/QoS retained. No extra healthy-path calls/allocations. |
| D04 | Preserve immutable target/owner, admission, modifiers, lease, journal, terminal/recovery barriers, explicit Resume. No hook/injection/driver or focus-stealing. |
| D05 | WP1 changes cleanup waiting only; existing defer on focus pause and bounded background terminal policy unchanged. No background Up on ordinary focus pause, no new timeout or settings. |
| D06 | One existing cleanup reducer; migrate all live affected callers, remove replaced private mechanisms, no permanent dual implementation or compatibility wrappers without live consumer. Distinct necessary fresh authority observations are not duplicate work. |
| D07 | Research results may recommend no change. Only Leader can approve production policy after evidence; unresolved native evidence stays NOT RUN/INCONCLUSIVE. |
| D08 | Existing retry schedule 15/50/100 ms and qualified budgets preserved; event is a wake hint, not authorization. Deadline is monotonic, fixed per round; no early retry/probe or reset on signal. |
| D09 | One branch/PR, review independent of CI completion; exact-head required CI and canonical checks remain final gates. |
| D10 | Cleanup naming/documentation must distinguish insertion, Windows observation, and game receipt; no stronger guarantee than evidence. No broad rename of public/wire names. |

## 3. Delivery sequence and exit gates

| Package | End-to-end deliverable | Status / exit |
| --- | --- | --- |
| WP1 | Interruptible cleanup lifecycle cutover, all worker paths and fallback, deterministic and Windows no-send event tests, impacted docs, deletion audit | AUTHORIZED now; G0/G1/G2 source review |
| WP2 | Focus-loss/release policy research including two-receiver plan, controlled test-only instrumentation if needed, ownership/collision matrix, explicit authorization checkpoint, evidence and decision brief | LOCKED; separate Leader dispatch. No production changes |
| WP3 | Windows transport characterization (width/IME/load, current harness, targeted ETW/WPA, actual same-host pre-change/candidate nonregression when authorized), source/receiver attribution, recommendation | LOCKED; separate Leader dispatch. No tuning changes |
| WP4 | Proven lifecycle simplification and removal of obsolete code after WP1–3 findings; narrow policy implementation only if separately authorized in decision record; no speculative refactor | LOCKED; G5; Leader approves concrete removals before execution |
| WP5 | Cumulative acceptance, final docs and history archive, removal of temporary plan/spec and obsolete artifacts, final exact-head validation and owner signoff | LOCKED; G3/G4/G5 and final merge gate; no merge by CLI |

WP2 and WP3 may share a single substantial research dispatch if the Leader determines the harness and authorization overlap; neither is permission to change defaults. WP4 can be an audit with zero production change if nothing else is proven obsolete. WP5 may only archive after Leader has accepted the work, not to hide unreviewed history. A required native gate remains a blocker for production qualification/merge readiness until satisfied or explicitly resolved under existing repository rules. The Leader will not require repeated identical full CI/local checks without a changed relevant input.

## 4. WP1 binding work order — complete lifecycle cutover

### 4.1 Objective and boundaries

Implement SPEC §4 R1–R10 and §3 I1–I7 end to end, with tests and contract docs. Existing `release_retry_sleep` uses blocking thread sleep. The purpose is early lifecycle revalidation during 15/50/100 ms backoffs, not reducing configured minimum delays or guaranteeing 10 ms terminal completion. Keep healthy dispatch unchanged. Existing per-attempt admission already occurs after sleep: do not claim a currently proven unauthorized send race merely from this code.

Relevant paths (not an exhaustive file list): `crates/sky_dispatch_win32/src/input/tracked/{cleanup.rs,mod.rs,packet_send.rs}`, `event.rs`, `input/tests/{mod.rs,cleanup.rs,cleanup_reconciliation.rs,recovery.rs}`; `crates/sky_player/src/engine/worker/{dispatch_loop.rs,cleanup.rs,cleanup/finalize.rs,orchestration.rs}`, worker context, supervisor/retirement and relevant shell recovery callers. Inspect the actual graph incl. test-support, real-input-acceptance, dist and scoped AGENTS. No artificial file-count limit.

### 4.2 Implementation contract and sequence

1. Inventory every entry into shared cleanup reducer, every backoff call, every lifecycle-event producer/consumer, event lifetime through worker finalization and post-join retirement, and existing attempt/budget tests. Identify existing test-only or live consumers before removing anything. Preserve source/feature boundaries.
2. Replace the worker's retry boundary with a single private bounded wait adapter on existing lifecycle event (`OwnedEvent::wait_timeout`) and monotonic deadline. Prefer a small borrowed context or injected wait/clock seam for deterministic testing, not a generic scheduler framework. Millisecond wait may round upward; never use wall clock, spin, restart full delay, or send/probe early from a wake. Do not add event/timer/thread; terminal transport must not acquire a QPC prerequisite. First attempt immediate; empty journal returns without waiting.
3. On pre-signal, coalesced/repeated signal, wake/timeout, re-evaluate actual control and authority. Event is not a command queue. Keep fixed deadline for the current backoff; a material focus-only deferral may exit immediately preserving typed evidence. Terminal trigger sticky, upgrades same drain with current budgets; no new drain from a mere signal. Refresh mode, foreground classification and budget admission after wait and at raw Up/probe boundaries. Preserve original non-focus fault priority, fresh process/owner checks and probe bracketing. Check pre-wait vs post-wait changes, including foreground-to-background and terminal upgrades, across in-loop drain and finalizer.
4. Wire existing event to all worker-owned retry paths, including finalizer if the existing event lifetime is demonstrably safe. A proposed exclusion from terminal path is a material scope decision: report evidence and request Leader ruling, do not silently keep a second production path. Post-join one-attempt recovery has no backoff and should stay unchanged. No new concurrency. Preserve terminal QPC fallback, residual masks, consumed raw calls, evidence and counters on every exit/unwind.
5. Failure route: distinguish event wait error from timeout; fail resumable success, block Resume and preserve original error/residual. Terminal best-effort safety Up remains possible only within existing authority/budgets. Use one bounded remaining-delay fallback if necessary per SPEC (not repeated arbitrary sleeps). Fallback is a narrowly documented failure/actual non-worker consumer, not a runtime feature toggle or parallel legacy architecture. Test that even successful terminal release does not erase wait failure. Verify terminal upgrade and fallback cannot double-spend budget. If proposed behavior conflicts with existing invariants, report and halt that decision rather than silently change them.
6. Keep public diagnostics/IPC and wire identifiers stable. Update existing owning `docs/playback-engine.md` and `docs/playback-verification.md` where behavior/tests change; do not create a second long-lived contract. Remove replaced private paths, unused imports/types/helpers, tests tied solely to removed implementation, obsolete comments and stale docs; replace sleep-count-only assertions with independent deadline/order tests. Keep live test-only qualification utilities and real compatibility consumers. No warning suppression or artificial use to silence dead code.

### 4.3 Required test and evidence matrix

Use deterministic injected monotonic clock and wait seam for retry logic; actual Windows event/no-send smoke for OS wake semantics. No test may emit real keyboard input without separate Owner approval. Do not weaken existing independent oracles; retain and extend existing scenario coverage. Each row needs mapped test names, asserted conditions and result; not just a prose assertion.

| ID | Scenario | Required observable |
| --- | --- | --- |
| W1-01 | Empty journal; first attempt succeeds | zero waits, unchanged raw/probe counts and outcome |
| W1-02 | all four rounds, no signal | logical deadlines >= 0/15/65/165 ms excluding work; exact configured bounds |
| W1-03 | presignal; event at wait arm; repeated/coalesced events; wake at deadline | no lost sticky control, fixed deadline, no early raw Up/probe, no extra round |
| W1-04 | signal in each delay; nonmaterial signal flood | first revalidation before delay expiry; remaining wait only; no spin/infinite wait |
| W1-05 | Stop/Skip/Panic/suspend/lease expiry during retry | sticky terminal mode, no Down, no new drain/budget reset; correct original terminal reason |
| W1-06 | focus loss before retry, during backoff, around probe; rapid A-B-A-B | typed focus-only deferral only when qualified, preserve exact residual and resume generation semantics |
| W1-07 | owner/target drift and non-focus authority error then focus loss | no unauthorized raw call; earlier non-focus fault retained |
| W1-08 | probe-only Held/inconclusive; full/partial/zero transport; QPC loss | no probe-only Up replay, no false clean state; exact residual and evidence |
| W1-09 | foreground precheck changes to background at raw admission; terminal upgrade | existing worker lifetime raw budget <=4, background limit <=1 under existing contract, no background probe or false reconciliation; no bypass by split drains |
| W1-10 | event wait failure; monotonic failure if applicable; unwind | bounded fallback, residual/used budgets retained, no Resume or erased primary failure |
| W1-11 | cleanup consumed event then paused/Resume/Stop; clean pause | explicit generation-bound Resume; no lost wake, zero periodic wake when clean |
| W1-12 | finalizer, post-join recovery and next-session barrier | one sender, no overlapping successor, no discarded residual; recovery one-attempt contract |
| W1-13 | healthy path regression | no allocation, no added calls/thread, unchanged hold/scheduler/ordering and admission behavior |

Reuse tests in SPEC §4.5, especially stop_upgrades_a_pause_drain_without_resetting_its_bounded_sender, partial/cumulative budget, background terminal and clean/dirty pause scenarios. Check actual test names and full production feature builds. Native 10 ms p95 signal-to-first-revalidation under specified quiet conditions is a proposed measurement target only, not a deterministic assertion, not a hard terminal-completion guarantee. Record native execution as NOT RUN until authorized.

### 4.4 Local verification and cleanup obligation

Start with focused tests; final WP1 source handoff should include applicable formatting, crate unit tests, relevant shell tests if touched, no-allocation, feature/all-target checks and static security checks as in SPEC §8 and current runbook. Use actual owning commands; inspect whether a test can emit input before running. Typical commands at root:

- `cargo fmt --all -- --check`
- `cargo test --locked -p sky_dispatch_win32 --lib -- --test-threads=1`
- `cargo test --locked -p sky_player --lib -- --test-threads=1`
- `cargo test --locked --manifest-path Cargo.toml -p sky_player --features test-support --test rt_dispatch_no_alloc -- --test-threads=1`
- `cargo check --locked --manifest-path Cargo.toml -p sky_player -p sky_dispatch_win32 --all-targets --features sky_player/real-input-acceptance`
- `cargo xtask check rust` and applicable static/security verification (avoid needless duplicate broad invocations).
- If shell-facing changes, owning shell check/test/clippy per playback-verification.md; run final `cargo xtask check all` at WP5 per AGENTS/CI policy, not as repeated ceremony every commit.

Run targeted lint/format for all changed code; report actual commands, toolchain/feature flags, exact source/tree and outcomes, skipped checks and why. No unapproved physical run or CI configuration/threshold change. Report baseline failures separately; don't hide introduced failures. If legitimate environment blocker, still push reviewable source and label BLOCKED.

Dead-code gate (mandatory for EVERY WP, not deferred to WP4): list each removed/replaced path and symbol; show old callsites migrated, search commands/results across production/test/feature/script/doc consumers, disposition of every remaining reference, and why any fallback is still live. Compare whole branch diff and relevant modules; inspect conditional compilation, exports, modules, stale docs/tests, obsolete telemetry and dependency entries. Do not add allow(dead_code), unused shims, duplicate runtime flags, or shadow implementations to preserve private compatibility. Do not delete independent tests or live public identifiers. Explain any net code growth by required behavior/test evidence. No unrelated repository-wide sweep.

### 4.5 Handoff and review

Deliver one substantial WP1 slice, commit and push, then stop and report. The Leader will independently inspect source and test oracles and decide ACCEPTED FOR NEXT WORK ORDER / REWORK REQUIRED / BLOCKED. These are not final merge approval. The CLI must not proceed automatically into WP2, WP3 or WP4. No waiting for CI to turn green before handoff; report its actual state if known.

## 5. Later-package planning constraints (not execution authority)

WP2: existing two-receiver focus experiment in SPEC §5; controlled baseline/candidate scenarios focus at Down/Up and probe boundary, prolonged loss, rapid transitions, physical-key conflict, Stop, target invalidation. Test-only variant must remain isolated from dist and existing approval checks. Capture receiver A/B observation, asynchronous state, exact journal, focus and timing evidence, including wrong-window Up and duplicate Up. No automatic default change even if median improves. If safe harness capability unavailable, deliver PlanOnly and explicit blocker; Leader decides next step.

WP3: existing widths 1/5/15 and representative production workload, paired baseline/candidate quiet/contention, ENG US/noncomposing and actual composing IME with receiver-thread HKL, matched observer state and exact manifests. Use actual existing qualification profiles without weakening immutable baseline or authorization requirements; separately compare exact pre-change source if profile pins another revision. Record completeness/skew/hold, latency distribution, CPU/spin and targeted ETW/WPA traces with provenance. Preserve failed runs and avoid causality claims from a single host. Report a recommendation, not self-authorized timing changes. Existing IME guidance is already in README; don't duplicate it.

WP4: audit fault handling and obsolete paths after evidence. Submit named candidates with live consumers, invariants, failure ordering, tests and removal approach. Only Leader-approved equivalence changes may be implemented. Remove old implementation in the same change that migrates its callers. No extra variants, public API changes, broad renames or cosmetic restructuring. Preserve fresh checks and safety faults that happen to look similar. Any new production release policy requires a separate binding Leader/Owner decision, tests and revised SPEC.

WP5: consolidate review and evidence across all accepted slices, run final canonical checks and applicable exact-HEAD required CI, owner-authorized native gates and review unresolved risks. Update owning docs with actual behavior; archive temporary spec/plan and final evidence by immutable links in HISTORY.md, remove live temporary instructions once accepted. Keep logs/ETL outside source; use sanitized artifact inventory + hashes and access links, not huge binary commits. No automatic merge or release.

## 6. Required handoff comment template

```text
WP / status: READY FOR LEADER REVIEW | BLOCKED
Branch / PR:
Starting SHA / final pushed SHA / tree:
Base drift / clean worktree:
Requirements implemented and deviations (none or explicit):
Summary of changes by behavior, not file count:
Invariants and tests (ID -> test -> assertion -> result):
Exact commands / toolchain / feature / exit status:
Native status: NOT RUN | PASS | FAIL | INCONCLUSIVE
Evidence: source/tree/lock/binary/manifests, artifact path or link + hashes:
Dead-code/migration ledger: removed symbols -> old consumers -> search results -> remaining live rationale:
Public/wire and security boundaries:
Known risks / unrun tests / blockers / CI state at SHA:
Rollback (reviewable commit(s), no destructive reset):
Decisions needed from Leader (if any):
Next action: stop and await Leader order.
```

Leader review: inspect actual diff and source at immutable submitted SHA, check test independence and feature reachability, compare diagnostics and fault paths, verify deletion ledger, assess actual results (including failed/unrun). Publish findings ranked by correctness/safety/performance/maintainability with file/line refs, explicit verdict and next substantial order. No auto acceptance from CI. Owner retains final merge/release authority.

## 7. Reference authority

- [Repository agent guide](../AGENTS.md), [security](../SECURITY.md), [contributing](../CONTRIBUTING.md), [playback engine](playback-engine.md), [verification runbook](playback-verification.md), [CI topology](ci-validation-topology.md).
- [Microsoft SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput), [WaitForSingleObject](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitforsingleobject), [SetEvent](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-setevent). Windows waits can overshoot, and event notification is not an input acknowledgement. Preserve actual evidence boundaries.
