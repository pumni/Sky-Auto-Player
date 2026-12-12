# Playback Verification

This is the current Windows runbook. It records current-source verification
and the owners of native qualification. The current behavior contract is
[playback-engine.md](playback-engine.md); security rules are in
[SECURITY.md](../SECURITY.md). Browser tests and archived PlanOnly projections
are not native timing or gameplay evidence.

Production dispatch executes pure **Control A** for all Down, Up, and mixed
actions over the onset-only chord plan with completion-anchored releases
(`release_not_before = completion_qpc + H_ticks`), `ProcessQosPolicy` pinned to
**Default**, and a frozen pre-spin window. Experimental B/C process QoS and
runtime adaptive spin are not deployed. Physical SendInput tests require
interactive foreground authorization and the owner's explicit authorization
for the machine, receiver, and scope. In unattended CI and automated runs,
physical SendInput remains **NOT RUN**.

## Dispatch 07 source-only closeout

The closed Dispatch 07 source-only review and its non-native projections are
archived at immutable source `c8390ed8` in
[HISTORY.md](HISTORY.md) and [Issue #708](https://github.com/pumni/Sky-Auto-Player/issues/708#issuecomment-7358855495).
Those revision-bound records do not describe a current qualification route or
contain native execution evidence. Native qualification remains **NOT RUN**,
G3 remains **OPEN**, and source-only delivery does not establish merge
readiness. The production worker cleanup contract is in
[playback-engine.md](playback-engine.md).

## PR #714 source closeout

The completed PR #714 source audit, mock and planner evidence, and plan-only
native dossier are archived in [HISTORY.md](HISTORY.md#pr-714-workload-driven-playback-closeout).
Native SendInput, ReceiveOnly, and gameplay remain **NOT RUN**; G3 remains
**OPEN**. The archive does not replace this runbook or authorize execution.

In `rt-native-acceptance`, isolated safety/cleanup fixtures (`Hold`,
`CleanupFullRelease`, `StopCleanup`, `SkipCleanup`,
`PauseResumeActiveCleanup`, `SuspendResume`, `ModifierHeldAfterOwned`) use
explicit scenario-local fixed long `H` values recorded in the report
(`scenario_hold_us`, `scenario_uses_isolated_long_hold`) so control triggers
reach actively held keys without altering production defaults. Fixed-pulse
candidate workloads carry distinct identities
(`mixed-up-down-fixed-pulse-v1`, `canonical-max-chord-fixed-pulse-v1`) and do
not claim identity with immutable historical 50 ms / 40 ms variable-hold
baselines. Historical V1/V2/V3 qualification profiles are reproducible only
from their immutable Git revisions.

## Evidence reachability

A test of a helper or hand-constructed state proves only that isolated behavior.
For claims about production scheduling, admission, dispatch, or retirement,
exercise the corresponding production entry path with reachable inputs and
controlled effects, or explicitly bound the claim. Prefer the existing
`ProductionDispatchTestHarness`, fault injection, and independent golden or
reference invariants. A passing synthetic state is not proof of a reachable
production transition. Native timing and physical-input claims still require
the separate qualification below.

## Local Windows gates

Select pinned checks relevant to the changed source and run them from the
repository root. This reference list is not a requirement to run every command
for every change. Record the exact command, exit code, test count, ignored or
skipped tests, and any environmental limitation.

    cargo xtask check rust
    cargo test --locked --manifest-path Cargo.toml -p sky_player --features test-support --test rt_dispatch_no_alloc -- --test-threads=1
    cargo test --locked --manifest-path xtask/Cargo.toml audits::security::tests -- --test-threads=1
    cargo check --locked --manifest-path Cargo.toml -p sky_player -p sky_dispatch_win32 --all-targets --features sky_player/real-input-acceptance
    cargo check --locked --manifest-path apps/desktop/src-tauri/Cargo.toml -p sky_desktop_shell --lib
    cargo test --locked --manifest-path apps/desktop/src-tauri/Cargo.toml -p sky_desktop_shell --lib --all-features -- --test-threads=1
    cargo clippy --locked --manifest-path apps/desktop/src-tauri/Cargo.toml -p sky_desktop_shell --lib --all-features -- -D warnings
    cargo xtask check static --skip-supply-chain
    cargo check --locked --manifest-path Cargo.toml -p sky_player --bin rt-native-acceptance --features sky_player/real-input-acceptance
    pwsh -NoProfile -File scripts/test_run_native_case_contracts.ps1
    pwsh -NoProfile -File scripts/native_acceptance_sink.ps1 -SelfTest
    git diff --check

For broad local coverage, **cargo xtask check all** runs the local static,
Rust, and desktop groups. It does not replace required hosted checks at the exact
PR HEAD. If pinned supply-chain tooling is unavailable, report the blocker and
the exact partial scope. **check static --skip-supply-chain** does not satisfy
or waive the supply-chain gate.

### Clean Windows LF checkout

`.gitattributes` pins the desktop and website text files to LF. An existing
Windows worktree created before that rule was applied may still contain CRLF
materializations even when the index and Git attributes are correct. Do not
change global Git settings, mass-renormalize source, or force-refresh a dirty
worktree to address a formatter result. Verify the attributes and use a new,
unused short-path worktree at the exact source revision:

    git check-attr text eol -- apps/desktop/biome.json apps/website/package.json
    git -c core.autocrlf=false worktree add --detach <unused-short-path> <exact-sha>

Run the owning checks there. Remove the disposable worktree with normal
`git worktree remove <path>` after verifying the exact path; if Git or local
command policy blocks cleanup, leave it in place and report the path. Do not
use recursive deletion as a workaround.

Interruptible cleanup retry backoff (`15`/`50`/`100` ms on the worker's
`OwnedEvent`) is covered locally without physical `SendInput` by deterministic
injected monotonic-clock/wait-seam tests (`sky_dispatch_win32` `cleanup_backoff`),
real Windows `OwnedEvent` no-send wake tests, and end-to-end `sky_player` worker
tests exercising event consumption during cleanup backoff followed by Resume,
Stop, stale-Resume invalidation, clean-paused wait, wait-failure error
preservation, non-focus probe error preservation, and unwind budget/evidence
conservation. These no-send tests and `rt_dispatch_no_alloc` verify functional
lifecycle invariants and zero heap allocation on the tested path only; they do
not measure native signal-to-revalidation latency or substitute for separately
authorized paired native qualification.

The backoff gate scenario proves consumption of a coalesced/pre-signalled
focus-loss interrupt by the real `OwnedEvent::wait_timeout`; it does not
attribute `Ok(true)` to a unique signal or prove a kernel-blocked wait race.
The pending-Resume case uses `Inconclusive` probe evidence, checks generation
advancement and superseded intent, and records the actual terminal admission
error (`tracked cleanup origin is not foreground`, `probe=Inconclusive(1)`).
The current production predicate does not classify that second attempt's
pre-send owner/focus rejection as resumable `FocusWithheld`; the test preserves
this fail-closed result and confirms focus return emits no additional Down.
Separate tests continue to cover resumable generation invalidation. Gate and
outcome watchdogs fail visibly.

For changed frontend or website sources, run the owning Bun checks from that
application directory. For shell lifecycle changes, also run the
**sky_desktop_shell** all-features test above. The relevant tests cover terminal
races, sender anomalies, session fencing, join and retirement ordering,
foreground recovery, bounded cleanup, quarantine, and watcher fallback.
Report focused command output rather than treating a browser mock as a native
sender test.

Qualification report versions are separate from harness binary manifest
schemas. The offline lifecycle trace report schema v4 is a separate contract
documented below.

Run the desktop check from the desktop package and the website checks from
the website package:

    Push-Location apps/desktop
    bun run check
    Pop-Location
    Push-Location apps/website
    bun run check
    bun run lint
    bun run format:check
    bun run test:unit
    Pop-Location

## Archived qualification procedures

Revision-bound campaign and publication procedures are archived by immutable
source revision in [HISTORY.md](HISTORY.md), including the
[WP4](HISTORY.md#pr-718-rust-first-tooling-wp4-archive),
[WP5](HISTORY.md#pr-718-rust-first-tooling-wp5-archive), and
[WP6](HISTORY.md#pr-718-rust-first-tooling-wp6-archive) records. Those source
links preserve provenance; the archived commands and manifests are not current
operations or authorization to run them. The current tree has no PlanOnly
campaign route. The immutable [native playback evidence archive](HISTORY.md#lean-native-playback-evidence-archive)
retains the original blocked, incomplete, and NOT RUN statuses.

The existing [`run_native_acceptance_case.ps1`](../scripts/run_native_acceptance_case.ps1)
is a direct, manual no-manifest adapter for DispatchCore and Scheduler. It
expects the release-path acceptance binary and uses the independent
project-owned WinForms ReceiveOnly sink; it is not immutable-artifact
qualification and does not itself establish a native result. Its target,
foreground, stream, sequence, cleanup, and Scheduler queue checks remain.
Unsupported profiles and retired manifest/binary parameters are rejected
during parameter binding, with no fallback route. A separate owner decision
and explicit authorization for the machine, receiver, and scope are required
before any physical or ReceiveOnly session; the adapter does not implement an
owner approval gate.

The run configuration hashes the selected executable but does not verify a
build receipt; `cargo_profile` and `cargo_features` record the expected release
target configuration, not verified build provenance. `expected_hold_us` is the
nominal one-frame floor including the timing margin, not necessarily the
effective scenario hold; use `scenario_hold_us` in the native report when
present. The Rust minimal receiver and native telemetry compatibility remain
available. No physical input, receiver launch, or ReceiveOnly qualification
occurred; G3 remains **OPEN** and native qualification remains **NOT RUN**.

## Current offline lifecycle evidence

The current `dispatch_lifecycle` evidence format is schema v4. The Rust example
[`dispatch_lifecycle_evidence.rs`](../crates/sky_player/examples/dispatch_lifecycle_evidence.rs)
uses the live scheduler with deterministic mock senders and records zero native
SendInput calls. It checks that an Up transport commit permits the next
same-key Down at its authored target, then checks that Pause completes verified
cleanup, sends nothing while paused, and permits a fresh authored-due Down after
the Resume control commits. Its timing object records FPS, frame interval, hold
frames, Timing Margin, H, and QPC frequency; it has no cleanup-delay or
resume-barrier fields.

Use the offline Rust commands with an absolute path outside the repository. The
lifecycle command requires a new destination and writes only complete schema v4
mock evidence. The validator reads an existing report and never runs the
producer or writes files:

    cargo xtask qualification lifecycle --output <absolute-external-new-json-path>
    cargo xtask qualification validate --report <absolute-json-path>

Both commands require a clean checkout and derive source identity from Git.
The lifecycle producer uses the pinned Cargo example with `test-support` only.
It invokes Cargo internally with `--locked --offline`; dependencies must
already be in the local Cargo cache, and the public lifecycle command has no
`--offline` option. These operations do not build or launch the physical
acceptance runner, launch a receiver, or publish evidence. Validation rejects
malformed, incomplete, wrong-source, unsupported, or non-v4 reports. Schema v4
is the only current lifecycle report reader; schemas v1–v3 have no current
reader. Native telemetry schema 28 is current; schemas 25–27 remain pinned
key-fixture compatibility evidence. The lifecycle output parent must already
exist, be outside the checkout, and be trusted against concurrent modification;
the no-clobber and owned-file cleanup checks do not claim defense against a
hostile writer with access to that directory. The separate Authenticode
CMS/SPC verification, updater, signing, credential, and release paths are
unchanged.

These mock and contract checks do not run native input. Native ReceiveOnly and
gameplay evidence remain subject to the authorization and runbook above.
Raw Up syscall count sums
`TerminalSendAttemptEvidence.raw_calls` for the worker terminal cleanup. It
does not use `ReleaseAllOutcome.attempts`, which counts admitted cleanup
attempts before the sender call. A withheld attempt or a pre-send failure adds
zero raw calls; unavailable raw evidence remains missing instead of becoming
zero. Raw counts retain their stop-cleanup run IDs. Any unavailable mandatory
metric marks the lifecycle report **INCOMPLETE**. Archived PlanOnly procedures
do not produce current-source lifecycle results.

Native ReceiveOnly requires a later owner decision and an explicitly controlled,
safe receiver. Do not substitute gameplay for the ReceiveOnly harness.
Archived PlanOnly projections, mocks, builds, and desktop tests are not gameplay
acceptance.

## Evidence interpretation

Keep sender timing separate from game sampling. **SendInput** completion does
not prove the game registered a note. Report missing or inconclusive measurements,
raw counts, skipped tests, and provenance gaps. Do not claim acceptance when a
required test, manifest identity, or native measurement is absent.
