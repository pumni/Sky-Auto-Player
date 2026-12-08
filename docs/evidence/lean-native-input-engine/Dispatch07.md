# Dispatch 07 — independent audit hardening

Status: **source hardening complete; WP6 remains BLOCKED; G3 remains OPEN.**

Binding inputs: [independent audit findings](https://github.com/pumni/Sky-Auto-Player/pull/713#issuecomment-7505061973)
and [Leader work order](https://github.com/pumni/Sky-Auto-Player/pull/713#issuecomment-7505652839).
Accepted baseline: `d0d570a5cea98e4a860b0f4f52b8798395265ac2`.

The source changes were tested at commit
`07cab954eb4ef976e10575419ddc2885e42f83ec`, tree
`a8d8ff8567bc334eac0233ffb2e1268b6a2b3bbf`. The final PR handoff records the
closeout branch HEAD/tree after this report and route-map update; those are
documentation-only changes after the verified source commit.

## A — Win32 handle ownership

`target_integrity_compatibility` now wraps either `OpenProcessToken` output in
`OwnedHandle` only after the API reports success and the output handle is
non-null. Every failed or malformed result returns `Unknown`; if target token
acquisition fails, RAII closes the already acquired current token. The
`TOKEN_QUERY` token right, `PROCESS_QUERY_LIMITED_INFORMATION` process right,
and fail-closed classification are unchanged. The borrowed `GetCurrentProcess`
pseudo-handle is never wrapped.

The analogous migrated constructors were audited: `OpenProcess`,
`CreateWaitableTimerExW`, `CreateEventW`, and `OpenEventW` check their
documented null-handle failure result before creating an owner. The named
`CreateEventW` collision path first owns the valid returned handle and then
returns an error, so RAII closes it. No additional ownership defect was found.

## B — isolated subprocess completion

The process-handle-count regression keeps its exact child selector, ignored
child test, test-only environment guard, hidden title-less system window,
capture-error assertion, and before/after handle-count equality. It now starts
the child with `--nocapture` and accepts success only when the child exits zero
and emits exactly one unique completion-marker line after all assertions and
window destruction. A stale selector that executes zero tests cannot satisfy
that condition.

The permanent helper regression accepts one successful marker and rejects
successful `running 0 tests` output, a successful run with no marker, a failing
child even with the marker, and duplicate markers. The first run exposed that
the Rust harness prefixes uncaptured output on the test-status line; the child
now emits a leading newline, and the parent regression passed. The separate
project-owned child lifecycle fixture remains within the existing D12
authorization; no external receiver or native process was launched.

## C — exact-candidate and deletion audit

The whole-branch audit covers `origin/main` at
`33d4b07367d6726613bad1f4e6c495cb19c6d1d0` through source commit
`07cab954eb4ef976e10575419ddc2885e42f83ec` (30 commits ahead, none behind).
The only whole-file deletion in that range is the retired
`crates/sky_dispatch_win32/src/input/physical_study.rs` implementation; the
remaining source files are retained or migrated by the accepted WP1–WP5/WP5-R
decisions.

The exact source search
`git grep -n -E 'sleep_until_us|sleep_until_ticks|THREAD_TIMER|pub mod sleeper|sleeper::' 07cab954eb4ef976e10575419ddc2885e42f83ec --`
finds only the public `sleeper` module export, its internal implementations and
self-tests, plus two historical selector/timing inventory snapshots. There is
no production caller or consumer in another crate, example, script, CI file,
manifest or current contract.

The module is retained under the Leader's uncertainty rule. It is a public
Rust module (`pub mod sleeper`); its manifest does not set `publish = false`,
and Cargo metadata sets no publication restriction. The crates.io API currently
reports that `sky_dispatch_win32` is not published, and repository workflow
search found no Cargo publication job. The repository has no policy that rules
out downstream Git dependencies or promises that this crate's public API is
internal-only. Therefore the external compatibility obligation is uncertain;
deleting the standalone API and its self-only tests would not meet the Leader's
deletion condition. No compatibility shim was added. `HybridWaiter` and its
callers were not changed.

The wider source/deletion search found no live references to
`PhysicalStudyHook`, `physical_study`, `TestFixedOverride`,
`test_clock_override`, `test_spin_override`, or
`spin_threshold_override` under `crates`, `apps`, or `scripts`. The retired
`crates/sky_dispatch_win32/src/input/physical_study.rs` implementation remains
deleted. Historical reports and generated test inventories remain unchanged.
Search hits for cleanup backoff identify active independent cleanup tests and
seams; these were preserved. The frozen `WaitGuardMode` parser and its explicit
rejection test also remain public behavior and were not treated as dead code.

## D — startup, cancellation, timer lifecycle and error coverage

The independent
`production_fixed_spin_threshold_initializes_before_ready_without_probe_and_honors_cancellation`
test still covers ProductionFixed startup before Ready and cancellation. The
four-row selector matrix remains covered separately. The existing
`lifecycle_counts_follow_owned_handle_close_on_unwind_and_wait_failures` test
checks timer creation failure and exact close/live counts on unwind, arm
failure, and single-timer wait failure.

`HybridWaiter` maps an unexpected `WaitForMultipleObjects` result to
`WaitFailure::MultiWait`, and `every_wait_failure_is_terminal_and_counted`
checks downstream terminal handling. There is no injected failure test for the
production multiwait API boundary itself. No intrusive seam was added; this
coverage limitation remains explicit. No timing, scheduling, authority,
modifier, lease, cleanup, dependency, compiler, or distribution behavior was
changed. No performance or native execution claim is made.

## E — verification and boundaries

All commands below ran on Windows x64 MSVC with Rust/Cargo 1.100.1 from the
repository pin.

| Command | Result |
| --- | --- |
| `node scripts/rust-pin.mjs verify` | Passed: rustc 1.100.1, Cargo 1.100.1 |
| `cargo fmt --all -- --check` | Passed |
| `git diff --check` | Passed |
| `cargo test --locked --manifest-path Cargo.toml -p sky_dispatch_win32 --features test-support --lib focus::tests:: -- --test-threads=1` | Passed: 8 passed, 2 ignored; includes the parent subprocess/resource regression and false-green helper regression |
| `cargo test --locked --manifest-path Cargo.toml -p sky_dispatch_win32 --features test-support --lib timer::tests::lifecycle_counts_follow_owned_handle_close_on_unwind_and_wait_failures -- --test-threads=1` | Passed: 1 test |
| `cargo test --locked --manifest-path Cargo.toml -p sky_player --features test-support --lib fixed_spin_selection_follows_effective_wait_for_every_backend_policy_pair -- --test-threads=1` | Passed: 1 test |
| `cargo test --locked --manifest-path Cargo.toml -p sky_player --features test-support --lib production_fixed_spin_threshold_initializes_before_ready_without_probe_and_honors_cancellation -- --test-threads=1` | Passed: 1 test |
| `cargo test --locked --manifest-path Cargo.toml -p sky_player --features test-support --test rt_dispatch_no_alloc -- --test-threads=1` | Passed: all 8 tests |
| `cargo check --locked --manifest-path Cargo.toml -p sky_dispatch_win32 --no-default-features` | Passed |
| `cargo xtask check all` (first full run) | Failed only at one unrelated workbench-motion E2E continuity assertion (`navWidth` 48 px versus expected `>56`): 183 passed, 1 skipped, 1 failed. |
| Isolated `bun run test:e2e -- --workers=1 --grep "mid-flight reversal, pointer takeover continuity, keyboard/theme/viewport interruptions, and reduced motion"` | Passed: 1 test. This confirmed the failure was transient under the full parallel browser load. |
| `cargo xtask check all` (unchanged full rerun) | Passed, exit 0. Static, security, supply-chain, all Rust/desktop feature checks and binding drift passed; browser suite passed 184 with 1 existing skip; desktop Vitest passed 576/576. Bun 1.4.4 was supplied from the pinned release archive. |

The hosted PR CI lane is used for packaged provenance; its exact run and status
are in the final PR handoff. No historical benchmark campaign, local signing
operation, or signing workaround was run. No native harness or receiver launch,
physical SendInput, ReceiveOnly execution, gameplay, ETW, or qualification gate
change occurred. WP6 remains BLOCKED and G3 remains OPEN.

The previously denied external disposable private test key remains recorded as
**uncleared**. This package did not access, print, upload, copy, reuse, clean up,
retry, or bypass policy for that key.
