# Lean Native Playback Core — implementation and review plan

Status: WP1 ASSIGNED; WP2–WP4 NOT AUTHORIZED YET.
Baseline: `0efe856d28e624853a96b83b4f0fb2b9bbc60027`.
Branch: `refactor/lean-native-playback-core` (one shared branch for all work).
Normative behavior: [design specification](lean-native-playback-spec.md).

## 0. Coordination protocol

One draft PR is the durable coordination log. Leader owns this plan/spec, decisions, review findings and explicit WP authorization; CLI owns implementation and evidence. User operates CLI and relays review requests to leader; there is no assumed autonomous/background monitoring. Do not start next WP until a leader comment explicitly authorizes it. A package may contain many cohesive commits and span any necessary files across crates, shell, UI, tests, scripts and docs; no artificial file-count limit or per-file handoffs. Routine local details and reversible tests are delegated; material decisions require leader. When blocked, continue independent in-scope work and submit precise options, evidence and recommendation.

Before work: fetch origin, check clean status (do not overwrite unrelated user work), switch to shared branch, fast-forward only, read current spec/plan and latest leader PR comments, record starting HEAD. Do not rebase, force-push, merge main, create a second branch/PR or modify leader-owned spec/plan without instruction. Commit coherent changes, push ordinary fast-forward; never bypass hooks or rewrite historic evidence. No credentials/secrets/local private logs in commits. If branch advanced, stop and reconcile with leader rather than overwrite.

After each WP: run focused format/lint/test and owning repo checks, report exact commands, exit codes, failures/skips, scope, SHA; push reviewable implementation and evidence summary on the same branch, post PR comment with exact HEAD and compare base. Request review immediately; no need to wait for CI green. Leader reviews diff and full affected call sites at exact SHA while CI runs, issues findings or next-package authorization. CI failure is not a reason to hide implementation, and pending CI is not final acceptance. If CLI cannot post a comment, user can relay the same report. Final merge requires full gate; leader does not merge automatically.

### Required deletion/migration audit for EVERY package

For each removed or replaced mechanism, enumerate old symbols, fields, config keys, tests, call sites, docs, scripts, UI/IPC consumers, cfg/feature branches, audit allowlists and schema fixtures. Search the actual checkout (rg/git grep, include relevant languages and test-support paths), migrate all live consumers and delete superseded private code in the same package. Run relevant feature/target checks; dead_code warnings are not sufficient. No legacy runtime path, fallback to old architecture, unused wrapper, compatibility flag, duplicate state machine, orphan tests, blanket allow(dead_code)/allow(unused) or weakened assertions. Historical immutable fixtures and deliberately retained public wire compatibility are exceptions: explicitly list reason and live consumer. Report search commands and remaining matches with classification. Leader reviews deletions and consumers, not just new code. Do not add a separate later cleanup package as an excuse for debt.

### Handoff format (PR comment)

```text
WP: <id> | READY FOR LEADER REVIEW / BLOCKED
Start SHA:
Pushed HEAD:
Scope implemented / intentionally deferred:
Behavior changes and preserved invariants:
Removed symbols/mechanisms + search evidence + justified remaining matches:
Tests added/updated + failure injection:
Commands (exact, exit status, relevant output):
CI: pending / running / results (do not wait)
Native run authorization + scope, machine/build/boot/QPC:
Evidence paths/hashes and PASS/FAIL/INCOMPLETE/NOT RUN:
Benchmark comparison (if applicable, raw evidence reference):
Open decisions/blockers and recommended options:
```

Keep concise evidence summaries on branch (e.g. docs/evidence/lean-native-playback/wp1.md, subject to owning evidence conventions). Raw artifacts outside worktree per runbook; attach sanitized artifacts or stable accessible links/hashes, no huge logs/binaries in source. No fabricated output. Do not treat PlanOnly/mock as native evidence.

## 1. WP1 — Measurement foundation and baseline (ASSIGNED NOW)

Goal: establish a low-observer-overhead receiver and reproducible baseline without changing production semantics. Complete the entire lab path, not just receiver code.

### Work

1. Inspect actual checkout at starting SHA, scoped instructions, existing native harness Cargo targets, sink runner, security audit and qualification protocol. Map sender/receiver boundaries, existing evidence schema, approved owner/fixture lifecycle. Inventory current auto-resume/clock/control/authority/telemetry symbols and all live consumers for WP2/3; report baseline counts, not arbitrary LOC targets.
2. Implement a test-only native minimal Win32 ReceiveOnly receiver as an existing harness target where possible; no new production crate/dependency. Use private project-owned window, explicit readiness/process/window incarnation, bounded preallocated memory, QPC observation, scan/extended/VK/direction/message metadata; optional signature only diagnostic. No per-event allocation/lock/file write/UI timer/consumer work. Export after measurement. Bound duration, capacity and settle; strict completeness and overflow detection. Keep ownership and foreground checks on sender unchanged. Keep minimal receiver isolated from production build and game. If adding an API conflicts with static allowlist, document precise least-privilege exception for leader rather than bypass audit.
3. Integrate versioned diagnostic runner/adapter and offline analyzer with existing workflow. Existing WinForms acceptance sink and historic versioned profiles/fixtures remain untouched unless a narrowly necessary compatibility fix is reported and reviewed. Keep provenance, identity, fail-closed entry gates; no alternate physical execution authority or weakening of manifest/owner approval. If historical branch-bound runner cannot support new branch/baseline, create a new clearly versioned plan under owning scripts rather than edit old pinned gates; escalate material authorization/schema design first. Support PlanOnly/no physical mode and negative self-tests.
4. Add decoder/overflow/count/order/identity/clock/settle tests and analyzer tests for absent/extra/wrong events, incomplete evidence, R<C valid, QPC tick tolerance, common hold, valid/invalid schemas, mismatched provenance. Keep strict historical tests. Ensure no production instrumentation added for lab-only purpose. Measure own receiver handler overhead if feasible without perturbing minimal mode; keep instrumentation separate.
5. Produce a reproducible paired measurement plan: same source+dist sender binary, same 60 fps H=17167 us / 100 ms cadence / 150 onsets, widths 1/5/15, WinForms vs minimal receiver; ENG US/non-composition pre-send HKL recorded, IME state recorded separately, same machine/boot/load/AC state and QPC domain. Six balanced AB/BA pairs per width as initial characterization (36 sessions); extend width 3/10, IME and load only in WP4 or leader-authorized scope. Report per-run and paired distributions (p50/p95/p99, max), receiver common hold and skew, event completeness, sender envelope, observer handler and worker CPU where available; no p99.9 claims from small samples. Do not pool independent configurations blindly. Capture native evidence only after explicit owner approval for machine, receiver and run scope under current runbook; otherwise submit PlanOnly and precise runnable instructions, mark native NOT RUN. No unattended physical test or game target.
6. Run format/lint, relevant unit/integration/static checks, no-alloc tests where applicable, existing analyzer/qualification contract tests and new PlanOnly negative/positive cases; ensure production source/profile/lockfile unchanged except approved test-only integration. Record exact SHA, artifact hashes, OS/build/CPU/QPC/layout, test results and limitations. Push and request review.

### Deliverables / exit

- Native receiver + integrated diagnostic measurement path, test-only build, strict analyzer and tests; no production behavior changes.
- Reproduction commands and manifest/plan evidence, baseline inventory and paired results if separately authorized.
- Proof old acceptance path still works (nonphysical checks required, native status explicit). No historical evidence modifications, no hidden legacy replacement path.
- Leader decides measurement validity and authorizes WP2; a blocked native run can be resolved independently by owner, not silently skipped.

## 2. WP2 — Unified focus lifecycle, clock and event-driven supervisor (planned)

Goal: one coherent user-facing behavior migration from automatic focus resume to explicit Resume, spanning native worker, shell, watcher, clock, config, UI status, tests and contracts.

- Apply normative spec §3: focus-loss latch with observed edge preservation, session/pause generation-fenced Resume intent, one shared Resume flow, no auto focus stealing, no replay. Distinguish background waiting intent from a later observed loss after return. Define clean/residual Pause from journal; cleanup on verified original focus return even without musical resume when existing authority permits. Revalidate after cleanup and preflight; keep terminal policy.
- Worker-local single continuous pause interval; checked epoch shift; retain pre-roll/progress attribution, no timeline drift. Migrate all consumers and test support.
- Use existing WinEvent watcher hint, finite event-driven supervisor wait replacing unconditional sleep, prompt command/completion handling, maintenance deadlines/lease/poll fallback preserved; test wake/reset/coalescing races. No new input hook/monitor or extra polling thread.
- Keep public DTO/wire identifiers stable; update UI semantics (paused/waiting for Sky after explicit Resume, no automatic resume) via compatible existing status where possible, escalate any material API change. Review current hotkey/Resume path; no forced focus. Update translations/help as appropriate.
- Delete auto-resume branches, focus restore grace deadline/config/state, clear_focus_restore_on_wait, redundant manual suspension state when journal replaces it, duplicate resume transitions and every obsolete caller/test/config reference. Preserve historical fixtures and live public compatibility with explicit rationale; no runtime legacy path.
- Tests: A→B→A coalescing; no Resume after return; Resume while background; later loss revokes; duplicate/stale session command; manual Pause cancels pending; Pause during pre-roll/active chord; cleanup failure/withheld/return; stop/skip/panic/suspend/lease during pause/resume; watcher fail and lost wake; correct progress and cursor; clean pause zero periodic timer wakes. Update owning contract and security hint wording if needed, not security boundary.
- Exit: full migration, focused checks and reviewable behavior evidence; compare uninterrupted stream parity, test changed focus behavior separately. Native runs require separate owner scope. No other performance changes.

## 3. WP3 — Lean dispatch, immutable authority, control and telemetry (planned)

Goal: reduce actual healthy-path work and structural duplication while preserving full authority and transport behavior.

- Consolidate existing ArmedSession/worker resource structs and immutable target binding; constructor establishes owner proof once, separate live invalidation. Trace all consumers in startup, admission, sender, cleanup, session and shell; remove only redundant INTERNAL checks proven by construction. Do not remove process-liveness, exact foreground HWND/PID on all musical packets, lease all packets, modifier Down, final control checks, journal, raw sender/QPC or assembly boundary.
- Shared terminal classification and fast blocked predicate; preserve precedence, reason codes, signal ordering and races. Packed control state only as isolated candidate with memory-order/concurrent-writer proof and measurement; leader chooses keep/revert. Keep lease and power separate.
- Audit project_send_timing, per-packet metric copying, derived diagnostics and snapshot readers. Move only nonessential work outside pre-call/per-packet; preserve mandatory telemetry and schema, zero allocation, fault reporting. Do not introduce extra hot-path locks/threads or duplicate observers. If already optimized, report no change rather than add abstractions.
- Keep transport journal masks, retry limits, recovery/quarantine ownership, raw input builder, scheduler behavior. No arbitrary rewrite of Prepare or retirement. SECURITY.md can clarify immutable internal proof vs external verification, update exact static audit only for approved necessary API surface. Keep independent tests/assembly oracle.
- Tests: final gate race hooks before/after lease/focus, modifier/up independence, retained process incarnation, invalidation, control precedence, panic before/after syscall, QPC/partial/zero send, no replay, cleanup probes, quarantine/successor, zero alloc 1/5/15/mixed. Cross-check event-stream parity, snapshot/telemetry schema and output.
- Exit: deletion ledger and actual diff demonstrate less duplicate production code; paired admission/telemetry measurement when authorized; do not land speculative micro-optimization without evidence. Leader reviews exact candidate, decides optional candidate retention.

## 4. WP4 — Runtime characterization, convergence and final acceptance (planned)

Goal: choose production constants from evidence, finalize all docs/contracts, verify exact head. No new architecture.

- Baseline 1000 us spin, 50 ms preroll, current Games MMCSS/fallback, thread QoS opt-out, process default. Independent balanced A/B for spin 0/250/500/750/1000 us; priority Normal/Highest/Games Normal/Games High; QoS default/opt-out. Keep one variable, same dist/lock/stream/receiver/host. Use test-only candidate mechanism or source commits on same branch (no permanent runtime flag). Start with bounded quiet runs, then repeat promising candidates under controlled load and AC/battery where available. ETW WPR/WPA as separate diagnostic runs; compare trace-off.
- Characterize IME active vs non-composition on authorized ReceiveOnly; record HKL and actual observed state independently, VK_PROCESSKEY and incomplete events, no automatic IME change or HKL denylist. Leader decides whether user advisory is useful and wording/placement. No per-packet IME checks. Do not claim Windows lost events or Sky behavior from sink.
- Leader pre-registers numeric budgets after WP1 baseline, before candidate comparison. Proposed starting rule: zero correctness failures; compare paired per-run p99 sender/receiver, skew, common hold, CPU/wakeups; meaningful improvement or simpler structure without credible regression. Estimate variability/confidence; repeat ambiguous results or keep baseline. No cherry-picked best run; report all failed/incomplete runs. Leader decides winner and approves exact production constant changes; remove unused experiment paths.
- Run applicable versioned native lifecycle/safety and uninterrupted stream parity profiles on controlled receiver; old baselines remain immutable. New profile for explicit Resume behavior (not weakening old parity). No game target; scope approval is distinct. If machine unavailable, report blocker, not PASS.
- Final whole-branch audit: re-run deletion searches, no dead cfg/legacy paths, remove temporary probes/flags/scripts not part of durable qualification, update SECURITY.md, owning playback docs, verification runbook, UI help and docs index as applicable. Keep historical evidence. Review diff against baseline and every changed consumer; no unapproved dependency/pin/wire/security change.
- Run pinned cargo xtask check all on final relevant source, all required CI on exact PR head, dist build, final source/tree/lock/binary/evidence hashes. Publish acceptance report with all command results and blockers. Leader reviews before marking ready; owner alone authorizes merge/release.

## 5. Review gates and decision register

| Decision | Owner | Status |
|---|---|---|
| Hold-only, strict order, single writer, raw SendInput | leader | frozen |
| Explicit Resume after observed loss | leader | approved design for WP2 only |
| Retained foreground, lease, modifier, journal, quarantine | leader | frozen |
| Minimal receiver scope and diagnostic protocol | leader | WP1 assigned; material changes escalate |
| Numeric performance budgets and runtime winner | leader | pending WP1 evidence |
| Packed controls, IME advisory, optional handoff simplification | leader | not automatically approved |
| Physical native run machine/receiver/scope | user | separate explicit authorization required |
| Routine code/test implementation | CLI | delegated within active WP |
| Merge/release | user | not authorized |

Review statuses: ASSIGNED, IMPLEMENTING, READY FOR REVIEW, CHANGES REQUESTED, ACCEPTED, BLOCKED. Leader comments must name WP and reviewed SHA; acceptance of one SHA does not automatically accept later commits. Review immediately when pushed, independent of CI completion. Only final merge gate requires exact-head required CI and all applicable checks. Use PR comments as durable decision log, not chat memory alone.
