# Playback Engine

This is the current contract for native playback scheduling, sender admission,
cleanup, and session retirement. The implementation map points to the current
source; [playback verification](playback-verification.md) owns commands and
qualification evidence. [SECURITY.md](../SECURITY.md) owns the security policy.

## Ownership and Progress Partitioning

- The Tauri playback service prepares a sheet, starts and controls a native
  session, monitors worker progress, joins the worker, commits retirement by
  session ID, and coordinates recovery and UI publication.
- **sky_player** owns the playback worker, target authority, final admission,
  dispatch control, timing, and the worker cleanup result.
- **sky_dispatch_core** owns the fixed musical executor and schedule policy.
- **sky_dispatch_win32** owns Windows focus queries, waits, and physical
  **SendInput** effects.

Native worker progress is strictly partitioned into four states:
`Starting`, `Active`, `Paused`, and `Draining`.
Shell-level **Quarantine** and **Retired** states remain exclusively owned by
the desktop shell (`apps/desktop/src-tauri/src/app_state.rs` and
`apps/desktop/src-tauri/src/native_runtime/playback/retirement.rs`).

Win32 resources with close ownership use `std::os::windows::io::OwnedHandle`;
API calls borrow the raw handle only for the duration of the call. This covers
the retained target process object, dispatch event and waitable timer, plus
temporary process and token handles used during identity queries. Each
resource has one owner and no duplicated handle. `HWND` values remain opaque
borrowed identifiers, process pseudo-handles remain borrowed, and timer
resolution guards continue to balance `timeBeginPeriod` separately. The
waitable timer remains confined to its creating worker thread. Final packet
admission checks retained-process liveness with a zero-time wait; full process
creation-time and image-path verification remains in supervisor continuity
checks. Test-only release observers run after the owned handle is closed.

The desktop supervisor thread retains an RAII `SupervisorLifetimeGuard`
throughout active physical playback. If the supervisor thread unwinds or panics
unexpectedly, the guard triggers prompt safety release with terminal reason
`"supervisor_unwind_or_exit"` via atomic one-winner signaling without blocking
on metrics locks. The guard is safely disarmed upon intentional termination
(`quit`, `skip`, `panic_release`, and confirmed `join`).

Preparation builds and validates the immutable onset-only dispatch plan
(`OnsetPlan` -> `PreparedDispatchSchedule`) before a worker starts,
materializing each chord's exact onset ticks (`ceil(onset_us * f / 1e6)`) and
exact nominal Up offset ticks (`ceil((onset_us + H) * f / 1e6)`) once at
prepare time. The worker moves prepared storage into its executor; it does not
compile, materialize, or reconvert microseconds on the hot path. Healthy
dispatch does not allocate.

Each prepared playback variant carries a compact nominal timing summary from
its canonical schedule: physical generation count when the onset plan was
compiled, hold floor `H`, minimum feasible same-key slack `I - H`, repeat and
zero-slack counts, and whether the variant is a hypothetical dry run. If a
dry-run onset plan cannot be compiled, its generation count is unavailable;
the summary does not block admission. There is no frame-based release-gap
threshold or runtime gate for nominal slack. A physical repeat with `I < H`
remains inadmissible, while `I == H` is valid under Hold-only and is reported
as zero nominal slack.

## Session authority and final admission

A physical session binds one immutable target HWND, owner PID, retained process
object, and process incarnation. The worker is the session's only physical
writer. Recovery may take the journal only after that worker has joined.

Pure **Control A** dispatch is the authoritative path for all Down, Up, and
mixed packets. `ProcessQosPolicy` is pinned to **Default**; experimental B/C
process QoS bit toggling, startup wake-error calibration, and adaptive pre-spin
adjustments are not enabled in production. The production hybrid-waiter
pre-spin threshold is fixed at `1000 us` (`DEFAULT_SPIN_THRESHOLD_US`,
`spin_threshold_source = "production_fixed_1000us"`), materialized once at
worker admission to checked QPC ticks with no startup timer probe. The
`50 ms` production preroll (`MIN_PRODUCTION_PREROLL_US`) is unchanged.

Both `dispatch_candidate` and `verify_final_packet_admission` retain
`#[inline(never)]` so the final admission boundary before `SendInput` remains
auditable in compiled x64 assembly.

Every musical packet, including an Up-only packet, passes a fresh final check
against the staged HWND and retained owner identity. A packet with Down also
requires an unpressed modifier set and a valid supervisor lease. The check
uses a fresh foreground HWND/PID query and process-liveness proof. Cached focus
state and callback notifications cannot grant admission.
`SendInput` inserts into the Windows input stream. The preceding check and
insertion are separate calls, so a foreground change can occur between them.

When supervisor lease age checking is enabled, the current sender applies its
lease proof to Up-only packets as well as Down-bearing packets. An expired or
unproven lease is terminal for either packet kind. Up-only packets remain
independent of modifier state; this lease behavior is retained intentionally.

At the successful `Armed` boundary, worker-owned resources retain the
immutable HWND/generation binding used by every prepared musical packet.
`SessionTarget` keeps the independent one-way target and owner invalidation
latches. Dispatch may reuse the captured binding, but it checks those latches
before admission and again after external process/foreground verification;
the raw sender boundary also verifies that the packet binding matches the
session release proof. The captured binding never replaces a fresh foreground
query, retained process-liveness proof, lease proof, or final control check.

### Modifier hold and replan policy

- When a modifier key is detected as `Held`, the worker enters a soft wait
  bounded by `max_hold_deadline`. An `Inconclusive` query fails closed and
  blocks admission.
- A modifier-blocked Down onset does not rebase the timeline epoch or delay due
  Ups. Any Up traffic due during modifier backoff proceeds independently.
- Releasing one modifier key or sending an independent Up does not reset the
  hold budget of other active keys.
- Modifier hold timeout strictly requires `modifier_hold_timeout_us > 0` at
  admission. Duration arithmetic overflow fails closed as a terminal error.

The foreground WinEvent callback is a wake hint only. The worker or recovery
owner rechecks current identity before acting; polling is the fallback if the
watcher is unavailable. Loss of authority, Stop, Skip, Panic, lease expiry, or
suspend prevents a new musical Down. Cleanup safety Up is a separate,
journal-limited path.

Admission fails closed if a required identity, foreground, modifier, or lease
check is unavailable or invalid. A musical Down is never sent outside the
exact current foreground owner.

## Musical executor and timing

One fixed 15-slot executor (`DispatchExecutor`) owns musical Down and Up
eligibility over a flat onset-only chord plan (`Vec<PreparedChord>`) and one
fixed pulse hold `H`. Each active slot retains only a compact chord index into
the immutable `PreparedChord` slice (no duplicated per-slot origin metadata).
Canonical eligibility selection (`select_at`) returns an execution-only
`DispatchSendIntent`: selected masks, the actual completion-anchored Up floor,
and (when present) the Down chord and its authored target. Checked diagnostic
attribution is separate from eligibility and walks the selected active Up
slots once in ascending slot order, validating masks, active slots, registered
scan codes, source-chord ownership, and the selected Up floor while
accumulating the first slot-order source index, the maximum release floor, the
minimum nominal Up, and the hold-floor mask in the same pass. Down-only sends
perform no Up traversal. Production calls the compact attribution path after
the sender returns while the selected Up slots remain active; it builds no
per-slot list and returns structural errors separately from timing results.
If nominal Up arithmetic is unavailable, the send remains governed by its
execution intent, optional Up attribution is omitted, and the existing timing
arithmetic anomaly counter records the omission; a valid Down authored target
and checked Up source identity remain available independently. Structural
validation covers every selected slot before nominal unavailability is
reported, so a structural contradiction takes precedence over a nominal
overflow. The strict observer captures per-slot detail from the same checked
traversal before transport and rejects unavailable or structurally invalid
attribution there. A structural contradiction is terminal: before transport
the observer path rejects it, and after transport Production records the
attempt first and enters existing anomaly reconciliation and cleanup. A
healthy completion commits scheduler state and closes the in-flight transport
journal before updating packet timing and lateness metrics. A
healthy chord uses one prepared packet and is never split across packets.
When disjoint Up and Down obligations are due together, they may share a
packet with every Up ordered before every Down. Authored Down order is
retained, and each slot's eligible Up is tracked independently. Trace Up-floor
and Down-floor fields are absent when their direction is absent from the
packet.

If final modifier admission rejects the Down part of an already selected
Mixed packet, the worker keeps its initialized Up prefix and its actual Up
floor, drops only the Down part, and runs the complete fresh Up-only admission
path. It neither reselects scheduler work nor prepares another packet. This
preserves independent due Up traffic while every applicable identity,
foreground, lease, control, and final sender check remains in force.

Let T be the ceiling of 1,000,000 divided by configured FPS, in microseconds.
The sender timing policy is:

- H = ceiling(hold_frames × T) + timing margin.

Releases are completion-anchored rather than authored as a separate Up stream:
after a successful Down commits with sender completion QPC `completion_qpc`,
each activated key slot becomes eligible for release at
`release_not_before = completion_qpc + H_ticks` (converted with ceiling
rounding to QPC ticks). There is no separate authored Up floor and no
additional musical release gap `G`. When the next onset chord overlaps any
currently held slot, it is blocked until every overlapping slot's release has
committed. Its lower bound is the later of its authored onset and the latest
overlapping release, but that bound does not set the next wait by itself. With
no due send, the scheduler wakes at the earliest future active-slot Up; an
authored Down onset competes for the wake only while the entire current chord
is idle. After a successful Up commits, the next same-key Down can be sent at
its authored onset time after a fresh scheduler evaluation.

When the worker evaluates the scheduler at the current QPC and receives
`Wait { deadline_qpc }`, it performs pre-wait target, focus, and control
admission and waits interruptibly on `deadline_qpc`. Once the waiter enters
the existing spin window, it can prepare one payload for the intent predicted
at the deadline. The worker retains that payload only for this wait. Every
dispatch wait carries a required physical target QPC; a wait that is already
due uses the real QPC sampled immediately before the wait, which stays distinct
from the wake QPC reported by the waiter.

- On `Due` with an authoritative observed wake QPC `dispatch_qpc`, the worker
  evaluates the scheduler directly at `dispatch_qpc`. A matching complete
  intent reuses the prepared payload. If the wake makes different work due,
  the worker builds the current packet on the stack. The packet puts all due
  Ups before any eligible intact Down chord and passes fresh final admission
  before `SendInput`.
  Packet construction checks for disjoint, in-range masks, then selects the
  slot-indexed template tables once per packet and records the Up prefix length
  as it writes the payload.
- A `Deadline` result whose observed wake QPC is missing, or earlier than the
  armed target, is contradictory clock evidence rather than a deadline. The
  worker records one clock failure and exits without dispatching that decision;
  the armed deadline is never substituted into the observed-wake position.
  Modifier maintenance waits keep using a fresh QPC on the next pass to select
  due work.
- Interrupted or early wakes never send stale work; the worker processes
  lifecycle/control transitions and recalculates on the next iteration.
- Already-due work is prepared and dispatched immediately without arming a
  waitable timer.

Timing and telemetry use five distinct timestamp concepts:

- **Authored onset**: the chord's scheduled musical onset (`epoch + onset_ticks`).
- **Eligible release**: the completion-anchored release deadline
  (`completion_qpc + H_ticks`).
- **Pre-call**: the QPC sample captured immediately before `SendInput`.
- **Completion**: the QPC sample captured immediately after `SendInput` returns.
- **Diagnostic nominal release**: derived on demand for reporting/telemetry as
  `ceil((onset_us + H_us) * f / 1e6)` (distinct from the physical lower-bound
  `ceil(onset_us * f / 1e6) + ceil(H_us * f / 1e6)`, which can differ by one
  tick at non-integral QPC frequencies); it is never an execution gate.
- **Origin onset attribution (`source_action_index`)**: under the onset-only
  plan, `source_action_index` identifies the originating onset chord for both
  Down records and their derived Up-slot records (rather than the retired
  interleaved paired-action index). Historical telemetry readers retain their
  historical paired-action meaning.

Resume waits for verified cleanup, a
reconciled release journal, current generation and foreground ownership, a
valid owner lease, and the committed Resume control. The next send uses a fresh
QPC admission sample and the playback epoch updated at Resume; cleanup does
not add an elapsed-time floor. H and sender completion are measured at the
sender boundary using QPC; these policies do not promise which game frame
samples a key.

A musical onset is attempted at most once. The worker commits a musical action
only from valid transport and QPC completion evidence. A packet with a
transport anomaly is not replayed. The first anomalous SendInput or required
QPC sender attempt terminates musical playback without replaying the attempted
onset. The worker reconciles only the exact journaled physical obligations
through bounded safety cleanup. A proven raw-zero Down creates no new physical
release obligation, but still terminates musical playback. Pre-send
control/admission replans are separate; they do not resume playback after a
sender anomaly.
Required QPC samples and the production waiter policy remain part of the
timing contract.

Worker metrics keep QPC tick counters as their source values and retain the
existing 50 ms live-publication cadence. A snapshot reader copies the dispatch
and observer source slots as one readout, then derives public microsecond
fields after releasing the slots. This keeps unit conversion out of the
dispatch publisher while keeping the public snapshot projection and telemetry
schema coordinated. Native telemetry schema 28 omits unconsumed compatibility
aliases for timeline-relative send timestamps, completion residual, dispatch
start error, and adaptive lead; consumers use sampled absolute QPC fields and
authored lateness. Historical schema 25–27 key fixtures remain pinned.
Observer sample expectations, pending work, missing samples, and queue drops
remain explicit in the snapshot.

Terminal metrics publish once after terminal cleanup, observer shutdown,
telemetry export, and scheduling-guard teardown, and before the typed terminal
result becomes visible. The desktop treats live snapshots as progress and
diagnostic data; worker join remains the fence for retirement and release
ownership transfer.

## Pause, Resume, and Journal

An observed focus-loss edge latches Pause for the active session, even if the
foreground watcher coalesces A→B→A before its latest HWND is sampled. The
watcher callback only records the loss and signals the worker; it never grants
sender authority. Exact foreground HWND/PID, target identity, process
continuity, lease, modifier, and final control checks remain at their existing
admission boundaries.

Manual Pause and focus loss use the same pause state and Resume path. Their
reason bits are attribution only: the playback clock opens one continuous
pause interval at the first worker-observed reason and closes it once, at a
generation-fenced Resume commit. Focus returning by itself leaves playback
paused. While focus is away, an explicit Resume may wait for the exact target;
a later observed loss after focus returns invalidates that intent. A manual
Pause also revokes a pending Resume. Neither path steals focus or rewinds the
current cursor.

After `Armed`, a positive pre-roll does not mask an acknowledged pause: the
worker projects `Paused` before projecting the remaining countdown as
`Preroll`. The countdown is frozen at the pause boundary and resumes with its
remaining time after explicit Resume. The shell still presents pre-roll as
Starting, but it admits Pause only when a live native snapshot proves the
session is armed; preparation before `Armed` remains non-controllable. Resume
is admitted only after the worker publishes Paused. The UI keeps the Pause
control available during observed pre-roll and reconciles both commands from
the worker's generation-bound acknowledgment.

An outstanding start-like UI operation is settled by a Paused observation only
when the same bound session has positive pre-roll snapshot evidence and the
pause generation advanced. A pre-arm Starting observation cannot settle Start.

The worker stores pause reasons, the checked pause generation, Resume intent,
and its tokenized disposition in one atomic state word. The desktop receives a
coherent control projection containing the current generation and whether that
generation has a pending Resume. Playback events and active status share the
increasing session sequence, so startup reconciliation can discard delayed
pre-reload events without overwriting newer control state.
Every desktop playback command carries its observed `pauseGeneration`; Resume
is rejected if that generation is missing or stale. A Resume request remains
visible while the native worker waits for foreground, including after the
generic operation timeout. A same-generation Paused snapshot does not
acknowledge it. A same-session observation with an advanced generation and no
pending Resume resolves the request when state returns to Starting/Playing, or
supersedes it when a newer Paused state arrives. Stale sequences and
observations that do not advance the generation leave both request and
operation ownership intact. On frontend reload, startup status reconciliation
restores a native pending Resume from this projection without treating an
ordinary Paused state as an acknowledgment.

Pause cleanup may run after the original target is foreground again without a
Resume. It uses the retained session authority, verifies journal cleanup and
preflight, and emits no musical Down. Manual Pause is published as acknowledged
after required in-focus cleanup completes. When focus is away, Pause is
acknowledged while the cleanup obligation remains pending; cleanup runs after
the exact target returns. Resume revalidates the authority prerequisites below
after cleanup, then shifts the epoch at one checked QPC sample.

If a resumable cleanup drain positively observes only that the immutable
origin is no longer foreground, it retains the exact `needs_up` or
`needs_probe` residual and returns to the paused wait. The worker carries this
typed observation from the fresh cleanup authority check; unrelated authority,
transport, QPC, mapping, and probe failures remain terminal. A foreground
match followed by a fresh loss during the same drain supersedes only the
affected pending Resume generation. A first loss sample before any positive
foreground observation preserves a Resume waiting for its first return. A
probe-only residual is retried by probing after the target returns and never
emits another Up. No deferred cleanup commits scheduler cancellation or sends
a musical Down before a later explicit Resume. A non-focus probe-authority
failure remains attached to that drain; later NotForeground evidence cannot
replace it with a resumable focus-only deferral.

When the engine is paused with a clean journal (all obligations reconciled),
the worker performs zero periodic waitable-timer wakes and waits indefinitely
on its lifecycle interrupt. The desktop supervisor uses a bounded event-driven
wait for command, focus, and worker-completion notifications while preserving
its 20 ms lease heartbeat and 100 ms snapshot, focus, and identity maintenance. A failed watcher
uses bounded polling; a failed supervisor event takes the existing safe-stop
path before its polling fallback.

At the Resume commit boundary, the worker revalidates all authority
prerequisites via `validate_resume_prerequisites`:
1. Supervisor lease freshness (`!is_expired()` and `!check_expired()`).
2. Target window identity validity and generation match.
3. Target owner process continuity (`WindowIdentityContinuity::Continuous`).
4. Target window foreground match (`focus_matches_hwnd`).
5. Release-owner proof currency (matching exact target HWND, generation, and
   continuous owner PID).

If instrument preflight or resumable cleanup itself positively observes the
exact target lose foreground, the worker records the focus edge against the
current pause generation and returns to the paused wait. Held-key, genuinely
inconclusive probe, identity, cleanup, lease, QPC, and transport failures
retain their existing terminal handling.

If uncommitted obligations exist in the journal upon resume, they are drained
via `suspend_live_input_for_dispatch_with_control` before re-establishing the
dispatch timeline.

## Journal and bounded cleanup

The tracked key journal is written before calling **SendInput**. Only journaled
keys may be released. The journal distinguishes:

- **needs_up**: a key still needs a transport-qualified safety Up.
- **needs_probe**: a foreground-qualified Up was transported, but release is
  not yet verified. A bounded terminal Up sent while the origin is in the
  background is retained as raw sender evidence and leaves the original
  **needs_up** obligation intact; it cannot become probe-only evidence.

Worker cleanup is bounded to at most four raw Up calls per drain. Retries apply
only to **needs_up**; **needs_probe** can be probed but never causes another Up.
A Held or Inconclusive probe keeps the residual unresolved. No cleanup path
releases keys outside the session journal.

Retry backoffs between cleanup rounds (`15`, `50`, and `100` ms; first attempt
immediate; zero waits for an empty journal) wait on the worker's existing
lifecycle `OwnedEvent` against a fixed monotonic deadline per round across all
worker-owned cleanup paths (startup abort, in-loop anomaly, pause/resume, and
terminal finalizer). A lifecycle signal prompts immediate authority and control
re-evaluation—allowing qualified resumable focus-only deferral or terminal
upgrade/exit without waiting out the remaining delay—while never authorizing an
early raw Up/probe or resetting the round deadline on non-material wakes. An
event-wait or monotonic-deadline failure is distinct from timeout: it records
the first failure, refuses resumable deferral and Resume admission, re-evaluates
control, authority, and budget **before** any fallback sleep (exiting
immediately without sleeping if no eligible next action remains), uses at most
one bounded remaining-delay sleep fallback per still-eligible round without
granting new background authority or extra raw-call budget, and remains reported
even if bounded terminal cleanup reconciles the tracked release. Similarly, a
later foreground-qualified `AllUp` probe may reconcile the journal but never
erases an earlier non-focus authority failure or authorizes Resume. If a worker
cleanup drain unwinds after prior raw Up attempts returned, the reducer flushes
known prior send evidence, consumed terminal budgets, and exact residual masks
before continuing unwind so terminal finalization cannot double-spend the
four-call budget or lose prior evidence.

Before and after each physical release probe, cleanup revalidates the retained
origin process/window proof and, where required, the exact foreground HWND/PID.
Only a probe bracketed by current authority may clear `needs_probe`; authority
drift leaves that residual quarantined. Probe-only cleanup never emits another
Up.

After worker join, one recovery attempt can make at most one raw Up call, then
probe the retained origin. Recovery uses the original HWND/PID/process
incarnation, freshly rechecks that authority around the probe, and never runs
concurrently with the session worker. A Held, Inconclusive, or authority-drift
result preserves the residual.

## Retirement, quarantine, and publication

The shell joins the worker before committing terminal retirement or transferring
the journal to post-join recovery. Retirement is fenced by session ID. If
release is not verified, the shell quarantines that physical session and denies
successor admission until release is verified. The retained residual and its
original authority remain associated with that session.

The shell commits terminal state and release/quarantine ownership before it
publishes a UI event. UI publication does not own retirement. Existing IPC
payloads and status-query recovery remain the compatibility path for stale or
missed events; session IDs fence old results from a newer playback.

## Source map

- Shell ownership, retirement, and recovery: **apps/desktop/src-tauri/src/native_runtime/playback/**.
- Worker authority and cleanup: **crates/sky_player/src/engine/**.
- Executor: [executor.rs](../crates/sky_dispatch_core/src/executor.rs).
- Windows target, packet, journal, and watcher:
  **crates/sky_dispatch_win32/src/**.
- No-allocation evidence:
  [rt_dispatch_no_alloc.rs](../crates/sky_player/tests/rt_dispatch_no_alloc.rs).
