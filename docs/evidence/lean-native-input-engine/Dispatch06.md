# Dispatch 06 — final source closeout

Status: **source closeout complete; WP6 native execution remains BLOCKED; G3
remains OPEN.**

Reviewed source: `af9b4b9ed676c0c94d743f697498956338f73d06`, tree
`0f19c45ad3bbb859279ec95886c1180f31994b60`. Binding decisions are in [Leader
Review 05 / Dispatch 06](https://github.com/pumni/Sky-Auto-Player/pull/713#issuecomment-7502849205),
the [Dispatch 05 authorization](https://github.com/pumni/Sky-Auto-Player/pull/713#issuecomment-7500481287),
and its [exact-SHA handoff](https://github.com/pumni/Sky-Auto-Player/pull/713#issuecomment-7502270039).

## Accepted source outcomes

WP1–WP5/WP5-R are accepted within their evidence scope. Production architecture
and tuning are frozen. The hosted packaged qualification evidence was accepted
at the reviewed `af9b4b9` source in workflow run
[`47964546339`](https://github.com/pumni/Sky-Auto-Player/actions/runs/47964546339),
job `147139697308`, artifact `16124539409`. The run verified installer SHA-256
`976c3714a9d36469c3bd3bc85fd7f23816d3b9c5e4f2499102869070d2638b17`, updater
sidecar SHA-256
`1238d86bed5099998af68b686b2935fee88e39e298db8c14feb69757c7ad07db`, and
archive SHA-256
`ecbf3335828c335f74f21748b7d751c1d2fae40fa3796db6c0f68d093392257e`.
The Leader checked workflow steps/logs and artifact metadata but did not
download or re-hash the archive. This hosted result applies to the reviewed
source and is distinct from the incomplete local unsigned installer evidence
in Dispatch 05.

No accepted evidence establishes a native SendInput speedup, receiver
improvement, gameplay result, G3 qualification, or merge readiness.

## Selector test matrix correction

The selector implementation is unchanged. This closeout replaces the
redundant second Production/default-policy case described in Dispatch 05 with
an explicit Production/`ProductionFixed` case. Dispatch 05 remains immutable
as prior evidence. The regression keeps the default policy case and both mock
combinations; it asserts effective wait, requested policy label, selected
source, threshold in microseconds, and exact QPC ticks at 10 MHz.

| Backend | Configured test policy | Effective wait | Requested policy label | Threshold / QPC ticks | Source label |
| --- | --- | --- | --- | --- | --- |
| Production | `LegacyTestWideSpin` from `WorkerConfig::default()` | Production | `production_fixed` | 1000 us / 10,000 | `production_fixed_1000us` |
| Production | Explicit `ProductionFixed` | Production | `production_fixed` | 1000 us / 10,000 | `production_fixed_1000us` |
| Mock | `LegacyTestWideSpin` | Mock test | `legacy_test_wide_spin` | 20,000 us / 200,000 | `legacy_test_wide_spin` |
| Mock | `ProductionFixed` | Production fixed | `production_fixed` | 1000 us / 10,000 | `production_fixed_1000us` |

Only the existing test-support regression was changed. No production source,
timing, scheduling, dependency, feature, or qualification-profile change was
made. The independent production-fixed startup/cancellation test remains.

## Whole-branch source, consumer and deletion audit

The audited range is `origin/main` at
`33d4b07367d6726613bad1f4e6c495cb19c6d1d0` through reviewed source
`af9b4b9ed676c0c94d743f697498956338f73d06` (28 commits ahead, no commits
behind at review). The reviewed branch delta covered 49 files; Dispatch 06
adds only this test correction and source-closeout documentation/removal of the
completed temporary work orders.

- `select_fixed_spin_threshold` has one worker-boot consumer and uses the
  already resolved `EffectiveRuntimePolicy.production_wait`. Production wait
  remains fixed at 1000 us; only the legacy mock-test path uses 20,000 us.
- Whole-tree search of live `crates`, `apps`, and `scripts` found no
  `PhysicalStudyHook`, `physical_study` module, arbitrary test spin override,
  `TestFixedOverride`, or test-clock override references. Historical reports
  remain unchanged as provenance.
- Retired campaign-only sweep, foreground, counter, clock and report paths
  remain deleted. Independent dispatch ordering/admission, resource lifecycle,
  cleanup, authority, timer-failure and no-allocation checks remain. The exact
  authorized child fixture remains scoped to its own test-owned child; the
  receive-only sink termination helper was not run.
- No workflow, security boundary, release authority, playback runbook,
  production timing/scheduling code, or dependency/feature contract was
  changed by this closeout. Existing accepted branch-level compiler-pin and
  unused dependency removals are unchanged.

The completed temporary SPEC and implementation plan are archived by immutable
links and file hashes in [HISTORY.md](../../HISTORY.md). The active route map no
longer points to those work orders. Current product requirements remain in the
owning playback, verification and security contracts.

## WP6 and remaining boundary

Leader accepted WP6 feasibility, but native execution is BLOCKED and G3 is
OPEN. The existing acceptance and receiver binaries remain bound to code
commit `13286006b4bc1c8a9402a283812dc042b215ff9e`, tree
`8e3632eee52bee33287f2651a8c64533b00a1ceb`; that is not the final docs HEAD
and no final-HEAD native artifact was created. No native preflight plan exists.

For clarity, the proposed three-session candidate characterization describes
**900 sender packets** and **6,300 expected receiver key events**. It is not a
paired baseline, native qualification, or G3. A separately scoped Owner
decision and complete G3 coverage/authorization plan are required. No new
profile, historical profile repin, gate change, harness or receiver launch,
physical SendInput, ReceiveOnly execution, gameplay, or ETW was performed.

The existing hosted PR CI lane is used for packaged provenance on the pushed
closeout source. Its exact run/status is recorded in the exact-SHA PR handoff;
this dispatch did not wait for CI. No local signing operation or workaround was
attempted. The prior external disposable test key remains recorded as
**uncleared**; this dispatch did not access, reuse, clean up, retry, or bypass
policy for it.

Source acceptance is not G3 or merge readiness. WP6 remains blocked pending the
Owner's separate native qualification decision.
