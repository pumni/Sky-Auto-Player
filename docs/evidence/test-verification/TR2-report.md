# TR2 implementation and verification report

**Work order:** [Leader verdict and TR2 authorization](https://github.com/pumni/Sky-Auto-Player/issues/691#issuecomment-7245484772)

**Repository:** `pumni/Sky-Auto-Player`

**Branch:** `refactor/source-architecture`

**Authorized start:** `b81cc06abd30effc876ce03902ec19bd1b281499`

**Implementation source used for TR2 benchmarks:** `895b81d6c13ea423c17c2157fcbde83a65c4de2b`

**Comparator:** `9a5229a20bd6b9f8df272f2d3016cd4e05455486` (clean TR1 source)

This report records the authorized TR1 corrections, approved F14 website lock remediation, and TR2 execution changes. The C1–C5 correction commit preceded changes to the verification execution strategy so failures remain attributable. All mutation tests ran in a disposable worktree with the mock or browser test harness; no native gameplay input was used.

## Corrections C1–C5 and F14

| Group | Correction and retained oracle |
| --- | --- |
| C1 | Replaced elapsed-time assertions with an owned terminal-reason mutex, an acknowledged contender, a bounded watchdog, and an assertion that the signal result arrives while the mutex is still held. Timeout and panic paths release and join their workers. The focused selector is `engine::tests::supervisor_retirement::signal_supervisor_expiry_completes_while_terminal_reason_lock_is_held`. |
| C2 | Restored the recovery worker's branch-specific quarantine check and placed the test acknowledgement before that branch can exit. Startup checkpoint cleanup is owned immediately after admission. Focus and modifier tests now acknowledge the actual gate decision; cleanup and final-release assertions follow worker shutdown. No grace sleep stands in for a decision acknowledgement. |
| C3 | The Player Dock test queries FPS, timing control, and their enclosing Advanced Timing group in one semantic landmark snapshot. It keeps the 1 px alignment/size bounds and checks group containment. |
| C4 | Search tests use controlled request promises and explicit started/resolved acknowledgements. The A–B–A test starts three distinct requests and resolves stale B after the newest A. The App listener spy matches the event name independently of listener options. |
| C5 | The Cargo Audit banner test derives both accepted complete banner names from the single pinned version constant; it rejects wrong versions, extra text, empty output, and multiline output. |
| F14 | The website lock resolves ESLint 10.16.0, `@typescript-eslint/parser` 8.74.0, and one `minimatch` 11.0.9. The website Node engine floor is `^22.23.4 || ^24.16.0 || >=26.3.0`; the repository's pinned Node 24.21.0 remains valid. No direct `minimatch` dependency or override was added and unrelated resolutions were retained. |

The local `bun pm scan` command reported that no security scanner is configured, and no local `osv-scanner` executable was available. I reviewed the package's official [minimatch advisory index](https://github.com/isaacs/minimatch/security/advisories), including [GHSA-cf2h-pxjq-68xw](https://github.com/isaacs/minimatch/security/advisories/GHSA-cf2h-pxjq-68xw), [GHSA-c859-jr93-m5j4](https://github.com/isaacs/minimatch/security/advisories/GHSA-c859-jr93-m5j4), and [GHSA-hqmv-qgp3-jx75](https://github.com/isaacs/minimatch/security/advisories/GHSA-hqmv-qgp3-jx75). Version 11.0.9 is above those affected/fixed ranges. This manual review is not an OSV scan; hosted OSV remains pending CI and was not awaited for handoff.

## Binding ownership and feature coverage

Each `cargo xtask bindings check` or `generate` invocation owns a unique ignored export directory. RAII cleanup removes it on success and failure; the owner rejects reparse-point paths and only reads/writes paths under its validated root. `generate` replaces only 89 DTO files and `command_names.ts`; the three support files are preserved. `check` compares the complete 93-file tree and command names. [TR2-binding-files.tsv](TR2-binding-files.tsv) records the authorized-start and implementation Git blobs plus SHA-256 for every tracked generated/support file: all 93 are unchanged from `b81cc06`.

The export route selects exactly the 89 `export_bindings_` tests in each shell feature configuration. Behavior routes skip only those selectors, so exports are not run twice and configuration-specific behavior remains covered:

| Feature configuration | Shell selectors listed | Export selectors | Behavior selectors listed | Behavior sample result (one run; four intentionally ignored) |
| --- | ---: | ---: | ---: | ---: |
| default + `tauri-test` | 345 | 89 | 256 | 252 passed |
| `--no-default-features --features tauri-test` | 353 | 89 | 264 | 260 passed |
| all features | 346 | 89 | 257 | 253 passed |

The workspace all-features route lists 1,531 test selectors and the complete selector inventory contains 2,575 rows. Compared by configuration, package, and selector ID, the 9a comparator has 2,567 rows: TR2 adds nine identifiers and retires one, with the retired identifier mapped to the new C1 name. The inventory now records workspace-root source paths and actual Cargo runner-target names; [TR2-selector-diff.tsv](TR2-selector-diff.tsv) shows the selector-level additions and rename. The feature-specific configuration matrix remains in [desktop-feature-selector-differences.tsv](inventory/desktop-feature-selector-differences.tsv).

The xtask behavior routes now pass `--test-threads=min(available_parallelism,2)` per harness. They no longer set process-wide `RUST_TEST_THREADS=1`. Direct concurrent `cargo test` processes in one checkout remain unsupported because their default ignored `TS_RS_EXPORT_DIR` is shared; use sequential invocations or separate worktrees. The canonical xtask route gives each export operation its own directory and safely supports concurrent invocations. The worker-count floor/cap has a dedicated unit test.

Two simultaneous `cargo xtask bindings check` invocations from the same checkout both passed all three export configurations. A subsequent `cargo xtask bindings generate` in the disposable worktree completed with no tracked generated-file diff. The first attempt combined that second-worktree build with both main-checkout builds while sharing one Cargo target; Windows denied replacement of `target/debug/xtask.exe`. That attempt is retained as a tool/build collision and is not counted as a binding result. [TR2-isolation-attempts.tsv](TR2-isolation-attempts.tsv) links all successful and failed command logs.

## Execution-cost benchmark

Raw per-sample data, including cold/warm phase, source, feature configuration, worker count, pass/fail/ignored counts, harness time, and wall time is in [TR2-benchmark-samples.tsv](TR2-benchmark-samples.tsv). The [host profile](TR2-host.json) records tool pins and the uncontrolled-load limitation. Warm results below are medians of five serial samples. Cold/warm-up samples are recorded separately and excluded from medians. The candidate feature-suite samples ran at source `895b81d6`; the engine source at `9749e45c` contains the same corrected engine code and predates only the xtask worker policy commit. Comparator runs used `9a5229a`.

| Suite and workers | Comparator median wall / harness | Candidate median wall / harness | Results |
| --- | ---: | ---: | --- |
| `sky_player --lib --all-features`, 1 worker | 29.639 s / 29.20 s | 29.754 s / 29.31 s | 5/5 pass; candidate includes the new C1 test (371 vs 370 passed) |
| `sky_player --lib --all-features`, 2 workers | 17.684 s / 17.30 s | 17.852 s / 17.41 s | 5/5 pass; candidate includes the new C1 test |
| shell all-features behavior, 1 worker | 24.459 s / 23.55 s | 23.177 s / 22.40 s | Candidate 5/5 pass; one comparator sample failed and remains recorded |
| shell all-features behavior, 2 workers | 14.073 s / 13.17 s | 12.716 s / 11.85 s | 5/5 pass on both |
| shell default + `tauri-test`, 1 → 2 workers | — | 23.868 s → 12.982 s / 23.12 s → 12.18 s | 5/5 pass per worker count |
| shell no-default + `tauri-test`, 1 → 2 workers | — | 23.889 s → 12.843 s / 23.17 s → 12.10 s | 5/5 pass per worker count |

On this 6-core/12-thread Ryzen 5 5500U with 15.35 GiB visible RAM, two workers cut the candidate shell behavior medians by about 45–46% across the three configurations without changing selected tests. The full warm benchmark batches ran serially with no other Cargo test job started; background host load was not continuously sampled and was uncontrolled. Tool pins were Rust 1.99.1, Node 24.21.0, and Bun 1.4.4 on Windows 11 build 26300.

The worker decision followed the corrections and observer-state isolation fix. At 12 workers the first run exposed a process-global observer-hook race; an RAII test guard now serializes only access to that hook and restores it after unwind. After that correction, five-sample probes at 12 and 6 workers each had one missed real modifier-timeout boundary. At 2 workers the engine test passed 5/5 and each of the three shell feature suites passed 5/5. These failures and successful samples remain in the raw table; no assertions were relaxed.

The first 28 shell benchmark wrapper attempts and 24 feature-suite wrapper attempts were command errors: the first wrapper passed an empty libtest option through PowerShell's automatic `$args`, and the next omitted Cargo's `--` separator. Neither wrapper executed a test. They are listed in [TR2-benchmark-command-errors.tsv](TR2-benchmark-command-errors.tsv), with representative raw errors under [raw/](raw/). The corrected wrapper subsequently produced the benchmark samples above.

## Mutation controls

Each row links to the exact disposable mutation diff and the command/output with exit status and assertion excerpt. Captured console text is preserved in UTF-8 with LF line endings and terminal whitespace removed for readable Git review. A negative control is successful only when the mutated source makes its intended oracle fail.

| Group | Mutation | Expected oracle |
| --- | --- | --- |
| C1 | Replace the nonblocking terminal-reason lock acquisition with a blocking acquisition. | The signal worker cannot report completion while the test-owned mutex remains held; the watchdog releases and joins it, then the lock-ownership assertion fails. [Diff](mutations/C1-blocking-lock.patch) · [command and output](raw/C1-blocking-lock.log) |
| C2 recovery | Exit the recovery loop after the acknowledged non-recovery foreground poll. | The test observes the initial `NotForeground` poll, later restores the exact owner, and requires the subsequent foreground recovery attempt. [Diff](mutations/C2-recovery-branch.patch) · [command and output](raw/C2-recovery-branch.log) |
| C2 checkpoint | Misclassify the manual-pause focus-gate acknowledgement. | The modifier/focus test times out waiting for the worker's acknowledged gate decision after modifier release. [Diff](mutations/C2-manual-pause-acknowledgement.patch) · [command and output](raw/C2-manual-pause-acknowledgement.log) |
| C3 | Add `mt-2` to the FPS control while preserving its `id`. | The semantic FPS/timing-control geometry assertion reports 6 px against its retained 1 px bound. [Diff](mutations/C3-fps-shift.patch) · [command and output](raw/C3-fps-shift.log) |
| C4 | Remove the search-request generation comparison from the guarded page merge. | Resolving stale B after the newest A leaves a stale Moonlit row visible; the A–B–A oracle expects zero. [Diff](mutations/C4-stale-search-generation.patch) · [command and output](raw/C4-stale-search-generation.log) |

The retained controls above failed at the intended assertions. The full control index is [TR2-mutation-controls.tsv](TR2-mutation-controls.tsv). During mutation refinement, one C2 edit placed `!recovery_attempted` inside the already-attempted branch and passed; it was not counted as a negative control and is retained in [its diff](mutations/C2-weak-mutant-survived.patch) and [output](raw/C2-weak-mutant-survived.log). The first C2 edit did not compile and the first C3 edit also removed the FPS `id`; both are separately preserved and not counted. Positive runs use the corrected source and are recorded in the verification section below. The C5 unit test itself is a positive/negative table test over both accepted banners and rejected banner variants.

## Verification record

Focused positives at source `895b81d6` passed: C1 signal/lock 10/10, C2 modifier/focus checkpoint 5/5, C2 post-join recovery polling 5/5, C5 audit banner 3/3, C3 1649×927 geometry 5/5, C4 controlled A–B–A search 5/5, and C4 in-flight clear 5/5. Exact commands and each result are in [TR2-positive-rust-repeats.tsv](TR2-positive-rust-repeats.tsv) and [TR2-positive-e2e-repeats.tsv](TR2-positive-e2e-repeats.tsv); a full C5 output is [here](raw/TR2-positive-C5-banner.log).

Binding concurrency/generation controls passed as recorded in [TR2-isolation-attempts.tsv](TR2-isolation-attempts.tsv). An initial canonical attempt at `e48a224b` stopped at desktop TypeScript checking because the controlled-search mock's optional property was not narrowed through its boolean alias. The error is preserved in [the initial canonical output](raw/TR2-canonical-initial-TS-failure.log); the implementation now captures the optional controller in a stable local, and the pinned desktop typecheck passed before the final run.

The final canonical command was `node scripts/toolchain-pin.mjs exec -- cargo xtask check all --json-summary`. At source `e7c18a662e2f6f2b9851f53deb48bf8e42ddf997`, with clean identical start/end tree `d715bdcbf1be47e81f07be370369c3a37ce0c3f9`, it passed in 820,876 ms. The summary records 21 static checks passed, the Rust formatter/Clippy/workspace and both desktop feature test routes passed (catalog reused within the run), and all four desktop checks passed: install, check, E2E, and native. The [machine-readable summary](TR2-canonical-summary.json) and [full canonical output](raw/TR2-canonical-final-output.log) retain exact source identity and result. `merge_readiness` is `not assessed`; hosted CI was not awaited. The machine-local mutation worktree is disposable and is not part of the delivered branch.

F14 website verification at source `895b81d6` is complete; every command result and log is indexed in [TR2-website-verification.tsv](TR2-website-verification.tsv). `bun install --frozen-lockfile` made no changes; unit tests passed 10/10 with 93 expectations; Astro check covered 51 files with 0 errors, 0 warnings, and one Zod URL deprecation hint; lint and format passed; build passed; distribution verification found 18 routes and 17 static files; SEO reported 0 errors and warnings; functional tests passed 115/115 after the current source build. `bun pm ls minimatch` showed one resolved `minimatch@11.0.9`. The local `bun pm scan` probe exited 1 because no scanner is configured; `osv-scanner` is not installed. Its output is [here](raw/TR2-osv-local-scan.log).

Hosted CI was intentionally not awaited. No ReceiveOnly qualification, physical-input test, release, or deployment was performed.
