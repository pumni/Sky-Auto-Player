# WP4B — ordered execution integration and campaign preparation

> **Historical archive:** This report is bound to its original source and preserves its recorded status. Its campaign scripts were removed from the active checkout; inspect them only at immutable pre-removal source [`13ad7b0e8ceb136633cbc16bc7824c167af9414d`](https://github.com/pumni/Sky-Auto-Player/tree/13ad7b0e8ceb136633cbc16bc7824c167af9414d). This archive does not authorize campaign execution. Current native input and ReceiveOnly remain **NOT RUN**; G3 remains **OPEN**.

Status: execution integration is implemented for review. The preparation run is
nonphysical. No receiver, native sender, `SendInput`, timing run, WP1 continuation,
WP4C experiment, merge, or release is authorized by this source package.

## Revisions and preserved evidence

The accepted WP3 baseline is
[`7eacf87d01220a11efec14bc22fcd0bd652c99bb`](https://github.com/pumni/Sky-Auto-Player/commit/7eacf87d01220a11efec14bc22fcd0bd652c99bb).
The accepted WP4A preparation artifacts remain historical and unchanged. WP4B
uses its own fixture,
[archived `lean-native-playback-wp4b-v1.json`](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/fixtures/lean-native-playback-wp4b-v1.json),
execution profile contract, and freshly generated external plan and artifacts.
PlaybackCoreLifecycle V1, V2, V3, and the WP4A V4 evidence retain their original
source, assertions, manifests, and results.

## Fixed 32-row campaign

Run all 23 lifecycle and safety rows first with the existing WinForms
`SchedulerQueuedV3Compat3` ReceiveOnly correctness observer. The first row is
`safety-canonical-single`, the in-campaign integration checkpoint. Then run all
nine independent 15-second timing rows with the actual
`lean-receive-only-v1` test-support receiver. The timing width blocks remain
`1,5,15`, `5,15,1`, and `15,1,5`.

Timing stays at 60 FPS, 500 us margin (`H = 17167 us`), 100 ms cadence, 150
onsets, Control A, quiet load, AC power, and the existing qualification
observer. Production spin, preroll, MMCSS, QoS, release, and packet-order
constants remain unchanged. No exhaustive tuning matrix is registered.

The WinForms rows retain sender transport and event-window evidence. Each
minimal timing row binds the ready record, live process/PID/HWND/image/hash/
FILETIME/QPC identity, foreground and ENG-US receiver-thread admission, sender
telemetry, completion handshake, settle interval, capture, actual receiver
exit, and offline chord analyzer result. The report analyzer rechecks report,
invocation, attempt, source, artifacts, row identity, and receiver evidence.

Both receiver arms now write the same structured admission contract with an
operator-wait sample and a final pre-launch sample. Each sample binds the exact
run, PID, HWND, process start FILETIME, executable path, session, receiver
artifact hash, actual window class, thread owner, foreground HWND, receiver
thread HKL `04090409`, and independently supplied `non-composition` state. The
final complete sample follows the last source and artifact verification and is
written immediately before the sender starts. Every V4 sender receives
`--operator-foreground-only`; neither receiver arm is asked to activate a
window.

The shared classifier reads the receiver's exact ready FILETIME key:
WinForms uses `process_start_time_filetime`; Minimal uses
`process_start_filetime`. It requires a decimal value and compares it exactly
to the independently observed process start and expected incarnation. A
missing, mismatched, or cross-receiver alias field fails closed. If the
operator-wait gate rejects admission, `receiver-admission.json` preserves the
structured failing sample and its identity expectations.

`owner-process-termination` is the deliberate exception to graceful observer
finalization. Its raw evidence binds the existing Rust termination fixture to
the observed owner PID/HWND/FILETIME/image and exit code `0x646`, requires the
header-only event stream, zero Down attempts, terminal retirement and zero raw
Up syscalls, and records why `sink-observer-summary.json` is absent. The
independent analyzer validates this evidence directly instead of requiring a
summary from the terminated process.

The explicit background-Resume row records the exact inert probe HWND sampled
at the successful `Resume` request, the request and call-completion QPC values,
and the worker commit QPC. A pass requires all three values in order and the
observed foreground HWND equal to that run's probe. The operator returns focus
only to that run's exact ReceiveOnly sink. The no-Resume row proves focus return
alone stays paused and observes only the first authored key pair before Stop.
Foreground checks sample every 20 ms; a third-party HWND fails closed when
sampled, and polling does not claim to observe every transient focus edge.

`preflight-user-held` uses the existing synthetic `test-support` admission
seam; it does not ask the operator to hold a real key. The ambiguous-packet row
is `INCONCLUSIVE` if the intended injection is not reached and stops the
campaign. Neither condition is converted to a pass by skipping evidence.

## Entry and finalization contract

The V4 dist sender includes the qualification-only
`playback-core-lifecycle-v4-entry` feature. A direct raw V4 sender command
without the exact per-case campaign context exits before native execution.
The existing case runner rejects V4 native calls outside the observed campaign
path. The campaign coordinator verifies every independently supplied hash,
fresh root, row order, source checkout, and machine context before creating the
campaign directory.

Immediately before each row, the coordinator performs one bounded exact remote
tip proof. It performs no network query while a sender is active. A parent
observer retains the actual case-process PID/start identity, waits for its real
exit even if the 15-minute wrapper marker elapses, hashes the case files, and
writes the completion receipt. Before moving to the next row, the offline
reporter independently replays the previous row and requires a clean PASS,
zero wrapper timeout, zero process exit, matching raw-file hashes, and matching
analysis hash. There is no subset, resume, replacement, or retry path. One
bounded campaign-close remote proof is recorded after completion or fail-stop.
The campaign keeps raw analysis status, completion status, and qualified-pass
status separately. A row receives `PASS` only after case exit zero, no wrapper
timeout, a successful completion continuation, and a valid PASS replay; an
unfinalized or invalid row cannot promote the 32-row campaign to PASS.

The focused nonphysical regression suite builds producer records through the
PowerShell serializer, analyzes all 32 synthetic rows through the production
reporter, then creates observed-exit receipts through the production receipt
builder and replays all raw hashes. Synthetic fixtures carry an explicit
test-only marker and the native CLI rejects them. The replay also exercises
missing summaries, unexpected owner termination, HKL and foreground changes
for both arms, third-party focus, activation-policy changes, conditional
injection non-reachability, and incomplete completion receipts.

## Historical preparation record

The historical procedure used a clean pushed branch and new external output
root. Its preparation source is preserved at [immutable source](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/prepare_lean_playback_wp4b_v1.ps1); this archive does not authorize campaign execution.

At that revision, preparation built a fresh exact-source dist manifest, V4 sender and minimal
receiver, captures machine UUID/boot/session/desktop/QPC/AC/power-scheme
context, then runs all 32 existing case-runner `-PreflightOnly` checks. Every
row must report no receiver, sender, output case directory, or `SendInput`
activity. The execution root remains nonexistent. Use the exact same clean
checkout and external plan for eventual review, execution, and reporting.

## Independent owner authorization inputs

The owner must independently bind all of the following to the exact prepared
plan and machine before execution:

- Plan SHA-256, source revision, source Git tree, and Cargo.lock SHA-256.
- Manifest, sender binary, and minimal receiver SHA-256 values.
- WinForms sink script hash and exact `pwsh.exe` path and SHA-256.
- WP4B fixture and canonical runner-provenance bundle SHA-256 values.
- Machine-context SHA-256, exact approved row order, and fresh external
  execution root.
- The byte-identical source checkout, current receiver-thread ENG-US HKL,
  independent confirmation of non-composition, and focus actions restricted to
  the row's project-owned ReceiveOnly sink or inert focus probe.

At the historical source, only the archived [WP4B campaign runner](https://github.com/pumni/Sky-Auto-Player/blob/13ad7b0e8ceb136633cbc16bc7824c167af9414d/scripts/run_lean_playback_wp4b_campaign.ps1) accepted this scope. Owner approval and the reviewed Leader decision were separate requirements; the archive does not authorize execution.

Stop on any source, artifact, remote, plan, machine, admission, focus, report,
transport, cleanup, authority, lease, modifier, no-replay, or receipt failure.
Preserve failed evidence. Do not retry a row or continue to another campaign.
