# WP1 measurement preparation and final campaign record

> **Historical archive:** This report is bound to its original source and preserves its recorded status. Its campaign scripts were removed from the active checkout; inspect them only at immutable pre-removal source [`13ad7b0e8ceb136633cbc16bc7824c167af9414d`](https://github.com/pumni/Sky-Auto-Player/tree/13ad7b0e8ceb136633cbc16bc7824c167af9414d). This archive does not authorize campaign execution. Current native input and ReceiveOnly remain **NOT RUN**; G3 remains **OPEN**.

## Final adjudication — INCOMPLETE, permanently closed

Leader accepted the partial characterization with limitations and authorized
no further WP1 physical runs or retries. The campaign is permanently closed
INCOMPLETE: 33 of 36 rows have valid measurements and 16 of 18 pairs are
complete (widths 1/5/15: 6/6, 6/6, 4/6). The accounting is 32 ordinary case
PASS, one recovered measurement (`w15-p5-WinForms`), one pre-launch rejection
(`w15-p5-Minimal`), and two untouched `NOT RUN` rows (`w15-p6-Minimal` and
`w15-p6-WinForms`). The recovered row has no established ordinary case exit
and is unpaired; it is descriptive only. Do not promote it to a case PASS or
the campaign to PASS. Do not run or retry any remaining row.

The final handoff and decision are [PR #700 comment 7257889501](https://github.com/pumni/Sky-Auto-Player/pull/700#issuecomment-7257889501)
and [Leader decision 7257960812](https://github.com/pumni/Sky-Auto-Player/pull/700#issuecomment-7257960812).
The campaign source is pinned to `b3e8d32856c37e7b1cb75252c966646559c87aba`
(tree `098e919c1f606097f3b60c8c8e8ddc0a61f41919`). Historical raw artifacts,
reports, and the recovered-finalization provenance remain outside Git and
unchanged.

The external evidence root is `sky-wp1-admission-feff23bf99\evidence`: 33 row
directories, 297 files, 101,639,985 bytes, and listing SHA-256
`87c10e0d7e0b1cd7db804d0a24bed5a05739e169a2f589a91b4d9a6afd32e513`.
Its `evidence-inventory.json` has SHA-256
`d44ae68cc39ede68fdbe42f121465720b2215b0c61d959a54bdd7e2399931c0e`.
The external recovery receipt has SHA-256
`0e1b38c97c3a96dd16b0e23bed0595382c355f4363cdc81ffe7259e309216301`; the
preserved paired reporter output has SHA-256
`1806d1158b745db7fa2841b966c81f9e923c97943b2cd18b5a39e1c85ffa7cc3` and
correctly exits nonzero for the incomplete campaign. It reports 33 valid rows,
including the recovered measurement, so its `PASS` field is not the ordinary
case-pass count. The row-34 stop receipt is preserved with SHA-256
`8bf0cbe86d4513f3b55de1be5273a67b7e47cccc7a2978880562d9deddb4a8f7`.

Leader's accepted descriptive medians of paired per-run quantile differences
for sender onset p50 are +0.3/+1.3/−0.8 µs and last receive p50 are
−32.4/−153.6/−393.1 µs at widths 1/5/15. These are medians of differences of
per-run quantiles, not event-level paired quantiles. Width 15 has only four
pairs; the evidence establishes no tuning winner, p99 inference, or gameplay
success. WP1 is partial receiver-path characterization only.

This implementation work performed no native physical execution and did not
change, rebuild, or reanalyze WP1 campaign artifacts.

Implementation started at `047c9b71478a385f777d213aea633eb93b3636f9`.
Production baseline `0efe856d28e624853a96b83b4f0fb2b9bbc60027` has tree
`5c79c8cf604072f331820126223188161d17d7b1`.

## Baseline inventory

Counts are matching source lines and distinct files at the immutable baseline.
The groups overlap. The search includes live code, test support, scripts and
docs so these counts include consumers and fixtures as well as definitions.

| Surface | Extended regex | Lines / files | Ownership and consumers |
| --- | --- | --- | --- |
| Focus restoration | `focus_restore_grace\|focus_restore_started_ticks\|clear_focus_restore_on_wait\|focus_restore_observed` | 60 / 20 | Core timing defaults and song planning fixture, desktop options assembly, engine boot tick conversion, admission invalidation, dispatch loop grace/deadlines, test hooks, mocked startup/retirement and native scenarios. |
| Clock | `PlaybackClockState\|SharedProgressClock\|manual_suspend` | 53 / 11 | Dispatch core pause arithmetic, worker epoch initialization and admission, dispatch loop, cleanup, shared progress publication and projection, fixture harness and worker tests. |
| Controls and supervisor | `ControlSignals\|SupervisorLifetimeGuard\|final_packet_lease_age_proof\|terminal_outcome` | 83 / 27 | Command, dispatch and final control readers, session lease and watchdog, shell guard and polling, cleanup classification, harness verdicts and safety tests. |
| Target authority | `TargetBinding\|ReleaseOwnerProof\|fresh_final_release_owner_proof\|final_down_admission` | 73 / 15 | Retained owner proof in target binding, worker boot and final admission, invalidation, release/recovery, desktop retirement and test support. |
| Telemetry | `project_send_timing\|project_metrics_for_snapshot\|snapshot_lite\|publish_diagnostics_snapshot` | 64 / 14 | Core timing-window projection, worker metric publication, session snapshots, shell progress and diagnostics, related tests. |

To enumerate matches, substitute each regex above without Markdown escapes
into this command.

```powershell
git grep -n -E '<regex>' 0efe856d28e624853a96b83b4f0fb2b9bbc60027 -- crates apps/desktop/src-tauri/src apps/desktop/src scripts docs
```

The shell playback session still sleeps 20 ms in its supervisor loop. The
foreground watcher delivers an out-of-context hint. The session and worker
also retain their own command, completion and lease coordination. The
worker owns the authoritative playback clock. The shell consumes published
progress and terminal snapshots and owns retirement. WP1 replaces no
production mechanism or consumer.

## Build and preflight

The original procedure used the clean WP1 branch and fresh external artifact and evidence roots. Its preparation and execution sources are preserved at immutable source [`13ad7b0`](https://github.com/pumni/Sky-Auto-Player/tree/13ad7b0e8ceb136633cbc16bc7824c167af9414d). The preparation command builds both dist executables with locked
Rust 1.99.1, hashes the executable artifacts and controlling scripts, binds
the plan to the machine, boot, Windows session and QPC frequency, and runs
all 36 case preflights. The evidence root must remain absent. PlanOnly cannot
execute a sample and its manifest does not establish consent.

Archived sources: [WP1 preparation](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/prepare_lean_playback_wp1_v1.ps1) and [historical PowerShell contract test](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/test_lean_playback_wp1_contracts.ps1).

## Owner authorization and execution

The original procedure requested explicit approval for this plan on the exact Windows host and boot
identified in the manifest. The scope is 36 sessions, six balanced WinForms
and minimal ReceiveOnly pairs at each width of 1, 5 and 15. Use the same
fresh dist sender, 60 FPS, 500 µs timing margin, 17,167 µs hold, 100 ms cadence,
and 150 onsets per session. Keep quiet load and the same AC state throughout.
An operator must focus the named project-owned receiver, confirm non-composition
separately from the recorded ENG US target-thread HKL, and remain at the machine.
Select English (United States), US keyboard before starting the campaign; avoid
typing or keyboard shortcuts into the observing window. Windows may remember an
input layout per application. The runner allows a bounded 12-second operator
wait for both exact foreground and target-thread HKL `04090409`, but fails
immediately on receiver exit or ownership/class mismatch. It does not change
the layout or force focus. After revalidating source and artifacts it samples
all admission predicates again before sender launch. The per-row
`receiver-admission.json` records observed HWND, owner PID, thread ID, class,
HKL and failure codes; an admission failure remains a failed row even if no
sender was launched.

Use the same exact checkout for preparation, preflight, execution and reporting.
Git clean status and tree identity do not guarantee byte-identical working
files (for example LF versus CRLF); the manifest binds raw file bytes. A
different checkout representation is rejected, not silently normalized.

Provide the approved source and tree, manifest and plan hashes, sender and
minimal executable hashes, WinForms script hash, and the actual PowerShell
host path and executable hash through the approval record. Use independently
supplied approved values in the execution command. Do not derive the expected
values from the plan and manifest files at launch.

Archived historical per-row runner: [run_native_acceptance_case.ps1](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/run_native_acceptance_case.ps1). Its profile and approval parameters are preserved only as revision-bound provenance.

Run rows in the approved order. The case runner stops on an invalid attempt
and refuses a second attempt at an owned row. Preserve every attempt and the
original raw artifacts. The minimal receiver aborts on window close. Success
requires a run-bound signal after clean sender join, a full 250 ms settle and
an atomically published capture followed by receiver exit. The receiver records
only messages delivered to its own window. Its handler does not translate key
messages or sample per-event foreground or owner identity.

Archived offline report source: [report_lean_playback_wp1.mjs](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/report_lean_playback_wp1.mjs).

The report lists every run and all 18 pairs. It compares per-run nearest-rank
p50/p95/p99 and max in each width without mixing arms or widths and retains
signed receiver-minus-completion deltas. Each arm uses the same raw sender
packet and Up-slot checks. The minimal arm records handler-entry messages;
the WinForms arm includes the processing and observations of its existing
observer. This is end-to-end receiver-path characterization. It cannot
isolate a Windows call or demonstrate game consumption. Absent handler
overhead and worker CPU samples are NOT_MEASURABLE. No p99.9 estimates are
generated.

Every new campaign requires separate owner approval before native
ReceiveOnly or paired measurements begin.

## Evidence contract correction after the first campaign

The campaign at `007f858b05675bb3de1d0ee9ddf29a5a3ca9686d` is closed
with one FAIL, 35 NOT RUN and zero valid pairs. The first WinForms run
reported 300 events and a joined worker. Its report omitted the obsolete
`calibration_placement` label, so the analyzer rejected the row.
The recorded verdict and raw artifacts remain part of that revision.

Both WP1 arms now require the raw Rust report to contain the number
`effective_spin_threshold_us: 1000` and the string
`spin_threshold_source: "production_fixed_1000us"`. The worker publishes
both values during timing boot. The test override label remains invalid
even if the numeric value is 1000. The invocation binds provenance and
layout. It supplies neither runtime policy field. Historical
`ChordWidthPilotV1` still requires its original calibration labels.
The corrected contract keeps the WP1 profile name and binds each campaign
to its own revision, manifest, plan and analyzer hashes.

The original raw report contains both policy values. The original contract
rejected it for the calibration label alone. The corrected diagnostic
replay accepted the raw evidence with no rejection reasons. The replay
was excluded from aggregation and the original row remains FAIL.

| Evidence | Producer | Consumer contract |
| --- | --- | --- |
| Sender envelope and policy | Acceptance `write_report`, `snapshot_json`, worker timing boot | Run ID, scenario, Control A, FPS, margin and sample duration come from `RunArgs`. Numeric hold and spin are microseconds. `spin_threshold_source` identifies production policy. Cleanup masks/counts are integers, terminal errors are null on success, release proof and anomaly fields are booleans. CPU is optional microseconds. |
| Geometry and join | Acceptance `attach_pilot_geometry`, `lifecycle_identity`, case reconciliation | Width, cadence in microseconds, 150 onsets, observer state and all three exact receiver counts. Lifecycle schema 2 binds the run and scenario, QPC in Hz and integer arm/join ticks in the same domain. Last send completion precedes or equals join. |
| Packet and Up-slot trace | Worker telemetry and `observer_trace.rs` | Schema 28, complete counters, 300 ordered packets, width-sized scan masks in alternating Down/Up packets, no recovery or transport errors, and exact confirmed Up sidecars for every key. Absolute QPC at pre-call/completion and optional wake/wait boundaries is in ticks. Authored offsets and release floors are recomputed in ticks using checked ceil from the fixed hold and cadence. |
| Attempt and invocation | [`lean_playback_wp1.ps1`](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/lean_playback_wp1.ps1) | Row, nonce, source revision/tree, manifest/plan and sender/arm hashes, exit and stream verdict, fixed workload, ENG-US HKL and operator non-composition assertion. These are independent of the raw snapshot policy. |
| WinForms ready, stream and summary | Unchanged `native_acceptance_sink.ps1` and runner live identity check | Compat3 ready and event schema 3, summary schema 1. Exact FILETIME is preserved across source JSON and invocation, with PID/HWND, stream ID, sequence and per-event foreground identity. Final queue counts must reconcile. Handler percentiles are optional microseconds. |
| Minimal ready, proof and capture | Test-only `lean_receive_only`, retained harness receiver binding and completion event | Schema 1 binds binary hashes, nonce, live PID/HWND/FILETIME, QPC frequency and width-derived count. The receiver validates `joined.proof` before settling. Offline analysis verifies the raw header and captured join/settle ticks against the independently observed live identity and sender lifecycle. Event scan/VK/direction, sequence and QPC are validated. This arm omits per-event foreground identity. |
| Offline report and pairs | [`report_lean_playback_wp1.mjs`](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/report_lean_playback_wp1.mjs), shared analyzer | Plan and manifest bytes bind the canonical schedule and fixture names. The analyzer emits Down-only onset latency and receiver-minus-completion, 300 sender envelopes, 150 each of Down and Up skew/common hold, and per-key hold. The reporter computes differences only for matched populations within a width and excludes a row with `failure.json` from pairing. |

For retrospective diagnosis, the reporter accepts `diagnostic` in place
of `case`, with the original plan and manifest paths and hashes, original
evidence root and explicit row ID. Redirect stdout outside that campaign.
This mode reads the same raw evidence as the live case analyzer and cannot
write a receipt or contribute to aggregation. Verify the original file
hashes before and after replay.

The Rust acceptance binary test exercises its actual snapshot and report
serializers with a mock-session snapshot and explicitly synthetic transport
and receiver observations. Its Node test exercises the actual `case`,
`diagnostic` and `paired` commands for both arms. A missing serializer field
fails the positive cases. Missing, wrong and same-value test-override
policy evidence fails the negative cases without modifying native artifacts.
