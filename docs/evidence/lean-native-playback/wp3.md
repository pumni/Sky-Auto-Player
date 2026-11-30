# WP3 — Lean dispatch and immutable authority

## Source and scope

- Accepted WP2 production baseline: `bf44f7b04f968fff0b022360c78b756099db5b61`.
- Documentation and contract base: `1be855b0a06a73b8fe984eabf7b76bac88cb11f9`.
- This report covers source-level operation counts and mock/nonphysical evidence. It does not claim physical latency or native stream qualification.

WP3 keeps the accepted worker lifecycle and target authority. `WorkerResources`
now retains the immutable HWND/generation stamp captured at the successful
`Armed` boundary. `SessionTarget` still owns the one-way target and owner
invalidation latches. Admission checks those latches before work and at the
final boundary after external process and foreground checks. The raw sender
still requires its immutable session proof to match the retained stamp.

## Healthy-path operation counts

The baseline and candidate use the existing `qpc-read-counting`, target-read,
admission-read, scheduler-evaluation, external-focus mock, process-authority
and mock-sender seams. The rows below report one measured dispatch suffix per
case. Counts are the same for each listed width.

| Packet shape | Width | Target atomic reads, WP2 → WP3 | Generation reloads, WP2 → WP3 | Admission atomic reads | QPC reads | Scheduler evaluations | Fresh foreground / owner / process identity / liveness checks | Mock sender attempts |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- | ---: |
| Down-only | 1, 5, 15 | 23 → 13 (−10) | 6 → 0 (−6) | 22 | 1 | 1 | 1 / 1 / 1 / 1 | 1 |
| Up-only | 1, 5, 15 | 21 → 11 (−10) | 6 → 0 (−6) | 22 | 1 | 1 | 1 / 1 / 1 / 1 | 1 |
| Mixed | 15 (7 Up + 8 Down) | 23 → 13 (−10) | 6 → 0 (−6) | 22 | 1 | 1 | 1 / 1 / 1 / 1 | 1 |
| Mixed modifier fallback to Up-only | 15 | 25 → 15 (−10) | 7 → 0 (−7) | 29 | 1 | 1 | 1 / 1 / 1 / 1 | 1 |

Admission atomics, QPC samples, scheduler evaluations, fresh external
verification and sender attempts did not decrease. Test-only proof Arc clone
counts remained zero. The mocked paths made zero real
`GetForegroundWindow` and `GetProcessTimes` calls; their single foreground,
owner PID, process identity and liveness counts are mock evidence, not native
observations.

Fail-closed cases also perform fewer internal target reads: blocked-generation
replan went from 12 to 10 target atomic reads and 4 to 0 generation reloads;
blocked-modifier replan went from 10 to 8 target atomic reads and 4 to 0
generation reloads. Neither case attempted a send.

The operation-count command was run first against the accepted WP2 source,
with only the measurement test shape extended, and again after the WP3 source
changes:

```powershell
cargo test --locked -p sky_player --features "test-support qpc-read-counting" --lib measured_final_admission_operations_for_healthy_packet_shapes -- --nocapture
```

Both runs exited 0. These counters demonstrate fewer source-level operations
in the measured mock path. They are not timing measurements and do not imply a
physical latency improvement.

## Deletion and consumer audit

- Removed `DispatchCandidate.target_stamp` and the corresponding
  `EffectivePacket` option/propagation. Candidate preparation and dispatch
  reuse `WorkerResources.target_stamp`; no candidate target-stamp consumer
  remains.
- Removed the pre-wait load-then-reload generation comparison. The target is
  immutable after `Armed`; pre-wait checks the live invalidation latches, while
  the final gate checks them again after external verification.
- Removed the duplicate `final_down_control_verdict` mapping. Both early and
  final gates use the same `final_control_precheck` classification.
- Removed the per-packet Up-origin proof lookup and owner comparison. The
  tracked backend documents that every nonempty release mask uses its one
  immutable session proof. Boot binds that proof before `Armed`; final raw send
  still validates that its target HWND/generation matches the proof.
- Reused `pause_exit_terminal_requested` for the cleanup terminal predicate;
  its signal order and the independent lease and system-power states remain.
- Updated the dispatch assembly source contract to require both control checks,
  external process/foreground proofs, and ordered post-query target/focus
  invalidation checks; negative fixtures reject a missing control gate or a
  reintroduced per-packet owner-proof reload.
- Retained `target_stamp_still_current` and `release_owner_proof_is_current`
  for boot/resume and safety cleanup consumers. Retained
  `WorkerRuntime.verified_target` because it caches physical-key preflight
  across an unchanged target and is cleared on invalidation/replan.
- Kept the raw transport journal, single-send boundary, mandatory QPC evidence,
  observer/telemetry publication, cleanup, quarantine and no-replay paths.
  No telemetry schema, public/wire identifier, runtime constant, dependency or
  packed-control representation changed.

## Nonphysical parity and verification

The exact direct-worker packet-stream oracle passed at both the accepted WP2
source and the WP3 source:

```powershell
cargo test --locked -p sky_player --features test-support --lib direct_dispatch_worker_1_5_15_width_and_dense_same_key_repeat_i_eq_h
```

Each source run exited 0 with 1 test passed. The test checks the mock event
stream for 1/5/15-key chords and dense same-key repeats against exact expected
packets.

The telemetry metrics suite also passed at both sources:

```powershell
cargo test --locked -p sky_player --features test-support --lib telemetry_metrics
```

Each run exited 0 with 51 tests passed. The suite checks snapshot projection,
trace-on/off output, mixed packet telemetry, transport failures and no-replay
behavior. The final `cargo xtask check all` additionally covers the pinned
telemetry schema and independent static gates.

The final mixed-width allocation check passed:

```powershell
cargo test --locked -p sky_player --features test-support --test rt_dispatch_no_alloc
```

Exit 0; 8 tests passed, including the new mixed 2/5/15-event cases and the
existing 1/5/15 chord, mixed packet, Up-prefix, observer and replan paths. The
allocator assertion measured zero normal-path allocations.

The source-contract fixture suite passed with 7 tests:

```powershell
cargo test --locked -p sky_xtask --bin xtask assembly_audit::tests
```

Exit 0. The optimized Windows x64 `dist` assembly was emitted and audited with:

```powershell
cargo rustc --locked -p sky_player --lib --profile dist --target x86_64-pc-windows-msvc -- --emit=asm
pwsh -NoProfile -File scripts/audit_dispatch_assembly.ps1
cargo rustc --locked -p sky_dispatch_win32 --lib --profile dist --target x86_64-pc-windows-msvc -- --emit=asm
pwsh -NoProfile -File scripts/audit_modifier_guard_assembly.ps1 -SkyPlayerAssemblyPath 'D:\Dev\Sky-Auto-Player\target\x86_64-pc-windows-msvc\dist\deps\sky_player-44ba3348dc28e314.s' -Win32AssemblyPath 'D:\Dev\Sky-Auto-Player\target\x86_64-pc-windows-msvc\dist\deps\sky_dispatch_win32-896d6d38f119c305.s'
```

All four commands exited 0. The dispatch audit reported one final admission
gate, one fresh owner-proof path, five fixed modifier queries, one deferred
sender, one live scheduler completion commit, one transport-journal commit,
and zero forbidden effects in the audited send suffix. The modifier/Win32
audit confirmed fixed modifier order
`VK_LWIN,VK_RWIN,VK_CONTROL,VK_SHIFT,VK_MENU`, five dispatch queries, one
`GetAsyncKeyState` call per query, and one Win32 `SendInput` between exactly
two QPC calls.

The required full gate passed:

```powershell
cargo xtask check all
```

Exit 0; static, Rust and desktop groups completed with full coverage. Static
checks reported 69 architecture advisories, zero security findings and seven
allowed Cargo Audit warnings. Workspace tests had no failures; opt-in cases
were ignored according to their declared conditions. Desktop no-default and
default test sets passed (265/257 passed, 4 ignored each); the frontend suite
passed 562 tests; browser E2E passed 175 with one explicitly skipped
visual-evidence capture; all three 90-file binding projections passed.

Physical/native lifecycle, physical stream parity, and timing qualification
were not run; those remain WP4 work under separate scope.
