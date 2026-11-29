# WP1 measurement preparation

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

Use the clean, pushed WP1 branch and fresh external artifact and evidence
roots. The preparation command builds both dist executables with locked
Rust 1.99.1, hashes the executable artifacts and controlling scripts, binds
the plan to the machine, boot, Windows session and QPC frequency, and runs
all 36 case preflights. The evidence root must remain absent. PlanOnly cannot
execute a sample and its manifest does not establish consent.

```powershell
pwsh -NoProfile -File scripts/prepare_lean_playback_wp1_v1.ps1 -Mode PlanOnly -ArtifactRoot <fresh-artifact-dir> -OutputRoot <fresh-evidence-dir>
pwsh -NoProfile -File scripts/test_lean_playback_wp1_contracts.ps1 -ArtifactRoot <artifact-dir>
```

## Owner authorization and execution

Request explicit approval for this plan on the exact Windows host and boot
identified in the manifest. The scope is 36 sessions, six balanced WinForms
and minimal ReceiveOnly pairs at each width of 1, 5 and 15. Use the same
fresh dist sender, 60 FPS, 500 µs timing margin, 17,167 µs hold, 100 ms cadence,
and 150 onsets per session. Keep quiet load and the same AC state throughout.
An operator must focus the named project-owned receiver, confirm non-composition
separately from the recorded ENG US target-thread HKL, and remain at the machine.

Provide the approved source and tree, manifest and plan hashes, sender and
minimal executable hashes, WinForms script hash, and the actual PowerShell
host path and executable hash through the approval record. Use independently
supplied approved values in the execution command. Do not derive the expected
values from the plan and manifest files at launch.

```powershell
pwsh -NoProfile -File scripts/run_native_acceptance_case.ps1 -QualificationProfile LeanNativePlaybackWp1V1 -Scenario chord-width-pilot-v1 -Workload chord-width-pilot-v1 -PilotChordWidth <width> -GameFps 60 -TimingMarginUs 500 -SampleSeconds 15 -TimingObserverForQualification -Wp1Row <row-id> -OutputRoot <approved-evidence-dir> -HarnessManifestPath <approved-manifest-path> -ApprovedPreflightPlanPath <approved-plan-path> -ExpectedApprovedSourceRevision <approved-source> -ExpectedApprovedSourceTree <approved-tree> -ExpectedApprovedManifestSha256 <approved-manifest-hash> -ExpectedApprovedPreflightPlanSha256 <approved-plan-hash> -ExpectedApprovedBinarySha256 <approved-sender-hash> -ExpectedApprovedMinimalReceiverSha256 <approved-minimal-hash> -ExpectedApprovedWinFormsScriptSha256 <approved-winforms-script-hash> -ExpectedApprovedWinFormsHostSha256 <approved-host-hash> -OwnerApprovedReceiveOnlyRun -ConfirmedImeState non-composition
```

Run rows in the approved order. The case runner stops on an invalid attempt
and refuses a second attempt at an owned row. Preserve every attempt and the
original raw artifacts. The minimal receiver aborts on window close. Success
requires a run-bound signal after clean sender join, a full 250 ms settle and
an atomically published capture followed by receiver exit. The receiver records
only messages delivered to its own window. Its handler does not translate key
messages or sample per-event foreground or owner identity.

```powershell
node scripts/report_lean_playback_wp1.mjs paired <approved-plan-path> <approved-plan-hash> <approved-manifest-path> <approved-manifest-hash> <approved-evidence-dir>
```

The report lists every run and all 18 pairs. It compares per-run nearest-rank
p50/p95/p99 and max in each width without mixing arms or widths and retains
signed receiver-minus-completion deltas. Each arm uses the same raw sender
packet and Up-slot checks. The minimal arm records handler-entry messages;
the WinForms arm includes the processing and observations of its existing
observer. This is end-to-end receiver-path characterization. It cannot
isolate a Windows call or demonstrate game consumption. Absent handler
overhead and worker CPU samples are NOT_MEASURABLE. No p99.9 estimates are
generated.

Native ReceiveOnly and paired measurements remain **NOT RUN** pending
separate owner approval.
