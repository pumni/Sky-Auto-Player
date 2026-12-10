# Rust toolchain policy

`rust-toolchain.toml` is the single production Rust toolchain source. Historical
migration notes and release acceptance records preserve the versions they used; they do
not define the current build contract.

## Current contract

- Production compiler: the exact stable patch in `rust-toolchain.toml`.
- Workspace MSRV: Rust `1.99`, declared independently by `Cargo.toml`.
- `sky_windows_security` has a package MSRV of Rust `1.100` because its Windows process
  ownership path uses the stable `ChildExt::main_thread_handle` API, available since 1.100.0.
  This package-local API floor does not change the workspace MSRV or toolchain pin.
- Edition: Rust `2024`.
- Target: `x86_64-pc-windows-msvc`.
- Dependency resolution: `Cargo.lock` is committed and native product builds use
  Cargo's locked mode.
- Root-level Cargo commands run directly, for example `cargo xtask check all`.
  Rustup resolves the compiler from `rust-toolchain.toml`; there is no wrapper
  process. `node scripts/rust-pin.mjs read` prints the canonical compiler pin
  and `node scripts/rust-pin.mjs verify` fails closed unless the active Rustup
  toolchain, `rustc`, and Cargo all report that exact version and no inherited
  `RUSTUP_TOOLCHAIN`, `RUSTC`, or `CARGO_BUILD_RUSTC` selection conflicts.
  Rustup and Cargo propagate the resolved toolchain as a fully qualified name
  such as `1.99.1-x86_64-pc-windows-msvc`, so the verifier accepts the pinned
  version with a host suffix and rejects any other version or floating channel.
- `cargo xtask check all`, `rust`, `desktop`, and `desktop-native` run that same
  verification once as a preflight, before any leaf executes. A conflicting
  selection fails the invocation with `rust_toolchain: failed` and
  `reason: rust-toolchain-verification-failed` in the JSON summary, and every
  requested group is reported `not-run`. `cargo xtask check static` is a
  source-only contract and skips the compiler probe: an already-built `xtask`
  binary can run that group without a compiler. The `cargo xtask` alias itself
  still builds with the pinned toolchain. The preflight needs Node; direct
  `cargo fmt`, `cargo test`, and `cargo build` invocations do not.
- Root override detection parses `.cargo/config.toml` or `.cargo/config` as TOML
  rather than scanning lines, so quoted keys, inline tables, and dotted keys
  cannot hide a `build.rustc` or an `env` key such as `RUSTUP_TOOLCHAIN`,
  `RUSTC`, or `CARGO_BUILD_RUSTC`. Groups that compile Rust run this same guard
  at their runtime entry, before the Node resolver, so the root config cannot
  select another compiler while the PATH version probes succeed. The scope is
  the trusted local checkout only: Cargo also merges user-level configuration,
  parent-directory configuration, and `--config` command-line overrides, which
  this guard neither inspects nor proves absent. The runtime preflight above is
  the check that reports the compiler actually selected.
- Native packaged-app provenance checks continue to compare embedded compiler metadata
  with the actual compiler used by the source-bound build; `build.rs` reads the
  compiler Cargo supplied through `RUSTC`. If Cargo supplies no `RUSTC`, the build
  script emits `unknown` instead of reporting whatever `rustc` happens to be on
  `PATH`, so release provenance cannot authenticate a guessed compiler.

Rustup searches for a toolchain file from the process's current directory upward through
its parents. The root pin therefore applies to commands started at the repository root,
`apps/desktop/`, and `apps/website/`. The `setup-rust-pinned` composite action installs
exactly the version read by `scripts/rust-pin.mjs` and exports that value to later steps so
jobs that run from nested directories keep the same compiler.

## Rust lint policy

The root `rustfmt.toml` fixes the 2024 language and style editions, LF
output, 100 columns, and four-space indentation on the stable pin. All eight
members inherit the workspace lint policy. Rust denies unsafe operations
outside explicit blocks in unsafe functions and unused must-use results.
Clippy denies holding locks across await, shipping `dbg!` calls, and unsafe
blocks or implementations without a local safety rationale. Record the actual
preconditions for pointers, handles, callbacks, or shared state at their use.
Keep existing crate-specific unsafe restrictions and scope any justified lint
exception to the affected invariant. The workspace uses default Clippy checks
and the explicit deny policy in `Cargo.toml`.

The required Rust validation has two complementary lanes. The existing
workspace Clippy pass uses all targets and all features with `-D warnings`.
It protects test and qualification code but does not establish production
lint cleanliness: enabling `test-support` can hide unused production items.

The production lint pass in `cargo xtask check rust` checks each first-party
library independently with no default features, library targets only, the
`dist` profile, locked dependencies and `-D warnings`. It also checks the
standalone xtask binary. `cargo xtask check desktop-native` checks the desktop
library and binary independently of test features in both desktop-runtime
and packaged production configurations, with `-D warnings`. The packaged
lint uses the `dist` profile with the existing no-frontend-assets check
configuration; the actual packaged artifact is still built and verified by
the existing package lane. Neither lint lane replaces the other.

Fix unused production items at their ownership boundary: delete genuinely
unused code or restrict test-only items and their imports to the features
that consume them. Do not add blanket `allow(dead_code)`, `allow(unused)`,
or warning-level compiler flags simply to pass a gate. Existing justified
lint exceptions must be reviewed in context; a green gate is not evidence
that every suppression is justified. Architecture audit advisories are a
separate policy and are not compiler warnings.

The resolver tests read pins from temporary fixture checkouts and pass explicit
environments when checking conflict rejection. They do not mutate the test
harness environment or forward commands.

## Dependency governance

- RustSec advisory policy lives in `.cargo/audit.toml`. Audit the whole locked
  graph, including non-Windows build tooling. No advisory IDs are ignored;
  informational warnings remain visible under the existing severity policy.
- Install the pinned Cargo Audit 0.22.2 and Cargo Vet 0.10.2 with locked installs
  for local `cargo xtask check all`; local Rust dependency validation runs both.
  Hosted CI runs those tools in the Rust workspace security job. The pinned OSV
  Scanner action runs separately against the desktop and website lockfiles in
  their owning security jobs.
- Retain Cargo Vet and existing exemptions until a replacement policy and its
  evidence are reviewed. Do not add exemptions merely to make CI green.
- Review advisory reachability for Windows product and Linux tooling separately.
  Dependency updates, stricter advisory severity, and changes to release trust
  require their own verification; this configuration change authorizes none.

## Upgrade policy

1. Start from the current `origin/main` and record the exact base commit.
2. Change the compiler only in `rust-toolchain.toml`; do not run `cargo update`.
3. Run the complete pinned `cargo xtask check all` gate, including production
   lint, all-target/all-feature Clippy with `-D warnings`, and locked tests.
4. Review Windows-specific runtime changes, especially TLS destructor behavior for the
   `sky_dispatch_win32` thread-local waitable timer.
5. Raise the workspace MSRV only after the compatibility pass succeeds. Do not add a new
   stable API merely to demonstrate compiler adoption.
6. Build and verify the exact native desktop artifact, including Rust version, target,
   and source commit provenance.

Compiler migration and dependency upgrades are separate changes. A dependency or lockfile
change requires its own review and evidence.

## Branch and release policy

`main` tracks the explicitly pinned current stable compiler and its deliberate MSRV.
Release branches may freeze their compiler and MSRV; they must not be rewritten as part of
a `main` migration unless a backport is explicitly requested. A reproducible regression
preserves its evidence and rolls back the compiler/MSRV change without lowering timing or
security gates.

## Qualification policy

Green CI establishes compiler/build/test compatibility only. The final native production
binary still requires the existing Rust, repository-tooling, static, security, package, and
updater gates, followed by the physical 10,000-boundary qualification and 100,000-boundary
rare-tail soak. Those runs require the isolated project-owned target window and must
preserve their raw JSON evidence. No compiler migration may claim final real-time
acceptance without those reports.
