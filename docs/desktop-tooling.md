# Desktop JavaScript tooling

The repository-root `.bun-version` is the canonical Bun pin (`1.4.5`). The
`apps/website/package.json` `packageManager` value is a checked mirror used by site
tooling. Desktop and site retain separate manifests and lockfiles:
`apps/desktop/package.json` with `apps/desktop/bun.lock`, and `apps/website/package.json` with
`apps/website/bun.lock`. There is no root Bun workspace manifest or root lockfile.

Run Bun commands from the owning app directory and keep installs frozen:

```powershell
# From the repository root
bun scripts/verify-bun-pin.mjs

# From apps/desktop/
bun install --frozen-lockfile
bun run check
bun run dev
# Run the desktop shell on Windows
bun run tauri:dev
```

The Vite development server is the frontend-only entry point. `tauri:dev`
starts the native shell and uses the configured Vite server. The Tauri package
build starts from this same app directory; its `beforeBuildCommand` runs only
`bun run build`. Git checks out formatter-managed text under both app roots as
LF, matching Biome (desktop), Prettier (website), and `.editorconfig`; run formatting commands from
the owning app directory. The retired dedicated calibration executable is not
built or bundled.

`cargo xtask check all` covers local static, Rust, and desktop groups. It does
not execute all hosted platform, security, package, signing, or release lanes;
verify the required hosted checks at the exact PR HEAD before merge readiness.

The desktop's emitted JavaScript size is advisory under D13: there is no hard raw/gzip ceiling or
percentage growth gate. Keep the approved CSS-first UI treatment and selectively use Motion only
within the authorized scope; do not split chunks or reduce visual fidelity to chase an arbitrary
bundle target. The valid WP2 browser profiles remain revision-bound evidence at the reviewed WP2
source and are linked from [HISTORY.md](HISTORY.md); re-use them for this polish checkpoint rather
than repeating unchanged performance runs. Browser profiles do not establish native timing.

## Receipt-bound native catalog profiling

Native library measurements must use a fresh artifact tied to the clean committed checkout.
Close any running Sky Auto Player instance normally; the profiler refuses to run alongside
an existing shell and never terminates an unrelated process. Use the repository-pinned Bun
and Rust toolchains. The receipt builder installs frozen dependencies, recreates the ignored
frontend distribution, verifies its digest across the Cargo build, reads the actual Cargo
artifact, and checks embedded commit/compiler metadata with `--selftest-build-info`.
The asset digest is not a substitute for the release source-fingerprint contract.
The receipt and benchmark output paths must be new, ignored files.

From the repository root in PowerShell (with the pinned Bun on PATH):

```powershell
bun scripts/verify-bun-pin.mjs
$evidence = Join-Path (Get-Location) "apps/desktop/test-results/native-profile"
$receipt = Join-Path $evidence "build-receipt.json"
$report = Join-Path $evidence "library.json"
node apps/desktop/scripts/build-profile-receipt.mjs "--output=$receipt" --profile=debug
if ($LASTEXITCODE -ne 0) { throw "Receipt build failed" }
$artifact = Get-Content -Raw $receipt | ConvertFrom-Json
node apps/desktop/scripts/profile-builtin-library.mjs "--exe=$($artifact.executable)" "--build-receipt=$receipt" "--output=$report"
if ($LASTEXITCODE -ne 0) { throw "Library profile failed" }
```

Use a different evidence directory for every revision or repeated run. The profiler rejects
missing receipts, changed source identities and executable digest mismatches. Record raw evidence
and host/build details with the reviewed source; do not compare different profiles or fixtures
as equivalent. For startup use the existing packaged startup benchmark with an explicitly
identified packaged executable and installation resource root, not an assumed debug binary.
No physical playback, gameplay input or Windows `SendInput` is part of this profiling path.
Browser captures and hosted build success alone do not establish local native latency or DPI
qualification.

## Website setup and checks

The static site has its own frozen install and runs without the Rust workspace:

```powershell
# From apps/website/
bun install --frozen-lockfile
bun run test:unit
bun run check
bun run lint
bun run format:check
bun run build
bun run verify:dist
bun run verify:seo
# Install the pinned Playwright browser once, then run functional browser tests
bunx playwright install chromium
bun run test:e2e
```

## Isolated desktop and website browser checks

`bun run test:e2e` and `bun run test:e2e:bundle` in `apps/desktop/` start their own loopback Vite
server and pass its actual bound URL to Playwright.
Similarly, `bun run test:e2e` in `apps/website/` starts an owned Astro preview
server on an OS-allocated IPv4 loopback port (`127.0.0.1:0`).
Local website test runs rebuild the static distribution fresh by default to prevent silent stale validation; CI and explicit invocations reuse prebuilt distributions via `--reuse-existing-build`.
Separate worktrees use independent ephemeral ports without polling, attaching to unrelated servers, or using broad process kills.

### Worktree isolation boundaries and limitations
- **Ephemeral network listeners:** Test servers bind OS-allocated IPv4 loopback ports (`127.0.0.1:0`), avoiding cross-worktree port collisions.
- **Concurrent writes:** `cargo xtask bindings check` and canonical check routes use invocation-owned binding export directories under ignored `target/xtask-binding-exports` and remove them on success or failure. `cargo xtask bindings generate` stages output there, then updates only the generated DTO files and `command_names.ts`; the three frontend support files remain outside generator ownership. Checking compares fresh generated paths and normalized bytes with the working tree and requires the full working-tree path set to equal the Git index path set. All three maintained support paths must exist. The check uses their paths for inventory and leaves their contents under frontend ownership. DTO ownership comes from the ts-rs generated header and command metadata has its own generator header. Stage legitimate additions and deletions before running the check. Generation validates staging and destination ownership before writing, then replaces individual files with per-file rollback. A filesystem failure can leave earlier replacements or removals applied. Run generation with one writer per checkout. Direct Cargo tests default to ignored `target/ts-rs-test-exports`, so they do not write into the tracked bridge. Concurrent direct Cargo test invocations in one checkout still share that default export directory and are unsupported; use separate worktrees or run them one at a time. Concurrent execution in one checkout also remains unsupported for fixed native resource and distribution outputs.
- **Environment inheritance:** Inherited environment variables (such as `CARGO_TARGET_DIR`, `TS_RS_EXPORT_DIR`, or `TAURI_CONFIG`) must remain checkout-relative; global overrides break worktree isolation.
- **Native OS singletons:** Native Windows user application state (e.g. `%APPDATA%/com.pumni.sky-auto-player`) and physical Win32 input sinks (`SendInput`) are global to the user desktop session and are not worktree-isolated.
- **Process containment:** `cargo xtask check` verification commands use an owned Windows Job Object or Unix process group with a 30-minute per-command timeout. Their stdout and stderr stream live; stderr records program, arguments, working directory, result, and duration without environment values. Other scripts and directly launched tools do not inherit this runner's process ownership.
- **Process lifecycle boundaries:** The owned verification runner terminates and waits for its process tree/group after timeout or when descendants remain after the root exits. Test commands outside that runner are still expected to exit cooperatively and avoid detached background daemons. Host sandboxing, credential separation, and adversarial multi-tenant isolation require external platform boundaries.
- **Qualification boundary:** Browser checks qualify web/mock UI integration only; they do not qualify native Windows timing, MMCSS scheduling, or focus tracking.

## Repository checks

Run the canonical pre-review gate from the repository root on Windows:

```powershell
cargo xtask check all
```

It runs Rust static contracts, workspace checks and tests, then the desktop
frozen install, Vite checks, browser E2E, native feature checks and generated
TypeScript binding comparison. The website's Astro and Playwright commands
remain independently runnable from `apps/website/` and are also enforced by
the site CI lane. `cargo xtask bindings check` checks generated Tauri DTO and
command-name output from the repository root in all three shell test feature
configurations. The Rust behavior route excludes only the 89 `ts-rs`
`export_bindings_` selectors; `bindings check` runs those selectors separately.
The workspace all-features behavior tests and the default plus no-default
`tauri-test` shell behavior configurations remain covered, including
configuration-only selectors. Each behavior harness uses
`min(available_parallelism, 2)` test workers to keep timing-sensitive suites
parallel while limiting scheduler contention on native Windows hosts.

`SKY_DESKTOP_SKIP_BROWSER` accepts `"0"` or `"false"` to run browser E2E, and `"1"`
or `"true"` to explicitly skip it. Values are trimmed and the words are
case-insensitive; empty or other values fail during preflight before check
commands run. An explicit skip keeps execution successful while reporting
partial coverage in the summary.

## Desktop formatter and lint gates

Biome 2.6.11 is the desktop formatter and general JavaScript, TypeScript, and
React linter. Its formatter matches the prior Prettier settings: two spaces,
100 columns, single quotes in JavaScript/CSS, double quotes in JSX, semicolons,
all trailing commas, and LF endings. Existing generated/build/report ignores
are explicit in `apps/desktop/biome.json`; Rust/Tauri implementation files under
`src-tauri/` stay outside the JS tool surface.

| Existing behavior | Current gate | Coverage decision |
| --- | --- | --- |
| Desktop formatting | `biome format` / `biome format --write` | Preserve the 100-column, quote, semicolon, comma, indentation, and line-ending policy. Desktop Prettier config files are retired; ignored/generated paths live in `apps/desktop/biome.json`. |
| General lint | Biome `recommended` plus explicit Biome rules and a scoped ESLint core list | Biome owns general JS/TS/React lint and keeps migrated blocking diagnostics at `error`. ESLint checks `no-empty`, `no-empty-static-block`, `no-invalid-regexp`, `no-unexpected-multiline`, `no-unused-labels`, and `no-useless-assignment` across JS/TS/TSX. It also checks `no-delete-var`, `no-octal`, `no-undef`, and `no-unused-vars` in JS/MJS/CJS. `@eslint/js` is retired. |
| `eslint-plugin-react-hooks` recommended rules | Blocking ESLint (`reactHooks.configs.flat.recommended`) | ESLint is the sole owner of React Hooks and React Compiler rules (`useHookAtTopLevel` is disabled in Biome). |
| Tauri import boundary | Biome `noRestrictedImports` | Biome rejects `@tauri-apps/**` imports under `src/` except `src/bridge/**` and `src/platform/**`. Generated bridge output remains ignored. |

Biome does not run its CSS linter in this package; the approved scope is general
JS/TS/React linting, and the existing authored CSS cascade includes deliberate
specificity and `!important` use. CSS formatting remains enabled. Biome's
`useReactCompiler` rule is not enabled;
ESLint's pinned `eslint-plugin-react-hooks` recommended config remains a
blocking gate and is covered by negative tests for Hooks and Compiler rules.

The audited exceptions keep the existing enforcement surface stable while
Biome is introduced: `a11y` lint diagnostics are not used as a substitute for
the existing axe/browser accessibility checks; Biome's exhaustive-dependency
port and component-hook-factory rule remain covered by ESLint because the pilot
reported mismatches against current project patterns; the Playwright describe
callback and iterable callback-return rules are excluded because current test
and bridge patterns are intentional. `noNonNullAssertion` is excluded from
Biome while strict TypeScript (`strict`, `noUncheckedIndexedAccess`, and
`exactOptionalPropertyTypes`) remains enabled. These exceptions do not disable
the retained ESLint gate or browser/accessibility tests.

The developer scripts keep the existing entry points: `lint` runs Biome and
blocking ESLint, `format` and `format:check` use Biome, and `check` runs
`typecheck`, `typecheck:playwright`, both lint gates, formatting, tooling
contract tests, Vitest, and the production web build.
