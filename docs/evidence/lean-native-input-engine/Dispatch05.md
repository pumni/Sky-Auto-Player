# Dispatch 05 — WP5-R correction and WP6 feasibility

Status: **WP5-R correction implemented and submitted for Leader review; WP6
feasibility/preparation complete within the authorized nonphysical boundary.**
Binding review: [Leader Dispatch 05 / PR #713](https://github.com/pumni/Sky-Auto-Player/pull/713#issuecomment-7500481287).

Repository: `pumni/Sky-Auto-Player`; branch:
`refactor/lean-native-input-engine`.

Reviewed input: `d090f32ffb4e0a0aca97ba314fc0606137c146e2`, tree
`7ca510a0614f5f987cf142644fec61a5ddd746bc`.

Implementation source: `13286006b4bc1c8a9402a283812dc042b215ff9e`, tree
`8e3632eee52bee33287f2651a8c64533b00a1ceb`. The final docs/report commit and
final canonical check identity are recorded in the exact-SHA PR handoff.

## WP5-R correction

`select_fixed_spin_threshold` now consumes the existing
`EffectiveRuntimePolicy.production_wait` decision. Under `test` and
`test-support`, effective production wait selects exactly 1000 us and
`ProductionFixed`; only the explicitly legacy mock-test decision selects
20,000 us and `LegacyTestWideSpin`. Non-test production still selects exactly
1000 us and `ProductionFixed`. No second resolver, arbitrary spin override or
runtime setting was added.

The permanent nonphysical regression exercises the selector at a 10 MHz QPC
frequency and checks threshold ticks, microsecond value, source, requested
policy and effective wait for these four combinations:

| Backend and requested policy | Effective wait | Selected threshold/source |
| --- | --- | --- |
| Production + default legacy policy | Production | 1000 us / `ProductionFixed` |
| Production + `WaitOptions::default()` | Production | 1000 us / `ProductionFixed` |
| Mock + explicit legacy policy | Mock test | 20,000 us / `LegacyTestWideSpin` |
| Mock + `ProductionFixed` | Production fixed | 1000 us / `ProductionFixed` |

The production-backend cases construct only worker configuration and policy;
they do not create a production transport or send input. The existing
Mock/`ProductionFixed` startup test remains and continues to cover startup
publication, timer/event waiter setup, pre-arm quit/skip and cancellation.
Production-backend desktop configuration literals under `tauri-test` now also
request `ProductionFixed`.

## Consumer and deletion audit

- `select_fixed_spin_threshold` has one production call site in worker boot;
  it receives the `EffectiveRuntimePolicy` already used by startup to choose
  the waiter and effective policy label.
- The former arbitrary test spin field and `TestFixedOverride` source do not
  occur in current source. The remaining `production_fixed_test_policy_has_no_legacy_spin_override`
  name is a negative policy assertion, not a consumer of that override.
- The retired `PhysicalStudyHook`, `physical_study` module and test clock
  override have no live source consumer. The corresponding file is absent from
  the checkout. Historical selector/source inventories and the prior WP5
  report still contain snapshot/provenance references; these were not edited.
- Remaining `LegacyTestWideSpin` worker configurations are mock test helpers
  and lifecycle fixtures. The two production-backend `tauri-test` literals are
  now `ProductionFixed`. `WaitOptions::default()` remains legacy for existing
  mock tests; the production regression proves that it cannot select a 20 ms
  production threshold.
- Historical qualification scripts and profile pins remain unchanged.

## Verification

All commands ran on the Windows x64 MSVC host with pinned Rust 1.100.1. Bun
1.4.4 was used for the package build.

| Command | Result |
| --- | --- |
| `cargo fmt --all` | Passed |
| `git diff --check` | Passed |
| `node scripts/rust-pin.mjs verify` | Passed: rustc 1.100.1, Cargo 1.100.1 |
| `cargo test --locked --manifest-path Cargo.toml -p sky_player --features test-support --lib fixed_spin_selection_follows_effective_wait_for_every_backend_policy_pair -- --test-threads=1` | Passed: 1 test |
| `cargo test --locked --manifest-path Cargo.toml -p sky_player --features test-support --lib production_fixed_spin_threshold_initializes_before_ready_without_probe_and_honors_cancellation -- --test-threads=1` | Passed: 1 test |
| `cargo test --locked --manifest-path Cargo.toml -p sky_player --features test-support --test rt_dispatch_no_alloc -- --test-threads=1` | Passed: all 8 tests |
| `cargo xtask check all` | First attempt caught a Clippy initializer lint in the new test; after correcting the initializer, the unmodified canonical command passed with exit 0. The browser suite reported 184 passed, 1 skipped; both Tauri binding drift checks passed (90 selectors each). Static, security and supply-chain checks passed. Architecture reported 73 existing warnings; dependency advisory warnings remained nonfatal under the current gate. |

No historical benchmark campaign was rerun. Canonical workspace lifecycle,
correctness, security, formatting/lint and desktop checks remain intact.

## Packaged unsigned provenance

The documented hosted unsigned build shape was used with a fresh external
target and `bundle.createUpdaterArtifacts=false`. It produced exactly one
NSIS installer and did not invoke a signing credential. The Bun 1.4.4 archive
was downloaded from the [official Bun v1.4.4 release](https://github.com/oven-sh/bun/releases/tag/bun-v1.4.4)
and matched the release asset SHA-256
`cd2c0fccc78f3ede1f50ca827a15f063eda13d4d150a3d0674f4f6e323d864a5`.

| Identity | Value |
| --- | --- |
| Source SHA / tree | `13286006b4bc1c8a9402a283812dc042b215ff9e` / `8e3632eee52bee33287f2651a8c64533b00a1ceb` |
| Cargo.lock SHA-256 | `70c6bfc09793bb2c6ebae660a78d7df4ddd7ceeb868cc6045718ed86ba9979a1` |
| Rust / Cargo | `1.100.1 (20ddd0171 2026-11-25)` / `1.100.1 (3acc79c0c 2026-11-05)` |
| Bun / Tauri CLI | `1.4.4` / `tauri-cli 2.12.3` |
| Target / profile | `x86_64-pc-windows-msvc` / `dist` |
| NSIS installer | `Sky Auto Player_4.7.0_x64-setup.exe`, 4,910,991 bytes; SHA-256 `e1408405e4e612bf8c26ed515891854d6adef802ca64f5f10cc980ee1f2d5cd4` |
| Authenticode evidence | `unsigned-zero-budget`, installer `NotSigned`; evidence SHA-256 `160408c637afd50720bcd65f212f50b78c985c5e3a36633d1b8a694cf43acc4a` |
| SPDX SBOM | Generated and verified against the one installer; SHA-256 `0aa64fa3d963c48bd3cac0ab584ebb56f33176a776ec06e5b8c12e2b789c62fe` |
| External artifact root | `C:\Users\pe4cE_HOA\AppData\Local\Temp\sky-auto-player-dispatch05-unsigned-f6871aea610d4bfeafc3501aa6afb9dd` |

The full `cargo xtask verify-tauri-bundle` check exited 1 because the unsigned
build correctly had no updater `.sig` sidecar; that verifier requires the
sidecar before it can emit a canonical artifact summary. The attempted existing
disposable updater-key/signature operation was rejected by automatic tool
review before process launch with `blocked by policy`. I did not retry it. No
new private key or updater signature was created. Therefore unsigned
Authenticode and SBOM provenance passed, while full Tauri bundle verification
remains incomplete. The installer was not installed or launched.

## WP6 feasibility and minimal compatibility proposal

Existing tooling already supplies the useful parts: the native acceptance
binary, the `run_native_acceptance_case.ps1` orchestrator, the
`native_acceptance_sink.ps1` receive-only window, the strict harness manifest,
and `analyze_chord_reception.mjs`. No additional harness or analyzer is
proposed.

The current pinned profiles do not accept this source identity:

- `ChordWidthPilotV1` is locked to branch
  `refactor/completion-anchored-pulse-engine`, baseline
  `e7293877a6ce58a387cb8edfe0a88399a85d2b15`, tree
  `1e2aa8c1a6b1d48a46cd419d89536a1051510890`, Cargo.lock SHA-256
  `9b9ba6c03131d96029421bfa9f6f69f9ce331e003e32e095eac54a714e73021e`, and
  Rust/Cargo 1.99.1. Its `Execute` mode remains hard-locked.
- `PlaybackCoreLifecycleV4` is bound to branch
  `refactor/lean-native-playback-core`, baseline
  `7eacf87d01220a11efec14bc22fcd0bd652c99bb`, tree
  `2d4e5868f606b14a0424ce9f9a224f95353e184b`, Rust/Cargo 1.99.1 and the
  `real-input-acceptance,playback-core-lifecycle-v4-entry` feature pair. Its
  nine width rows and counterbalanced block order are a separate lineage.
- The existing analyzer accepts only the current minimal-receiver profiles or
  the pinned ChordWidth calibration schema; it does not accept a new
  candidate-only identity without a versioned profile branch.

Minimal future compatibility work, requiring separate Leader review before
any implementation, is a versioned candidate-only profile in the existing
profile/manifest/case-runner/preparer/analyzer path. It would bind the current
source/tree/lock/toolchain and both binary/script hashes below, preserve the
existing owner approval gate, and omit baseline-comparison and historical
calibration requirements. It would not add an execution authority or alter
production dispatch.

Proposed candidate-only characterization:

| Session order | Width | Onsets | Receiver packets | Expected key events |
| --- | ---: | ---: | ---: | ---: |
| 1 | 15 | 150 | 300 | 4,500 |
| 2 | 1 | 150 | 300 | 300 |
| 3 | 5 | 150 | 300 | 1,500 |
| Total | — | 450 | 900 | 6,300 |

Each session uses 100,000 us cadence, 60 FPS, H=17,167 us, 500 us timing
margin, `ProductionFixed` 1000 us, Control A, quiet-only load, observer on and
the existing queued receiver. Enforce exact order/counts, paired Down/Up,
hold floors, cleanup and worker join. Fail-stop on target/focus/identity change,
receiver loss, unexpected input, count/order/hold mismatch, sender error or
cleanup timeout; preserve invalid attempts and do not retry. The owner confirms
the target, foreground, ENG US layout and no active composition before any
separately authorized run. Receiver delivery does not establish Sky gameplay.

Exact revision-bound preflight inputs prepared (no preflight plan was created):

| Input | Identity |
| --- | --- |
| Candidate source | branch `refactor/lean-native-input-engine`; SHA `13286006b4bc1c8a9402a283812dc042b215ff9e`; tree `8e3632eee52bee33287f2651a8c64533b00a1ceb` |
| Lock/toolchain | Cargo.lock SHA above; rustc/Cargo 1.100.1; target `x86_64-pc-windows-msvc`; profile `dist` |
| Acceptance harness | `rt-native-acceptance.exe`, feature `real-input-acceptance`, SHA-256 `44b1e1f727a03fd40e54c6c6b955889f8687ded8b151ab3a886c114208724f1c` |
| Existing minimal receiver build | `lean-receive-only.exe`, feature `test-support`, SHA-256 `dafc5a4faafe0cd2c4d3d6e37a1a7f29b2c25971946960e8dfce841830da6f0d`; built only, not launched |
| Case runner | `scripts/run_native_acceptance_case.ps1`, SHA-256 `565f9b564440dc3b4255389c54d1d064ab9b5797e1635c8fe1c0a2678f6ea427` |
| Reused receive-only sink | `scripts/native_acceptance_sink.ps1`, SHA-256 `c29f735de5379e150d67abc716ce9ff793b8b90d999035f8d3f370d2fe6ef080` |
| Analyzer | `scripts/analyze_chord_reception.mjs`, SHA-256 `adc21c7acb5f90617bf20156b7b25cf0ea9513e1c095c932950f17bab22a2911` |
| Manifest/profile modules | `dispatch_harness_manifest.psm1` SHA-256 `4a970d3d2c8a0754dd578e8c50211e33110c5a5f1b08d1c15f06398e7d0dc3af`; `dispatch_qualification_profiles.psm1` SHA-256 `13e79383a6804122f57efd2baed211f54660d7d43b3399e63fb616458208688d` |
| PowerShell host | PowerShell 7.6.10, `pwsh.exe` SHA-256 `e94166ed9f376559c1359bafb08bc49e463a494c330f67644ec1d9f1ffeb5ee5` |
| Native preflight plan | **NOT CREATED** — no existing profile accepts this revision/workload; no harness or receiver process was started |

The three-session proposal is candidate characterization only, is not G3
qualification, and needs separate Owner approval. WP6 native execution remains
locked.

## Credential and execution boundary

The prior Dispatch 04 handoff recorded the external disposable private test
key as **uncleared after the earlier deletion denial**. This dispatch did not
inspect, read, print, copy, upload, use, recheck or retry deletion of that key.
The separate new-key operation was rejected before execution; no new private
test key was generated. No harness or receiver was launched, no ReceiveOnly
execution or physical SendInput occurred, and no gameplay or ETW capture was
performed.
