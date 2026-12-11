# Lean native input engine — Dispatch 04 / WP5 closeout

Status: **WP5 implementation and verification submitted for Leader review**.
WP1/WP1-R are accepted, WP2 is closed with the existing foreground/admission
architecture retained, WP3 is accepted with Rust-native `OwnedHandle`, and WP4
is closed with the production 1000 us spin threshold, current priority/QoS, and
current `dist` configuration retained. WP6 execution remains locked; this
report includes planning only. The binding review and work order is [Leader
Dispatch 04](https://github.com/pumni/Sky-Auto-Player/pull/713#issuecomment-7497154969).

Repository: `pumni/Sky-Auto-Player`; branch:
`refactor/lean-native-input-engine`; PR: [#713](https://github.com/pumni/Sky-Auto-Player/pull/713).
Accepted Dispatch 04 baseline R0:
`03c0bef132fe2c9bbc39c22146d13e718b9e9d95`, tree
`faf12e8f6527d3635a84a036d05d22c8741caf18`. The exact final source SHA/tree
and push identity are in the PR handoff; this report is included in that source
commit.

## Source changes

- Kept native event, waitable timer, retained process, temporary process, and
  token ownership in `OwnedHandle`, with immediate adoption after successful
  acquisition and borrowed raw handles at Win32 API boundaries. Preserved the
  exact access masks, error reads, timer confinement, and resource lifetime.
- Removed the duplicate `cfg` on `AuthorityDropCounter::drop`, obsolete
  process-wait and asynchronous modifier-query counters, unused test exports,
  benchmark-only live-foreground harness constructor/branch, and retired
  physical-study hook/module.
- Isolated the process-wide handle-count equality oracle in its own exact
  subprocess test. The parent waits for the child and checks its result; the
  child creates/destroys its own hidden window, compares exact before/after
  handle counts, and checks the expected capture error. The equality assertion
  is unchanged.
- Removed the ignored event-wait/sleep-proxy measurement and its
  `WP3_NO_SEND_TRACE_PATH` flag. Existing direct event-wake, cleanup,
  stop/resume, and worker lifecycle correctness checks remain.
- Preserved the exact test-owned child termination fixture required by the
  canonical test gate. Its source-owned child is launched with the exact ignored
  test selector; the test retains a query/synchronize process handle, kills and
  waits only its own `std::process::Child`, then verifies that the retained
  object is signaled. No ReceiveOnly sink termination helper is executed.
- Kept `observe_current_modifier_keys` private to its production module and
  retained the qualification foreground observation under the accurately named
  `current_foreground_window_for_qualification`; its lifecycle acceptance
  consumer was migrated. Retained the test-support modifier inconclusive
  constant because an independent modifier-replan safety test consumes it.
- Removed the WP1-R campaign segment from the shared dispatch test file while
  keeping the direct-dispatch ordering, hold, pre-wait admission, observer,
  paused-idle, and lifecycle correctness tests. Removed the experiment-only
  `test_spin_threshold_us` field, `TestFixedOverride` source label, and
  threshold sweep test after the 250/500/1000 us campaign completed. The
  existing `TestWaitPolicy` test-support modes remain: `LegacyTestWideSpin`
  selects 20,000 us for legacy mock tests and `ProductionFixed` selects the
  shipping 1000 us threshold. Production configuration is unchanged. The
  independent production-fixed startup/cancellation test remains.
- Kept the independent timer failure hooks. Timer creation failure is consumed
  by `production_wait_timer_creation_failure_is_terminal_before_armed`; arm
  and wait failure hooks remain covered by timer lifecycle tests.

No production timing, scheduling, foreground, modifier, lease, hold, journal,
single-writer, cleanup, or admission behavior changed. No dependency or lockfile
change was made.

## Resource and ownership audit

The Win32 resource audit covered the actual constructors and lifecycle
consumers:

- `CreateEventW`, `CreateWaitableTimerExW`, and successful owned `OpenProcess`
  results are checked for null, immediately adopted by `OwnedHandle`, and never
  passed through a parallel manual-close path. `SetEvent`, waits, and other
  Win32 calls borrow the owned handle. The timer still carries
  `PhantomData<Rc<()>>`, preserving its prior `!Send`/`!Sync` thread confinement.
- `GetLastError` reads remain immediately after failed Win32 acquisitions;
  test-injected creation failure returns before the API call. Existing timer
  rights remain `TIMER_MODIFY_STATE | SYNCHRONIZE`. Retained process rights
  remain `PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE`; temporary process
  identity and token handles retain their narrower query-only rights.
- The current-process pseudo-handle remains borrowed. HWND remains a borrowed
  identifier. MMCSS and timer-resolution guards continue using their distinct
  release APIs and are not represented as `OwnedHandle`.
- `WindowIdentityAuthority` no longer has manual `CloseHandle` or unsafe
  `Send`/`Sync` implementations. Auto traits follow its owned fields. Its
  authority is shared through the session target/watchdog and is released when
  those owners are dropped; `NativeDispatchSession::join` joins the worker and
  watchdog but does not by itself promise that every session-target `Arc` has
  been dropped.
- Lifecycle counters are observer/drop-order evidence, not independent proof
  that the kernel closed a handle. The retained child fixture verifies the
  retained object itself becomes signaled after its owned child exits; the
  isolated process-handle count test keeps exact equality as a separate
  leak/close oracle.
- Search of the affected crate found no remaining manual `CloseHandle` path or
  unsafe `Send`/`Sync` implementation for these resources. Existing independent
  authority, cleanup, accounting, assembly-boundary, timer-failure, and
  zero-allocation oracles remain.

The retained-process regression fixture terminates and waits only for its
own `std::process::Child`. Other canonical tests and harness checks may also
create and clean up their own disposable subprocesses. The separate
`terminate_receive_only_sink_process_for_test` helper is not run by this work
package.

## Deletion and consumer ledger

| Removed mechanism | Consumer audit and disposition |
| --- | --- |
| Duplicate `cfg` on `AuthorityDropCounter::drop` | Removed; no behavior or consumer. |
| Process-wide authority-drop counter and getter | Removed; cross-test global state was racy. Per-instance drop observer remains for the lifecycle ordering test. |
| `PROCESS_WAIT_CALL_COUNT` and its getter/reset/increment | Removed; campaign-only instrumentation had no correctness consumer. |
| Async key-query counter/getter/reset | Removed; campaign-only counter had no correctness consumer. Modifier state and five Down modifier queries remain. |
| `observe_current_modifier_keys` public re-export | Removed; production sibling uses the private function; the qualification test constant remains test-support gated. |
| `clear_modifier_key_state_query_for_test` | Removed after exact search showed no consumer; independent query substitution seams remain. |
| `current_foreground_window_for_benchmark` | Renamed to `current_foreground_window_for_qualification`; its active acceptance lifecycle consumer migrated. |
| Real-foreground benchmark harness constructor and live-clock branch | Removed after WP1-R consumer deletion; deterministic mock harness remains. |
| WP1-R benchmark functions, counters, env gates, custom quantile/schema writers, and report-only test scaffolding | Removed from `dispatch_loop_direct_dispatch_tests.rs`; separate direct-dispatch and safety tests remain. |
| Arbitrary test spin-threshold override, `TestFixedOverride` source, and fixed-spin sweep test | Removed after D/E; legacy 20 ms and shipping 1000 us test policies remain. The WP1 Rust report contract now rejects `legacy_test_wide_spin` as a qualification result. |
| `PhysicalStudyHook`, `physical_study` module/export, and test actual-pre-call clock override | Removed as retired experimental implementations with no remaining consumer. |
| `measure_no_send_cleanup_signal_to_revalidation_100_pairs` and `WP3_NO_SEND_TRACE_PATH` | Removed as campaign-only measurement; separate real-`OwnedEvent` wake and cleanup correctness tests remain in `cleanup_backoff` and `sky_player` lifecycle tests. |
| Six bulky WP1/WP1-R/WP3-WP4 evidence files | Removed from active evidence after adding immutable links, byte sizes, and hashes to [HISTORY](../../HISTORY.md) at R0. |

The remaining `observe_current_modifier_keys` references are its private
definition and its internal production caller. The active
`current_foreground_window_for_qualification` consumer is the acceptance
lifecycle wait path. The test-support `MODIFIER_QUERY_INCONCLUSIVE` export
remains because `modifier_replan.rs` uses it as an independent safety oracle.
`wait_for_hint` remains because desktop retirement consumes it. Frozen config
parsing/adaptive-mode rejection and the accepted historical evidence remain
unchanged. At the historical WP1 source, `test_wp1_rust_report.mjs` was an active acceptance contract; WP5 retired that campaign-only fixture and its reporter. Its source remains available at immutable [WP4 source](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/test_wp1_rust_report.mjs). Current schema-3 observer compatibility remains covered by the Rust reader tests.

## Corrected paired evidence

No benchmark was rerun. The report uses existing WP3/WP4 D/E summaries, raw
logs, and observer traces, verifies each external file against its existing run
summary, then derives per-run matched comparisons. Original campaign reports
remain byte-identical at the immutable R0 links in [HISTORY](../../HISTORY.md).
The old `authored_deadline_relative_qpc_ticks` label used
`physical_eligibility_qpc_ticks`; those samples are **physical-not-before
relative**, not authored-onset lateness. The old pooled per-condition
percentiles are not paired estimates. No historical raw record was edited.

Three sanitized derived files are active beside this report:

| File | Contents | Rows | SHA-256 |
| --- | --- | ---: | --- |
| [Dispatch04-paired-run-metrics.csv](Dispatch04-paired-run-metrics.csv) | Per-run paired p50/p95/p99/max, population counts, physical wait/no-wake counts, Up counts, and paired quantile deltas/absolute differences | 360 | `F15FBED186B34DCE88BCCDF370C9B11498A60F101852AB82852896C5034751E5` |
| [Dispatch04-paired-delta-ranges.csv](Dispatch04-paired-delta-ranges.csv) | Six-pair min/median/max signed deltas and median/max absolute per-pair quantile differences by condition and metric | 240 | `E42B35C65CD20E9D1DD5CED64CBFEBBEA31F66BEA59FC4522358D718B9A933A5` |
| [Dispatch04-cpu-by-condition.csv](Dispatch04-cpu-by-condition.csv) | CPU, spin, wake, wait, onset, and packet values by exact condition, source/spin arm, and observer state; widths are not pooled | 70 | `CB0E274C417DC1A9DFF12350291F07BA6AC79D731E0104D9F0D7043AD833E966` |

Provenance: D run-summary SHA-256
`E7267C2FD471203C8399468EA6E23E126314E12C5D9F1511C201D4DEAF6441D8`; E
run-summary SHA-256
`DE93A0E788626691CFE904129AA589B7FCFCD1CF23FA3D20757B63F5DDD05D55`; the
derived manifest of 420 logs and 210 observer-on raw traces is
`B7F93C6CE7F79C49334CCA22F5AA6C703579F2EDD679A2C4EC6304BBCEC7978A`. The
one-off derivation script hash is
`C8B0C41446F4F6157E8D80A21FAEBD3CE4A086D5BA080164AF2F4C8E8123D705`; the
CSV formatting script hash is
`641EAAEE140E7F50E45540504D135D89B3BA5295056548662FACD6DE7EB44FC2`.
Those external raw files and scripts remain in the task-local temporary
campaign directory and were not imported into the repository. The Leader had
previously noted that those raw external artifacts were not independently
available for review; the new CSVs make the derived per-run evidence
reviewable, but do not remove that raw-artifact limitation.

Metric definitions (QPC was 10 MHz; divide ticks by 10 for microseconds):

- `pre_call_minus_physical_eligibility` is pre-call minus physical eligibility
  QPC for each eligible record. `wake_minus_physical_eligibility` is wake QPC
  minus physical eligibility QPC, only for measured wakes.
- `authored_down_onset_lateness` uses the existing `authored_lateness_ticks`
  field on Down-bearing records only. It is not mixed with Up-only packets.
- `up_actual_floor_minus_authored_up` is the actual Up floor minus authored Up
  target from `floor_displacement_ticks`. `up_precall_minus_actual_floor` is
  pre-call minus the actual floor from `residual_ticks`. The existing oracle
  still checks the Up floor is the maximum of authored Up target, Up
  not-before, and packet not-before.
- Percentiles use nearest rank. Signed metrics are sorted signed; the run CSV
  also carries max absolute magnitude. Missing wake samples are reported as
  `no_wait_no_wake_records`, never imputed as zero. Wait-without-wake and
  wake-without-wait counts are zero in these runs.

D compares candidate to R0 for width-15 dense quiet/load and sparse quiet/load,
six matched pairs per condition. Each dense run has 300 physical-eligibility
records, 151 measured waits/wakes, and 149 already-due/direct-evaluation
no-wait/no-wake records. Across six dense runs that is 906 wakes and 894
no-wakes among 1,800 records. Each sparse run has 300 waits/wakes and no
no-wake records. Each run includes 150 authored Down samples and 2,250
expected/captured Up slots with zero drops.

Selected D p99 paired deltas are in ticks, with the six-pair range and median /
maximum absolute quantile difference shown. Dense quiet physical-eligibility
delta is `+1406 [-7557, +9942]` (absolute `5693.5 / 9942`); its authored Down
delta is `+1326 [-7536, +9837]` (absolute `5597.5 / 9837`). Dense load physical
eligibility is `-2393.5 [-134547, -595]` (absolute `2393.5 / 134547`); authored
Down is `-2369 [-134613, -583]` (absolute `2369 / 134613`). Sparse quiet
physical eligibility is `-411.5 [-818, +188]` (absolute `411.5 / 818`);
authored Down is `-481 [-3658, +1456]` (absolute `841.5 / 3658`). Sparse load
physical eligibility is `+29.5 [-317, +177]` (absolute `103 / 317`); authored
Down is `+219 [-184, +9246]` (absolute `294.5 / 9246`). These mixed and
wide/cross-zero ranges do not support a robust source-gain claim.

E contains 252 runs, 37,800 onsets, and 70,271 mock packets across 250/500 us
test overrides and the no-override production-fixed 1000 us control. For each
width-15 dense/sparse quiet/load condition it contains six matched comparisons
of each override arm to 1000 us. At p99, width-15 dense quiet authored Down
lateness is `+234813.5` ticks (250 minus 1000) and `+46801` ticks (500 minus
1000); sparse quiet is `+7160.5` and `+4183.5` ticks. The full six-pair ranges
and absolute differences, including load conditions and physical-eligibility
and wake metrics, are in the CSVs. The previously accepted results favor
retaining 1000 us; this correction does not retune or select a threshold.

CPU and spin evidence is separated by condition in the CPU CSV. Observer-off
rows have no event spin samples; observer-on rows include instrumentation.
Windows CPU-time snapshots are coarse (15.625 ms quantization in the original
report), and the observed spin fraction is based on instrumented runs. These
synthetic mock measurements do not establish physical `SendInput`, receiver,
or game delivery latency. D/E used the verified optimized `dist` test profile:
`opt-level=3`, Thin LTO, one codegen unit, overflow checks enabled, Rust/Cargo
1.100.1, target `x86_64-pc-windows-msvc`, and locked dependencies. The historical
candidate binary used for D/E was
`221102065011A1F3D8D9345E4529FFEBA87ECBBF1A71BF15638CBBA604614952`; R0
binary was `8E337BC02C35F770D09D2BE1B6038CBBA2189691CBE82307721CEAFE37CE1B64`.
The harness bytes matched at
`FE9C2B3BCDDD82925CB840ED3F15B19138CF880F8AE04B6849BD538F7D5F12E5`. These
measurement hashes do not identify the final lint-clean source. The later
lint-clean `dist` binary was
`79710B243ADE80C04091B77E3E51190D39A3BD6F73A93625D07C2E282D003CD0` and
passed only the already reported 250 us mixed observer-on smoke; no D/E matrix
was repeated.

## WP6 ReceiveOnly proposal — planning only

**Proposed scope:** one owner-supervised, project-owned ReceiveOnly
characterization after a separate explicit WP6 Leader dispatch. Use the
existing `ChordWidthPilotV1` workload shape: width 15, then 1, then 5; three
candidate sessions total, one per width; sparse 100 ms cadence; 150 onsets per
session; 15 second sample; 60 FPS, `H = 17167 us`, 500 us timing margin,
Control A, fixed 1000 us production spin, qualification observer enabled, and
quiet load. This is a bounded candidate characterization, not a paired source
comparison. Do not add a dense/disjoint case: the current ChordWidthPilot
workload supports only the sparse 100 ms pattern. Do not add unbounded retries
or exploratory arms.

**Compatibility blocker:** the current `ChordWidthPilotV1` preparation and
execution gate is pinned to the old
`refactor/completion-anchored-pulse-engine` lineage, frozen Cargo.lock, and Rust
1.99.1. `PlaybackCoreLifecycleV4` is pinned to
`refactor/lean-native-playback-core`, has its own baseline and feature contract,
and marks its ordinary preflight path as preparation-only. Neither profile
currently binds this branch's WP5 candidate. Do not bypass either gate, reuse
their manifests, or invoke an execution switch. A future WP6 dispatch must
first select a compatible source identity/procedure in an existing runner and
bind the exact reviewed source SHA/tree, `Cargo.lock` hash, Rust/Cargo pin,
MSVC target, `dist` profile/features, freshly built harness and receiver
binary hashes, and external plan/report hashes. If that cannot be done without
changing an existing profile's source contract, request a separate Leader
decision before making that narrow update. Do not build a new harness/profile
framework.

No compatible R0 control is currently defined by the existing profile. Do not
compare this candidate-only characterization to an unrelated historical
profile or claim a source delta. A later Leader decision may define a paired
R0 comparison only after the existing profile can bind both clean worktrees
with the same toolchain, lockfile, target, profile, feature set, host boot,
and receiver session. Freeze its order before starting and do not change
production tuning between arms.

**Preflight identities and operator conditions:** record source SHA/tree and
clean status, Cargo.lock SHA-256, `rustc -Vv`/`cargo -V`, OS build and target,
profile/features, binary SHA-256, receiver script/executable SHA-256, and
external plan SHA-256. At the actual run, record the receiver's process image
hash, PID plus creation time, HWND/class/title, QPC frequency, and retained
owner identity in external evidence. Require an ENG US keyboard layout with
IME/composition inactive, owner-confirmed before each session. The only allowed
scan-code set in the current instrument profile is `Y U I O P`, `H J K L ;`,
and `N M , . /`; owner confirms those keys are not bound to personal or system
actions. Log no text, user key presses, or personal input. The receiver records
only its own approved key messages and numeric timestamps/counts.

**Required measurements and stop conditions:** retain sender authored Down
lateness, physical-not-before error, wait/wake counts, pre-call/completion
spans, actual Up floor and hold checks; receiver QPC event timestamps, event
count/order, per-key Down/Up pairing, drops, and same-domain sender/receiver
skew. Require exact expected event and packet counts, zero duplicate/missing
Up, zero residual hold obligations, and clean worker join/receiver cleanup.
Abort and mark the run invalid on foreground/HWND/PID/creation-time change,
layout/composition change, receiver loss, identity mismatch, unexpected input,
count/order/hold failure, sender terminal error, or cleanup timeout. Preserve
failed run artifacts and do not silently retry. Receiver observation proves
only delivery to the project-owned receiver; it does not prove game sampling or
gameplay acceptance. No ETW, gameplay, or other target is in scope.

The owner must separately approve the exact machine, receiver, permitted key
scope, run count/order, operator interaction, and all exact source/binary
identities. The Leader must then issue a separate WP6 execution dispatch. Until
both approvals and profile compatibility are in place: **ReceiveOnly NOT RUN;
G3 OPEN**.

## Verification

The exact commands, source identity, exit codes, test counts, build provenance,
and any limitations are recorded in the single exact-SHA Dispatch 04 handoff
on [PR #713](https://github.com/pumni/Sky-Auto-Player/pull/713). The required
canonical `cargo xtask check all` invocation is unmodified and includes the
exact authorized child lifecycle fixture; no selectors are filtered. The two
desktop `tauri-test` feature configurations and packaged unsigned native
provenance lane are reported separately. No physical input or ReceiveOnly
execution is part of WP5.

## Remaining scope

No CI wait is required before review. Do not self-approve, select production
tuning, begin WP6 execution, merge, or release. **G3 remains OPEN.**
