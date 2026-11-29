# TR3 implementation and verification report

**Work order:** [Leader verdict and TR3 dispatch](https://github.com/pumni/Sky-Auto-Player/issues/691#issuecomment-7248685116)

**Repository:** pumni/Sky-Auto-Player

**Branch / PR:** refactor/source-architecture / #690

**Authorized start:** 1db4a7c7757d4bb225ca83822bc3971cdde4f961

**Implementation source used for final canonical verification:** 5fe56c2d61989da1f2183f03d5abe89641b016a3, tree 1736ba100a0382629063d6b13930753e68c31a79

This report records the TR3 runner, coverage, diagnostics, and execution-cost work. TR1 corrections and F14 were closed before this dispatch. No playback, frontend, website, dependency, feature, CI policy, release, or authorization changes were made for TR3.

## Implementation

Development verification processes now stream stdout and stderr as they arrive while preserving owned process-tree cleanup, null stdin, environment filtering, timeout handling, and failure diagnostics. Long ordinary verification callers were migrated. Sensitive and structured-output operations retain bounded or filtered capture paths. Superseded ordinary run helpers and unused caller paths were removed.

The xtask summaries retain schema version 1 and now expose per-leaf and group elapsed milliseconds, coverage separately from execution status, source identity at start/end, explicit reuse, and progress/failure detail. Browser skip preflight accepts absent/0/false as run and 1/true as skip; malformed and empty values stop before work. Positive and negative preflight checks passed. The no-skip canonical run explicitly used SKY_DESKTOP_SKIP_BROWSER=0.

Tests cover simultaneous large stdout/stderr streams, spawn and nonzero outcomes, timeout and owned descendant cleanup, environment filtering, summary fixtures, and preflight behavior. The process lifecycle uses the existing Windows Job Object and Unix process group ownership paths. No new dependency or test framework was added. The existing three feature configurations, generated bindings, and their behavioral coverage remain intact.

## Verification and outcomes

Focused checks passed: pinned Rust formatting; streaming fixture tests (3/3); coverage/preflight/schema tests (20/20); xtask strict Clippy; workspace all-target/all-feature Clippy; and a Linux-target test compilation check. The empty browser-skip value negative control failed in preflight before checks ran. The positive browser control ran E2E.

The final canonical command was:

    node scripts/toolchain-pin.mjs exec -- cargo xtask check all --json-summary

It ran with a clean tree at start and end, passed every requested group with complete group coverage, and took 4,215,061 ms (70m 15.061s). Exact schema-v1 output and every leaf duration are in [TR3-canonical-summary.json](TR3-canonical-summary.json); the flattened timing table is [TR3-command-timings.tsv](TR3-command-timings.tsv).

| Canonical phase | Duration |
| --- | ---: |
| Static group, 21 leaves | 19.322 s |
| Rust group, including workspace and both desktop feature suites | 3,810.948 s |
| Desktop group | 384.788 s |
| Entire canonical run | 4,215.061 s |

The longest leaves were desktop-no-default-tests (1,776.517 s), workspace-tests (1,033.353 s), and desktop-default-tests (993.474 s). Desktop check took 60.567 s; E2E took 226.573 s; desktop-native took 97.399 s. The native group included three isolated binding exports, each with 89 passing selectors and a passing binding-drift check. No generated binding changes resulted.

The E2E leaf passed with 174 tests passed and one opt-in visual-evidence test skipped. This is a test-level skip; the requested xtask group executed and passed with complete runner coverage. The two Cargo feature suites passed with 260 and 252 tests respectively, four intentionally ignored in each. Supply-chain checks passed with seven advisories in the existing configured allowed-warning set.

## Failures retained and diagnosis

An earlier canonical attempt on c698d00e found that the desktop ownership audit selected an earlier function boundary. The audit was scoped to run_with_session; its focused/static verification then passed. The next canonical attempt on 8a4afd43 reached all-target Clippy and found an unreaped spawned test child. The fixture now retains and waits on the child handle, and the redundant nested descendant fixture was removed while root-and-child timeout cleanup coverage remains.

The first canonical attempt on final implementation source 5fe56c2d failed in workspace-tests after 370 passed tests and one timing-boundary failure: quit_concurrent_with_modifier_timeout_honors_quit. That exact selector passed when run alone. The complete sky_player all-features library suite then passed 371/371 at the configured two-thread setting. A single final canonical rerun on unchanged clean source passed. Its failed leaf took 376,019 ms. No assertion or timeout was weakened.

Additional focused outputs and the exact available failure diagnostic are in [TR3-captured-output-excerpts.md](TR3-captured-output-excerpts.md). The executor streamed child output live, but the complete byte-for-byte stdout/stderr transcript was not persisted separately. The machine summary and timing record are exact; the excerpt file identifies this raw-log limitation rather than reconstructing missing output.

## Cost accounting and scope

The final canonical run consumed 70m 15.061s wall time. The recorded final phase and leaf timings are in the timing table. The prior failed final-source workspace attempt consumed 376.019s; earlier static and Clippy failures were corrected before the final run, but their individual wall durations were not retained. Implementation/rework start and end timestamps were not captured by the executor, so no phase duration is inferred for them.

TR2's canonical comparator is source e7c18a662e2f6f2b9851f53deb48bf8e42ddf997, which passed in 820,876 ms; the report is linked at [TR2 report](TR2-report.md). No unchanged TR1/TR2 benchmark, mutation campaign, website suite, dependency scan, or selector inventory was repeated. Hosted CI was not awaited. merge_readiness remains not assessed. No TR4 work was started.

The evidence files in this report are added after the canonical run and do not change the tested implementation source. Historical TR1/TR2 reports and inventories remain unmodified.
