# Dispatch 03 — WP3/WP4 evidence

Status: **implementation and bounded measurements complete; awaiting Leader
review.** This report is bound to [Leader Dispatch 03](https://github.com/pumni/Sky-Auto-Player/pull/713#issuecomment-7492373493)
and accepted R0 `ebee447ff35112ccd4b95ca2615492db3c7823b4`. The exact pushed
source SHA is in the PR handoff. WP5–WP6 remain locked.

## Scope and limits

WP3 migrates owned Win32 handles to `std::os::windows::io::OwnedHandle`,
borrows raw handles only for synchronous API calls, removes manual close/drop
logic and unsafe `Send`/`Sync` implementations, and adds lifecycle checks for
shared release, unwind, creation error, arm error, wait error, and identity
capture error. It preserves the foreground/admission architecture and all
dispatch policy. No dependency or production spin-threshold change was made.

WP4 used the existing test-only worker path and its fixed-spin override. Every
worker used `BackendConfig::Mock`; the reported “send” timestamp is the mock
transport pre-call boundary, and completion is mock completion. The harness
asserted zero physical `SendInput` calls. No ReceiveOnly qualification,
gameplay, or ETW/WPA capture was run.

The matrix used width-1 sparse quiet; width-15 dense, sparse, and mixed quiet;
and the same three width-15 cases under bounded load. Each condition used six
balanced repetitions with observer off and on. Each run authored 150 onsets.
The load helper was bounded to approximately 50% of one core and applied no
affinity or priority changes. Mixed runs used a 25 ms mock transport delay.
The machine was the Windows 11 host recorded in WP1, with QPC at 10 MHz.

## Optimized build identity

R0 and the comparison candidate used Rust/Cargo 1.100.1, host
`x86_64-pc-windows-msvc`, the same locked dependencies (Cargo.lock SHA-256
`70C6BFC09793BB2C6EBAE660A78D7DF4DDD7CEEB868CC6045718ED86BA9979A1`), and
byte-identical benchmark harnesses (SHA-256
`FE9C2B3BCDDD82925CB840ED3F15B19138CF880F8AE04B6849BD538F7D5F12E5`). The
verified `dist` test profile used `opt-level=3`, Thin LTO, one codegen unit,
overflow checks on, and `test-support`; the verbose rustc command included
`--test` and those profile flags.

| Artifact | SHA-256 |
| --- | --- |
| R0 optimized test executable used for D | `8E337BC02C35F770D09D2BE1B6038CBBA2189691CBE82307721CEAFE37CE1B64` |
| Candidate optimized test executable used for D/E | `221102065011A1F3D8D9345E4529FFEBA87ECBBF1A71BF15638CBBA604614952` |
| R0 verbose build log | `648C80B81787B63DF9200325EDAB4D80418317B0077528C01D99DB685A3A235F` |
| Candidate verbose build log | `6F004AD0697051AC7117B2A898371BF989D064AFD869C43751DFF7CC49C85D3B` |
| Final lint-clean candidate dist executable (quality build and smoke only) | `79710B243ADE80C04091B77E3E51190D39A3BD6F73A93625D07C2E282D003CD0` |
| Final lint-clean candidate verbose build log | `B7BAAD1CB871218AA1329F7AF8EABABB9D1F6E0FB0A638B8DBCD9CE9236FB668` |

After D/E, warning-denying Clippy prompted syntax-only direct returns in
one-time identity helpers, a test-only lifecycle field rename/default derive,
and two safety comments. These changes do not execute in the measured worker
path. The final lint-clean source was rebuilt in `dist`; its 250 us mixed,
observer-on smoke passed with 150 onsets, 226 mock packets, zero physical
calls, and exact 1125/1125 activation/release accounting. The full D/E matrix
is identified by the two measured executable hashes above and was not rerun
for those non-worker-path lint cleanups.

## D — R0 versus candidate at fixed 1000 us

Six balanced R0/candidate pairs were run per condition and observer mode: 168
runs, 25,200 total onsets and 46,848 mock packets. All 168 selected the
production-fixed 1000 us threshold and `event+high_resolution_timer` wait
strategy. All runs passed; physical calls, cancellations, nonzero final
release obligations, and accounting mismatches were zero.

Observer-on deadline metrics pool six raw runs (nearest-rank percentiles).
`D` is `physical_eligibility_qpc_ticks`, the current physical not-before
target; `S` is mock `pre_call_qpc_ticks`; `W` is measured wake QPC when
available. Values are microseconds. `no-wake` counts successful packet
records with no wake sample; immediate or already-due packets account for
these records, so they are not telemetry drops.

| Condition | Source | n | S-D p50 / p95 / p99 | W-D p95 / p99 | no-wake |
| --- | --- | ---: | ---: | ---: | ---: |
| width1_sparse_quiet | Candidate | 1800 | 9.9 / 14.9 / 70.4 | 0.0 / 58.0 | 0 |
| width1_sparse_quiet | R0 | 1800 | 10.7 / 15.7 / 65.4 | 0.0 / 50.8 | 0 |
| width15_dense_quiet | Candidate | 1800 | 91.5 / 3671.7 / 4391.7 | 0.0 / 86.0 | 894 |
| width15_dense_quiet | R0 | 1800 | 70.5 / 3367.7 / 3813.9 | 0.0 / 34.1 | 894 |
| width15_sparse_quiet | Candidate | 1800 | 10.6 / 15.0 / 62.9 | 0.0 / 22.0 | 0 |
| width15_sparse_quiet | R0 | 1800 | 10.9 / 16.6 / 86.5 | 0.0 / 48.7 | 0 |
| width15_mixed_quiet | Candidate | 1356 | 8219.3 / 16793.9 / 17154.2 | 0.0 / 25.3 | 900 |
| width15_mixed_quiet | R0 | 1356 | 8253.1 / 16807.6 / 17152.0 | 0.0 / 19.2 | 900 |
| width15_dense_load | Candidate | 1800 | 37.5 / 2606.8 / 2856.3 | 0.0 / 4.5 | 894 |
| width15_dense_load | R0 | 1800 | 72.8 / 14461.2 / 15883.7 | 0.0 / 48.7 | 894 |
| width15_sparse_load | Candidate | 1800 | 10.8 / 16.1 / 40.4 | 0.0 / 19.2 | 0 |
| width15_sparse_load | R0 | 1800 | 11.3 / 17.2 / 41.0 | 0.0 / 10.3 | 0 |
| width15_mixed_load | Candidate | 1356 | 8230.2 / 16763.5 / 17048.2 | 0.0 / 10.2 | 900 |
| width15_mixed_load | R0 | 1356 | 8237.7 / 16791.8 / 17219.8 | 0.0 / 0.0 | 900 |

## E — fixed-spin arms

The candidate ran six balanced repetitions of each 250, 500, and 1000 us arm
per condition and observer mode: 252 runs, 37,800 total onsets and 70,271
mock packets. The 1000 us arm removed the override and exercised the existing
production-fixed configuration. Counts were 84 runs per threshold across both
observer modes. All runs passed on the high-resolution timer strategy; all
threshold sources matched their arm. Physical calls, cancellations,
nonzero final release obligations, and accounting mismatches were zero.

Observer-on deadline metrics pool six raw runs (nearest-rank percentiles), in
microseconds. One width-15 mixed quiet 250 us run produced 225 packets rather
than 226 because one additional adjacent Up/Down transition coalesced. Its
observer accepted every attempted record (`dropped=0`); the worker test
verified exact Down/Up order and balanced held-key accounting on every run.

| Condition | Spin us | n | S-D p50 / p95 / p99 | W-D p95 / p99 | no-wake |
| --- | ---: | ---: | ---: | ---: | ---: |
| width1_sparse_quiet | 250 | 1800 | 168.7 / 508.9 / 744.0 | 497.4 / 727.8 | 0 |
| width1_sparse_quiet | 500 | 1800 | 12.8 / 235.8 / 490.0 | 226.4 / 480.5 | 0 |
| width1_sparse_quiet | 1000 | 1800 | 11.5 / 16.7 / 50.4 | 0.0 / 13.0 | 0 |
| width15_dense_quiet | 250 | 1800 | 570.0 / 24987.4 / 27493.7 | 446.4 / 687.7 | 894 |
| width15_dense_quiet | 500 | 1800 | 261.6 / 7436.6 / 8821.5 | 184.5 / 412.3 | 894 |
| width15_dense_quiet | 1000 | 1800 | 73.2 / 3376.2 / 3885.0 | 0.0 / 63.9 | 894 |
| width15_sparse_quiet | 250 | 1800 | 145.5 / 508.6 / 756.7 | 495.4 / 745.0 | 0 |
| width15_sparse_quiet | 500 | 1800 | 13.3 / 269.1 / 484.4 | 257.5 / 471.5 | 0 |
| width15_sparse_quiet | 1000 | 1800 | 11.6 / 16.8 / 61.9 | 0.0 / 16.0 | 0 |
| width15_mixed_quiet | 250 | 1355 | 8286.4 / 16787.7 / 17285.9 | 494.0 / 717.3 | 898 |
| width15_mixed_quiet | 500 | 1356 | 8290.6 / 16741.1 / 17130.9 | 353.3 / 602.0 | 900 |
| width15_mixed_quiet | 1000 | 1356 | 8263.3 / 16702.1 / 17133.3 | 0.0 / 2.0 | 900 |
| width15_dense_load | 250 | 1800 | 565.3 / 24608.0 / 27220.1 | 475.3 / 728.9 | 894 |
| width15_dense_load | 500 | 1800 | 198.0 / 6359.3 / 7856.4 | 122.2 / 331.2 | 894 |
| width15_dense_load | 1000 | 1800 | 68.7 / 3370.7 / 3878.8 | 0.0 / 28.3 | 894 |
| width15_sparse_load | 250 | 1800 | 118.8 / 427.7 / 748.8 | 417.4 / 737.9 | 0 |
| width15_sparse_load | 500 | 1800 | 12.0 / 174.7 / 413.2 | 163.4 / 402.0 | 0 |
| width15_sparse_load | 1000 | 1800 | 10.8 / 16.1 / 40.3 | 0.0 / 10.7 | 0 |
| width15_mixed_load | 250 | 1356 | 8246.0 / 16890.5 / 17339.7 | 419.8 / 662.9 | 900 |
| width15_mixed_load | 500 | 1356 | 8233.7 / 16799.4 / 17388.0 | 184.2 / 347.1 | 900 |
| width15_mixed_load | 1000 | 1356 | 8243.0 / 16797.7 / 17185.1 | 0.0 / 7.9 | 900 |

## CPU, spin, wait, and interpretation

These are medians across the 42 runs in each source/threshold and observer
group. CPU counters are coarse Windows process/thread snapshots; they are not
per-packet CPU attribution. `process_cpu_us` spans pre-plan through telemetry
extraction and includes the bounded-load thread. Observer-on instrumentation
adds work. Spin time is recorded only with the observer enabled. A zero in an
observer-off wake counter means that counter was not enabled, not that the
worker woke zero times.

| Stage | Source/arm | Observer | Worker thread CPU p50 us | Worker process CPU p50 us | Whole harness CPU p50 us | Spin p50 us | Playback wall p50 us |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| D | Candidate | off | 62500 | 218750 | 218750 | — | 6359457 |
| D | Candidate | on | 62500 | 718750 | 750000 | 102482 | 6360793 |
| D | R0 | off | 78125 | 437500 | 437500 | — | 6359156 |
| D | R0 | on | 62500 | 406250 | 421875 | 105547 | 6360759 |
| E | 250 | off | 15625 | 46875 | 46875 | — | 6359654 |
| E | 250 | on | 0 | 437500 | 453125 | 3533 | 6360771 |
| E | 500 | off | 15625 | 46875 | 46875 | — | 6359613 |
| E | 500 | on | 15625 | 468750 | 484375 | 23720 | 6360987 |
| E | 1000 | off | 46875 | 156250 | 156250 | — | 6359796 |
| E | 1000 | on | 93750 | 921875 | 937500 | 94097 | 6360535 |

Every observer-on group contained 64 wait-window samples per run and zero
interrupted waits. Timer arm and return samples matched. Quiet sparse cases
usually had wake at or before the deadline; dense and mixed cases had many
already-due packets with no timer/wake sample. The mixed-case S-D tails largely
reflect the 25 ms mock transport delay and must not be read as physical
SendInput latency. Candidate/R0 source metrics vary by condition, and the
coarse CPU snapshots are inconsistent between observer modes. These results
do not show a robust across-condition source performance gain or justify
choosing a different production spin threshold. Keep the existing production
1000 us value pending a separate Leader decision.

## Regression and deletion ledger

- `cargo test -p sky_dispatch_win32 --features test-support`: 207 passed, 2
  ignored, 1 filtered. Lifecycle, timer, event, wait, cleanup, and authority
  tests passed. The process-termination fixture was explicitly filtered and
  not run.
- `cargo test -p sky_player --features test-support --lib`: 399 passed.
- `cargo test --workspace --all-features`: 1,512 passed, 12 ignored; 91
  selectors filtered (`export_bindings_` and the prohibited process-termination
  fixture). Test inputs remained mock/test-only.
- `cargo xtask check desktop --json-summary`: passed all four desktop leaves
  using the repository-pinned Bun 1.4.4. `desktop-check` passed typecheck,
  lint, format, 18 tooling tests, 50 Vitest files / 576 tests, and the web
  build; `desktop-e2e` passed 184 tests with one visual-capture selector
  explicitly skipped; `desktop-native` passed no-default and `dist` Clippy,
  all-features Cargo check, and both default/all-features binding-drift
  selectors (90 each). `desktop-install` passed frozen install. The existing
  web chunk-size advisory remained non-failing. An initial attempt saw global
  Bun 1.4.5 instead of the pinned 1.4.4 and was stopped before Vitest; it is
  not counted as a gate result. The successful rerun prepended the verified
  pinned Bun binary to `PATH` and passed `scripts/verify-bun-pin.mjs`.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings` and
  the no-default-features `dist` library clippy pass for all six production
  Rust packages passed; warning-denying no-default-features `sky_xtask` clippy
  passed. `cargo fmt --all -- --check` and `node scripts/rust-pin.mjs verify`
  passed.
- `cargo xtask check static --json-summary`: all 21 leaves passed, including
  architecture, security, and supply-chain audit/vet. Existing architecture
  advisory size warnings remained non-failing.
- A default-feature `cargo test --workspace` attempt did not represent the
  repository Rust gate: Desktop's terminal-release tests require the explicit
  `tauri-test` feature and compilation failed with missing test-only symbols.
  The all-features workspace test configuration passed as listed above.
- The canonical `cargo xtask check all` was not run: its fixed workspace test
  invocation cannot filter the prohibited process-termination fixture. The
  equivalent relevant static, lint, and test steps were run with that exact
  fixture filtered. No CI result was awaited.

Deletion and consumer audit:

| Removed or migrated mechanism | Result |
| --- | --- |
| `OwnedEvent` manual `CloseHandle` destructor and integer handle storage | Replaced by immediate `OwnedHandle` ownership; API methods borrow `AsRawHandle`. |
| `WaitableTimer` manual destructor | Replaced by `OwnedHandle`; `PhantomData<Rc<()>>` preserves prior thread confinement. Timer-resolution guard and wait wrapper remain. |
| `WindowIdentityAuthority` raw `isize`, manual close, and unsafe `Send`/`Sync` impls | Replaced by `Option<OwnedHandle>`; standard auto traits; test observer runs after handle field drop. |
| Temporary process/token `CloseHandle` paths in focus and identity constructors | Replaced by owned handles immediately after successful acquisition, including fallible query exits. Pseudo-handles and HWNDs remain borrowed. |
| `use_real_process_identity_for_test` and `u8::MAX` sentinel | Removed; synthetic authority has `Some(AtomicU8)`, retained process uses `None`. |
| `AdaptiveSpinEstimator`, its private constants, and self-only tests | Removed; `WaitGuardMode::Frozen` parsing and adaptive rejection remain. |
| `measure_spin_overhead_us` and its sole self-test consumer | Removed. Public sleeper/wait wrappers and timer-resolution fallback remain. |
| Public modifier observation re-export in non-test builds | Gated behind `test-support`; internal production use remains private. |
| Historical mislabeled worker metric | Raw WP1 evidence unchanged; interpretation correction appended to WP1 and the current harness emits `gate_start_to_pre_call_us`, separate mock completion, and signed deadline-relative S-D/W-D. |

No `CloseHandle`, `unsafe impl Send/Sync`, `use_real_process_identity_for_test`,
`AdaptiveSpinEstimator`, or `measure_spin_overhead_us` remains in the active
`crates`, `apps`, or `scripts` source. The old identity-test `u8::MAX`
sentinel is gone; the unrelated `u8::MAX` saturation for the Win32 inserted
count remains. The retired metric label appears only in a negative assertion
that verifies the current quantile output omits it; immutable WP1 raw records
retain their original label and were not edited. The existing test-only
process-termination helper remains reachable from its acceptance/test
consumers; its fixture was not invoked.

## Preserved run manifests and decision boundary

The external `%TEMP%\sky-dispatch03\D-run-summary.json` and
`E-run-summary.json` contain every run record, executable path, raw telemetry
path, and per-file SHA-256. Their SHA-256 values are `E7267C2FD471203C8399468EA6E23E126314E12C5D9F1511C201D4DEAF6441D8` and
`DE93A0E788626691CFE904129AA589B7FCFCD1CF23FA3D20757B63F5DDD05D55`. All 420
logs and 210 observer-on raw files were re-hashed successfully; no run had a
missing/mismatched artifact hash. Raw logs and telemetry stay outside the
repository; this report preserves the aggregate measurements and manifest
hashes. Physical input, ReceiveOnly, gameplay and ETW remain **NOT RUN**.
