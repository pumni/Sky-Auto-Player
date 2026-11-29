# F18 final qualification correction

[Binding correction](https://github.com/pumni/Sky-Auto-Player/issues/691#issuecomment-7251161212) · [PR #690](https://github.com/pumni/Sky-Auto-Player/pull/690)

Authorized start `3c84268ca9eeee1bc89b72e91ff6c9b212cdf28c`. Corrected source `89714e583d29fc1beb2503ae6830e266b05c590d`, tree `f706388d81f7f1c889cd54cfd7435217a84c8527`. The issue handoff records the final pushed SHA and hosted status. The [first hosted failure](https://github.com/pumni/Sky-Auto-Player/actions/runs/46227798229/job/141236965287) recorded 173 passed, one failed and one opt-in skipped. The handoff selector failed at the 10-second `Starting next song` assertion before reaching the click. The original response delay did not hold the mock state event timer. The transient status depended on observation scheduling. The job log does not establish which transition the browser missed or that Library navigation exceeded 450 ms. The full job log is retained under ignored `target/f18/hosted-job-direct.log` (SHA-256 `9C32CE044F1F812E40A7F76745583BC4F2D53D244EC93E32C0E345C7A42E8942`). It names a hosted error-context file. The run did not publish a browser trace artifact.

## Correction and negative proof

The browser-mock opt-in holds the first playback session until a test releases its natural finish. The mock publishes an observation after normal retirement, then reports the actual successor start request with a different session ID and the expected frozen-context title. The successor gate holds both admission and its start response, so neither a mock Playing event nor the response can complete the handoff early. No store, transport, or Tauri bridge behavior changed.

The source-switch case installs its click and heading observers before releasing the predecessor, waits for the ordered mock checkpoints and real `Starting next song` UI, then uses Playwright's trusted click. It checks the status at click, waits for the observer's animation-frame completion, and proves Liked Songs is visible in under 450 ms while the successor is still held. After release it checks Candle Run, Playing, and Liked Songs. Cleanup releases pending mock gates and disconnects measurement observers. The Built-in page/selection and frozen search cases used the same exact transient status oracle and now use the same checkpoints. The adjacent retirement case already accepts either the transition or the successor title and preserves its final-state assertions. Recovery cases still use the existing response-delay seam.

The disposable negative made Liked Songs navigation wait for the handoff-release event. It failed at the heading assertion after a trusted click during `Starting next song`. Timing diagnostics recorded no completion and Built-in Songs still visible. The source mutation was restored byte for byte. Its retained trace has SHA-256 `E76A95501CE5C234B64CEFC91B57684B53D8930609681A539100ACE1984C5BE6` under `target/f18/negative-traces/`. An earlier negative invocation selected zero cases because the anchored grep did not match Playwright's qualified title. Its log was retained separately and excluded from the negative proof.

## Local verification

Commands ran under `apps/desktop` with pinned Bun 1.4.4. First-run logs, exit codes, wall times and retained traces are under ignored `target/f18/`.

| Check | Exit | Wall | Result |
| --- | ---: | ---: | --- |
| `bun run typecheck` | 0 | 1.279 s | Passed |
| `bun run format:check` | 0 | 0.334 s | Passed |
| `bun run lint` | 0 | 14.746 s | Biome and ESLint passed |
| `bun run test src/bridge/mockBridge.test.ts src/state/store.test.ts` | 0 | 12.543 s | 155 tests passed |
| Four affected or adjacent `playback.spec.ts` selectors | 0 | 27.125 s | Four passed, trusted handoff click to heading 43.4 ms |
| Disposable blocked navigation | 1 | 16.334 s | Expected failure at pre-release Liked Songs visibility |

| One full `bun run test:e2e --trace retain-on-failure --output ../../target/f18/full-traces` | 1 | 481.755 s | Six workers, 165 passed, nine failed, one opt-in skipped. All F18 selectors passed. |

The full run recorded 83.9 ms from the trusted click to the visible Liked Songs heading. The failures were outside the corrected selectors. Seven hit test timeouts, the compact playlist case reported Axe `aria-hidden-focus`, and the workbench state regression missed expected locator text. The full log includes all nine selectors and trace references. The first failure was the Runtime tabs test at its 30-second timeout (trace SHA-256 `959481E6DCD12A81CEF455C0FBF6690C5CDE143457FC677C98D75D9F732107F3`). Those tests are outside the F18 dispatch, and no cause is assigned to their local failures.

After the full run, the correction restored the frozen search case's original two-second successor duration, anchored the successor mock clock to actual admission, and bounded the measurement completion wait to five seconds. The 450 ms acceptance bound is unchanged. The full run and negative control preceded these details. Final-source verification reran the cheap checks and the four browser selectors below.
| Final-source check | Exit | Wall | Result |
| --- | ---: | ---: | --- |
| `bun run typecheck` | 0 | 1.798 s | Passed |
| `bun run format:check` | 0 | 0.381 s | Passed |
| `bun run lint` | 0 | 13.976 s | Passed |
| `bun run test src/bridge/mockBridge.test.ts src/state/store.test.ts` | 0 | 12.865 s | 155 tests passed |
| Four browser selectors | 0 | 27.600 s | Four passed. Trusted click to visible Liked Songs took 41 ms while the handoff was held. |

The focused browser command was `bun run test:e2e playback.spec.ts --grep 'natural (finish retires|Auto Play (preserves the Built-in|continues its frozen|keeps a newly browsed))' --trace retain-on-failure --output ../../target/f18/final-targeted-traces`. Rust, binding, website and release checks were outside this correction. Hosted qualification of the pushed SHA remains required.
