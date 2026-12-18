# Historical source snapshots

## Dispatch deadline preparation

The [dispatch deadline preparation work order](https://github.com/pumni/Sky-Auto-Player/blob/369942284e1f1fd9a9d674d4feaf174bfdda96c4/docs/dispatch-deadline-preparation-plan.md)
records the required wake-evidence baseline A, candidate B's one-shot
spin-window payload staging and the no-send A/B results. Normal dispatch uses
the staged payload path described in the [playback engine contract](playback-engine.md).
A final-source mock rerun at `84c4bd09` and `36994228` kept equal requested and
sent key counts with zero drops or anomalies; B had lower paired P99 wake-to-mock
in 49 of 64 pairs.

The owner kept candidate B and waived ReceiveOnly qualification for this branch.
ReceiveOnly, physical SendInput, gameplay and release qualification remain
**NOT RUN**; mock, lifecycle and assembly evidence do not establish native
timing or gameplay improvement or merge/release readiness. G3 remains **OPEN**
under [Playback verification](playback-verification.md).

## Compact dispatch attribution and process QoS trial

The [compact diagnostics work order](https://github.com/pumni/Sky-Auto-Player/blob/55569b7f3b81069af395faa2aa4661b59d0db3e4/docs/dispatch-compact-diagnostics-plan.md)
records the migration to a single checked Up-slot traversal. The production
sender consumes its aggregate, and the strict observer also reads per-slot
evidence through that traversal. The [playback engine contract](playback-engine.md)
describes the live behavior.

The [retired process QoS trial](https://github.com/pumni/Sky-Auto-Player/blob/c279bf6526b950df151fbfe8c09f3b1591fef238/crates/sky_dispatch_win32/src/power.rs)
had no playback or acceptance caller. Its mock adapter, state-restoration
probes and mock tests exercised only the retired process-level overrides.
The live per-thread guard retains its lifecycle smoke test and remains part
of worker scheduling-resource teardown.

## PR #718 Rust-first tooling WP4 archive

The pre-WP4 checkout at immutable source
[`ced80f115e24fbd9871c9c07c3df73268091f305`](https://github.com/pumni/Sky-Auto-Player/tree/ced80f115e24fbd9871c9c07c3df73268091f305)
preserves the superseded qualification procedures and their exact callers.
This revision is archival provenance only; it is not authority to run a
historical campaign against the current checkout.

| Archived item at immutable source `ced80f1` |
| --- |
| [C0 replay campaign](https://github.com/pumni/Sky-Auto-Player/blob/ced80f115e24fbd9871c9c07c3df73268091f305/scripts/requalify_dispatch_core_c0.ps1) |
| [scheduler ReceiveOnly pump probe](https://github.com/pumni/Sky-Auto-Player/blob/ced80f115e24fbd9871c9c07c3df73268091f305/scripts/scheduler_receiveonly_pump_probe.ps1) and its [standalone contract test](https://github.com/pumni/Sky-Auto-Player/blob/ced80f115e24fbd9871c9c07c3df73268091f305/scripts/test_scheduler_receiveonly_pump_probe_contracts.ps1) |
| [branch-pinned CompletionAnchoredPulseV1 planner and its contract test](https://github.com/pumni/Sky-Auto-Player/blob/ced80f115e24fbd9871c9c07c3df73268091f305/scripts/dispatch_qualification_profiles.psm1) and [test source](https://github.com/pumni/Sky-Auto-Player/blob/ced80f115e24fbd9871c9c07c3df73268091f305/scripts/test_qualify_dispatch_core_contracts.ps1) |
| [Lean Native Playback plan](https://github.com/pumni/Sky-Auto-Player/blob/ced80f115e24fbd9871c9c07c3df73268091f305/docs/lean-native-playback-plan.md) and [specification](https://github.com/pumni/Sky-Auto-Player/blob/ced80f115e24fbd9871c9c07c3df73268091f305/docs/lean-native-playback-spec.md) |
| [pre-WP4 playback verification procedures](https://github.com/pumni/Sky-Auto-Player/blob/ced80f115e24fbd9871c9c07c3df73268091f305/docs/playback-verification.md) |

The C0 campaign had no live caller; its manifest fixture remains in the active
`test_qualify_dispatch_core_contracts.ps1` suite as an independent profile and
manifest oracle. The scheduler pump probe had only its self-test as a caller;
the independent WinForms [`native_acceptance_sink.ps1`](../scripts/native_acceptance_sink.ps1)
remains the current reference observer. The retired admission-variant name
branch was an always-throw path; generic invalid-value coverage remains in the
Rust argument parser test.

The CompletionAnchoredPulseV1 PlanOnly profile and its parity/lineage contract
were exported only from the shared profile module for their historical
contract-test block; neither current shared runner accepted that profile.
Their fixed branch and lock are retained at `ced80f1`. Static token mining
that paired these old rows with Rust source was retired; current Rust scenario
planning and safety tests assert hold floors and zero-Down lifecycles through
the production plan path.

PlaybackCoreLifecycle V1/V2/V3, WP1/WP4A/WP4B, CompletionAnchoredPulseV1,
ChordWidthPilotV1, and C0 artifacts remain bound to their historical branch,
source, lock, and runner identities. Their raw evidence is preserved in the
[immutable native playback archive](#lean-native-playback-evidence-archive),
including the WP1, WP3, WP4A, and WP4B records. These revision-bound records do
not authorize execution on this checkout. The current runbook
describes only current-source obligations. At the WP4 snapshot, shared
qualification profiles and manifests, the native case runner, WinForms
reference observer, publication authority, and the independent Authenticode
CMS/SPC verifier remained live pending later review. WP6 supersedes that status
for the branch-bound profile, manifest, orchestration, and publication helpers;
the WinForms observer, direct case capability, minimal Rust receiver, and
independent Authenticode verifier remain. No physical input or ReceiveOnly
qualification was performed; native qualification remains **NOT RUN** and G3
remains **OPEN**.

## PR #718 Rust-first tooling WP5 archive

WP5 removed the historical campaign leaf families and the PowerShell lifecycle
producer/validator after migrating current offline schema v4 lifecycle
ownership to the approved Rust `xtask qualification` commands. Immutable source
[`13ad7b0e8ceb136633cbc16bc7824c167af9414d`](https://github.com/pumni/Sky-Auto-Player/tree/13ad7b0e8ceb136633cbc16bc7824c167af9414d)
is the accepted pre-removal WP4 HEAD. Links below preserve original source for
inspection and reproducibility in disposable historical checkouts. They grant
no current execution authority; original campaign reports keep their original
blocked, incomplete, and NOT RUN outcomes. External artifacts or branch tips
must not be substituted for the exact historical source, lock, and manifest.

| Archived leaf at immutable source `13ad7b0` |
| --- |
| WP1 runner, preparation, contract test, offline report, and Rust report fixture: [runner](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/lean_playback_wp1.ps1), [preparation](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/prepare_lean_playback_wp1_v1.ps1), [contract test](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/test_lean_playback_wp1_contracts.ps1), [reporter](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/report_lean_playback_wp1.mjs), [Rust report fixture test](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/test_wp1_rust_report.mjs), [minimal receiver validator](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/lean_receive_only_v1.mjs), [WP1 receiver/reporter test](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/lean_receive_only_v1.test.mjs) |
| WP4A preparation and fixture: [preparation](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/prepare_lean_playback_wp4a_v1.ps1), [fixture](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/fixtures/lean-native-playback-wp4a-v1.json) |
| WP4B campaign runner, adapter, preparation, contracts, report, tests, and fixture: [campaign runner](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/run_lean_playback_wp4b_campaign.ps1), [case adapter](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/lean_playback_wp4b.ps1), [adapter module](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/lib/lean_native_playback_wp4b.psm1), [preparation](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/prepare_lean_playback_wp4b_v1.ps1), [contracts](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/test_lean_playback_wp4b_contracts.ps1), [reporter](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/report_lean_playback_wp4b.mjs), [Node contracts](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/lean_playback_wp4b.test.mjs), [fixture](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/fixtures/lean-native-playback-wp4b-v1.json) |
| ChordWidthPilot preparation and preflight contract test: [preparation](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/prepare_chord_width_pilot_v1.ps1), [contract test](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/test_chord_width_pilot_v1_preflight.ps1) |
| PowerShell dispatch lifecycle producer and schema v4 validator: [producer](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/run_dispatch_lifecycle_evidence.ps1), [validator](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/lib/dispatch_lifecycle_report_contract.ps1) |

The independent Rust lifecycle fixture and its mutation tests remain at current
source. The Rust scenario plan, production native safety proofs, telemetry
compatibility, WinForms observer, and minimal receiver implementation remain
live; only their obsolete campaign callers and private campaign formats were
retired. The current runbook is [playback-verification.md](playback-verification.md).

## PR #718 Rust-first tooling WP6 archive

WP6 retired the remaining revision-bound comparison, build, PlanOnly,
profile/manifest/report, campaign orchestration, and publication procedures
after tracing their consumers. The exact pre-retirement checkout is the
immutable parent
[`6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7`](https://github.com/pumni/Sky-Auto-Player/tree/6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7).
These links preserve historical source for review and disposable reproduction;
they grant no authority to run campaigns or publish evidence. Existing
`rt-r3` source/evidence refs, manifests, hashes, and reported statuses remain
unchanged.

| Archived family at immutable source `6c78d7b` |
| --- |
| Shared compare/PlanOnly orchestration and private contract suite: [qualifier](https://github.com/pumni/Sky-Auto-Player/blob/6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7/scripts/qualify_dispatch_core.ps1), [contract suite](https://github.com/pumni/Sky-Auto-Player/blob/6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7/scripts/test_qualify_dispatch_core_contracts.ps1) |
| Branch-pinned builder, profiles, manifest validator, report projection, orchestration, and lifecycle collector: [builder](https://github.com/pumni/Sky-Auto-Player/blob/6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7/scripts/build_dispatch_core_harness.ps1), [profiles](https://github.com/pumni/Sky-Auto-Player/blob/6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7/scripts/dispatch_qualification_profiles.psm1), [manifest](https://github.com/pumni/Sky-Auto-Player/blob/6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7/scripts/dispatch_harness_manifest.psm1), [report](https://github.com/pumni/Sky-Auto-Player/blob/6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7/scripts/dispatch_qualification_report.psm1), [orchestration](https://github.com/pumni/Sky-Auto-Player/blob/6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7/scripts/dispatch_qualification_orchestration.psm1), [collector](https://github.com/pumni/Sky-Auto-Player/blob/6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7/scripts/lib/playback_core_lifecycle_collector.psm1) |
| Campaign-only C0 manifest fixture and pair screen: [C0 fixture](https://github.com/pumni/Sky-Auto-Player/blob/6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7/scripts/fixtures/dispatch-core-c0-b52106b4.manifest.json), [pair screen](https://github.com/pumni/Sky-Auto-Player/blob/6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7/scripts/dispatch_pair_screen.psm1) |
| ChordWidthPilot campaign analyzer and its analyzer-to-Rust campaign test: [Node analyzer](https://github.com/pumni/Sky-Auto-Player/blob/6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7/scripts/analyze_chord_reception.mjs), [Node tests](https://github.com/pumni/Sky-Auto-Player/blob/6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7/scripts/analyze_chord_reception.test.mjs), [Rust serializer round trip](https://github.com/pumni/Sky-Auto-Player/blob/6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7/crates/sky_player/src/bin/acceptance/benchmark_schedule_tests.rs) |
| Branch-bound publication utility and private publication metadata tests: [publisher](https://github.com/pumni/Sky-Auto-Player/blob/6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7/scripts/publish_rt_dispatch_evidence.ps1), [contract](https://github.com/pumni/Sky-Auto-Player/blob/6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7/scripts/lib/evidence_publication_contract.ps1), [tests](https://github.com/pumni/Sky-Auto-Player/blob/6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7/scripts/test_evidence_contracts.ps1) |
| Previous shared native case runner before removing its historical manifest branches: [runner at WP6 start](https://github.com/pumni/Sky-Auto-Player/blob/6c78d7ba7834c2e433a72c7c81d5f6068c05dfc7/scripts/run_native_acceptance_case.ps1) |

The current direct case adapter remains in PowerShell for its existing
DispatchCore and Scheduler no-manifest paths: it uses the repository's default
release acceptance binary, preserves target/foreground/process cleanup and
report-window checks, and retains the independent WinForms ReceiveOnly
observer. The Rust minimal receiver, current Rust scenario and zero-send
lifecycle path, telemetry schemas 25–28, and schema-3 observer compatibility
also remain. The campaign-specific analyzer round trip was retired; the
current receiver and observer remain independent capabilities. The
Authenticode CMS/SPC verifier, signing and credential protections, updater,
release authority, workflows, and hosted gate coverage were not changed.

The deleted qualification family had no current repository caller outside its
own orchestration/tests and no current workflow registration. The publisher's
`rt-r3` P0–P5 source branches and existing evidence refs are historical outputs;
they were inspected and left intact. No outstanding current publication
obligation or consumer was found in tracked source and the reviewed PR #718
history. Publication and pair-screen tooling had no surviving caller, so both
and their private tests were archived. No campaign, receiver, physical input,
or publication was executed. G3 remains **OPEN**; WP7 was held pending further
Leader dispatch at the time of this archive.

## PR #718 Rust-first tooling WP7 archive

The standalone `cpu_contention_load.ps1` helper had no active caller; the live
native case adapter already owns its opt-in inline contention workers. The
standalone helper is preserved at its immutable source
[`059a71eaace83227395adac5a4159b0616c643ff`](https://github.com/pumni/Sky-Auto-Player/blob/059a71eaace83227395adac5a4159b0616c643ff/scripts/cpu_contention_load.ps1).
No native or contention run was performed for WP7.

## PR #718 lean verification WP1 source archive

The historical startup-calibration evidence exporter, prepared-normal audit
alias, offline Issue #666 A/B runner, and website WP1/WP2 evidence runners are
replayable from the immutable [pre-cleanup source at
`28d8577e`](https://github.com/pumni/Sky-Auto-Player/tree/28d8577e8738a78bc4b2406217c9eba895ee1941).
This source snapshot is historical provenance, not current CI or qualification
authority. The original wake-calibration record remains in the [Checkpoint E
snapshot](https://github.com/pumni/Sky-Auto-Player/blob/35aebb64e78d4ec1fcb1665fb3472d3e888ad778/docs/evidence/wake-calibration-qualification-20261018.json).

## Lean release architecture source closeout

WP1–WP4 source implementation was accepted at
[`3a8b04e103e3e76277cb6923afad97ccc519f2b7`](https://github.com/pumni/Sky-Auto-Player/tree/3a8b04e103e3e76277cb6923afad97ccc519f2b7)
against baseline [`ad7adfc`](https://github.com/pumni/Sky-Auto-Player/tree/ad7adfc288a6ea364a8d46fe1df51f14c4b0a760).
The review surface is [PR #716](https://github.com/pumni/Sky-Auto-Player/pull/716), with
[WP1 acceptance](https://github.com/pumni/Sky-Auto-Player/pull/716#issuecomment-7591694620),
[WP2 acceptance / D-WP2-01](https://github.com/pumni/Sky-Auto-Player/pull/716#issuecomment-7592241144),
[WP3 acceptance](https://github.com/pumni/Sky-Auto-Player/pull/716#issuecomment-7592686568),
and the [WP4 evidence report](https://github.com/pumni/Sky-Auto-Player/pull/716#issuecomment-7593447934).
The accepted architecture keeps one release path, ten release jobs, thirteen
CI selectors, historical eight-job recovery and source-bound current ten-job
recovery. Shared identity and metadata operations replace duplicate validation
and write mechanisms; independent evidence and mutation authorization remain.
Guarded curl publication, Windows Authenticode policy seams, and independent
secret-free qualification/cleanup remain intentional. The attempted signing-job
executable-reuse optimization was rejected; no release speedup is claimed.

The temporary work orders are archived at the immutable reviewed source:

| Archived file at `3a8b04e1` | Bytes (reported) | SHA-256 (reported) |
| --- | ---: | --- |
| [Lean release specification](https://github.com/pumni/Sky-Auto-Player/blob/3a8b04e103e3e76277cb6923afad97ccc519f2b7/docs/work-orders/lean-release-spec.md) | 16,553 | `fcf850388c0a8b41db99902a725aca71edfff7efea1e4605e5dc44a058c37a7e` |
| [Lean release implementation plan](https://github.com/pumni/Sky-Auto-Player/blob/3a8b04e103e3e76277cb6923afad97ccc519f2b7/docs/work-orders/lean-release-implementation-plan.md) | 15,690 | `da65a293b702890c6acef82ea537e29af75a04d10e81223d4367280d249b3947` |

The earlier [hosted run 48591786788](https://github.com/pumni/Sky-Auto-Player/actions/runs/48591786788)
at `e59ff515` passed Linux subprocess, disposable-key signing, packaged NSIS,
updater fixture, release contract, static/actionlint, Rust and desktop security
jobs. Its Windows format failure was addressed in `3a8b04e1`.
[Run 48597190159](https://github.com/pumni/Sky-Auto-Player/actions/runs/48597190159)
at the reviewed source had a confirmed website OSV failure on css-what 7.0.0
(three advisories, fixed version reported as 8.1.0), also present in
[baseline CI](https://github.com/pumni/Sky-Auto-Player/actions/runs/48569288136).
Local full check all remains incomplete (missing cargo-audit and local
desktop CRLF formatting); the local Rust and release self-test checks passed
within their reported revision scope. Final exact-head CI, local full check
and explicit owner approval remain required. No production release, recovery
dispatch or metadata write was performed. This archive is source closeout,
not qualification, merge or release authorization.

Current policy lives in [Release authority](v4-release-authority.md),
[Release execution topology](v4-release-execution-topology.md),
[Updater key custody](v4-updater-key-custody.md), and
[CI validation topology](ci-validation-topology.md).

## Lean native input engine final source closeout

Leader Review 05 accepted WP1–WP5/WP5-R within their evidence scope, froze
production architecture and tuning, accepted hosted packaged qualification at
the reviewed source, and accepted WP6 feasibility while keeping native
execution blocked and G3 open. The bounded Dispatch 06 source closeout was
authorized by [Leader Review 05 / Dispatch 06](https://github.com/pumni/Sky-Auto-Player/pull/713#issuecomment-7502849205),
following the [Dispatch 05 authorization](https://github.com/pumni/Sky-Auto-Player/pull/713#issuecomment-7500481287)
and [exact-SHA Dispatch 05 handoff](https://github.com/pumni/Sky-Auto-Player/pull/713#issuecomment-7502270039).
The final source closeout and its revision-bound evidence are recorded in the
[immutable native input-engine archive](#lean-native-input-engine-evidence-archive),
including Dispatch 05, Dispatch 06, Dispatch 07 and the accepted WP5 evidence.
The derived CSV records remain bound to their original source. Their
measurements do not establish a native
SendInput speedup, receiver improvement, G3 qualification, or merge readiness.

The completed temporary SPEC and implementation plan were removed from the
active docs tree after closeout. Their immutable source is reviewed commit
[`af9b4b9ed676c0c94d743f697498956338f73d06`](https://github.com/pumni/Sky-Auto-Player/tree/af9b4b9ed676c0c94d743f697498956338f73d06),
which also anchors the accepted hosted package evidence in run
[`47964546339`](https://github.com/pumni/Sky-Auto-Player/actions/runs/47964546339).
That run verified the hosted installer and updater sidecar; its artifact was
not downloaded or re-hashed by the Leader. This hosted evidence is distinct
from the incomplete local unsigned installer record in Dispatch 05. The
subsequent exact-HEAD closeout uses the existing hosted PR lane; its current
status is recorded in the Dispatch 06 handoff without waiting for completion.

| Archived file at `af9b4b9` source | Bytes | SHA-256 |
| --- | ---: | --- |
| [Lean native input engine SPEC](https://github.com/pumni/Sky-Auto-Player/blob/af9b4b9ed676c0c94d743f697498956338f73d06/docs/lean-native-input-engine-spec.md) | 19,448 | `A98563784621E000A8747AD0F3BEFDFE1A54C0F1DCFF2DD9542033070D1320F2` |
| [Lean native input engine implementation plan and dispatches](https://github.com/pumni/Sky-Auto-Player/blob/af9b4b9ed676c0c94d743f697498956338f73d06/docs/lean-native-input-engine-implementation-plan.md) | 25,981 | `4F0B5BC8B80F3F76EB70E743C68C4EA0DB88B8F48B50025B9275534DE50CB1C` |

The plan and SPEC are archival provenance, not active requirements or
qualification authority. Current timing, scheduling, lifecycle, security and
native qualification requirements remain in [Playback engine](playback-engine.md),
[Playback verification](playback-verification.md) and
[Security policy](../SECURITY.md). WP6 native execution remains blocked pending
the Owner's separately scoped decision; source acceptance is not G3 or merge
readiness.

## Lean native input engine Dispatch 03 campaign archive

Dispatch 04 removed the completed Dispatch 03 measurement reports and bulky
WP1-R projections from the active evidence directory after deriving corrected
paired summaries from their existing raw runs. The original records remain
immutable at reviewed source commit
[`03c0bef132fe2c9bbc39c22146d13e718b9e9d95`](https://github.com/pumni/Sky-Auto-Player/tree/03c0bef132fe2c9bbc39c22146d13e718b9e9d95),
which was the accepted WP3/WP4 baseline. The immutable
[Dispatch 04 closeout](#lean-native-input-engine-evidence-archive) records the
metric correction, derived artifacts, and provenance limits. These
historical campaign results are not native qualification or current-source
performance claims.

| Archived file at `03c0bef1` source | Bytes | SHA-256 |
| --- | ---: | --- |
| [WP1 evidence report](https://github.com/pumni/Sky-Auto-Player/blob/03c0bef132fe2c9bbc39c22146d13e718b9e9d95/docs/evidence/lean-native-input-engine/WP1.md) | 40,958 | `279E4BD49A2C982D4F420A907CF030436B81827A634113E4A36B821C3268C2E5` |
| [WP1-R external artifact manifest](https://github.com/pumni/Sky-Auto-Player/blob/03c0bef132fe2c9bbc39c22146d13e718b9e9d95/docs/evidence/lean-native-input-engine/WP1-R-external-artifact-manifest.json) | 16,164 | `D64B1DA4B302C2C8738CC98609885A9227C711F7481FB74F55F140DCEBFB7111` |
| [WP1-R foreground summary](https://github.com/pumni/Sky-Auto-Player/blob/03c0bef132fe2c9bbc39c22146d13e718b9e9d95/docs/evidence/lean-native-input-engine/WP1-R-foreground-summary.json) | 8,801 | `3165561CD68E9EA0D6C61216462C437D01423224E323F3E4181DAB5B3E08813A` |
| [WP1-R representative samples](https://github.com/pumni/Sky-Auto-Player/blob/03c0bef132fe2c9bbc39c22146d13e718b9e9d95/docs/evidence/lean-native-input-engine/WP1-R-representative-samples.json) | 6,192 | `B3FD6F901B2B86AF1D3170FBD0574955D017A68A7DAA415D6F5B2AB459B30877` |
| [WP1-R worker summary](https://github.com/pumni/Sky-Auto-Player/blob/03c0bef132fe2c9bbc39c22146d13e718b9e9d95/docs/evidence/lean-native-input-engine/WP1-R-worker-summary.json) | 212,878 | `93305DD0F2C6C4ED77AC4AB0E524D08CBD93FAD793C852609560A2A3B0271C5D` |
| [WP3/WP4 report](https://github.com/pumni/Sky-Auto-Player/blob/03c0bef132fe2c9bbc39c22146d13e718b9e9d95/docs/evidence/lean-native-input-engine/WP3-WP4.md) | 15,896 | `79B48E02C3696BDA242B40690737DEC0ECC034A0B117945217049BB183F198D3` |

## Native input lifecycle experimental archive

Leader Review 06 archived the experimental `NativeInputLifecycleV1` profile at
the immutable [reviewed source commit
`c8390ed8`](https://github.com/pumni/Sky-Auto-Player/tree/c8390ed8b5a2a16e8176b7b6a19d6f5679074c87)
and its [Issue #708 handoff](https://github.com/pumni/Sky-Auto-Player/issues/708#issuecomment-7358474387).
Dispatch 07 removed the campaign-only profile and its active qualification
branches from the live tree. The archived source and issue projections record
PlanOnly/preflight evidence only: Leader review checked consistency of the 86
published preflight records; native execution remains `NOT RUN`, G3 remains
`OPEN`, and the records do not qualify native timing or gameplay.

The temporary design and research files are preserved at that immutable source
revision:

| Archived file at `c8390ed8` | Bytes | SHA-256 |
| --- | ---: | --- |
| [Native input lifecycle specification](https://github.com/pumni/Sky-Auto-Player/blob/c8390ed8b5a2a16e8176b7b6a19d6f5679074c87/docs/native-input-lifecycle-spec.md) | 36,009 | `451585C2F548425AF1DFD1C14C45BEB94A367179CEFA41CF024EAA94AC1FED70` |
| [Native input lifecycle implementation plan and work orders](https://github.com/pumni/Sky-Auto-Player/blob/c8390ed8b5a2a16e8176b7b6a19d6f5679074c87/docs/native-input-lifecycle-implementation-plan.md) | 22,340 | `CBDD87E6B4FE766B1F22DBA7B09C61E4977069B11C6CABF9B1DBD97765B24EEA` |
| [Native input lifecycle research readiness](https://github.com/pumni/Sky-Auto-Player/blob/c8390ed8b5a2a16e8176b7b6a19d6f5679074c87/docs/native-input-lifecycle-research-readiness.md) | 19,954 | `0421F6C13594D50123C04EA5B6C8A753FE44B767C41622209D92B665B940AFC5` |

The review inputs are the [binding Leader Review 06 / Dispatch 07
order](https://github.com/pumni/Sky-Auto-Player/issues/708#issuecomment-7358855495)
and the [bounded source handoff](https://github.com/pumni/Sky-Auto-Player/issues/708#issuecomment-7358474387).
Published sanitized projections remain in the [PlanOnly plan, parts
1](https://github.com/pumni/Sky-Auto-Player/issues/708#issuecomment-7358343061),
[2](https://github.com/pumni/Sky-Auto-Player/issues/708#issuecomment-7358357586),
and [3](https://github.com/pumni/Sky-Auto-Player/issues/708#issuecomment-7358358751);
the [preflight results, parts
1](https://github.com/pumni/Sky-Auto-Player/issues/708#issuecomment-7358359742)
and [2](https://github.com/pumni/Sky-Auto-Player/issues/708#issuecomment-7358360904);
and [build provenance / authored-stream parity](https://github.com/pumni/Sky-Auto-Player/issues/708#issuecomment-7358361866).
These projections are revision-bound evidence; current production cleanup
behavior and verification guidance remain in
[playback-engine.md](playback-engine.md) and
[playback-verification.md](playback-verification.md).

## Test reliability and verification records

The temporary [SPEC](https://github.com/pumni/Sky-Auto-Player/blob/e48a224b2a40af0395faef23a4a2052db2515e28/docs/test-verification-spec.md)
and [implementation plan](https://github.com/pumni/Sky-Auto-Player/blob/46c2d0ddca299dc0f5f972bc0b721eee7af78c94/docs/test-verification-implementation-plan.md)
are archived with the [issue #691 work orders](https://github.com/pumni/Sky-Auto-Player/issues/691)
and the [final TR5 dispatch](https://github.com/pumni/Sky-Auto-Player/issues/691#issuecomment-7250955831).
The [TR5 verification report](#test-verification-evidence-archive) records
qualification scope, dispositions, and remaining risks. Current rules
live in [CI validation topology](ci-validation-topology.md),
[desktop tooling](desktop-tooling.md), and the scoped agent guides. The archive
records the implementation handoff. Final acceptance remains with the Leader
and the owner.

## Source architecture consolidation records

The leader-led source architecture program's temporary SPEC, implementation
plan, and WP1–WP5 reports are preserved at their immutable source commits
below. The final WP5 correction and WP6 dispatch is Section 17 of the plan at
[`a2a0dd39a560e8f54b34981ec17c7f6d2b9d4eb0`](https://github.com/pumni/Sky-Auto-Player/blob/a2a0dd39a560e8f54b34981ec17c7f6d2b9d4eb0/docs/source-architecture-implementation-plan.md#17-leader-review-of-wp5-and-final-correction--wp6-dispatch),
authorized by [issue #689, comment 7236865015](https://github.com/pumni/Sky-Auto-Player/issues/689#issuecomment-7236865015).
The cumulative review surface is [PR #690](https://github.com/pumni/Sky-Auto-Player/pull/690).

The active architecture and source-organization conventions live in
[architecture.md](architecture.md); current validation responsibilities live
in [CI validation topology](ci-validation-topology.md) and
[Rust toolchain policy](rust-toolchain-policy.md). These archived plans and
reports are revision-bound provenance, not current contracts or final
qualification. Current WP5 correction results, WP6 gate evidence, and remaining
proof status are recorded in the archived [WP6 final acceptance](#source-architecture-evidence-archive);
antivirus retirement under Owner Decision D23 is recorded in the archived
[antivirus retirement acceptance](#source-architecture-evidence-archive)
(superseding the antivirus-specific gates of the archived SPEC, plan, and WP6 matrix,
and archiving the temporary [Antivirus retirement work order](https://github.com/pumni/Sky-Auto-Player/blob/ebbbe22ee620e00edb60a86ce7ae3cf2322c4787/docs/antivirus-retirement-work-order.md)
at immutable commit `ebbbe22ee620e00edb60a86ce7ae3cf2322c4787`).
Leader and Owner acceptance remain pending.

| Archived file at immutable source | Bytes | SHA-256 |
| --- | ---: | --- |
| [Source architecture SPEC v0.2](https://github.com/pumni/Sky-Auto-Player/blob/bf3a95b0ac69729b9698c4044203c1db032c9216/docs/source-architecture-spec.md) | 43,525 | `DD267DB28E7F996EAF37DC5B295DA61C7A668C793065C275562A71592EE737FF` |
| [Implementation plan, including binding Section 17](https://github.com/pumni/Sky-Auto-Player/blob/a2a0dd39a560e8f54b34981ec17c7f6d2b9d4eb0/docs/source-architecture-implementation-plan.md) | 89,284 | `2477A3BB70CF436FFFCC53B0604E224A82AED207A498BF13362D9DD0589C46B5` |
| [WP1 baseline evidence](https://github.com/pumni/Sky-Auto-Player/blob/8a4eb58e253ab9249c9abab902385c81567fb694/docs/evidence/source-architecture/WP1-baseline.md) | 34,463 | `5CB100982EE4F87AA750286F83E28C409A035E498C0440098040E1EE639B290C` |
| [WP2 correction evidence](https://github.com/pumni/Sky-Auto-Player/blob/a559a21b1af4c798df1de033f9f26125875e1635/docs/evidence/source-architecture/WP2-correction.md) | 6,497 | `FF3E046AAE08227E4A5C1BDDA4B151948488320A74CCFDB9B1EDEF5C389D1BAC` |
| [WP2 workspace cutover evidence](https://github.com/pumni/Sky-Auto-Player/blob/5ab946ddffd101fc6f8ea5a9fa2127118a40f57f/docs/evidence/source-architecture/WP2-workspace-cutover.md) | 14,094 | `473D9E53B67F96286E0213409BA0E4D3AEFF5A281EB65694C9B5DC416EDE38F5` |
| [WP3 manifest consolidation evidence](https://github.com/pumni/Sky-Auto-Player/blob/a559a21b1af4c798df1de033f9f26125875e1635/docs/evidence/source-architecture/WP3-manifest-consolidation.md) | 10,276 | `045E054571F5B523BEA43A7D00625C1F3B9939FE4617D03AEC5B33E28878DB6C` |
| [WP4 source organization evidence](https://github.com/pumni/Sky-Auto-Player/blob/eef1024493ee23b5ca420d5b981edb354ea4b9ef/docs/evidence/source-architecture/WP4-source-organization.md) | 12,913 | `881673002B92C65FE5E4E37B070E89AA3776809A07C60B3CAE52787F6E6DAF67` |
| [WP5 targeted consolidation evidence](https://github.com/pumni/Sky-Auto-Player/blob/4b1d4dd2e10b7dda6ab3d54ca2a7fe4e5156b471/docs/evidence/source-architecture/WP5-targeted-consolidation.md) | 15,080 | `AF4AF731908FFBF689BBBD6749154489798E7D5A63976A3571AC740D8D8EF515` |

## Hold-only dispatch simplification work order

The PR #686 implementation work order is preserved at immutable reviewed W3 source
[`886a7769b59eea656d0aa8bd035fedb26f7a750f`](https://github.com/pumni/Sky-Auto-Player/tree/886a7769b59eea656d0aa8bd035fedb26f7a750f).
The active architecture contracts are [playback-engine.md](playback-engine.md),
[song-planning.md](song-planning.md), and [playback-verification.md](playback-verification.md).
The [archived work order](https://github.com/pumni/Sky-Auto-Player/blob/886a7769b59eea656d0aa8bd035fedb26f7a750f/docs/hold-only-dispatch-work-order.md)
and [PR #686](https://github.com/pumni/Sky-Auto-Player/pull/686) retain the staged leader
decisions, mock evidence and [W4-P integration requirements](https://github.com/pumni/Sky-Auto-Player/pull/686#issuecomment-7209243514).
The W1–W3 architecture has been accepted; final Windows verification and native
qualification remain outstanding. Archiving this implementation plan does not
grant native execution, merge, or release approval.

## Completion-anchored pulse engine work order

The completed PR #685 temporary branch work order was archived during final closeout of
`refactor/completion-anchored-pulse-engine` after Leader acceptance of the exploratory
ReceiveOnly D1–D3 checkpoints (`#issuecomment-7191567834`). Its immutable source is the
reviewed research commit
[`ffaec3266d9f11d82db8ed86bfe2a8d6fda429bd`](https://github.com/pumni/Sky-Auto-Player/tree/ffaec3266d9f11d82db8ed86bfe2a8d6fda429bd).
Active contracts live in [architecture.md](architecture.md), [playback-engine.md](playback-engine.md),
[song-planning.md](song-planning.md), and [playback-verification.md](playback-verification.md).
This archive entry records historical provenance only and does not grant merge, release, or
native execution authorization.

| Archived file at `ffaec326` source | Bytes | SHA-256 |
| --- | ---: | --- |
| [Completion-anchored pulse engine work order](https://github.com/pumni/Sky-Auto-Player/blob/ffaec3266d9f11d82db8ed86bfe2a8d6fda429bd/docs/work-orders/completion-anchored-pulse-engine.md) | 23,813 | `B0EE302ADA25AF52D0E58B73C5F9F00E14783CA79AA60679DD6623C46C12E7EA` |

## Graphite 2.0 desktop workbench redesign records

The completed Graphite 2.0 design specification and execution plan were removed from the active
docs tree during final closeout of PR #684. Their immutable source is the reviewed integrated
B-R1 + Wave C commit
[`4a87b7d18b2892815e67274bb51bb928053a1447`](https://github.com/pumni/Sky-Auto-Player/tree/4a87b7d18b2892815e67274bb51bb928053a1447).
Active workbench appearance, layout, motion, admission, and regression contracts live in
[desktop-workbench.md](desktop-workbench.md), and current visual captures live in
[docs/ui/current/manifest.json](ui/current/manifest.json). PR #684 retains the wave review
decisions, D07 admission dossier, and final closeout handoff.

| Archived file at `4a87b7d1` source | Bytes | SHA-256 |
| --- | ---: | --- |
| [Graphite 2.0 design specification](https://github.com/pumni/Sky-Auto-Player/blob/4a87b7d18b2892815e67274bb51bb928053a1447/docs/ui/graphite-2.0-design-spec.md) | 41,554 | `064C2B4B21F6F3CED98C80165F87F7EB71DBCF0CD5A739C1665C32A3A4991580` |
| [Graphite 2.0 execution plan](https://github.com/pumni/Sky-Auto-Player/blob/4a87b7d18b2892815e67274bb51bb928053a1447/docs/ui/graphite-2.0-execution-plan.md) | 23,174 | `3261388EF95D3CCBA68BCDA9C0603B31F95AA54D98DED3034658053C5C7F6FDD` |

The completed Graphite Settings refinement specification (S01–S08 + S-R1) was archived during final
closure of PR #684 after Agent Leader acceptance ([S-R1 work order](https://github.com/pumni/Sky-Auto-Player/pull/684#issuecomment-7173914339),
[S-R1 acceptance](https://github.com/pumni/Sky-Auto-Player/pull/684#issuecomment-7174620620)). Active
Settings contracts remain in [desktop-workbench.md](desktop-workbench.md).

| Archived file at `cc0f7082` source | Bytes | SHA-256 |
| --- | ---: | --- |
| [Graphite Settings — Clean Preferences v1.0](https://github.com/pumni/Sky-Auto-Player/blob/cc0f7082cf5484b77ac40a0c11f9d28ee0bf01d0/docs/ui/graphite-settings-spec.md) | 20,456 | `5F589236A9523CC17D330E728ECA5199F4F013EAC04351DCEAED30397EC547D7` |

## Desktop UI modernization WP1/WP2 records

The completed campaign work order, migration ledger, WP2 report, and large evidence captures were
removed from the active docs tree during WP3. Their immutable source is the reviewed WP2 commit
[`b7387d1a89a80f6f9f0c16c91825b5fb7632bca6`](https://github.com/pumni/Sky-Auto-Player/tree/b7387d1a89a80f6f9f0c16c91825b5fb7632bca6).
The report contains the comparative browser profiles and their limits; those runs are reused as
revision-bound evidence and do not qualify native timing. D13 supersedes D12: the former absolute
bundle ceilings and percentage threshold are historical only, and bundle size is now advisory.

| Archived file at WP2 source | Bytes | SHA-256 |
| --- | ---: | --- |
| [Modernization work order](https://github.com/pumni/Sky-Auto-Player/blob/b7387d1a89a80f6f9f0c16c91825b5fb7632bca6/docs/ui/modernization-work-order.md) | 30,467 | `CDF408F873C2F13044D62495D78F6AFFC0446F099AAD46B5F0C68EC3E1A7DA7B` |
| [WP1-R1 migration ledger](https://github.com/pumni/Sky-Auto-Player/blob/b7387d1a89a80f6f9f0c16c91825b5fb7632bca6/docs/ui/wp1-r1-coverage-migration.md) | 9,976 | `77904D8F142DEA123B816A6CB225455321575CE2B61E2B4C5370B52233A185A3` |
| [WP2 evidence report](https://github.com/pumni/Sky-Auto-Player/blob/b7387d1a89a80f6f9f0c16c91825b5fb7632bca6/docs/ui/evidence/wp2/README.md) | 10,751 | `AA86691DA4AF134368D1C74537F469809B80A1E5BA815DBE942AB8113B2D907D` |
| [Expanded visual evidence ZIP](https://github.com/pumni/Sky-Auto-Player/blob/b7387d1a89a80f6f9f0c16c91825b5fb7632bca6/docs/ui/evidence/wp2/expanded-visual-evidence.zip) | 1,644,182 | `56665FD72943A05302F4349B0362275CFC34A7AFA757597DD79A19892D0351E6` |
| [Candidate startup profile](https://github.com/pumni/Sky-Auto-Player/blob/b7387d1a89a80f6f9f0c16c91825b5fb7632bca6/docs/ui/evidence/wp2/d12-wp2-candidate-startup.json) | 114,611 | `FBD28321BC626E864B16CE2C1B55D89D4329E5D2C80C791BFB00FA9CF90791E1` |
| [Browser profile baseline](https://github.com/pumni/Sky-Auto-Player/blob/b7387d1a89a80f6f9f0c16c91825b5fb7632bca6/docs/ui/evidence/wp2/wp2-browser-profile-baseline.json) | 24,033 | `FEEC2CE4AB0FFD45684189FE999DD2ADB012BF50A8CCFFC2A81ECFBE7EC76195` |
| [Browser profile candidate](https://github.com/pumni/Sky-Auto-Player/blob/b7387d1a89a80f6f9f0c16c91825b5fb7632bca6/docs/ui/evidence/wp2/wp2-browser-profile-candidate.json) | 24,672 | `CED07DEAEA5CE2D525B9897FA03B8DA07177CFB45B185C0AF86768E2840328FE` |

The WP2 comparison used Windows 11, Node 24.21, Chromium 156.0.8078.4, a 1366×768 CSS viewport,
DPR 1, deterministic mock data, and production Vite preview. It used one warm-up and ten measured
fresh contexts for browser profiles and five interaction samples. At source `c016`, shell-ready
p50/p95 was 392.2/515.8 ms versus 469.3/541.2 ms at baseline `96de`; initial loaded JS was
252,140 encoded bytes (+0.83%) and 807,590 decoded bytes (+0.82%). Frame interval p50/p95 stayed
near 16.7/33.3 ms. These comparative browser samples are reused for WP3; they are not native
Windows timing claims. The WP2 report's raw Axe reports remain active in `docs/ui/evidence/wp2/`
for the D11 regression record.

The completed PR #679 release-gap removal work order is archived at [main merge b69e4ad](https://github.com/pumni/Sky-Auto-Player/blob/b69e4ad219689049df8fb97e9a50ef11a751397f/docs/playback-remove-release-gap-plan.md). It is provenance, not current authorization or a live plan. Current contracts are [playback engine](playback-engine.md), [song planning](song-planning.md), and [playback verification](playback-verification.md).

The executed playback-core redesign plan is retained only at its immutable
source revision: [plan at
d275398ee97b73cbbead1d47b0e825774160fa6e](https://github.com/pumni/Sky-Auto-Player/blob/d275398ee97b73cbbead1d47b0e825774160fa6e/docs/playback-core-redesign-plan.md).
It is provenance, not a current contract.

The executed dispatch redesign plan for PR #670 is retained only at its immutable
source revision: [plan at
2eee386a707f797316e54627f35b71e668718a6c](https://github.com/pumni/Sky-Auto-Player/blob/2eee386a707f797316e54627f35b71e668718a6c/docs/dispatch-redesign-plan.md).
Active invariants and runbook procedures are consolidated into
[playback-engine.md](playback-engine.md) and
[playback-verification.md](playback-verification.md).

Archived records are revision-bound and are not qualification evidence for
current source. Browse the pinned trees when an original report or dataset is
needed.

- **Dispatch-session and Issue #666 evidence before archival cleanup:** the
  [immutable evidence snapshot at `f5539695400a19e80381f6fd9f6d557b8c8d2b85`](https://github.com/pumni/Sky-Auto-Player/tree/f5539695400a19e80381f6fd9f6d557b8c8d2b85/docs/evidence)
  contains the reports and supporting records removed from the active docs tree.
  It is revision-bound historical material, not qualification evidence for
  current source.

- **Retired release and built-in catalog ADR sources at Checkpoint F:**
  [ADR-0007](https://github.com/pumni/Sky-Auto-Player/blob/0421b5e2d81b1a89e95c43706385cee77a7c0b12/docs/adr/ADR-0007-single-repository-v4-release-architecture.md),
  [ADR-0008](https://github.com/pumni/Sky-Auto-Player/blob/0421b5e2d81b1a89e95c43706385cee77a7c0b12/docs/adr/ADR-0008-v4-builtin-song-catalog.md),
  and [ADR-0009](https://github.com/pumni/Sky-Auto-Player/blob/0421b5e2d81b1a89e95c43706385cee77a7c0b12/docs/adr/ADR-0009-v4-github-latest-policy.md).
  Current release requirements are in [release authority](v4-release-authority.md);
  current catalog identity and membership requirements are in the
  [Library V1 contract](library-v1-contract.md).

- [Earlier docs and issue evidence](https://github.com/pumni/Sky-Auto-Player/tree/41ef5335f4f4a357c7160b782b00b0d576586ec2/docs)
- [Issue #646 qualification, including FINAL-RT-R5](https://github.com/pumni/Sky-Auto-Player/tree/fcf8fcf87bd3215c110039185ece535516191aaf/evidence/dispatch-core-646)
- [Issue #646 pinned baseline qualification snapshot](https://github.com/pumni/Sky-Auto-Player/tree/536f7fb2a7f1e180684e0211c26bef22d6ee1b77/evidence/dispatch-core-646)
- [Retired scheduler ADRs](https://github.com/pumni/Sky-Auto-Player/tree/536f7fb2a7f1e180684e0211c26bef22d6ee1b77/docs/adr)
- [Previous native playback test parity record](https://github.com/pumni/Sky-Auto-Player/blob/fcf8fcf87bd3215c110039185ece535516191aaf/docs/evidence/issue-540-native-playback-test-parity.json)
- **Retired engineering and UI audit snapshots at the Checkpoint D revision:**
  [Tauri development warnings audit](https://github.com/pumni/Sky-Auto-Player/blob/3ed063b45fc546fb687437b433678c33b9ba50d8/docs/TAURI_DEV_WARNINGS_AUDIT.md),
  [desktop UI audit](https://github.com/pumni/Sky-Auto-Player/blob/3ed063b45fc546fb687437b433678c33b9ba50d8/docs/ui/desktop-ui-audit-2026-11.md),
  and [workbench clarity QA](https://github.com/pumni/Sky-Auto-Player/blob/3ed063b45fc546fb687437b433678c33b9ba50d8/docs/ui/workbench-clarity-qa.md).
- **Superseded transitional ADR snapshots at the Checkpoint D revision:**
  [ADR-0002](https://github.com/pumni/Sky-Auto-Player/blob/3ed063b45fc546fb687437b433678c33b9ba50d8/docs/adr/ADR-0002-tauri-desktop-ui.md),
  [ADR-0003](https://github.com/pumni/Sky-Auto-Player/blob/3ed063b45fc546fb687437b433678c33b9ba50d8/docs/adr/ADR-0003-rust-first-clean-architecture.md),
  and [ADR-0005](https://github.com/pumni/Sky-Auto-Player/blob/3ed063b45fc546fb687437b433678c33b9ba50d8/docs/adr/ADR-0005-rust-xtask-release.md).
- **Signing, numeric compatibility, and release evidence snapshots at the Checkpoint D revision:**
  [hosted signing proof](https://github.com/pumni/Sky-Auto-Player/blob/3ed063b45fc546fb687437b433678c33b9ba50d8/docs/v4-hosted-signing-proof.md),
  [song numeric compatibility inventory](https://github.com/pumni/Sky-Auto-Player/blob/3ed063b45fc546fb687437b433678c33b9ba50d8/docs/song-numeric-compatibility.md),
  and [release execution topology with deployed v4.2.0 evidence](https://github.com/pumni/Sky-Auto-Player/blob/3ed063b45fc546fb687437b433678c33b9ba50d8/docs/v4-release-execution-topology.md).
- **Published v4.3.0 release and source snapshots:** Published notes remain at [GitHub Releases](https://github.com/pumni/Sky-Auto-Player/releases/tag/v4.3.0). Checkpoint E source snapshots include the [root changelog](https://github.com/pumni/Sky-Auto-Player/blob/35aebb64e78d4ec1fcb1665fb3472d3e888ad778/CHANGELOG.md), [wake-calibration qualification JSON](https://github.com/pumni/Sky-Auto-Player/blob/35aebb64e78d4ec1fcb1665fb3472d3e888ad778/docs/evidence/wake-calibration-qualification-20261018.json), [JSON checksum](https://github.com/pumni/Sky-Auto-Player/blob/35aebb64e78d4ec1fcb1665fb3472d3e888ad778/docs/evidence/wake-calibration-qualification-20261018.json.sha256), and [v4.3.0 source notes](https://github.com/pumni/Sky-Auto-Player/blob/35aebb64e78d4ec1fcb1665fb3472d3e888ad778/docs/releases/v4.3.0.md).

## PR #714 workload-driven playback closeout

WP3 archived the completed SPEC and implementation work order after source
closeout. Their immutable source is accepted WP2 commit
[`4b6cc7f8cd1d0eeb958d447a36eb4feb07dbfc57`](https://github.com/pumni/Sky-Auto-Player/tree/4b6cc7f8cd1d0eeb958d447a36eb4feb07dbfc57)
and the [binding Leader Review 02R / Dispatch 03](https://github.com/pumni/Sky-Auto-Player/pull/714#issuecomment-7560473655).
The files are planning provenance, not active requirements:

| Archived file at `4b6cc7f` source | Bytes | SHA-256 |
| --- | ---: | --- |
| [Lean playback SPEC](https://github.com/pumni/Sky-Auto-Player/blob/4b6cc7f8cd1d0eeb958d447a36eb4feb07dbfc57/docs/work-orders/sky-lean-playback-spec.md) | 23,736 | `2c2f53f0db3e43efe13dec5ce5a1c9ad7a9c7ee468e1bf831fc3149d0ee4cd26` |
| [Lean playback implementation plan and dispatches](https://github.com/pumni/Sky-Auto-Player/blob/4b6cc7f8cd1d0eeb958d447a36eb4feb07dbfc57/docs/work-orders/sky-lean-playback-implementation-plan.md) | 20,479 | `cf4de09488090578a89b5f48e9c91c4beda573edafec529a2e0354f2165f646f` |

The completed campaign's generator, report and two normalized mock snapshots
are archived at immutable accepted source
[`642b9a81987d2c84d8d6098945fd243aa64b8f3f`](https://github.com/pumni/Sky-Auto-Player/tree/642b9a81987d2c84d8d6098945fd243aa64b8f3f)
(tree `b76b79beecc3b8a5257ebd67e2b294d57c877b93`). They are not live tools,
fixtures, or current qualification instructions.

| Archived file at `642b9a8` source | Bytes | SHA-256 | Git blob |
| --- | ---: | --- | --- |
| [pr714_planner_corpus.rs](https://github.com/pumni/Sky-Auto-Player/blob/642b9a81987d2c84d8d6098945fd243aa64b8f3f/crates/sky_app_core/examples/pr714_planner_corpus.rs) | 11352 | `8cf30f15d090b0bed5abbb78e4fefc3fd8229a1ae921aadaa705a4e0f4dd33a0` | `88815489b2b1a9c656bad8b6dbf13e6207512037` |
| [pr714-wp3.md](https://github.com/pumni/Sky-Auto-Player/blob/642b9a81987d2c84d8d6098945fd243aa64b8f3f/docs/evidence/lean-native-playback/pr714-wp3.md) | 26520 | `05271ac0255bec8c461bdcf7764752caaf0fcb1b1a3b5a556968c4930d54dbac` | `c974bbd13f41859644e6205085ca30e12537eaa8` |
| [pr714-lifecycle-normalized.json](https://github.com/pumni/Sky-Auto-Player/blob/642b9a81987d2c84d8d6098945fd243aa64b8f3f/docs/evidence/lean-native-playback/pr714-lifecycle-normalized.json) | 4339 | `7d63778a8bbd59bf42c43f9db033f31fff0330b8177545b3ec2803e99284ac58` | `84190a0d6ba8de6a3a23ca489f1942582848d0dd` |
| [pr714-lifecycle-normalized-wp3-closeout.json](https://github.com/pumni/Sky-Auto-Player/blob/642b9a81987d2c84d8d6098945fd243aa64b8f3f/docs/evidence/lean-native-playback/pr714-lifecycle-normalized-wp3-closeout.json) | 4339 | `7953a2995486405ca38eeaab406f760ac51222ce704744e8ff89668e98a2f1c0` | `fd37837cf251c2709b96433d7c501e747d76a221` |

The [final handoff](https://github.com/pumni/Sky-Auto-Player/pull/714#issuecomment-7568787073),
[Leader source acceptance](https://github.com/pumni/Sky-Auto-Player/pull/714#issuecomment-7569005347),
and [architecture audit / archive decision](https://github.com/pumni/Sky-Auto-Player/pull/714#issuecomment-7569371897)
record the scope and limitations. The corrected corpus comparison reported
153 songs × 10 profiles (1,530 records, 18 fields, zero mismatches), with
79,174 onset groups and 133,012 physical key generations per profile.
The normalized lifecycle evidence used deterministic mocks with zero native
SendInput calls. Local canonical verification and
[hosted CI](https://github.com/pumni/Sky-Auto-Player/actions/runs/48425851374)
passed at `642b9a8`, before this archive cleanup. These results are
revision-bound, not proof of native latency, receiver accuracy, or qualification.
To reproduce the campaign, retrieve the pinned generator and report above
into disposable checkouts and follow the archived report's evidence-only
overlay and normalization instructions.

Current timing, safety, and native qualification authority remain in
[playback-engine.md](playback-engine.md),
[playback-verification.md](playback-verification.md), and
[SECURITY.md](../SECURITY.md). Native input, ReceiveOnly, and gameplay remain
**NOT RUN**; G3 remains **OPEN**. The archive grants no execution,
merge, or release authorization.

## PRs #687, #706, #712 and #718 — completed work-order archives

These coordination documents were removed from the active tree after their
source PRs merged. Each link below is the exact B0 file, preserved as immutable
historical source; the six blobs total 150,835 bytes. They are not current
instructions, product contracts, or qualification authority. Current song-audit,
listening and provenance guidance is in
[Library V1](library-v1-contract.md#song-audit-and-candidate-review);
historical curation artifacts are in the
[song curation evidence archive](#song-curation-evidence-archive).
desktop behavior remains in [the Workbench contract](desktop-workbench.md),
and native qualification remains governed by [the playback runbook](playback-verification.md)
(G3 **OPEN / NOT RUN**).

| Merged PR | Archived document at B0 | Bytes |
| --- | --- | ---: |
| [#687](https://github.com/pumni/Sky-Auto-Player/pull/687) | [Catalog and global-search work order](https://github.com/pumni/Sky-Auto-Player/blob/b0e741d8b793b9fdb0e271396d1f88a2749f5cae/docs/work-orders/pr-687-catalog-and-global-search.md) | 19,572 |
| [#706](https://github.com/pumni/Sky-Auto-Player/pull/706) | [Modern Workbench plan](https://github.com/pumni/Sky-Auto-Player/blob/b0e741d8b793b9fdb0e271396d1f88a2749f5cae/docs/work-orders/modern-workbench-plan.md) | 30,443 |
| [#706](https://github.com/pumni/Sky-Auto-Player/pull/706) | [Modern Workbench specification](https://github.com/pumni/Sky-Auto-Player/blob/b0e741d8b793b9fdb0e271396d1f88a2749f5cae/docs/work-orders/modern-workbench-spec.md) | 21,768 |
| [#712](https://github.com/pumni/Sky-Auto-Player/pull/712) | [Website refactor specification](https://github.com/pumni/Sky-Auto-Player/blob/b0e741d8b793b9fdb0e271396d1f88a2749f5cae/docs/website-refactor-spec.md) | 47,030 |
| [#718](https://github.com/pumni/Sky-Auto-Player/pull/718) | [Rust-first tooling plan](https://github.com/pumni/Sky-Auto-Player/blob/b0e741d8b793b9fdb0e271396d1f88a2749f5cae/docs/rust-first-tooling-plan.md) | 16,313 |
| [#718](https://github.com/pumni/Sky-Auto-Player/pull/718) | [Rust-first tooling specification](https://github.com/pumni/Sky-Auto-Player/blob/b0e741d8b793b9fdb0e271396d1f88a2749f5cae/docs/rust-first-tooling-spec.md) | 15,709 |

## PR #720 — owner-approved evidence archival closeout

Commit
[`12f29aa9eed29aeb9d476efe5fb32a6626782694`](https://github.com/pumni/Sky-Auto-Player/commit/12f29aa9eed29aeb9d476efe5fb32a6626782694)
removed 114 historical files from the active tree: 7 native input-engine, 4
native playback, 2 source-architecture, 87 test-verification, 7 website-refactor,
and 7 song-curation artifacts. The files remain available through immutable
Git references below; none of these links makes a historical procedure a
current requirement or qualification. The deleted families contained 30,773
lines and 3,223,328 original blob bytes. The B0 source
[`bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09`](https://github.com/pumni/Sky-Auto-Player/tree/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09)
has identical blobs for 112 files. Website WP1 and WP2 were updated after B0;
their exact accepted pre-deletion versions are linked from
[`d5c3670f669b79d28e8d3feb99cf7a27143cdfba`](https://github.com/pumni/Sky-Auto-Player/tree/d5c3670f669b79d28e8d3feb99cf7a27143cdfba).
The archive is grouped by evidence family, without reproducing the deleted
file inventory.

### Lean native input-engine evidence archive

The [B0 evidence tree](https://github.com/pumni/Sky-Auto-Player/tree/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/evidence/lean-native-input-engine)
preserves Dispatch 04 measurement data, Dispatch 05–07 closeouts, and WP5
evidence. Direct records: [Dispatch 05](https://github.com/pumni/Sky-Auto-Player/blob/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/evidence/lean-native-input-engine/Dispatch05.md),
[Dispatch 06](https://github.com/pumni/Sky-Auto-Player/blob/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/evidence/lean-native-input-engine/Dispatch06.md),
[Dispatch 07](https://github.com/pumni/Sky-Auto-Player/blob/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/evidence/lean-native-input-engine/Dispatch07.md),
and [WP5](https://github.com/pumni/Sky-Auto-Player/blob/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/evidence/lean-native-input-engine/WP5.md).
These historical measurements retain their original source and methodology
limits; they do not establish native timing improvement or G3.

### Lean native playback evidence archive

The [B0 evidence tree](https://github.com/pumni/Sky-Auto-Player/tree/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/evidence/lean-native-playback)
preserves the WP1, WP3, WP4A, and WP4B records. Direct reports:
[WP1](https://github.com/pumni/Sky-Auto-Player/blob/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/evidence/lean-native-playback/wp1.md),
[WP3](https://github.com/pumni/Sky-Auto-Player/blob/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/evidence/lean-native-playback/wp3.md),
[WP4A](https://github.com/pumni/Sky-Auto-Player/blob/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/evidence/lean-native-playback/wp4a.md),
and [WP4B](https://github.com/pumni/Sky-Auto-Player/blob/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/evidence/lean-native-playback/wp4b.md).
The recorded plans, procedures, and results remain revision-bound and preserve
their blocked, incomplete, and NOT RUN outcomes. Native qualification remains
**NOT RUN** and G3 remains **OPEN**.

### Source architecture evidence archive

The [B0 evidence tree](https://github.com/pumni/Sky-Auto-Player/tree/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/evidence/source-architecture)
contains the WP6 and antivirus-retirement records. Direct links:
[WP6 final acceptance](https://github.com/pumni/Sky-Auto-Player/blob/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/evidence/source-architecture/WP6-final-acceptance.md)
and [antivirus retirement acceptance](https://github.com/pumni/Sky-Auto-Player/blob/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/evidence/source-architecture/antivirus-retirement-acceptance.md).
Their acceptance and pending-status statements apply to their recorded
revisions; current architecture and validation ownership remain in
[architecture.md](architecture.md) and [CI validation topology](ci-validation-topology.md).

### Test verification evidence archive

The [B0 evidence tree](https://github.com/pumni/Sky-Auto-Player/tree/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/evidence/test-verification)
preserves TR0–TR5 reports, source inventories, mutations, raw command output,
and their recorded failures, skips, and limitations. Direct references:
[TR0 baseline](https://github.com/pumni/Sky-Auto-Player/blob/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/evidence/test-verification/TR0-baseline.md),
[TR5 final acceptance](https://github.com/pumni/Sky-Auto-Player/blob/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/evidence/test-verification/TR5-final-acceptance.md),
and the [Rust selector inventory](https://github.com/pumni/Sky-Auto-Player/blob/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/evidence/test-verification/inventory/rust-selectors.tsv).
These records describe their exact historical sources and do not substitute
for current pinned verification.

### Website refactor evidence archive

The [B0 evidence tree](https://github.com/pumni/Sky-Auto-Player/tree/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/evidence/website-refactor)
preserves the five files whose blobs were unchanged at B0. The accepted,
updated reports are [WP1 at the pre-deletion source](https://github.com/pumni/Sky-Auto-Player/blob/d5c3670f669b79d28e8d3feb99cf7a27143cdfba/docs/evidence/website-refactor/wp1.md)
and [WP2 at the pre-deletion source](https://github.com/pumni/Sky-Auto-Player/blob/d5c3670f669b79d28e8d3feb99cf7a27143cdfba/docs/evidence/website-refactor/wp2.md),
with the [complete pre-deletion family tree](https://github.com/pumni/Sky-Auto-Player/tree/d5c3670f669b79d28e8d3feb99cf7a27143cdfba/docs/evidence/website-refactor).
Website evidence remains specific to its recorded source, tooling, and
qualification scope.

### Song curation evidence archive

The [B0 song-curation tree](https://github.com/pumni/Sky-Auto-Player/tree/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/song-curation)
preserves the historical inventory and candidate-review reports. Direct
references include the [candidate matrix](https://github.com/pumni/Sky-Auto-Player/blob/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/song-curation/candidate-review-matrix.md),
[matrix data](https://github.com/pumni/Sky-Auto-Player/blob/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/song-curation/candidate-review-matrix.csv),
the [historical inventory JSON](https://github.com/pumni/Sky-Auto-Player/blob/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/song-curation/inventory.json),
[historical inventory CSV](https://github.com/pumni/Sky-Auto-Player/blob/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/song-curation/inventory.csv),
and [inventory summary](https://github.com/pumni/Sky-Auto-Player/blob/bcd22ff362ffd298e0f9049f19d57fdf4ef9bf09/docs/song-curation/inventory-summary.md).
These structural screens and source metadata are not musical-fidelity,
authorship, or rights determinations. Current audit and human-review guidance
is in [Library V1](library-v1-contract.md#song-audit-and-candidate-review);
catalog identity and packaging authority remain with the committed manifest
and [Tauri packaging contract](v4-tauri-packaging.md).

The deleted native records do not alter current safety authority:
[Playback engine](playback-engine.md), [Playback verification](playback-verification.md),
and [Security policy](../SECURITY.md) remain current. No archived evidence
grants physical-input, ReceiveOnly, merge, or release authorization.
