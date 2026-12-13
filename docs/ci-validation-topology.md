# CI validation topology

This document records the accepted validation topology. The Rust-native
`cargo xtask ci classify` command is the source of lane selection. Unknown,
malformed, unavailable, ambiguous, or empty Git diffs fail closed to full
validation. It writes the lane values and `classification_reason` to stdout and
appends them to `GITHUB_OUTPUT` using a delimiter-safe multiline record for the
human-readable reason.

## Triggers

- `.github/workflows/ci.yml` runs for pushes to `main`, pull requests, and
  explicit `workflow_dispatch` requests. It also runs full validation every
  Sunday at 03:17 UTC.
- A website-affecting `main` push runs the site security and validation jobs,
  packages `apps/website/dist` from the exact validated source, and permits
  automatic Pages deployment only after both jobs and the aggregate gate succeed.
- `.github/workflows/pages.yml` is the manual Pages recovery workflow. It is
  `workflow_dispatch`-only, requires canonical `main`, and runs the pinned site
  scan against the exact dispatched SHA before building and deploying.
- Pull request runs share a workflow-and-PR concurrency group and may cancel an
  older run for the same PR. Manual runs have a unique run-ID group, and only
  PR runs are cancelable.

## Classifier outputs

The `changes` job projects these classifier outputs:

- `rust_required`: Rust workspace validation is required.
- `desktop_required`: the Desktop web/browser lane is required.
- `desktop_e2e_required`: Desktop development-server E2E validation is
  required.
- `desktop_native_required`: Windows native Desktop/Tauri validation is
  required.
- `package_required`: package and Tauri qualification is required.
- `updater_required`: updater bridge/contract/E2E validation is required.
- `release_required`: the Windows release-contract lane is required.
- `signing_proof_required`: the independent unsigned-before-sign test-key proof
  is required.
- `rust_security_required`: Cargo Audit and Cargo-vet are required for the Rust
  workspace.
- `desktop_security_required`: OSV Scanner is required for the Tauri desktop
  `apps/desktop/bun.lock` lockfile.
- `site_security_required`: OSV Scanner is required for the Astro website
  `apps/website/bun.lock` lockfile.
- `site_required`: website validation and Pages artifact packaging are
  required.
- `static_required`: typed classifier output selecting the static gate.
- `classification_reason`: the human-readable classifier explanation.

The `changes` job installs the pinned Rust toolchain, caches the xtask build,
and has a 15-minute budget for the first cold build. Pull requests explicitly
use `--diff-mode pr`: the classifier verifies that the checked-out `HEAD` is
the event head, computes `git merge-base` for event base/head, and diffs from
that merge base to the head. This avoids treating commits added to `main` after
the feature branch split as PR changes. Pushes explicitly use
`--diff-mode push` and diff `before..head`. For a shallow PR checkout,
bounded retries fetch the event base branch and the repository's
`refs/pull/<number>/head` ref; the classifier verifies that ref still names the
event head. It does not ask the base repository to fetch a fork head by its raw
object ID. Missing, mismatched, or inaccessible refs, source SHA mismatches,
absent merge bases, malformed paths, failed diffs, and empty diffs request full
validation with an explanation. `workflow_dispatch` and the weekly schedule
request full validation. Edits to the Rust classifier, its CLI dispatcher, or
CI control plane also select full validation.

After classification, the `changes` job validates all thirteen Boolean
selectors as exact lowercase `true` or `false` values. Missing or malformed
output fails classification; it is never treated as a request to skip work.
The aggregate gate validates its consumed selectors again after requiring
`changes` to succeed. It requires each selected job to report exactly `success`
and each unselected job to report exactly `skipped`.

## Ecosystem security checks

The reusable `rust-security.yml` workflow runs Cargo Audit 0.22.2 and
Cargo-vet 0.10.2 in one Rust security job. Their setup, preparation, and scan
steps keep independent prerequisite conditions; a cache miss or failure in one
tool does not suppress the other. The pinned tool cache remains read-only on
pull requests and saves only after its own successful scan.

The reusable `javascript-security.yml` workflow runs the official pinned OSV
Scanner v2.7.0 against exactly one lockfile chosen by its caller. The desktop
job scans only `apps/desktop/bun.lock`; the site job scans only
`apps/website/bun.lock`. These jobs do not install Rust or Bun. Every reusable
security run checks out and verifies the exact source SHA supplied by its
caller. A selected scan must succeed; an unselected job must report `skipped`.
Missing, malformed, cancelled, failed, or unexpectedly skipped required proofs
fail the aggregate gate.

Desktop product changes select both Rust and desktop security. Website changes
select website security. Rust tooling-only changes select Rust security.
Mixed paths select the union of their scopes. Shared toolchain changes and
CI/security control-plane workflow changes select all three security scopes;
unknown, malformed, unavailable, ambiguous, or empty diffs, manual full
validation, and the weekly run keep full coverage. These rules apply uniformly;
there are no PR-specific exemptions.

`static_required` is a typed classifier output. It retains the existing static
lane selection rule and does not depend on parsing the human-readable
`classification_reason`. `desktop_required` is the final Desktop web/browser
meaning; native validation uses the separate `desktop_native_required` output.
`desktop_e2e_required` remains the development-server E2E selector.

Known documentation-only changes select the static contract gate, including
deletions of non-Markdown targets under `docs/`. The explicit guide files are
root `README.md`, `CHANGELOG.md`, `AGENTS.md`, and `CONTRIBUTING.md`, plus
`apps/desktop/src-tauri/AGENTS.md`, `apps/desktop/tests/AGENTS.md`,
`crates/sky_player/AGENTS.md`, `docs/AGENTS.md`, and `xtask/AGENTS.md`.
General `docs/**` and `docs/releases/**` remain static-only. The website unit
fixture reads `docs/playback-engine.md`, so that guide selects both static and
website validation. The static documentation-integrity check scans top-level
repository Markdown and Markdown under `docs/` for one-line inline local links;
it is not a complete CommonMark checker and does not scan scoped guidance files
outside those locations.

The shared `scripts/process-session.mjs` runner selects its existing Rust,
desktop, and native validation plus desktop E2E and website validation because
both desktop and website E2E launchers import it. Desktop E2E selection also
runs the production-bundle smoke. Its unit-test file,
`scripts/process-session.test.mjs`, keeps the existing Rust, desktop, and
native selection without desktop E2E or website validation; the consumer scan
found no site or browser E2E launcher importing that test file.

The Windows `validate` job owns this process-session test and is selected when
either Rust or native validation is required. Its Rust workspace proof runs
only for `rust_required`. The independent Windows `desktop_native` job runs
only for `desktop_native_required` and owns `cargo xtask check desktop-native`.
For a native-only change, both jobs run: `validate` supplies the existing
process-session proof while `desktop_native` supplies the native feature and
binding proofs. Both results are required by the stable aggregate gate.

The Linux `static` job installs Go 1.25.0 and actionlint v1.7.12 at pinned
versions, then validates every `.github/workflows/*.yml` file before running
the Rust static and security contracts. It also runs deterministic offline
fixtures for the read-only CI metrics tool. The Rust release-runner contract
checks that these pins and the actionlint invocation remain in CI.

Unknown paths, classifier failures, and explicit full validation set every
lane to true. Security jobs are independent and never consume the candidate
artifact as a substitute for a dependency proof.

## Rust test execution across hosted jobs

The Ubuntu `static` job runs the default xtask test suite from the repository
root with the pinned Rust toolchain. A release selection always implies
`static_required` in the classifier, including mixed and fail-closed full
selections, so the Linux `linux_process_runtime` job does not repeat that
suite. It keeps its distinct release build and production subprocess/recovery
smoke test. Both jobs remain selected and independently required by the
aggregate gate when their selectors are true.

The Windows `release_contract` job keeps the release mock self-test, the
private-key verifier regression, the complete default xtask suite, and the
`sky_windows_security` registry/process tests. The complete suite covers the
release-module tests in that same job. The ignored signing readback test
remains explicitly invoked by `signing_proof`. Windows workspace validation
uses independent `validate` and `desktop_native` jobs: the former runs the
production Rust feature matrix only for `rust_required`, while the latter runs
the native production configurations and all three binding-test
configurations only for `desktop_native_required`. The `validate` job remains
selected for either lane so native-only changes retain the Windows
process-session proof. Linux production process qualification, Windows
registry/process behavior, and release artifact, security, package, and
signing jobs remain independent coverage.

The aggregate status remains exactly `Sky Auto Player — required CI gate`.
It requires every selected validation lane to succeed and permits an unselected
lane only when its classifier output requires that lane to be skipped. A
successful workflow with a missing required status is not equivalent to this
gate. The status job also requires each selected proof job to succeed and each
unselected proof job to report `skipped`.

## Representative path matrix

| Changed path or event | Product and validation selection | Security scopes |
| --- | --- | --- |
| `README.md`, `CHANGELOG.md`, `CONTRIBUTING.md`, root and known scoped `AGENTS.md`, or `docs/**` other than `docs/playback-engine.md` | Static contract gate only; documentation deletions, including linked non-Markdown targets, remain visible to docs integrity | None |
| `docs/releases/**` or release notes | Static contract gate only; release assembly consumes the matching notes file when applicable | None |
| `docs/playback-engine.md` | Static contract plus website validation and validated Pages artifact; website unit tests consume this guide | Website only |
| `scripts/process-session.mjs` | Existing Rust, desktop, and native validation plus development browser E2E, production-bundle smoke, and website validation; shared by both E2E launchers | Rust workspace, desktop JavaScript, and website |
| `scripts/process-session.test.mjs` | Existing Rust, desktop, and native validation; no browser E2E or website consumer | Rust workspace and desktop JavaScript |
| Website source under `apps/website/**` | Website validation and validated Pages artifact | Website only |
| `apps/website/package.json`, `apps/website/bun.lock` | Website validation and validated Pages artifact | Website only |
| `.github/actions/site-validate/**` | Static contract plus website validation and Pages artifact | Website only |
| `apps/desktop/src/**` on a PR | Desktop web/browser and E2E; Windows jobs remain path-selected | Rust workspace and desktop JavaScript |
| Windows integration paths:<br>`apps/desktop/src/bridge/tauriBridge.ts`<br>`apps/desktop/src/bridge/startupTelemetry.ts`<br>`apps/desktop/src/bridge/generated/**`<br>`apps/desktop/src/platform/runtime.ts`<br>`apps/desktop/src/platform/windowControls.ts`<br>`apps/desktop/src/platform/startupWindowReveal.ts`<br>`apps/desktop/src/platform/systemAppearance.ts`<br>`apps/desktop/src/platform/externalLinks.ts`<br>`apps/desktop/src/app/BootstrapGate.tsx`<br>`apps/desktop/src/app/usePackagedSmokeTest.ts`<br>`apps/desktop/src/main.tsx` | Desktop web/browser and E2E plus Windows native and NSIS package qualification | Rust workspace and desktop JavaScript |
| Any `apps/desktop/**` change on a `main` push | Desktop web/browser, E2E, and Windows candidate/package qualification | Rust workspace and desktop JavaScript |
| `apps/desktop/package.json`, `apps/desktop/bun.lock` | Desktop web/browser, candidate/package, and updater validation | Rust workspace and desktop JavaScript |
| `apps/desktop/src-tauri/**`, including `src-tauri/Cargo.toml` | Native and package lanes; updater/release lanes remain path-specific | Rust workspace and desktop JavaScript; no site validation |
| Workspace manifests, `Cargo.lock`, `crates/**`, or `.cargo/**` | Existing Rust, native, package, updater, and release lanes remain selected by path | Rust workspace; desktop JavaScript also runs when the changed path selects desktop product validation |
| Rust tooling-only change such as `xtask/Cargo.toml` | Rust validation | Rust workspace only |
| `.config/security_audit_baseline.json` | Rust security policy validation | Rust workspace only |
| `.bun-version`, `rust-toolchain.toml`, Rust setup action, or shared toolchain resolver | Full existing validation coverage | Rust workspace, desktop JavaScript, and website |
| `.github/workflows/ci.yml`, security workflows, `pages.yml`, or `release-v4.yml` | CI control-plane or owned release/site validation; existing product gates remain | Rust workspace, desktop JavaScript, and website |
| Mixed desktop and website changes | Union of desktop and website validation | Rust workspace, desktop JavaScript, and website |
| Unknown, ambiguous, malformed, or empty diffs; manual full validation; weekly validation | Full fail-closed validation | Rust workspace, desktop JavaScript, and website |

Multi-path changes use the union of their lane requirements. A release note
does not suppress a lane required by another changed path.

The classifier keeps these Tauri entrypoint and adapter paths in an explicit
Windows integration owner set. A Rust regression test also scans production
`.ts`/`.tsx` files for direct runtime imports from `@tauri-apps/api/*` and
`@tauri-apps/plugin-*`, excluding test/spec files, declaration files, and
type-only imports, and asserts that each importer selects Windows native and
package qualification.
This scan is test-only; path classification does not inspect frontend source at
runtime. New Tauri runtime adapters must be added to the explicit owner set.

## Build-once boundaries

- The current Tauri candidate is built once and its exact bytes are consumed
  by packaged and updater qualification.
- The updater bridge is built once and consumed by updater E2E.
- The Desktop web production bundle is built once per `desktop_web` job, then
  previewed for bundle smoke testing.
- The site `dist` is built and tested once in the CI `site` job, packaged
  directly from that directory, and deployed as the exact validated Pages
  artifact.

Desktop development E2E and production-bundle smoke use separate Playwright
result directories under `apps/desktop/test-results`. Playwright retains a
trace only for failed tests. CI uploads only the failed lane's result directory
with run, attempt, and lane attribution, for seven days. Uploads do not run on
success or cancellation. The desktop Playwright config does not produce an
HTML report, so CI does not claim or upload one. The retained traces and test
results contain synthetic mock UI data; they exclude credentials, environment
dumps, installers, signing material, and dependency directories.

Site CI and local builds invoke Bun/Astro directly. The website embeds stable
download and release history destinations without reading desktop version
metadata or calling a release API. CI validates the build, output, SEO, and
functional contracts. Manual Pages recovery verifies the built output and
SEO before deployment. See the [website release policy](../apps/website/README.md#release-destinations).

## Deliberate non-deduplication

Separate runner checkout, Rust setup, and Bun setup remain where they preserve
job isolation and parallel execution. The Windows validation dependency check
is shared within `validate` because both native validation lanes require the
same tool list; lane-specific repository checks remain separate.

Release-specific, updater, signing, SBOM, NSIS, browser, accessibility, and
artifact-integrity tests remain in their existing jobs. This topology does not
trade those checks for shared state.

## Local impact inspection

`cargo xtask ci classify --working-tree [--base <ref>]` is a read-only preview of PR-mode
lanes for staged, unstaged, and untracked non-ignored paths relative to HEAD, or from
the local merge-base of an explicit base ref.
It uses the existing classifier, treats renames as deletion plus addition, and
fails closed on Git errors, missing base commits, or malformed paths. This is an
advisory impact hint, not a replacement for the canonical merge gate or a
behavioral risk assessment.

`cargo xtask check <group> --json-summary` emits an `[xtask-summary]` JSON record
using schema version 1. `status` reports execution (`"passed"` or `"failed"`);
additive `coverage` fields distinguish `"complete"`, `"partial"`, `"not-run"`,
and source-unqualified `"unknown"`. Groups and executed leaves include
`duration_ms`; explicit skips and not-run leaves have no invented duration.
Catalog reuse remains explicit. Browser skip configuration is preflighted before
check commands and is recorded without exposing its environment value.

Preflight runs before any leaf and reports its own `status`. For `all`, `rust`,
`desktop`, and `desktop-native` it also verifies once — not per nested dispatch —
that the compiler this process will use is the pinned one, recording
`rust_toolchain: "passed"`. A conflicting `RUSTUP_TOOLCHAIN`, `RUSTC`, or
`CARGO_BUILD_RUSTC` selection fails the whole invocation with
`rust_toolchain: "failed"` and `reason: "rust-toolchain-verification-failed"`;
every requested group and leaf is reported `not-run` and the exit status is
nonzero. `static` is a source-only contract, so it records
`rust_toolchain: "source-only"` and skips the compiler probe; an already-built
`xtask` binary can run that group without a compiler, while the `cargo xtask`
alias itself still builds with the pinned toolchain. The preflight requires Node;
direct `cargo fmt`, `cargo test`, and `cargo build` invocations do not.

The summary reports start and finish source observations (`head`, `tree`, and
`status`), along with `overall_status` (`"clean"`, `"dirty"`,
`"changed-head-or-tree"`, or `"unknown"`); it records working tree cleanliness
at start and finish without asserting continuous immutability throughout
execution. Non-clean inputs are identified with an `unqualified-` prefix on
`source_identity`, and top-level coverage is `"unknown"`. A successful group
with an explicit skip has execution status `"passed"` and coverage `"partial"`.
Ordinary failures still emit the summary while preserving non-zero exit
semantics. Development verification commands stream stdout and stderr live;
stderr records exact program, arguments, working directory, exit outcome, and
elapsed time, without logging environment values. Preserve the raw command log,
exit code, and source identity separately. This summary is not merge
authorization.

## Local command roots

- At the repository root, choose the pinned local group covering the changed
  source: `cargo xtask check static`, `cargo xtask check rust`, or
  `cargo xtask check desktop`. `cargo xtask check all` runs these local static,
  Rust, and desktop groups in order and stops at the first failure. It does not
  replace required hosted CI, which includes separately selected operating
  system, security, package, signing, updater, and release jobs. Verify those
  jobs at the exact PR HEAD before claiming merge readiness. Rustup selects the
  pinned compiler from `rust-toolchain.toml` (see [Rust toolchain
  policy](rust-toolchain-policy.md)). `cargo xtask check desktop-native`
  runs warning-denying native Tauri production lint, all-feature checking,
  and generated binding comparison. `cargo xtask check rust` also lints each
  first-party library separately without test features, in the `dist` profile,
  plus the standalone xtask binary before the all-feature Clippy/test pass.
- On Windows, synchronous development Cargo checks report root exit separately
  from owned Job Object cleanup. The root retains its 30-minute watchdog. After
  root exit, remaining job members receive up to five seconds to exit naturally
  within the remaining command budget. The runner terminates residual members
  of that job and requires confirmed zero members and complete pipe draining.
  Root failure, unconfirmed cleanup and stream errors fail the command. Bun,
  supply-chain tools, and release, signing and updater process paths keep their
  existing completion rules.
- Every owned Windows child is created with its primary thread suspended,
  assigned to its kill-on-close Job Object, and resumed only after the new job
  reports exactly the root member. Assignment, resume, or bounded startup
  cleanup failure prevents the command from starting successfully.
- Run desktop Bun commands from `apps/desktop/`. `bun run dev` starts Vite;
  on Windows, `bun run tauri:dev` starts the native shell around Vite.
- Run website Bun commands from `apps/website/` with its own frozen lockfile.
  `bun run check`, `lint`, `format:check`, `build`, `verify:dist`,
  `verify:seo`, and `test:e2e` are the standalone site gates.
- The Tauri packaging hook is configured for the `apps/desktop/` working
  directory and runs `bun run build`. Calibration is no longer a packaged
  executable or package-time build step; native wake diagnostics remain part of
  the production runtime.

## Safe classifier extension procedure

Future classifier changes must:

1. Add the path rule.
2. Add a positive fixture.
3. Add a negative or union fixture.
4. Preserve unknown-path fail-closed behavior.
5. Run classifier self-tests and the static contract.
6. Verify exact-head CI.

The fixture must demonstrate both the intended lane and the unchanged lanes
for representative multi-path and unknown-path inputs.

## Rust-owned CI and artifact tools

Rust owns deterministic CI classification, candidate and bridge schemas,
artifact inventory and digest checks, PE inspection, and the isolated
NSIS/updater fixture lifecycle. PowerShell remains for Windows
tool installation, Authenticode provider/tool invocation, and release transaction
orchestration.

| Rust owner | Current contract | Active caller or adapter |
| --- | --- | --- |
| `xtask/src/ci_classifier.rs` and unit tests | Classifies event base/head SHAs and manual full dispatch; unknown or invalid changes fail closed to full validation. | The `changes` job calls `cargo xtask ci classify`. |
| `ci_candidate.rs` and shared `ci_artifacts.rs` | Candidate schema v3 binds only the installer, updater signature, and public key; the exact four-file inventory remains locked. | Candidate producer, packaged CI, and updater fixture call `cargo xtask ci candidate create/validate`. |
| `ci_bridge.rs` and `ci_artifacts.rs` | Bridge schema v1 preserves its exact two-file inventory and detached source worktree. | `cargo xtask ci bridge build-fixture` builds and validates the bridge; updater consumers call Rust validation. |
| `ci.rs` and `updater_fixture.rs` | Verify exact-commit source identity and prepare detached fixture sources without rewriting the canonical Cargo manifest, lockfile, Tauri config, or catalog. | Updater fixture callers use the Rust-owned source preparation and validation. |

`sky_windows_security::registry` and the `xtask` NSIS/updater owners enforce the
Windows fixture boundary. `nsis_harness.rs` scopes product HKCU keys,
install/AppData roots, shortcuts, child processes, and cleanup to a unique
runner-temp root. `updater_fixture.rs` verifies exact candidate/bridge bytes,
loopback HTTP, rollback, N-to-N+1 migration, old-root rejection, and user-song
preservation. Windows workflow jobs call these Rust commands directly.

## Hosted execution and teardown bounds

The `updater_bridge`, `updater_e2e`, and `packaged` jobs in
`.github/workflows/ci.yml` each have a 90-minute job timeout. The hosted
`.github/workflows/release-v4.yml` bounds its unsigned build at 120 minutes,
sign/qualification at 180 minutes, attestation at 45 minutes, publication at
60 minutes, and final verification at 20 minutes. Its preflight and metadata
jobs do not set `timeout-minutes` and therefore use GitHub Actions' documented
360-minute job default.

The fixture owners also bound individual work: bridge dependency installation
has a 45-minute deadline and bridge compilation has a 75-minute deadline;
NSIS install and uninstall children have 300- and 60-second deadlines;
updater children have 180-second deadlines. These operation deadlines do not
control teardown. Owned Windows process trees are terminated with a 2-second
teardown budget, and inherited output pipes have a 500-millisecond drain
budget. Loopback request headers have a 10-second total read deadline; each
response's headers and body share a 120-second absolute write deadline. Each
socket operation is capped at 2 seconds, and shutdown interrupts an active
socket before joining the fixture server thread. Cleanup continues across all
registered stages and returns aggregated failures. The outer job timeout
remains the final bound if a runner or operating-system operation does not
respond.

The documented GitHub Actions job default is described in the
[workflow syntax reference](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax#jobsjob_idtimeout-minutes).

## Deterministic evidence tools

`xtask/src/assembly_audit.rs` owns deterministic checks for the live
`sky_player::engine::worker::dispatch_loop::dispatch_candidate`,
`sky_player::engine::worker::admission::verify_final_packet_admission`, and the
Win32 deferred sender. Both `dispatch_candidate` and
`verify_final_packet_admission` carry `#[inline(never)]`. The `dispatch` audit
verifies unconditional CFG dominance (`entry -> verify_final_packet_admission -> deferred_sender -> on_send_completed_at -> commit_physical_packet`) with no
jump-table bypass waivers, audits the final admission gate body for fixed
modifier checks and fresh owner proof without physical sends, and checks the
post-gate suffix before `deferred_sender`. The `modifier-guard` audit checks
the fixed modifier order and the scoped Win32 send path, including one
`SendInput` between pre-call and completion QPC samples. It deliberately does
not apply copy/division thresholds to the whole worker function.

The `scripts/audit_*_assembly.ps1` files are thin adapters for these current
audits. Rust fixture tests cover accepted and rejected assembly shapes, and the
audit has also been run against actual Windows x64 `dist` assembly output.
