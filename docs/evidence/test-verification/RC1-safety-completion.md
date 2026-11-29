# RC1 safety completion

[Binding safety completion dispatch](https://github.com/pumni/Sky-Auto-Player/issues/691#issuecomment-7251801254) · [Prior RC1 evidence](RC1-rust-configuration.md) · [PR #690](https://github.com/pumni/Sky-Auto-Player/pull/690)

Start was clean at `4c2abe7f1d3bde10049ee4fa18793f87555d9a21`, tree `3e493f161d99533c5f9d3970bb5d76a4b26727d6`. The verified implementation is `ba3ae8b5a98275575e720c0742cd86a5ebec5b9d`, tree `7458dc62527044aa32360d02cc8aff36c08994ad`. The final report commit is evidence only. The issue handoff records exact pushed identity and hosted status.

## Resolver fixtures

The four existing unit selectors and the existing integration selector still call the production `AppPaths::resolve`. The same test executable runs the exact selected case in an explicit child mode, with a fresh sandbox and a declared environment. The sandbox supplies absolute install and app-data roots and platform fallbacks. The per-case environment overrides relative app data, relative songs, nested app data or valid external app data. Repository-root and songs resolver inputs start absent unless the case sets them. On Windows the loader's SystemRoot is the sole additional inherited variable. No resolver credentials or parent fallback paths are forwarded.

The parent requires a successful child exit and exactly one case-specific marker printed after the assertions. An invalid child mode fails directly, with no recursive invocation. The watchdog kills and reaps its direct child if necessary. Fixture children perform only the resolver assertions and spawn no descendants. A file captures child output through the watchdog and is removed with the sandbox. Parents check the relevant environment before and after child execution. The Windows suites used two workers with separate case inputs and unique directories. There are no new selectors or ignored cases. Both old environment guards and the resolver lock were removed. A workspace source sweep found no remaining Rust calls to `std::env::set_var` or `std::env::remove_var` in the scanned Rust owners.

The exact positive preflight ran one case and passed. A disposable wrong-root expectation made the real child assertion fail, propagated its panic through the parent and exited 101. Its original bytes were restored with a fresh modification time. Final Windows tests rebuilt the restored source. Linux resolver execution was unavailable locally. The only WSL distribution was Docker Desktop with no Rust tools, and the Linux Docker engine endpoint was offline. No Linux runtime result is claimed.

## Safety lint

The workspace now denies `clippy::undocumented_unsafe_blocks`. The 79 reported locations from the original Windows diagnostic pass were addressed as follows. The unit owner also removed its four process-environment calls, which had previously been documented with the insufficient lock claim and were outside the 79.

| Owner and module | Reported sites | Disposition |
| --- | ---: | --- |
| Dispatch Win32 `cpu.rs` | 10 | Replaced eight unsafe initializers with equivalent default `FILETIME` values. Documented current process/thread pseudo-handles and writable output storage at the two calls. |
| Dispatch Win32 `focus.rs`, `window_identity.rs`, `foreground_watcher.rs` | 25 + 14 + 1 | Documented opaque identifiers, buffer capacity, output lifetime, process handle ownership, and synchronous enumeration context. Reviewed both Send and Sync against the constructors, shared owner usage, atomic test overrides, and final Drop. Kept the explicit implementations. |
| Dispatch Win32 `input/packet.rs`, `input/raw.rs` | 3 + 2 | Documented initialized packet storage, keyboard union member selection, and thread-local error access without changing send order. |
| Dispatch Win32 `event.rs`, `mmcss.rs`, `power.rs`, `timer.rs`, `wait/hybrid.rs` | 1 + 1 + 2 + 3 + 1 | Documented thread-local error, pseudo-handle and throttling buffer contracts. |
| Windows security `win32.rs` | 3 | Documented thread-local reads following credential API failures. |
| Desktop `power_lifecycle.rs` tests | 5 | Moved or clarified safety rationale at each macro argument. Registered callback contexts remain live in the process-lifetime OnceLock, including after unregister. |
| Player `rt_dispatch_no_alloc.rs` test | 4 | Documented each delegated System allocation operation's layout and allocation provenance requirements. |
| Native adapter `install_root_contract.rs` | 4 | Removed process-environment mutation and restoration in favor of the same child-scoped fixture. |

Prod FFI call sequences and ownership are unchanged. The lint checks the presence of local justification and does not certify overall soundness. No blanket allows or new exceptions were added. The clone policy remains at the pinned default and the three error-handling probes remain advisory.

## Local verification

Commands used `node scripts/toolchain-pin.mjs exec --` with the pinned Rust 1.99.1 toolchain. First-run transcripts, exits and argument records are retained under ignored `target/rc1-safety/`. The prior seven-lint inventory was reused.

| Command or scope | Exit | Wall (s) |
| --- | ---: | ---: |
| `cargo test --locked -p sky_native_adapters --lib paths::tests::resolve_accepts_valid_external_absolute_app_data_override -- --exact` preflight | 0 | 16.643 |
| Same exact command with deliberately incorrect expected config root | 101 | 15.755 |
| `cargo fmt --all -- --check` | 0 | 4.227 |
| `cargo test --locked -p sky_native_adapters --lib -- --test-threads=2` | 0 | 12.475 |
| `cargo test --locked -p sky_native_adapters --test install_root_contract -- --test-threads=2` | 0 | 5.643 |
| `cargo clippy --manifest-path Cargo.toml --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 41.898 |
| Six independent production library Clippy invocations in order: app core, dispatch core, dispatch Win32, adapters, player, Windows security | 0 each | 4.565 / 1.209 / 3.261 / 3.802 / 4.038 / 1.000 |
| No-default standalone xtask Clippy | 0 | 19.371 |
| No-default desktop-runtime Clippy | 0 | 25.509 |
| No-default desktop-runtime + packaged-assets dist Clippy | 0 | 22.432 |
| `cargo xtask check static --json-summary` | 0 | 63.008 |

Each production library used `cargo clippy --manifest-path Cargo.toml -p <package> --lib --no-default-features --profile dist --locked -- -D warnings`. The standalone xtask used its binary target and the default profile. Desktop used the existing no-frontend-assets TAURI_CONFIG and both library and binary targets. The Windows adapter suites passed 31 unit and four integration tests. The static summary recorded clean start/end and all 21 leaves passed. Strict Clippy emitted no residual undocumented-unsafe diagnostics on the verified Windows configurations.

Git comparisons preserved the compiler pin, production profiles, workflow files, `.gitattributes`, and all 93 generated binding paths/blob IDs. `Cargo.lock` remains byte-identical with SHA-256 `a30234510d815f56e1ca49c9168e14e3189166b9c401216c10e288a1f145e3ca`. No resolver fixture sandbox was left in the temp directory. No full local canonical verification, binding re-export or unrelated suite was run. Exact-head hosted qualification remains mandatory.
