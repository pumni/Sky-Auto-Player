# Lean verification — execution plan

Leader-owned dispatch and acceptance register. Read the [normative specification](lean-verification-spec.md) first. All work happens on refactor/lean-verification, one draft PR to main. Temporary plan; archive at immutable commit and remove from final merge tree.

## Control protocol

Current state: WP1 DISPATCHED; WP2 and WP3 planned, NOT authorized until leader dispatch. Owner runs implementation CLI on local machine; no remote background agent. The PR Conversation is the authoritative handoff ledger. Read latest leader decisions and exact branch HEAD before starting. Implementation may complete an entire work package in multiple logical commits without per-file approval. Do not stop between trivial edits, do not wait for CI green before handing off, do not proceed beyond assigned package. Push normally, no force. If main advances, report drift; leader decides integration. If a local check fails, investigate and correct introduced problems, report blockers honestly, and push reviewable source once independent authorized work is complete. A broken partial change is not accepted as complete.

Leader verdicts: SOURCE ACCEPTED / CHANGES REQUIRED / BLOCKED (exact SHA, findings and unresolved evidence). SOURCE ACCEPTED is permission to proceed only if explicit next DISPATCH accompanies it; not merge approval. Owner alone authorizes merge; draft remains open until final acceptance. If GitHub author identity cannot use formal review, use Conversation comments. No permanent progress files, evidence logs, or phase-named implementation files in final tree.

## WP1 — Historical retirement and verification contract cutover (large package)

**Authorized now.** Own the complete end-to-end removal of historical-only verification and replace brittle meta-contracts with existing live proof. Work across xtask, scripts, CI, docs, test fixtures and configuration as needed; not a few-file exercise. Use D1–D3 and D5, T1–T6.

### 1A — Historical startup calibration and compatibility distinction

- Start at ci.yml static step "Run startup calibration export hash self-test"; inspect startup_calibration.rs, main.rs usage/dispatch, export_startup_calibration_evidence.ps1, test_startup_calibration_evidence_export.ps1, lib/startup_calibration_projection.ps1 and all references. Remove historical-only CLI, module, scripts, fixtures, test registration and CI/static guard references together. Update docs/ci-validation-topology.md and other active docs. Preserve replay at baseline immutable links in HISTORY if needed.
- Preserve actual installed legacy calibration cleanup (NSIS upgrade), fixed spin threshold and native diagnostics. Do not delete historical data still consumed by supported migration.
- Review prepared-normal audit compatibility alias and wrapper. Delete if no supported consumer remains; otherwise provide exact consumer/obligation for leader. Preserve real dispatch/modifier-guard assembly audit.

### 1B — Retired updater, app/dispatcher and release source guards

- Inspect checks.rs static registration, checks/tauri_metadata.rs legacy-updater-retirement, app_boundaries.rs FORBIDDEN_DUPLICATES / retired root checks, architecture.rs LEGACY_DISPATCH_PATHS, checks/release_pipeline.rs old PowerShell script/step denylists, checks/ci_contracts.rs retired classifier/calibration/rehearsal wiring, docs_integrity historical exceptions, all owning tests and allowlist. Remove checks and fixtures protecting only names/layouts of retired implementations, not current toolchain/app boundary or packaging constraints. No new prohibition list for deleted names.
- Replace literal settings key presence and fixed test-owner declarations with existing behavioral settings migration coverage or a focused test using real persisted old settings and inspecting actual saved output. Trace install/upgrade and package feature behavior. Keep actual current updater trust, installed state migration, old root rejection, native runtime and secret isolation. Remove obsolete scans or narrow mixed guards to current capability/property, not old names. Avoid duplicate tests if existing tests already protect behavior.
- Remove dead check names from check summary lists, group/session tests and docs. Confirm summary semantics remain truthful.

### 1C — Source contract and meta-test simplification

- Inspect checks/ci_contracts.rs (including ci_classifier_source_contract, updater_bridge_source_contract, packaged_ci_contract), ci_contracts/tests.rs, website_tests.rs, checks/release_pipeline.rs and related checks/release_runner.rs, tauri_metadata.rs, rust_toolchain.rs, bun_pin.rs, audits/architecture.rs and app_boundaries.rs. Remove exact private symbol/test-name checks, redundant step name/order/format checks and test fixtures whose sole purpose is enforcing them. Treat broad scans as inventory, not blanket delete authority.
- Keep actual classifier tests, aggregate Bash negative tests, security summary independence tests, release state machine/fixture negative tests, actionlint, typed manifests, dependency direction, security checks and artifact/permission guards. Preserve current signed/unsigned order, immutable artifact binding, permissions, secret scope, isolated runner and bounded process cleanup. Where source guard covers a live security risk not otherwise tested, keep it (or propose a concrete equivalent for leader if architectural change required). No generic parser/policy replacement.
- Evaluate line-count/context advisory checks: remove purely cosmetic advisory infrastructure if no active consumer or constraint; do not remove hard safety/performance rules or existing hard architecture policy without leader decision. Document any retained costly guard and why it remains.

### 1D — Historical campaign inventory and actual retirement

- Trace callers for scripts/lean_playback_wp1*, prepare_lean_playback_wp*, lean_playback_wp4b*, run_lean_playback_wp4b_campaign, report_lean_playback*, test_lean_playback*, test_wp1_rust_report, run_issue666_m4_guard_ab_offline, scripts/lib/lean_native_playback_wp4b.psm1, related fixtures, website scripts/wp1-evidence, wp1-perf, wp2-evidence. Inspect playback-verification.md, HISTORY, active profile manifests and current website capture workflow. Also look for equivalent retired families missed by this list.
- Delete whole proven historical-only families and their active references, retaining immutable provenance and supported current qualification. No wholesale removal of qualification profiles merely because versioned; baseline source may be old but the comparison is current. If evidence insufficient, keep that family and give specific decision request. No physical input or execution of a historical campaign.

### 1E — Verification and delivery

- Record before/after command reachability and removal ledger for each family. Search removed symbols/paths across tracked source, configuration, scripts, docs and fixtures (including dynamic dispatch and test registration). Classify remaining matches; no dangling docs links or empty wrappers.
- Run pinned cargo fmt --all -- --check (format first), focused xtask tests for changed validators, cargo test --locked --manifest-path xtask/Cargo.toml where supported, appropriate clippy for xtask and affected crates, relevant settings/installer fixture tests without native physical input, cargo xtask check static --skip-supply-chain (explicit partial), actionlint for workflow edits, git diff --check. Run current canonical checks as required by AGENTS or report exact blockers; do not claim merge readiness. If JS scripts/tests changed run corresponding Bun/node checks. No need to wait for hosted CI.
- Deliver commits for coherent historical retirement and meta-contract cleanup (number of commits flexible); push branch once work package complete. PR report includes SHA, removal ledger, retained live controls, commands + exit/test counts/skips, exact blockers, CI run URL/status if available, and decisions requested. No implementation agent approval.

Leader review WP1: compare baseline to submitted HEAD, inspect full diff and touched source, trace removed callers/fixtures, independently check negative-test behavior and current compatibility obligations, inspect CI as available. Require correction for stale references/dead code, missing coverage, weakened trust, extra tooling. Dispatch WP2 only after source acceptance or explicit bounded overlap decision.

## WP2 — CI execution topology and agent feedback (NOT dispatched)

Own all redundant verification scheduling and local command/policy simplification on accepted WP1 HEAD. Preserve 13 selectors and aggregate gate, current required lane semantics and every supported OS/feature obligation. Do not redesign release transaction or path classifier without leader decision.

- Build temporary execution inventory in PR comment: job, event/path selectors, platform, command, cwd, env, profile/features, filters/ignored, real coverage and consumers. Include static, release_contract, linux_process_runtime, validate Rust/desktop-native, desktop_web, updater_contract, signing_proof, candidate/packaged/updater, security and website. Identify duplicate Node process-session, xtask suite, release_v4::tests, build/typecheck work, feature configurations; distinguish actual duplicate from cross-platform isolation. Compare logs and discovery counts where possible.
- D4 first: remove release_v4::tests duplicate only if later full suite includes same tests/env/feature and no changed fixture state; retain ignored tests explicitly executed and release self-test unique behavior. Narrow overlapping same-platform full xtask suite execution or combine within existing lanes if verified equivalent; do not drop Linux runtime or Windows registry/process coverage. Preserve setup/cache/provenance and fail-closed aggregate checks; no change to action versions/tool pins. Preserve desktop bundle reuse and Pages exact validated artifact.
- Review feature matrix: retain production default/no-default and all-feature compile/lint, distinct behavior tests; propose any reduction with evidence of discovery and coverage for leader decision before applying. Keep test thread cap. Do not adopt Nextest/Bazel/just in this change. Evaluate only if it can be measured without dependency changes, optional.
- Clarify local commands and coverage; update AGENTS.md, xtask/AGENTS.md, CONTRIBUTING.md, relevant scoped guides and docs/ci-validation-topology.md. Local focused checks plus exact-head required CI for merge readiness; no unconditional unrelated local all. Keep check all existing semantics/name as explicit Rust/static/desktop convenience. Add concise test and retirement principles from spec. Preserve full manual/scheduled, source observation/skip semantics and official security gates. No new command unless leader decides.
- Verify actionlint, classifier positive/negative mixed/fork/unknown cases, aggregate shell checks, touched xtask unit/integration and package checks, production feature checks when changed, focused app commands, git diff --check. Report comparable actual CI timing or unavailable; no numeric target.
- Acceptance: before/after inventory proves equivalence of removed work, no missing required selector/aggregate status or proof, no obsolete step guard/test fixture, current docs agree with actual commands. Leader reviews exact pushed SHA without waiting for CI; issues WP3 dispatch after source acceptance.

## WP3 — Product test rationalization and final integration (NOT dispatched)

Own test-suite cleanup across desktop, website and Rust fixture families with a live-behavior map; preserve product source/behavior. This is one substantial package, not per-file tasks.

- Inventory desktop 23 ordinary E2E spec paths and 50 source unit test files, website 4 E2E specs and unit suite, Rust native/planner/settings tests. Identify overlap by invariant, not count/name. Start desktop library.spec.ts, library-layout, workbench layout/state/resize/motion, design-system-finishing, player-dock-density, theme-accessibility, visual-evidence; website accessibility.spec.ts, navigation, site-contracts and verify scripts. Remove tests solely freezing retired CSS/structure/phase details; merge parameterized duplicate scenarios only if meaningful assertions preserved. Prefer low-level tests for pure logic and E2E for user interaction, keep race/focus/responsive/accessibility/real layout invariants and no arbitrary sleeps or tolerance changes.
- Separate manual capture-only visual-evidence.spec.ts discovery from routine E2E via existing runner/config or separate explicit project/command; preserve image refresh and published provenance. Don't invent redundant new capture tool. Check list output and capture invocation (without writing production asset changes) and ensure default run has no capture-only skips. Preserve actual regression visual tests.
- Review Rust test fixture duplication and historical-only evidence; no bulk deletion by file size/name. Retain property/golden independently validated tests, supported song formats, settings migrations, no-alloc, cleanup, admission, worker retirement, native event/fault handling, package/updater/registry coverage. If uncertain leave protected test and report precise reason. Avoid broad reorganizations that merely move files.
- Whole branch cleanup: inspect all changed/deleted files and refs; remove dead imports/helpers/test data/allowlists/commands/CLI help/aliases/dependency entries/old active docs. No old and new architecture operating in parallel. Ensure no work-order terminology or planning scaffolding in final active source. No permanent cleanup checker.
- Verify appropriate Rust fmt/clippy/test and feature builds, desktop Bun install --frozen-lockfile + check + E2E and bundle smoke as relevant, website Bun install --frozen-lockfile + check/lint/format:check/build/verify:dist/verify:seo/test:unit/test:e2e as relevant, actionlint and git diff --check. Confirm local environment limitations, no actual SendInput/ReceiveOnly. Report exact commands, exit, counts/skips and current source. No blind repeat of prior commands if relevant source unchanged; final source identity must be explicit.
- Leader conducts final cumulative review, records decision/archive links, orders removal of temporary spec/plan (same branch; not a new package of feature work), reviews final diff/HEAD, checks exact required CI, and reports merge readiness to owner. No auto-merge, release or deployment authorization.

## Implementation handoff template (PR comment)

```text
IMPLEMENTATION HANDOFF — WPn
Base accepted SHA:
Submitted HEAD SHA:
Commits:
Scope delivered:
Removal ledger: item | former caller | current obligation | retained proof | evidence
Retained exceptions / decisions needed:
Checks: command | cwd/platform/features | exit | test counts/skips | log evidence
CI: exact HEAD run URL and status (pending is valid)
Residual risk / not run:
git diff --check and clean worktree:
Ready for SOURCE REVIEW (not merge approval).
```

## Leader acceptance register

- D0: spec and plan issued from baseline 42d04f30a5b35e0d1734f6c1f092226281291f89. WP1 authorized; WP2/WP3 held.
- WP1: awaiting implementation handoff.
- WP2: not dispatched.
- WP3: not dispatched.
- Final merge: not authorized.
