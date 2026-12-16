# System Architecture

The Tauri/React desktop is the only supported user-facing product. Its
commands are handled by the native Rust composition root; the repository has
no separate scripting runtime in the packaged application.

## Repository layout

```text
apps/desktop/       React + Vite frontend and Tauri shell
apps/website/       independent static Astro site for GitHub Pages
crates/             Rust libraries: domain, dispatch, player, adapters, security
xtask/              Rust repository checks, audits and release tooling
build_support/      shared Rust build-time support
supply-chain/       Cargo Vet policy and review data
songs/              built-in sheet files packaged by the desktop app
builtin-songs/      immutable built-in catalog manifest and metadata
scripts/            repository and release qualification helpers
Cargo.toml          root Cargo workspace manifest
Cargo.lock          root workspace dependency lock
rust-toolchain.toml pinned Rust compiler and components
```

The root Cargo manifest defines the single Rust workspace, including the
libraries, repository tooling, and Tauri shell at `apps/desktop/src-tauri`.
Package names such as `sky_desktop_shell` and `sky_app_core` remain stable
responsibility names used by Cargo commands and CI. Desktop and website keep
their own `package.json` and `bun.lock` so each app has a frozen, independently
validated dependency graph. There is no root Bun workspace or duplicate root
JavaScript manifest.

The website builds static Pages output without invoking Cargo or Tauri. The
desktop Vite bundle is consumed by the Tauri shell, which packages the Rust
workspace output and the catalog resources. Local command roots and CI lane
ownership are recorded in [desktop tooling](desktop-tooling.md) and
[CI validation topology](ci-validation-topology.md).

## Layers

```text
React / TypeScript
        |
        v
sky_desktop_shell
        |
        +--> sky_app_core          pure application/domain policies
        +--> sky_native_adapters   filesystem and process adapters
        +--> sky_player            playback application/runtime service
        +--> Tauri updater plugin  signed update check/download/install
```

`sky_app_core` remains inward and must not depend on Tauri, Win32, the desktop
shell, `sky_player`, or concrete filesystem/network/process implementations.
Effects are composed by the shell and outer adapter crates. The only physical
keyboard input boundary is Windows `SendInput`; the application does not read
or modify another process, inject code, install keyboard/input hooks, or bypass
anti-cheat. The Win32 adapter has one narrowly scoped out-of-context foreground
WinEvent hint source; it never grants sender admission.

### Module ownership

Each state has one owner and each module has a focused invariant:

- `sky_app_core` owns pure application and domain policy (parsing, validation, sheet models). Catalog identity/path normalization and WRatio ranking live in `catalog/identity.rs` and `catalog/ranking.rs`; the legacy song parser, schedule, and risk analysis live in `song/legacy.rs`, `song/schedule.rs`, and `song/risk.rs` behind the existing facades.
- `sky_native_adapters` encapsulates concrete filesystem and process adapters. Settings and library persistence live in `settings_store.rs` and `library_store.rs`; the catalog source/composition modules live under `catalog/`; settings and catalog-cache writes share the platform-aware `atomic_file.rs` replacement implementation. Direct Win32 waiting, focus, priority, power and input effects remain in `sky_dispatch_win32`.
- **sky_player** owns the playback worker, target authority, admission/control, QPC timing, telemetry, and worker cleanup. **sky_desktop_shell** owns playback-service orchestration, ordered worker join and retirement, post-join recovery coordination, and UI publication.
- `sky_dispatch_core` owns pure onset-plan validation and completion-anchored pulse scheduling policy.
- `sky_dispatch_win32` owns Windows wait, focus, priority, and `SendInput` boundaries.
- `sky_desktop_shell` (`apps/desktop/src-tauri`) owns Tauri command decoding, delivery DTO translation, and the Rust-owned `UpdateService` policy boundary. It contains no song scheduling, risk analysis, persisted-settings migration, or realtime dispatch algorithms.

### Source organization conventions

Keep package roots and executable entry points focused on composition and
routing. Give each policy, state owner, and platform effect one implementation
owner; retain existing public paths with explicit re-exports instead of a
second implementation. Migrate callers with an extraction and remove the old
private implementation and unused wrappers.

Place tests beside their implementation or in a dedicated test owner guarded by
`cfg(test)`. Production source guards must inspect the physical production
owner separately from its test owner. Keep runnable commands such as the
release CLI self-test in production-compiled modules when the CLI exposes them;
keep their regression suites under `cfg(test)`. The 500-line module target and
800-line review threshold are guidance for cohesion, not enforced limits.

Workspace dependency inheritance must preserve each dependency's package,
source, version, optionality, default-feature setting, enabled features, kind,
and target condition. Verify effective locked metadata and relevant feature
projections after manifest changes. Keep the existing IPC binding generator and
check as the source for generated TypeScript contracts. Safety boundaries,
dependency direction, production features, and package/release checks remain
enforced contracts.

### Repository tooling owners

- `xtask/src/ci_classifier.rs` owns conservative changed-path lane selection;
  classifier fixtures live in `ci_classifier/tests.rs` under `cfg(test)`.
- `xtask/src/release_v4.rs` owns release transaction authority. Its
  `release_v4/selftest.rs` module is production-compiled so
  `cargo xtask release-v4 self-test` remains runnable; scenario regression
  tests live in `release_v4/tests.rs` under `cfg(test)`.
- `xtask/src/updater_fixture.rs` owns the isolated updater fixture build and
  source identity; `updater_fixture/http.rs` owns the loopback protocol and
  `updater_fixture/tests.rs` owns its regressions. The source guards inspect
  each production and test owner separately.

## Native desktop ownership

All 32 stable request/response commands have one native handler. The separate
`subscribe_ui_events` Tauri command establishes the UI event subscription; it
is not a request/response method in the IPC method table. The production
router has no auxiliary process or automatic fallback. `core.ready` remains a
compatibility wire event name and is produced by the native runtime where the
frontend contract requires it.

`NativeDesktopRuntime` in `apps/desktop/src-tauri/src/native_runtime.rs` remains
the state, coordination, and dispatch ownership root. Its `bootstrap.rs`,
`settings.rs`, and `update.rs` children physically own construction/bootstrap,
settings coordination, and update coordination against that same runtime
state. `NativeEventHub` is implemented in `native_runtime/events.rs`; its
subscription, queue, publisher, and fail-closed behavior are unchanged.

- `native_runtime/catalog.rs` owns catalog and library operations, including
  generation-fenced loading, reconciliation, cache handling, and composition.
  Its `catalog/library.rs`, `catalog/viewport.rs`, and `catalog/analysis.rs`
  children own playlist transactions, viewport/liked coordination, and sheet
  detail/analysis respectively.
- `native_runtime/playback/` owns playback planning and control through
  `NativePlaybackService`; the qualified worker and sender boundaries are
  unchanged.
- `native_runtime/network.rs` owns inspector session admission, bounded
  collection, the single attributed local gateway test, and retirement;
  `network/projection.rs` derives compact snapshot DTOs from canonical native
  observations and projects route freshness without exposing capture times or
  per-sample probe records. Windows source-bound route selection, the read-only
  default-route table, adapter and owner-table collection, and user-requested
  local gateway ICMP are implemented in `sky_native_adapters/src/network/windows/`,
  with no playback-engine coupling.
- `commands.rs` retains the actual Tauri command handlers and shared dispatch
  helpers. Capability DTOs live under `commands/` and are explicitly re-exported
  through their existing `commands::Type` paths. The production
  `generate_handler!` registry remains in `lib.rs`, and the runtime dispatch
  match remains in `native_runtime.rs`.
- `lib.rs` retains startup composition, the production handler registry, and
  shutdown ordering. Its IPC and updater smoke tests live in `lib_tests/`, while
  packaged selftest helpers live in `selftest.rs` with the existing public entry
  points re-exported at the crate root.

V4 update operations remain owned by the Rust `UpdateService`, which invokes
the official Tauri updater. Native runtime tests cover catalog and library
behavior, event delivery, and playback integration. The
`sky_player` engine tests cover startup and readiness, lease supervision,
preparation and dispatch, release and cleanup, native send paths, telemetry,
target and focus admission, pause and suspend, and timing.

Rust module declarations and Cargo test discovery determine which modules are
compiled and exercised; the directory layout, function size, and import style
are reviewed conventions. The architecture audit enforces dependency direction,
test-support feature gating, production emitter and schedule-clone boundaries,
and the documented production unsafe boundaries.

### Desktop frontend state and UI ownership

The desktop keeps one canonical Zustand store behind the typed bridge. Feature
state and controllers compose through that store; they do not maintain duplicate
Library or Playback state. Settings writes and update handoff requests cross the
existing bridge, while Rust `UpdateService` remains the authority for update
policy and native update state.

Native settings own `appearance_mode` and its legacy migration. System appearance
uses one platform source at a time (Tauri window events when packaged, browser
media query otherwise), is applied before normal startup reveal, and is not
stored in browser storage. A bounded 2.5-second fail-open may reveal the
OS-media startup screen while native bootstrap is delayed.

Library state preserves bounded paging, selection versus playing identity,
latest-intent playlist and Like mutations, and generation-aware cache
reconciliation. Playback state preserves session identity and retirement,
operation fencing, native status recovery, frozen-source traversal, and the
natural Auto Play handoff. Workbench layout and drag state remain transient;
only completed preference changes are persisted. Settings retain their modal
focus lifecycle, and diagnostics present native measurements without fabricating
unavailable or dry-run data.

Frontend unit and browser tests cover store behavior and visible workflows.
They establish browser-side behavior only; they do not replace packaged Tauri,
Windows focus, or physical-input qualification.

## Playback boundary

```text
song file -> pure Rust parser/planner -> native playback adapter
          -> sky_player -> dispatch_core/dispatch_win32 -> SendInput
```

Playback ownership and realtime behavior are specified in
[playback-engine.md](playback-engine.md); native and gameplay qualification is
specified in [playback-verification.md](playback-verification.md). This overview
records only the repository boundary: the Tauri shell owns
playback-service orchestration and ordered retirement; **sky_player** owns the
native worker, timing, and sender admission; **sky_dispatch_core** owns musical
scheduling policy; and **sky_dispatch_win32** owns Windows physical effects.
Dry-run playback does not reach the physical input backend.

## Timing settings and update boundaries

Users control timing margin manually; the persisted default remains 500 µs.
Production sender diagnostics expose only measurements owned by the active
playback session and its frozen policy. The separate calibration UI, worker,
cache reader, and recommendation path have been retired by product decision;
this does not claim native parity or a timing improvement. Installer upgrade
removes the obsolete executable from the install root and preserves app-data,
including old cache bytes. Production playback now uses a fixed 1000 µs
pre-spin threshold, materialized at startup without a wake-calibration probe.
The historical calibration evidence tools remain offline-only; see
[playback verification](playback-verification.md).

The Rust UpdateService coordinates update state and invokes the Tauri updater.
Release authority, signing, artifact integrity, and packaging requirements
remain owned by [release authority](v4-release-authority.md) and
[distribution](distribution-and-update.md). React does not receive updater
secrets or release policy. The packaged previous-v4 to candidate-v4 fixture
remains test-only.
## Unsafe boundary and test seams

Production unsafe Rust is limited to the reviewed platform boundaries below.
The newly audited desktop and native-adapter blocks carry local `// SAFETY:`
justifications; the existing Win32 adapter modules remain separately listed in
the architecture allowlist. Application orchestration, domain policies
(`sky_app_core`), Tauri command delivery, catalog indexing, timing settings,
and updater policy remain safe Rust.

| Module                                                                                                                                                                | Unsafe operation                                                        | Safety invariant                                                                                                                  |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| `crates/sky_dispatch_win32/src/{clock,cpu,event,focus,focus/foreground_watcher,focus/window_identity,input/packet,input/physical,input/raw,mmcss,power,timer,wait/hybrid}.rs` | Win32 handles, callbacks, timing, packet construction, and `SendInput`  | Platform calls stay in the Windows adapter; the foreground callback is out-of-context and hint-only; owned handles are closed by their owner. |
| `crates/sky_native_adapters/src/atomic_file.rs`                                                                                                                  | `MoveFileExW` atomic settings and catalog-cache replacement              | NUL-terminated source and destination buffers stay live through the synchronous replace call.                                     |
| `crates/sky_native_adapters/src/network/windows.rs`                                                                                                                 | Local IP Helper, owner-table, identity, and awake-time calls             | Aligned buffers are size-checked, process queries use limited identity rights, and endpoint rows are bounded.                     |
| `crates/sky_native_adapters/src/network/windows/routes.rs`                                                                                                          | Local route and default-gateway resolution                              | `GetBestRoute2` uses the observed TCP source and validated interface; bounded route-table rows are released by `FreeMibTable`.      |
| `crates/sky_native_adapters/src/network/windows/icmp.rs`                                                                                                            | User-requested ICMP echo calls                                          | Route/interface identity is revalidated, targets are unicast literals, handles are RAII-owned, and echo calls are bounded to 1 s. |
| `apps/desktop/src-tauri/src/{power_lifecycle,single_instance,windows_caption,windows_icon}.rs`                                                                             | Power registration, process/window APIs, and window callbacks/resources | Callback context lifetime, process access limits, UI-thread HWND lifetime, and owned handles are checked at these platform edges. |

The scanner reports unsafe code under `cfg(test)` separately from production
unsafe. `crates/sky_native_adapters/src/paths.rs` uses unsafe environment
mutation only in serialized resolver tests; no production path changes process
environment state.

Test seams are feature-gated or test-gated and never activated by environment variables alone in production. Production packages compose safe seams explicitly while runtime builds use disabled seams. The workspace builds no extension modules or alternate player bindings.

## Evidence and repository tooling

Production behavior is established by checked-out source, direct Rust and
TypeScript tests, and committed fixtures. Historical records and frozen data
preserve evidence for their recorded revisions; they do not set current
architecture by themselves. Rust and Bun are the canonical product and
development toolchains.

`cargo xtask` dispatches verification groups and hosts architecture, security,
desktop-boundary, documentation, supply-chain, packaging, and release/trust
checks. These checks enforce behavioral, architecture, and security contracts.

Use the Rust repository tool for current verification groups:

Use the pinned root command in [CI validation topology](ci-validation-topology.md#local-command-roots);
select focused groups during iteration rather than running all of them before
repeating the canonical aggregate.

The `xtask` architecture, security, branding, and runtime-boundary checks are canonical.
