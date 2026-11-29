# TR4 implementation and verification

[Binding TR4 dispatch](https://github.com/pumni/Sky-Auto-Player/issues/691#issuecomment-7250751357)

- Authorized start `131d79169f8b814b29980823bc05555eb7747f15`, tree `c419b3c1f95f52a3f1d65fd321d7169ca380af04`.
- Verified implementation `e454695fdea96154c535b69608769c79ccb58cea`, tree `8ef03779926946fe81bade1eba95368aa9f33811`. This report is an evidence-only follow-up.
- Branch `refactor/source-architecture`, draft PR [#690](https://github.com/pumni/Sky-Auto-Player/pull/690).
- Local timestamps on 2026-11-29 (UTC+07). Diagnosis started 11:39:20 and completed 11:40:51. Implementation work overlapped the warm measurements and ended with the source commits before the 11:45:25 verification batch. Individual command timestamps and transcripts are in ignored `target/tr4/`.

## F16 · Local Rust execution cost remains open

One initial file-redirected invocation and two warm direct invocations on the same host and target used the runner's exact no-default behavioral Cargo argv. Each ran 260 passing tests with four intentionally ignored and 89 export selectors filtered.

```text
CARGO_TARGET_DIR=target/check-all-rust-tests
node scripts/toolchain-pin.mjs exec -- cargo test --manifest-path Cargo.toml -p sky_desktop_shell --lib --no-default-features --features tauri-test --locked -- --test-threads=2 --skip export_bindings_
```

| Sink and cache | Cargo Finished | Harness | End to end | Exit |
| --- | ---: | ---: | ---: | ---: |
| File, first invocation with incremental compilation/linking | 33.65 s | 13.47 s | 47.375 s | 0 |
| File, warm | 0.72 s | 12.32 s | 13.284 s | 0 |
| CLI console, warm | 0.70 s | 11.75 s | 12.666 s | 0 |

Cargo emitted compile lines on the first invocation and a process snapshot observed `cargo`, `rustc` and `link`. The warm pair shows no CLI console penalty at this workload and cache state. Direct invocation lacks xtask's owned-process forwarding path. No separate post-root or child-tree wait was measured, and the historical 1,776.517 s leaf remains unattributed. The runner, target layout and watchdog are unchanged. The required binding check later reproduced a post-root delay under xtask with output already redirected to a file. Cargo reported 19.74 s of build time and the first export harness passed all 89 tests in 0.33 s. Output stopped at 11:46:36. The process snapshot no longer showed a Cargo child of xtask but still showed MSVC `vctip.exe` PID 6244, launched at link completion. The command remained stalled until the 180 s local cutoff. Stopping only the invocation's xtask PID caused that `vctip.exe` process to disappear within the next snapshot. That behavior is consistent with kill-on-close of an owned descendant and points to tree completion on this attempt. It does not establish how much of TR3's different command was spent in the same state. The next useful measurement is an exact Windows owned-job membership and root/tree timing observation on a planned verification run.

## Desktop dispatch and retained guards

The retired desktop source guard grouped match arms by function spelling, indentation and position, then searched for command substrings. The executable replacement drives the actual check dispatcher and records program, argv, working directory and environment at the Bun command boundary and the native call boundary. It checks native-only, full desktop, all group order, explicit browser skip and failure with downstream leaves marked not-run. The mandatory hosted static lane already runs the xtask test suite.

The deliberate native-only substitution of `bun run test:e2e` for native checks exited 101 and reported the unexpected Bun invocation. The restored production dispatcher was renamed and its desktop match arms reordered, with the final suite passing. The seam observes routing and coverage bookkeeping. Child behavior continues to be exercised by the existing native and desktop lanes.

The Windows process-tree guard remains. The existing runtime fixtures cover Windows and Unix ownership and teardown but do not directly invoke the non-Windows `sky_windows_security::ProcessTree::terminate` fail-closed API. A Linux test at that API would provide a direct replacement oracle. The three workflow helpers for job blocks, named steps and dispatch-only triggers remain. Their indentation assumptions are a maintenance limitation. Hosted actionlint checks syntax, and the existing runtime fixtures cover selected release boundaries. Neither supplies equivalent evidence for all trigger, permission, dependency and release ownership assertions. A future migration can replace individual assertions when a structured representation and paired negative fixtures cover them. All ten lanes and release/security guards remain.

## Binding inventory

Fresh successful ts-rs exports and generated IPC command metadata now match the Git-indexed bridge path set and the normalized working-tree output. All three support paths are required independently. Generator headers identify DTOs and command metadata. Unknown files and reparse points fail validation. Generation validates destination ownership and staged command bytes before writing, preserves support bytes and allows DTO additions and removals. Per-file rollback protects a replacement in progress. Earlier writes or removals can remain applied after a filesystem failure, so generation remains single-writer.

Disposable fixtures exercise addition and removal as separate inventory changes, validation before writes, missing support, empty output, missing/extra/stale DTOs, wrong or missing command metadata, and untracked output. Existing export cleanup and reparse rejection fixtures remain. Git tree listings at the authorized start and implementation SHA matched all 93 bridge paths and blob IDs.

## F17 · Modifier timeout boundary remains open

The exact failing selector passed once at two workers. The representative all-features engine library suite passed 371 tests at two workers. The test-only checkpoint samples QPC at the top of the dispatch loop, before command processing. The later `ModifierHeld` path samples QPC again and can decide the timeout in that same iteration. A deadline crossing between samples can bypass the checkpoint. The later path checks terminal controls before permitting the modifier wait. Neither run reproduced the historical failure, so the observed checkpoint gap is a possible explanation and production Quit semantics at the historical failure remain unproven. No engine source, test wait, tolerance or concurrency setting changed.

## Focused verification

Commands below use `node scripts/toolchain-pin.mjs exec --` before `cargo`. The engine commands used `CARGO_TARGET_DIR=target/check-all-rust-tests`. No physical input was used.

| Command | Exit | Wall | Result |
| --- | ---: | ---: | --- |
| `cargo fmt --all -- --check` | 0 | 3.000 s | Passed |
| `cargo test --locked --manifest-path xtask/Cargo.toml checks::` | 0 | 14.191 s | 105 focused checks on the pre-variation source |
| `cargo test --locked --manifest-path xtask/Cargo.toml checks::tests::desktop_dispatch_owns_commands_and_reports_coverage -- --exact` | 101 | 5.733 s | Expected negative on deliberately mutated dispatch |
| `cargo clippy --locked --manifest-path xtask/Cargo.toml --all-targets -- -D warnings` | 0 | 11.418 s | Passed |
| `cargo test --locked --manifest-path xtask/Cargo.toml` | 0 | 26.411 s | 371 unit and 2 integration passed, 4 unit tests ignored |
| `cargo xtask check static --json-summary` | 0 | 20.381 s | 21 leaves passed |
| `cargo test --manifest-path Cargo.toml -p sky_player --lib --all-features --locked engine::tests::modifier_replan::quit_concurrent_with_modifier_timeout_honors_quit -- --exact --test-threads=2` | 0 | 5.345 s | Exact selector passed |
| `cargo test --manifest-path Cargo.toml -p sky_player --lib --all-features --locked -- --test-threads=2` | 0 | 17.850 s | 371 passed |
| `cargo xtask bindings check` | -1 | 180.352 s | Locally cancelled during the first owned export, 89 harness tests passed |

The binding command did not reach the normal drift comparison. Default plus `tauri-test` and all-features exports did not run. A separate read-only comparison of the archived no-default files confirmed all 89 DTO paths and normalized text. The cancelled stage had no generated command metadata to compare. The disposable tests cover command drift and replacement validation. Local actionlint was unavailable. The hosted pinned actionlint lane remains mandatory. No local canonical or full desktop, website or release suite was run. Local canonical coverage was not assessed.

Verification ended with bounded cancellation at 11:49:15, followed by cleanup and the supplemental DTO comparison. The negative mutation was restored, and the cancelled staging directory was moved from the export parent to ignored `target/tr4/cancelled-no-default-export`. No live export run or owned process from this invocation remains. Logs and temporary scripts stay ignored. No workflow, dependency, toolchain, feature, production engine, process ownership or release behavior changed.

TR4 is blocked at end-to-end binding qualification on this host. The branch is handed back for Leader review with the exact-head hosted gates still required. Hosted completion was not awaited.
