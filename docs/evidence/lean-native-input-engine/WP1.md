# Lean native input engine — WP1 evidence

Status: **BLOCKED**. WP1 A–D work and the safe nonphysical measurements are
recorded here. Leader review is requested at the pushed report HEAD. WP2–WP6
remain locked; G3 remains open.

## Source and toolchain identity

- Repository: `pumni/Sky-Auto-Player`; branch:
  `refactor/lean-native-input-engine`; coordination PR:
  https://github.com/pumni/Sky-Auto-Player/pull/713.
- B0 source: `69627bab0dcfde51e5be8d6ca85f3a6a3bd856b4`, tree
  `28235c3827286b9359875d604c35226a1c94134a`.
- Leader planning HEAD: `25a67e6a47e15bb7ef5f32392a9d66b7bf3132cc`.
- Tested code HEAD: `50dd0fdefa140838cb148180304d5126fc3389f5` (C3), tree
  `79d6c6aa496af0e5a392e2230237bcdf340ee0ba`. The report commit is a
  report-only delta; its exact SHA and tree are stated in the PR handoff.
- Compiler-only candidate C0: `61cf8e4a540ae0a5ae4273ac6b82718dac8bb4ad`,
  tree `3eb99ed9115b7d13c757c40df05902955f871213`. C0 changes the canonical
  toolchain pin relative to the implementation planning commit; production
  files and lockfile match B0.
- C1 compatibility commit: `038a6af59f42a738caef5d5b244535a962c970ee`.
  C2 measurement harness commit: `b95b45fdfbcd455ca7e6355a0380778f43a6b2a2`.
  C3 qualification fixture setup commit: `50dd0fdefa140838cb148180304d5126fc3389f5`.
- The implementation worktree was clean at C3 and tracked the authorized
  remote branch. The original checkout was left untouched and was clean at
  `1620dc99791878fcdd85d459851e8f7e0cb12024`; no local edits were overwritten.
- Rust: `rustc 1.100.1 (20ddd0171 2026-11-25)`, Cargo
  `1.100.1 (3acc79c0c 2026-11-05)`, target
  `x86_64-pc-windows-msvc`, edition 2024, MSRV 1.99. B0 used the installed
  pinned Rust 1.99.1. `node scripts/rust-pin.mjs verify` passed. `Cargo.lock`
  SHA-256 is
  `B217628A9DA6489BC7BEB717A44895B7E6E2C9870B5541B1B496C124E5A8B3B4` and is
  unchanged from B0. No dependency, MSRV, target, profile, safety, or dispatch
  policy changed.
- Bun: project pin 1.4.4; checks used the official Bun 1.4.4 binary, not the
  globally installed 1.4.5. Its downloaded checksum archive SHA-256 was
  `cd2c0fccc78f3ede1f50ca827a15f063eda13d4d150a3d0674f4f6e323d864a5`.
  Frozen installation made no lockfile changes.
- Host: Windows 11 Home build 26300; AMD Ryzen 5 5500U, 12 logical
  processors; Balanced power scheme, AC attached; QPC frequency 10,000,000 Hz
  (100 ns per tick). No serials or process/window identities were retained.
  `CARGO_TARGET_DIR`, `RUSTFLAGS`, and `CARGO_ENCODED_RUSTFLAGS` were unset
  before verification; benchmark builds used distinct external target dirs.

## Scope and source changes

The compiler pin moved from 1.99.1 to 1.100.1 in `rust-toolchain.toml` (C0).
C1 fixed three genuine new lint diagnostics without suppressions or weaker
assertions: a profile iteration, production wait-policy boolean, and the
independent executor property-test oracle. C2 added only test-support
instrumentation: `crates/sky_dispatch_win32/benches/wp1_matrix.rs` and an
environment-gated mock worker matrix in
`crates/sky_player/src/engine/worker/dispatch_loop_direct_dispatch_tests.rs`.
The benchmark forbids unsafe code and is registered behind `test-support`.
C3 corrected the historical PowerShell qualification fixture setup so it
selects that fixture's pinned 1.99.1 toolchain and runs from its own checkout,
then restores the caller environment and location. No product path or
qualification assertion was relaxed.

There were no production behavior changes. No public or wire identifier,
hold rule, safety gate, foreground policy, cleanup behavior, dependency,
MSRV, release setting, or CI policy changed. No raw logs, binaries, or song
names are committed.

## Lifecycle source and consumer audit

The production path remains:

1. `build_onset_plan` creates the onset schedule;
   `PreparedDispatchSchedule::prepare` and
   `DispatchExecutor::from_prepared_schedule` prepare it before the session is
   armed. Desktop preparation is in
   `apps/desktop/src-tauri/src/native_runtime/playback/session/preparation.rs`.
2. `NativeDispatchSession::start` starts the single worker. The worker waits
   through `wait_for_next_boundary` and the production `HybridWaiter`: an
   interruptible event/high-resolution timer followed by QPC spinning at the
   existing fixed 1000 us threshold. After wake it immediately evaluates the
   current candidate through `prepare_dispatch_candidate` and
   `dispatch_candidate`; there is no staged future packet, G gate, adaptive
   spin, or batching path.
3. `verify_final_packet_admission` performs early and final control checks,
   fresh foreground authority, lease and owner proofs. A matching HWND is
   followed by PID verification; when focus is required the retained process
   handle gets a zero-time liveness check and the fresh HWND/PID check is
   repeated. Down-bearing packets query the five modifier keys and fail closed
   on inconclusive state. Up-only packets retain target/lease authority but
   skip modifier queries. A mixed packet that needs an Up prefix gets a new
   admission for the subsequent Down. There is no claim that foreground
   observation atomically routes `SendInput`.
4. Cold/new-target preflight checks that mapped instrument keys are physically
   up and caches by target stamp. Full process identity continuity, including
   process time/image checks, remains supervisor work; the final gate does not
   query `GetProcessTimes` or the process image. The desktop monitor retains
   its OwnedEvent wait, 20 ms progress/lease cadence, and 100 ms foreground,
   identity, and snapshot fallback.
5. `send_once_prepared_view` reaches the single raw `SendInput` call in
   `input/raw.rs`, with QPC immediately around the call. Musical packets are
   attempted once. Partial, zero, ambiguous, malformed, or timing failures
   remain terminal; bounded retries belong only to safety cleanup.
6. The same worker commits scheduler and physical journal state. Finalization
   uses `finalize_worker` and the tracked cleanup state machine; the desktop
   retirement consumer waits for worker join before recovery.

`SetWinEventHook` remains an out-of-context wake hint. The exact consumer audit
found `wait_for_hint` used by the desktop post-join recovery loop, so it is
active and retained. The `verify_final_down_admission` seam is `cfg(test)` and
is consumed by safety tests. `current_foreground_window_for_benchmark` is
`test-support` only and has acceptance-test and benchmark consumers. The new
bench and worker test both ran; no unused benchmark scaffolding was left in
production.

The direct `sky_dispatch_win32` dependency in
`crates/sky_native_adapters/Cargo.toml` has no source consumer and Cargo emits
the unused-dependency warning. It predates WP1. It was not removed because
dependency changes require Leader authorization; this is an open audit item.

Deletion manifest:

| Mechanism | Removed symbols | Migrated callers | Search and residual references | Rationale |
| --- | --- | --- | --- | --- |
| Production dispatch, admission, wait, sender, cleanup, watcher, retirement | None | None | Exact whole-branch `rg` search below; 267 matches, including active callers, tests, contracts, and historical evidence | WP1 authorizes measurement and compiler work, not a production alternative. Source audit confirms existing safety/lifecycle consumers. |
| Benchmark/test harness | None; added test-only entrypoints | New `cargo bench` entrypoint and environment-gated mock worker test are the consumers | Same search; Cargo bench target and explicit test invocation are active | Test-support-only, no shipping runtime branch. |

Exact whole-branch search used for the audit:

```text
rg -n --glob '!target/**' 'prepare_dispatch_candidate|dispatch_candidate|wait_for_next_boundary|verify_final_packet_admission|verify_final_down_admission|send_once_prepared_view|finalize_worker|wait_for_hint|post_join_recovery_loop|current_foreground_window_for_benchmark|wp1_full_worker_nonphysical_benchmark_when_enabled|SKY_WP1_WORKER_BENCH|wp1_matrix' crates apps scripts docs .github Cargo.toml
```

The exact search output is included in the external artifact manifest. It also
contains historical inventory and immutable evidence matches; those are not
production consumers. `cargo xtask check rust` reported no unused new Rust
items. No dead-code allowance, compatibility wrapper, or alternate production
implementation was added.

## Nonphysical benchmark evidence

All raw data is external under `%TEMP%\sky-wp1-nonphysical`; no raw dataset is
committed. `wp1-artifacts-final-sha256.csv` inventories 237 files, including
the paired raw runs, preliminary/partial attempts, summaries, scripts, build
logs, and offline inventory. Manifest SHA-256:
`F443F23614CF4C23B63BA3127C6795D661481823DF4760344F94CC871A4EB295`.
The final summaries and hashes are:

| Comparison | Summary | SHA-256 |
| --- | --- | --- |
| B0 1.99.1 vs C0 1.100.1 scheduler | `compiler-ab-pairs/paired-quantiles.json` | `5D7A8E8E267EF129F9259117C5EC5DFA969754151D0E33C990C1E3EBED9F21CE` |
| B0 vs C0 standalone APIs | `compiler-ab-pairs/api-paired-quantiles.json` | `75BB6951226CDD910CA7C472B8AF1BFD4864D2E9D2F093C091CA727519A1E2F0` |
| B0 vs C0 mock worker | `compiler-worker-ab-pairs/paired-worker-metrics.json` | `1BA8662DEAEC9A4A8628FA0606A3A02954F99AEBEDD7FF666A3BADB297A9FDD9` |
| B0 vs C2 supplemental scheduler | `ab-pairs-final/paired-quantiles.json` | `BD58DDD2C9753562994A3088905D00972F65CA7C78D939266B858C066232E250` |
| B0 vs C2 supplemental APIs | `ab-pairs-final/api-paired-quantiles.json` | `423108E5158BF683EE08BAFB85732D332507ECF472E8D3424DB0FBF948B0A2BD` |
| B0 vs C2 supplemental mock worker | `worker-ab-pairs-final-v2/paired-worker-metrics.json` | `D0B814FB232B35AF52297D60ECBE144843D03A21FCEAB5C44F5174C834D899AD` |

For compiler-only comparison, B0 and C0 production sources and lockfiles are
identical; only the pin differs in product source/config. The three temporary
test harness files were verified byte-identical in both detached measurement
worktrees. B0 and C0 scheduler executables were respectively
`b8c32045919223222f46789753ed14ff997a2eb22ce796bcbd2630def32b6013` and
`bfa5d7d4c463341c84312c691978b909dee9a07f3c4f1fb0dac5a869406f4912`; worker
executables were `f252f71e456bfd16ab8fbc7517fa164954fa7665f3301d986a4a70024713a23c`
and `a02760a03e067912a3152ae062d4a1a9e76ec7c7ad746038d37388e8f2c31936`.
The supplemental B0/C2 run includes the C1 lint-compatibility source changes,
so it is a source-plus-compiler comparison and is not presented as compiler
only. C3 changed only the PowerShell fixture runner; C2 is the measured code
candidate for those supplemental runs.

Protocol and coverage:

- Both comparisons used one warm-up per arm and six alternating AB/BA pairs
  (12 measured process runs, all exit 0). QPC was 10 MHz. No measurement run
  recorded a `SendInput` call.
- Scheduler runs covered 48 geometry/plan-size/width conditions per run:
  `I=H`, `I=H+1 ms`, sparse 100 ms, 2 ms late wake, disjoint mixed, and 5 s
  long idle; plan sizes 100/1,000/10,000 and widths 1/5/15 (mixed is width 1).
  Seven scheduler stages and three API groups are summarized as 210 available
  condition/stage rows plus 12 API quantiles. Each condition had at least
  1,000 total evaluations plus commits per run; mixed-stage minimum was 1,089.
  Stage counts differ by geometry, and some stage rows have only one sample;
  those are not treated as large per-stage populations. The bench reports raw
  QPC samples, build/evaluation/commit counts, thread CPU, and plan/prepared/
  executor capacity. For width 15 and 10,000 generations, capacity estimates
  were identical in B0/C0: plan 240,128 B, prepared peak 940,128 B, executor
  320,400 B.
- Worker runs covered 18 conditions per process, with observer off/on for
  dense repeats at widths 1/5/15, sparse widths 1/5/15, one disjoint mixed
  case, a 500 ms idle case, and a 25 ms synthetic mock transport case. Each
  worker case uses two chords/four packets; this is an end-to-end sample, not
  enough for per-event p95/p99. All 18 finished in every final run. The worker
  uses `NativeDispatchSession`, production `HybridWaiter`, and mock transport;
  focus-owner Win32 checks are not reached. Worker CPU counters are quantized
  in 15.625 ms steps. `spin_duty_cycle_ppm` is `spin_time_us * 1,000,000 /
  playback_wall_time_us` and can exceed 1,000,000; it is not CPU utilization.
- Build and driver commands (from each checkout root; `<exe>` resolves to the
  binary hashes listed above):

  ```text
  cargo bench --locked --manifest-path Cargo.toml -p sky_dispatch_win32 --features test-support --bench wp1_matrix --no-run
  cargo test --locked --manifest-path Cargo.toml -p sky_player --features test-support --release --no-run wp1_full_worker_nonphysical_benchmark_when_enabled
  cargo xtask song-audit inventory --output-dir "$env:TEMP\sky-wp1-nonphysical\song-inventory"
  ```

  The paired commands used these exact target and output directories (the
  external driver performs one warm-up per arm, then six alternating AB/BA
  pairs; its test invocation is `--nocapture --test-threads=1`):

  ```powershell
  $root = Join-Path $env:TEMP 'sky-wp1-nonphysical'
  $baselineScheduler = (Get-ChildItem (Join-Path $root 'baseline-target') -Recurse -Filter 'wp1_matrix-*.exe' | Select-Object -First 1).FullName
  $c0Scheduler = (Get-ChildItem (Join-Path $root 'c0-target') -Recurse -Filter 'wp1_matrix-*.exe' | Select-Object -First 1).FullName
  $baselineWorker = (Get-ChildItem (Join-Path $root 'baseline-target') -Recurse -Filter 'sky_player-*.exe' | Select-Object -First 1).FullName
  $c0Worker = (Get-ChildItem (Join-Path $root 'c0-target') -Recurse -Filter 'sky_player-*.exe' | Select-Object -First 1).FullName
  & (Join-Path $root 'run-pairs.ps1') -Kind scheduler -BaselineExe $baselineScheduler -CandidateExe $c0Scheduler -OutputDir (Join-Path $root 'compiler-ab-pairs')
  & (Join-Path $root 'summarize-pairs.ps1') -Kind scheduler -InputDir (Join-Path $root 'compiler-ab-pairs')
  & (Join-Path $root 'run-pairs.ps1') -Kind worker -BaselineExe $baselineWorker -CandidateExe $c0Worker -OutputDir (Join-Path $root 'compiler-worker-ab-pairs')
  & (Join-Path $root 'summarize-pairs.ps1') -Kind worker -InputDir (Join-Path $root 'compiler-worker-ab-pairs')
  $candidateScheduler = (Get-ChildItem (Join-Path $root 'candidate-target') -Recurse -Filter 'wp1_matrix-*.exe' | Select-Object -First 1).FullName
  $candidateWorker = (Get-ChildItem (Join-Path $root 'candidate-target') -Recurse -Filter 'sky_player-*.exe' | Select-Object -First 1).FullName
  & (Join-Path $root 'run-pairs.ps1') -Kind scheduler -BaselineExe $baselineScheduler -CandidateExe $candidateScheduler -OutputDir (Join-Path $root 'ab-pairs-final')
  & (Join-Path $root 'summarize-pairs.ps1') -Kind scheduler -InputDir (Join-Path $root 'ab-pairs-final')
  & (Join-Path $root 'run-pairs.ps1') -Kind worker -BaselineExe $baselineWorker -CandidateExe $candidateWorker -OutputDir (Join-Path $root 'worker-ab-pairs-final-v2')
  & (Join-Path $root 'summarize-pairs.ps1') -Kind worker -InputDir (Join-Path $root 'worker-ab-pairs-final-v2')
  ```

  Both Cargo benchmark builds passed on B0, C0, and C2 with separate target
  directories. Each final run driver and summarizer exited 0; metadata records
  all 14 launches, their order, binary hashes, wall/process CPU, QPC frequency,
  samples, and exit codes.
- Scheduler/API probes take two additional QPC readings per timed sample.
  QPC and `GetForegroundWindow` standalone p50 were 0 ticks and p95/p99 1
  tick in both B0/C0. Five discarded modifier queries had p50 12 ticks in
  both; p99 medians were 14 ticks in both. One disjoint-mixed scheduler row
  showed a paired p50 shift of -0.5 tick; most paired p50/p95/p99 deltas were
  zero. At 100 ns resolution these small changes do not establish a speedup.
- Representative width-15, observer-off full-worker elapsed deltas were mixed:

  | Comparison and case | Paired median delta | Six-pair range |
  | --- | ---: | ---: |
  | B0→C0, dense `I=H` | -842 ticks (-84.2 us) | -15,682 to +4,960 ticks |
  | B0→C0, dense `I=H+1 ms` | -3,166 ticks (-316.6 us) | -5,088 to +11,750 ticks |
  | B0→C0, sparse 100 ms | +4,877 ticks (+487.7 us) | -12,092 to +8,113 ticks |
  | B0→C2, dense `I=H` | +3,609 ticks (+360.9 us) | -8,039 to +6,435 ticks |
  | B0→C2, dense `I=H+1 ms` | -5,641 ticks (-564.1 us) | -17,777 to +11,531 ticks |
  | B0→C2, sparse 100 ms | +2,439.5 ticks (+243.95 us) | -5,278 to +8,890 ticks |

- The worker records full-session elapsed and maximum stage windows, not
  per-event percentile samples. No controlled CPU-load arm, process working
  set, or direct benchmark allocation count was collected. Existing
  no-allocation verification passed separately. No p99.9, receiver timing,
  syscall-to-receiver delay, or game delivery latency is inferred.
- An early worker output parser did not handle the Rust test-harness prefix;
  its preliminary artifact is retained and excluded. The external parser was
  corrected and the complete `worker-ab-pairs-final-v2` six-pair set was
  rerun. An earlier compiler-pair wrapper also stopped after successful
  scheduler launches because it tested `$LASTEXITCODE` for a PowerShell script;
  the run metadata remained exit 0 and was summarized successfully. No final
  run was dropped or trimmed. A first Tauri build used global Bun 1.4.5 and
  was stopped with exit 1 during frontend work; the exact pinned Bun 1.4.4
  build below passed.

### F1–F6 status

| Probe | WP1 evidence | Limit |
| --- | --- | --- |
| F1 `GetForegroundWindow` | Standalone call group measured; HWND discarded and not logged. | No controlled project-owned window was active; not an authority check. |
| F2 foreground HWND plus PID | Not measured. | No controlled active target. |
| F3 retained-process zero-time liveness | Not measured. | No controlled process handle/target. |
| F4 five modifier queries | Standalone five-query cost measured; result discarded. | Not timed within an actual healthy/rejecting final gate. |
| F5 actual final packet gate | Not measured. | Would require controlled owner/focus evidence; no focus forcing. |
| F6 candidate-to-pre-call boundary | Synthetic mock worker boundary measured. | Mock target; owner/focus proof and actual sender path not reached. |

No active foreground window was forced or captured. No actual key state,
HWND/PID, process identity, personal input, or receiver data was retained.
There was no controlled CPU load, ETW capture, actual `SendInput`, physical
qualification, or Sky gameplay.

## Offline corpus

`cargo xtask song-audit inventory --output-dir <external-temp-dir>` passed:
153 active manifest entries, all 153 parsed/audited; manifest SHA-256
`fc3b24eb32c45301ec840dfb8fb2aed1a03cd9ef46b46fe8dcd9dc7ffe2239a3`.
Aggregates only: 130,844 same-key repeats, 0 impossible repeats, 0 zero-slack
repeats, and 0 repeats faster than 16,667 us. All 153 songs had a minimum
`I-H` slack of at least 58,333 us; median per-song minimum was 167,333 us,
p95 340,333 us, maximum 815,333 us. Existing H is 17,167 us. No song names or
paths are included here. External inventory JSON and CSV hashes are in the
manifest (`46D5962D738204946DEA5A9A87E9B8514D6FABE96C613F27D0F141687C5D4F7D`
and `283CFBAD7C8EDF35FD700D697A83989D97FEE68CBE69DAFEDDEF58692D17EEC9`). These offline
screening measurements do not change runtime behavior or establish actual
receiver timing.

## Verification

All commands below used the canonical pin unless stated; exit codes are
explicit.

| Command / result | Outcome |
| --- | --- |
| `node scripts/rust-pin.mjs verify` | Exit 0 on C3. |
| `cargo fmt --all -- --check` | Exit 0 on C3. |
| `cargo xtask check rust` | Exit 0 on C2; full coverage, production and all-feature lint, workspace tests, and desktop default/no-default tests. C3 changed only the PowerShell fixture runner. Log SHA-256 `727E24A3CA24FE1722B117D941F561E916D82DE8955C58A7AA5879623BF14923`. |
| `cargo xtask check desktop` | Exit 0 on C3; full coverage. Bun check passed; 50 Vitest files/576 tests passed; E2E 184 passed/1 skipped (manual visual capture); native desktop lint, check, binding tests and drift checks passed. Existing Vite chunk warning: index bundle 679.65 kB. |
| `cargo test --locked --manifest-path Cargo.toml -p sky_player --features test-support --test rt_dispatch_no_alloc -- --test-threads=1` | Exit 0; 8/8 passed. |
| `cargo test --locked --manifest-path xtask/Cargo.toml audits::security::tests -- --test-threads=1` | Exit 0; 9/9 passed. |
| `cargo check --locked --manifest-path Cargo.toml -p sky_player -p sky_dispatch_win32 --all-targets --features sky_player/real-input-acceptance` | Exit 0; compile only. Acceptance was not run. |
| `cargo test --locked --manifest-path apps/desktop/src-tauri/Cargo.toml -p sky_desktop_shell --lib --all-features -- --test-threads=1` | Exit 0; 351 passed, 0 failed, 4 ignored. |
| `cargo clippy --locked --manifest-path apps/desktop/src-tauri/Cargo.toml -p sky_desktop_shell --lib --all-features -- -D warnings` | Exit 0. |
| `pwsh -NoProfile -File scripts/test_qualify_dispatch_core_contracts.ps1` | Exit 0 on C3; fixture, parser, paired CSV/provenance, CompletionAnchoredPulse, M3, lifecycle V1/V2 and fail-stop contracts passed. Log SHA-256 `7739A4C3E03C7D4C02C6B4CB13A9745CE1707CC7CBBBFF423B814E60308BAFD7`. |
| `bun install --frozen-lockfile` | Exit 0; no lock changes. |
| `cargo fmt --all -- --check`; `git diff --check 25a67e6a47e15bb7ef5f32392a9d66b7bf3132cc..HEAD` | Both exit 0. A broader B0-to-HEAD diff check reports one trailing whitespace line in the Leader-authored planning document at line 55; it is outside implementation commits and was left untouched. |
| `cargo xtask check all` | Exit 1 at `cargo audit --file Cargo.lock`; six earlier static leaves passed, supply-chain failed, later static leaves and nested Rust/Desktop groups were not run by this invocation. Two advisories affect locked `serde_json 1.0.154`: RUSTSEC-2026-0649 and RUSTSEC-2026-0650, both solution `>=1.0.157`. No lock/dependency change was authorized. Log SHA-256 `AE614288CD6AA02D6739FC0EA204E333BBFC9BF54B86E91E75ADE1830613098F`. |

After adding this report, `cargo xtask check all` is rerun so the documentation
integrity leaf sees the report; its result is included in the PR handoff. The
known supply-chain failure is not bypassed with a skipped leaf.

An unsigned, unbundled dist-profile Tauri executable was built with pinned Bun
1.4.4 and `SKY_AUTHENTICODE_MODE=unsigned-zero-budget`; signing key/password
variables were absent. Command:
`bun run tauri build --ci --no-bundle -- --locked --profile dist` (exit 0).
Artifact SHA-256:
`3A3903D8D0C8113E62F29FFBABE537CD618404AB422AA28D156AC1E2A344AE45`.
This is a local unsigned executable, not an installer or release artifact.

## Blockers and decisions for the Leader

1. **Supply-chain gate:** keep `Cargo.lock` frozen and accept the blocker, or
   explicitly authorize a focused `serde_json >=1.0.157` dependency/lock update
   with a separate review and rerun of the complete pinned gate. WP1 did not
   choose or apply an update.
2. **Missing controlled Win32 measurements:** decide whether the partial F1/F4
   probes and synthetic F6 are sufficient for WP1 review, or provide a safe
   project-owned foreground window/process plus a bounded reproducible load
   window for F2–F5. No focus change or physical input was performed.
3. **Existing unused direct dependency:** decide whether to authorize removal
   of `sky_dispatch_win32` from `sky_native_adapters` after its feature and
   consumer audit, or document its intended non-source use. WP1 did not alter
   dependency declarations.
4. **Measurement detail:** the scheduler matrix reports operation counts and
   capacity estimates, but it does not instrument allocator counts; worker
   cases are short four-packet sessions and do not provide per-event p95/p99.
   Decide whether these limits are acceptable for WP1 or require additional
   nonphysical evidence before closing the package.

No production optimization is selected. Recommendation for Leader review:
retain the current dispatch/admission path until the security gate and missing
measurement decisions are resolved; only then dispatch a separately
authorized package. Native ReceiveOnly: **NOT RUN**. Live Sky gameplay:
**NOT RUN**. CI is informational and is queried for the exact pushed HEAD in
the PR handoff.

## WP1-R superseding correction (append-only)

This section supersedes the preceding C5 worker observer labels, inherited
wait-policy characterization, short worker cases, and incomplete F1–F6
baseline. The preceding report remains unchanged as revision-bound C5 history;
its values and conclusions are not WP1-R evidence.

### Source and synchronization

- Reviewed C5: `48b9a8d00455eb255c8196d0b6652f8e39534c41`.
- Leader-review `origin/main`: `33d4b07367d6726613bad1f4e6c495cb19c6d1d0`.
- Ordinary merge commit: `ae02b6f411d91b4c54059f3b4dff92fd503e4a10`, tree
  `a774da4ba1ce8e2072af6c22be0ab4136ae7b24b`, with C5 and that `main` as its
  parents. Fetched `origin/main` again before handoff; it remained the same
  SHA and is an ancestor of the branch.
- Rust and Cargo remain pinned to `1.100.1`.
- Main already contains `serde_json 1.0.157` and the related cargo-vet audit.
  No serde update or duplicate audit was made. Relative to `origin/main`, the
  only `Cargo.lock` change is removal of the `sky_dispatch_win32` edge from
  `sky_native_adapters`; `supply-chain/audits.toml` has no branch delta.
- Worker measurements were captured at
  `d0bf1a6df06e1356dab8248206122b3c39d9b3e4` (tree
  `d95b0efc1382029332755aed1ca3635b9ab6eb0c`). The later `c70b9def` change
  made the outer elapsed and process-CPU field names spell out their existing
  pre-plan through telemetry-extraction interval; it did not change that
  interval or worker policy. A later clippy-driven refactor grouped the same
  worker-case parameters into `Wp1rWorkerCase`; it changed argument passing
  only, not case construction, policy, or timing calculations. The corrected
  foreground run passed at `0a8fccbd448623344e547e6405d3bd0123cbbd72`.

### Corrected worker benchmark

The corrected worker case sets `DispatchProfile::Production`, clears the
test spin-threshold override, and selects `ProductionFixed`. Before creating
each session it checks `EffectiveRuntimePolicy`; after session creation it
asserts effective observer state, telemetry mode/capacity, the effective
`1000 us` spin threshold, and acquired `event+high_resolution_timer` strategy.
The labels are `qualification_observer_off` and
`qualification_observer_on`; each agrees with effective policy. The old
`observer_off` label and inherited `LegacyTestWideSpin` `20000 us` setting are
not used. The existing correctness-test option helper was not changed; these
overrides live only in the benchmark case.

The run completed 132 sessions: 96 quiet and 36 with bounded load. Each
condition has six balanced AB/BA observer pairs, 150 authored onsets per
session, mock transport, validated packet order/status/release obligations,
zero observer drops, and zero physical `SendInput` calls. Width 1 includes
dense and sparse cases; widths 5 and 15 include dense, sparse, and mixed
cases. The bounded-load cases use width 15 for all three workloads. The load
thread is unpinned and alternates 5 ms busy / 5 ms sleeping, approximately
half of one logical core.

The timing comparison below is descriptive. Full-session time starts before
plan construction and ends after join, snapshot, and telemetry extraction;
the paired delta also includes harness work. Playback-wall deltas are small
and variable. These measurements do not establish a causal observer cost or
speedup. Worker CPU is the dispatch worker thread. Process CPU covers the
pre-plan through telemetry-extraction interval, including harness and bounded
load-thread work. The spin fraction is time spent spinning divided by playback
wall time; it is not CPU utilization.

| Load | Width | Workload | Packets/run | Paired full-session delta, median (range) us | Paired playback-wall delta, median us | Worker CPU, observer-on median (range) us | Process CPU, observer-on median us | Spin fraction, observer-on ppm |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Quiet | 1 | Dense | 300 | 82,217 (78,637–83,449) | 1,544 | 117,188 (93,750–140,625) | 296,875 | 35,112 |
| Quiet | 1 | Sparse | 300 | 81,282 (78,251–97,026) | 1,234 | 117,188 (0–453,125) | 718,750 | 12,138 |
| Quiet | 5 | Dense | 300 | 98,368 (94,107–102,120) | 2,396 | 101,562 (62,500–140,625) | 273,438 | 35,168 |
| Quiet | 5 | Sparse | 300 | 95,395 (94,580–97,881) | 1,177 | 429,688 (0–468,750) | 976,562 | 12,157 |
| Quiet | 5 | Mixed | 226 | 66,910 (64,920–68,125) | 562 | 85,938 (62,500–125,000) | 390,625 | 6,987 |
| Quiet | 15 | Dense | 300 | 134,739 (131,687–161,051) | 1,973 | 93,750 (93,750–140,625) | 351,562 | 35,108 |
| Quiet | 15 | Sparse | 300 | 132,584 (130,429–162,911) | 942 | 203,125 (0–453,125) | 859,375 | 12,194 |
| Quiet | 15 | Mixed | 226 | 86,498 (84,776–92,130) | 434 | 54,688 (31,250–93,750) | 367,188 | 6,891 |
| Bounded load | 15 | Dense | 300 | 155,267 (148,518–162,267) | 2,049 | 101,562 (78,125–156,250) | 1,718,750 | 36,552 |
| Bounded load | 15 | Sparse | 300 | 146,221 (144,607–150,737) | 972 | 101,562 (0–437,500) | 7,851,562 | 12,664 |
| Bounded load | 15 | Mixed | 226 | 96,242 (89,973–98,886) | 894 | 78,125 (62,500–125,000) | 3,453,125 | 7,392 |

Observer-on event quantiles below are computed per run and summarized across
the six run quantiles; runs and widths are never pooled. The `max` column is
the largest event maximum among the six runs. Wake-to-gate statistics include
only available wake timestamps at or before target crossing. The raw-file
audit separately counts before/at/after and missing timestamps: every
available wake was before target; there were zero at-target and zero
after-target wakes. Each dense condition has 906 available of 1,800 packets
(894 missing); each mixed condition has 456 of 1,356 packets (900 missing);
each sparse condition has 1,800 of 1,800 available. No condition had a
missing target timestamp.

| Load | Width | Workload | Wake to final-gate start p50 / p95 / p99 / max us | Final-gate duration p50 / p95 / p99 / max us |
| --- | ---: | --- | --- | --- |
| Quiet | 1 | Dense | 36.5 / 50.5 / 55 / 114 | 4 / 7.5 / 9 / 70 |
| Quiet | 1 | Sparse | 36 / 48 / 53 / 154 | 7 / 14.5 / 16 / 110 |
| Quiet | 5 | Dense | 38.5 / 52 / 59 / 78 | 4 / 8 / 10 / 31 |
| Quiet | 5 | Sparse | 36 / 50 / 54 / 104 | 7 / 13.5 / 16 / 34 |
| Quiet | 5 | Mixed | 34 / 47 / 54 / 79 | 7 / 13 / 16 / 111 |
| Quiet | 15 | Dense | 42 / 58 / 61 / 335 | 4 / 8.5 / 10 / 23 |
| Quiet | 15 | Sparse | 37 / 52.5 / 58.5 / 86 | 7 / 13.5 / 16 / 41 |
| Quiet | 15 | Mixed | 33 / 48 / 53 / 60 | 8 / 13 / 16 / 28 |
| Bounded load | 15 | Dense | 35 / 52 / 60.5 / 78 | 4 / 7 / 8.5 / 11 |
| Bounded load | 15 | Sparse | 31.5 / 49.5 / 59.5 / 147 | 7 / 12 / 15 / 26 |
| Bounded load | 15 | Mixed | 28.5 / 42.5 / 52.5 / 60 | 6 / 11.5 / 14.5 / 41 |

The 66 external observer-on telemetry files contain 13,512 quiet and 4,956
bounded-load packet records. Mixed cases use a calibrated synthetic 25 ms
mock completion offset: their `pre-call` to mock-completion median is about
25.4 ms. It is mock transport time, not receiver or physical input latency.
The [worker summary](WP1-R-worker-summary.json) contains all per-condition
paired values, run quantiles, policy checks, and wake-availability counts.

### Foreground and admission baseline

The visible project window was manually focused by the owner. The probe
verified project ownership in memory; no HWND, PID, title, or process identity
is included in this report or its tracked summaries. No focus override,
`SetForegroundWindow`, input capture, or physical `SendInput` was used.
QPC frequency was 10 MHz (0.1 us per tick). Each F1–F4 group warms each API
256 times, then measures 1,000 blocks of 16 calls. Fractional per-call QPC
ticks are retained from block totals; QPC-pair overhead is reported and not
subtracted. The table shows p50 / p95 / p99 / maximum per-call us. Because a
single QPC tick is 0.1 us, values below that are block-average estimates, not
individually resolvable calls.

| Load | F1 GetForegroundWindow | F2 fresh HWND/PID match | F3 retained liveness | F4 liveness + five real modifier queries |
| --- | --- | --- | --- | --- |
| Quiet | 0.025 / 0.025 / 0.031 / 0.038 | 0.119 / 0.125 / 0.150 / 0.400 | 0.244 / 0.250 / 0.250 / 0.469 | 1.688 / 1.781 / 5.419 / 39.425 |
| Bounded load | 0.025 / 0.031 / 0.031 / 0.363 | 0.106 / 0.131 / 0.150 / 0.169 | 0.244 / 0.250 / 0.294 / 0.819 | 1.750 / 1.763 / 1.988 / 3.581 |

F2 made exactly 16,000 timed foreground queries and 16,000 owner-PID queries
per group; its 1,000 separate focus-stability checks bring foreground calls
to 17,000. F3 made 16,000 retained liveness checks using
`WaitForSingleObject`, with zero `GetProcessTimes` calls. F4 made 16,000
liveness checks and 80,000 actual `GetAsyncKeyState` queries. QPC-pair
overhead was p50 0 and p95/p99 1 tick (0.1 us).

F5/F6 used the existing production dispatch test harness, real foreground and
owner authority, real modifier APIs, and mock packet transport. There are 100
healthy samples per Down, Up-only, and Mixed gate. Every measured gate made
one foreground-owner query and one retained process-liveness check backed by
one `WaitForSingleObject`; Down and Mixed each made five modifier queries,
and Up-only made zero. All packet statuses were complete and physical calls
were zero. Quantiles are p50 / p95 / p99 / max us:

| Packet type | Final-gate duration | Candidate-to-pre-call | Gate-end to pre-call |
| --- | --- | --- | --- |
| Down | 34.6 / 44.1 / 145.1 / 239.8 | 44.4 / 56 / 158.8 / 259.1 | 1.3 / 1.8 / 9.3 / 11.5 |
| Up-only | 24.9 / 30.1 / 30.8 / 44.5 | 85 / 93.8 / 94.8 / 138.3 | 6.6 / 8 / 8.1 / 11 |
| Mixed | 59.1 / 173.9 / 289.7 / 313.5 | 120.7 / 238.1 / 356.4 / 379.8 | 7 / 7.9 / 8.8 / 43.6 |

The candidate-to-pre-call interval begins before scheduler evaluation and
candidate preparation. Mock completion was immediate in these F5/F6 samples.
A deliberately wrong expected owner PID for the same actual project window
was rejected in a separate negative control (one foreground query, one owner
query); it is not part of healthy timing. The Mixed modifier-block fallback
was not exercised. The [foreground summary](WP1-R-foreground-summary.json)
and [sanitized representative samples](WP1-R-representative-samples.json)
include the recorded counts and sample boundaries without window identity.

The initial foreground pass used integer division for the 16-call block
averages and is invalid; its F1 zero value is withdrawn. Its raw artifact is
preserved externally and hashed in the
[external artifact manifest](WP1-R-external-artifact-manifest.json). One
subsequent harness attempt stopped before writing raw samples because an
unmeasured Mixed cleanup requested an Up before the production scheduler's
release deadline. The setup-only cleanup margin was increased and the complete
corrected run then passed. Neither excluded attempt contributes timing rows.

### Dependency and deletion audit

- Removed the unused direct `sky_dispatch_win32` dependency from
  `sky_native_adapters` and its single `Cargo.lock` package edge. The locked
  all-features tree for `sky_native_adapters` passes and contains no such
  dependency; `rg -n 'sky_dispatch_win32' crates/sky_native_adapters` returns
  no matches. The architecture guide now describes this crate as owning
  filesystem/process adapters; its audit accepts the no-edge case while still
  forbidding `sky_player` and validating any declared dispatch edge as a
  Windows-only normal dependency. The no-edge fixture is covered by the
  architecture tests. The offline adapter crate check passed before commit.
- Removed the obsolete `wp1_matrix` bench target and
  `crates/sky_dispatch_win32/benches/wp1_matrix.rs` (610 lines). The exact
  residual search
  `rg -n --glob '!docs/evidence/**' --glob '!target/**' 'wp1_matrix|wp1_full_worker_nonphysical_benchmark_when_enabled|SKY_WP1_WORKER_BENCH|run_wp1_worker_case' crates apps scripts .github Cargo.toml`
  returns no matches.
- `wait_for_hint` is retained: the production consumer remains
  `apps/desktop/src-tauri/src/native_runtime/playback/retirement.rs:290`,
  alongside its declaration and unit test.
- Old references in this file's C5 section remain intentionally as historical
  evidence. They are not current benchmark code or current residuals.

### Verification

| Command | Result |
| --- | --- |
| `cargo test --locked --manifest-path Cargo.toml -p sky_player --features test-support wp1r_corrected_worker_nonphysical_benchmark_when_enabled -- --nocapture --test-threads=1` | Exit 0; corrected full matrix, 1 test passed. 96 quiet + 36 bounded-load sessions. |
| `cargo test --locked --manifest-path Cargo.toml -p sky_player --features test-support wp1r_project_window_foreground_and_admission_baseline_when_enabled -- --nocapture --test-threads=1` | Exit 0 at the foreground source SHA above; 1 test passed, 300 direct gate samples. |
| `node scripts/rust-pin.mjs verify` | Exit 0; rustc and cargo `1.100.1`. |
| `cargo fmt --all -- --check` and `git diff --check` | Exit 0. |
| `cargo tree --locked -e features --all-features -p sky_native_adapters` | Exit 0; no `sky_dispatch_win32` path. |
| `cargo test --locked --manifest-path Cargo.toml -p sky_player --features test-support --test rt_dispatch_no_alloc -- --test-threads=1` | Exit 0; 8 passed. |
| `cargo test --locked --manifest-path xtask/Cargo.toml audits::security::tests -- --test-threads=1` | Exit 0; 9 passed, 375 filtered. |
| `cargo test --locked --manifest-path xtask/Cargo.toml audits::architecture::tests -- --test-threads=1` | Exit 0; 22 passed, 362 filtered. Includes the new adapter no-edge fixture. |
| `cargo check --locked --manifest-path Cargo.toml -p sky_player -p sky_dispatch_win32 --all-targets --features sky_player/real-input-acceptance` | Exit 0; compile-only. Acceptance was not run. |
| `pwsh -NoProfile -File scripts/test_qualify_dispatch_core_contracts.ps1` | Exit 0; parser, paired evidence/provenance, lifecycle, cleanup, fail-stop and related fixture contracts passed. |
| Website with pinned Bun 1.4.4: frozen install, `check`, `lint`, `format:check`, `test:unit`, `build`, `verify:dist`, `verify:seo`, `test:e2e` | All exit 0; 10 unit tests and 117 E2E tests passed; 18 pages built; dist and SEO verification passed (0 SEO errors/warnings). Astro check reported 0 errors, 0 warnings, 1 hint. |
| `cargo xtask check all` | The first post-evidence run stopped at the architecture leaf (exit 1): its old contract required the now-audited unused dependency. The guide, audit, and fixture were corrected without relaxing player-direction or declared-edge target checks. The next run passed static and supply-chain, then clippy rejected a nested conditional in the updated guard; that was collapsed into match arms. A later run passed static and per-crate clippy, then workspace clippy found the 10-argument worker benchmark helper; the call data was grouped in `Wp1rWorkerCase` without changing benchmark semantics. The 22 architecture tests, warning-denying xtask clippy, and workspace all-target/all-feature clippy then passed. A final aggregate run follows this correction; its results and tested SHA are recorded in the top-level PR #713 handoff. No CI wait. |

Full worker and foreground result summaries are tracked in this directory;
full worker traces, command logs, and the invalid foreground pass remain
external. The manifest hashes 73 external artifacts and records its own
SHA-256 in the PR handoff. No compiler comparison or song corpus was rerun.
Physical input, ReceiveOnly qualification, gameplay, and ETW capture remain
**NOT RUN**; G3 remains open. No production timing, focus, hold, cleanup, or
scheduling policy was changed.

## Dispatch 03 metric interpretation correction

The historical `WP1-R-worker-summary.json` field named
`target_crossing_to_mock_completion_us` was calculated as
`pre_call_qpc_ticks - target_crossing_qpc_ticks`. It therefore measures
final-gate-start to mock pre-call, not mock completion. The separate
`precall_to_mock_completion_us` field continues to measure mock completion
after the pre-call sample. Keep every historical raw value and summary record
unchanged; interpret the mislabeled field as
`gate_start_to_pre_call_us`. The Dispatch 03 harness emits that corrected
label, preserves mock pre-call-to-completion as a separate interval, and adds
signed `S-D` and `W-D` samples relative to the exported physical-eligibility
target, with missing wakes counted separately. This correction
does not change the recorded measurements or their source data.
