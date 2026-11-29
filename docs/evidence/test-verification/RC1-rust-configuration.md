# RC1 Rust configuration and lint hardening

[Binding dispatch](https://github.com/pumni/Sky-Auto-Player/issues/691#issuecomment-7251618158) · [Draft PR #690](https://github.com/pumni/Sky-Auto-Player/pull/690)

**RC1 BLOCKED on two proposed lint adoptions.** The independently verified configuration corrections are ready for review. Start was clean at `9443ceb943941d09d9a72bff071230f55a1f02cd`, tree `d0257247dc36c35d21182a59b7ca70f89691ef31`. The tested configuration commit is `3a2f39188d4b0c270a26f74b197748a9b887181f`, tree `b28f0b59a812899e76c14f79c332379df498b434`. The final pushed commit adds this report. The issue handoff records its exact identity and hosted status.

## Effective policy and configuration

- Added workspace `unused_must_use = "deny"` and `dbg_macro = "deny"`. All eight members still inherit the workspace policy. The existing `unsafe_op_in_unsafe_fn`, `await_holding_lock`, independent crate unsafe restrictions, default Clippy and `-D warnings` remain. No new suppression or exception was added.
- Stable rustfmt explicitly uses 100 columns, four spaces, and field-init shorthand. Its preview produced no source changes. Edition/style 2024 and LF remain. Rust Analyzer keeps all features and uses the documented inherited check features and all-target defaults. No tracked Python, Python stub or batch file matched the editor stanzas removed. [Rust Analyzer configuration](https://rust-analyzer.github.io/book/configuration.html#rust-analyzercheckalltargets)
- Removed redundant default library declarations, the desktop's explicit default build-script declaration and empty Tauri dependency feature lists. Centralized first-party `windows-sys = "=0.61.2"` and `url = "2.5.9"`. All member-local Windows features, exact Tauri pins, resolver, targets, MSRV and production profiles remain.
- Retired the two dormant Clippy assertion allowances and the feasibility-only cargo-deny configuration. Repository reference review found documentation and classifier inventory only, with no live cargo-deny command or gate. Current docs and classifier expectations now cover the formatter and generic unknown root configuration. Unknown configuration still selects all validation lanes. Cargo Audit, Cargo Vet, OSV, source/security checks and hosted workflow requirements remain.

## Diagnostic inventory and Leader decisions needed

The Windows pass used the existing locked all-target/all-feature workspace Clippy argv with JSON diagnostics. The initial `-W` form still promoted selected diagnostics under `-D warnings` and stopped early. The one corrected collection used `--force-warn` for the seven named probes only, preserving `-D warnings` for all other diagnostics. An invocation-local empty `CLIPPY_CONF_DIR` prevented the two dormant test allowances from hiding probe diagnostics. The corrected pass completed. Counts are unique source locations after deduplicating repeated builds of the same target and are specific to this pin, feature set, and host. They do not cover all Linux-only cfg branches or inventory every use of the constructs.

| Lint | Unique sites | Scope and disposition |
| --- | ---: | --- |
| `unused_must_use`, `dbg_macro` | 0 each | Adopted and verified with strict Clippy. |
| `undocumented_unsafe_blocks` | 79 | 63 in dispatch Win32, 3 in Windows security, 4 in the adapter integration test, 4 in the player allocator test and 5 in desktop power tests. Includes Win32 FFI and the `WindowIdentityAuthority` `Send` implementation, plus some existing rationales outside macro arguments that Clippy does not associate with the unsafe expression. Blocked. |
| `redundant_clone` | 107 | Desktop 59, xtask 37, player 5, adapters 3, app core 1, dispatch core 1 and dispatch Win32 1. Includes fixtures and production ownership paths. Blocked pending bounded ownership review. |
| `expect_used` | 165 | All eight members. Includes fixtures, build-script diagnostics and production invariants. Probe only. |
| `unwrap_used` | 20 | Dispatch core 1, app core 4 and xtask 15. Includes a benchmark, fixtures and validation/tooling paths. Probe only. |
| `let_underscore_must_use` | 395 | Desktop 144, xtask 126, player 86, adapters 27, dispatch Win32 8 and Windows security 4. Both intentional best-effort paths and paths worth separate error-handling review. Probe only. |

**Unsafe soundness blocker.** `crates/sky_native_adapters/tests/install_root_contract.rs:172,182,193,196` mutates/restores the process environment inside the regular integration-test harness. The test is not Windows-gated and provides no proof that Unix threads or foreign code do not concurrently read the environment. Related patterns are visible in `crates/sky_native_adapters/src/paths.rs`. Windows permits this operation, which is insufficient to justify the portable fixture. A separately reviewed child-scoped environment fixture can preserve the resolver assertions without adding a fabricated safety comment. No unsafe code or fixture coverage was rewritten in RC1. [Rust standard library safety contract](https://doc.rust-lang.org/std/env/fn.set_var.html#safety)

**Ownership review blocker.** The clone inventory reaches the observer queue (`crates/sky_player/src/engine/worker/dispatch/observer.rs:208`), desktop retirement and terminal publication (`apps/desktop/src-tauri/src/native_runtime/playback/session.rs:1310,1372`), update error publication and release tooling. The lint reports an otherwise-unused original, which does not establish equivalent owner/drop behavior on these paths. This breadth needs owner-by-owner review of moves and drops before adopting the gate. No clone was removed mechanically or suppressed.

For a future error-handling review, `xtask/src/ci_candidate.rs:234` uses a path-component unwrap during candidate staging. Check whether the existing filename validation can provide that component directly. `crates/sky_native_adapters/src/atomic_file.rs:11` intentionally keeps the primary replace error while attempting temp cleanup. Any separate cleanup reporting should preserve that error. `apps/desktop/src-tauri/build.rs:58` deliberately fails the build if Tauri permission configuration fails. The checked generation counter in `crates/sky_dispatch_core/src/accounting.rs:29` is an explicit internal invariant. RC1 leaves these panic and error paths intact.

## Verification and preserved artifacts

Pinned tools were rustc/Cargo 1.99.1, Clippy 0.1.99 and rustfmt 1.10.0-stable. Workspace MSRV is 1.99. Logs, diagnostic JSON, per-location extracts, exact argument records and timings remain under ignored `target/rc1/`.

Locked `cargo metadata --format-version 1 --all-features --filter-platform <triple>` matched before and after for Windows MSVC (343 packages) and Linux GNU (393 packages), both with eight workspace members. The comparison normalized only the named first-party dependency requirement strings and compared the complete remaining metadata, including targets, declared features and resolved edges/features. `Cargo.lock` SHA-256 remains `a30234510d815f56e1ca49c9168e14e3189166b9c401216c10e288a1f145e3ca`. All 93 generated binding paths and blob IDs matched. The compiler pin, production profile definitions, `.gitattributes`, workflow files and production Rust source were unchanged.

Commands below used `node scripts/toolchain-pin.mjs exec --`. Each production library used `cargo clippy --manifest-path Cargo.toml -p <package> --lib --no-default-features --profile dist --locked -- -D warnings`. Desktop used the existing `TAURI_CONFIG={"build":{"frontendDist":null}}` and the library plus `sky_desktop_shell` binary. The packaged command used `dist`.

| Command or scope | Exit | Wall (s) |
| --- | ---: | ---: |
| Initial workspace diagnostic `-W` preflight, stopped on promoted candidate diagnostics | 101 | 7.671 |
| Complete workspace diagnostic, named probes forced to warnings | 0 | 35.502 |
| Locked metadata before Windows / Linux | 0 / 0 | 1.419 / 0.965 |
| Locked metadata after Windows / Linux | 0 / 0 | 0.914 / 0.923 |
| Rustfmt shorthand preview / `cargo fmt --all -- --check` | 0 / 0 | 2.978 / 2.800 |
| Exact `ci_classifier::tests::rust_configuration_and_dependency_policies_select_required_lanes` | 0 | 39.258 |
| `cargo clippy --manifest-path Cargo.toml --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 31.535 |
| Independent dist Clippy for `sky_app_core`, `sky_dispatch_core`, `sky_dispatch_win32`, `sky_native_adapters`, `sky_player`, `sky_windows_security` | 0 each | 3.936 / 0.964 / 2.504 / 3.422 / 3.504 / 0.795 |
| Standalone `sky_xtask` binary, no-default locked Clippy | 0 | 13.441 |
| Desktop `desktop-runtime`, no-default locked Clippy | 0 | 19.462 |
| Desktop `desktop-runtime,packaged-assets`, no-default locked dist Clippy | 0 | 28.809 |
| `cargo xtask check static --json-summary` | 0 | 23.213 |

The static summary recorded clean start and end and all 21 leaves passed. The focused test covered the only changed Rust test owner. Production Rust sources and unsafe paths were unchanged, so their suites were not repeated. Full local canonical verification, binding exports and unrelated native, desktop, website and release suites were outside this checkpoint. Exact-head hosted qualification remains mandatory.

The separate [F18 local evidence triage](https://github.com/pumni/Sky-Auto-Player/issues/691#issuecomment-7251731961) used the retained logs and traces without a browser rerun or product change.
