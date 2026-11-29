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

## Nonphysical reproduction

Use a clean checkout of the shared branch. Keep the evidence directory outside
the repository. The PlanOnly generator emits an inventory of the provided
artifact hashes. It does not attest to their build origin or grant permission
to execute them.

```powershell
cargo build --locked --profile dist -p sky_player --features real-input-acceptance --bin rt-native-acceptance
cargo build --locked --profile dist -p sky_dispatch_win32 --features test-support --example lean-receive-only
node scripts/prepare_lean_playback_wp1_v1.mjs PlanOnly target/dist/rt-native-acceptance.exe target/dist/examples/lean-receive-only.exe
```

PlanOnly schedules six balanced pairs each at widths 1, 5 and 15. Each width
alternates WinForms-first and minimal-first. Both arms use the same sender
dist binary, 60 FPS, 500 µs margin, 17,167 µs hold, 100 ms cadence and 150
onsets. Capture on a single machine and boot with matched quiet load and
AC state. Record the pre-send target-thread HKL (ENG US) and independently
record actual non-composition state. Keep the same QPC domain throughout.
Record source, tree, lock, plan, binaries and raw evidence hashes. Preserve
failed and incomplete sessions with their original pair IDs.

Per run, report nearest-rank p50/p95/p99 and max for sender envelope,
authored-to-send and authored-to-receive timings, receive skew and common
and per-key hold. Compare corresponding per-run statistics within each
pair and report their distributions separately by width. Include counts,
handler overhead and worker CPU where available. Collect receiver overhead
as a separate study. Treat absent observations as unavailable and exclude
invalid pairs from paired timing aggregation while reporting their failure
counts. The comparison does not support p99.9 claims.

## Execution status

Native ReceiveOnly and paired measurements are **NOT RUN**. No owner approval
of the specific machine, receivers and scope was supplied. Integration is
also blocked on the Leader's decision on the versioned execution profile and
the post-join capture handshake. The historical WinForms profile still checks
its original hashes, sink identity and frozen branch. The offline minimal
capture analyzer expects validated sender boundaries from the future
adapter and does not independently establish artifact provenance.

The nonphysical checks ran on Windows build 26300 with an AMD Ryzen 5 5500U
and a host QPC frequency of 10 MHz. The boot timestamp was
`2026-11-17T03:09:16.9028040Z`. No keyboard layout or IME state was sampled
for a native run.

The historical Rust acceptance tests, WinForms observer self-test and
historical analyzer tests passed. The larger PowerShell qualification
contract failed after its Rust observer test passed. Line 2907 of
`scripts/test_qualify_dispatch_core_contracts.ps1` expects the removed
`rust/crates/...` workspace prefix. The qualification script and fixture
locations match the production baseline. A separate Leader decision is
needed before migrating those frozen-profile paths.
