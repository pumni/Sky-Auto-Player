# Security Policy

## Canonical security contract

This file is the source of truth for Sky Auto Player's security boundary. Project documentation
and guidance may summarize these rules, but they do not own or redefine them. The executable
enforcement gate is `cargo xtask check static`.

Sky Auto Player is a Windows 11 desktop tool that reads music-sheet files and simulates keyboard
keypresses through the public Windows `SendInput` API so users can play music sheets in
[Sky: Children of the Light](https://www.thatskygame.com/) hands-free.

The entire system is built on three non-negotiable mandates.

### 1. No game or process tampering

Sky Auto Player **never**:

- modifies or patches game files;
- reads or writes another process's memory;
- installs keyboard/input hooks (`SetWindowsHookEx`, `WH_KEYBOARD*`, and similar);
- injects DLLs or code into another process;
- attaches a debugger to another process;
- bypasses anti-cheat or interferes with anti-cheat operation.

The only hook exception is the audited Win32 adapter at
`crates/sky_dispatch_win32/src/focus/foreground_watcher.rs`. It registers
exactly `EVENT_SYSTEM_FOREGROUND` with `WINEVENT_OUTOFCONTEXT`; its callback
publishes a coalesced HWND hint only. The hint does not authorize input or
change the immutable target. In-context hooks, keyboard hooks, and hooks that
observe or synthesize input remain forbidden. The watcher uses its owned
message-loop APIs only to establish and stop that loop; the security audit
allows its exact event-hook and message-loop symbols and rejects additional
window APIs in that module.

### 2. `SendInput` only for gameplay input

The only supported mechanism for gameplay keystroke simulation is `user32.SendInput`. Legacy
`keybd_event` / `mouse_event` calls and third-party input injection modules such as
`python-keyboard`, `pynput`, and similar tooling are forbidden.

Platform APIs used for observation, timing, UI, calibration, packaging, or updater behavior do not
authorize a second gameplay-input mechanism and must remain inside their documented boundaries.

### 3. Strict validation and fail-closed security behavior

CLI arguments, configuration, song inputs, hotkey bindings, timing values, updater inputs, and other
external data must be validated before reaching sensitive execution boundaries. Malformed,
unsupported, ambiguous, or integrity-invalid security-sensitive input is rejected rather than
silently coerced into a permissive behavior.

Playback binds one window owner process before Arm. Its retained Windows handle requests only
`PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE`: limited identity queries plus zero-time
liveness waits on the same process object. The creation time and image path bind the PID
incarnation, and each musical packet still checks the exact foreground HWND/PID. Playback never
requests process-memory, thread, or termination rights. The native acceptance fixture's separate
termination-capable handle is test-only and can target only the project's identity-verified
ReceiveOnly sink.

The optional Network Inspector starts only on explicit user request and is a standard-user local
observer. It presents observed Sky TCP peers, their source-bound OS route context, and one optional
local gateway test. Passive observation emits no network traffic. The local test is available only
when a fresh route for an attributed, established Sky TCP peer resolves one gateway and interface;
it sends bounded ICMP Echo requests to that gateway only. It cannot target the observed remote peer,
an arbitrary address, or a selected game endpoint. A route or connection identity change stops the
test, and only Rust-owned rolling aggregate statistics cross IPC. This does not identify a Sky room
server or remote UDP peer, or qualify Sky game-server RTT, loss, or jitter. Process attribution uses
only `PROCESS_QUERY_LIMITED_INFORMATION` to check the Sky executable basename and process
incarnation; it does not authenticate the publisher. The observer does not read game memory,
capture packet payloads, decode the game protocol, use ETW or TCP EStats, or request elevation. Its
read-only route context uses `GetBestRoute2` with the observed local TCP source and remote
destination plus the validated adapter LUID/index. That predicts the current operating-system route
and does not confirm the path used by an existing connection. Default gateways come from the
bounded `GetIpForwardTable2` result, released with `FreeMibTable`. The Windows adapter imports are
source-scoped to
`crates/sky_native_adapters/src/network/windows.rs`,
`crates/sky_native_adapters/src/network/windows/routes.rs`, and
`crates/sky_native_adapters/src/network/windows/icmp.rs`; each has a separate exact API-symbol
set for adapter/owner-table discovery, route query, and ICMP observation. UDP local-bind inventory,
route mutation, arbitrary-target probing, ETW, EStats, and arbitrary socket APIs are outside the
supported product path. The failed ETW feasibility implementation, experimental permissions, and
test-only feature wiring are retired; sanitized evidence remains revision-bound in the
[implementation record](docs/playback-guide-network-inspector-plan.md) and immutable Git history.
The security audit rejects other symbols in these modules and all such effects elsewhere. Network
inspection stops and joins before playback or update handoff, cannot start during physical playback
or update installation, and remains reusable after temporary playback drains. Permanent application
shutdown closes the service.

## Auditing

The mandates above are enforced by review and by the Rust xtask security audit, which scans the
native product source for forbidden input hooks, process-memory APIs, remote-thread/debug tooling,
legacy input APIs, and disallowed Win32 surfaces. It also enforces the explicit approved
`windows_sys` module boundary. New references fail the audit.
Historical exceptions, if any, are recorded in `.config/security_audit_baseline.json` with their
justification and tracking reference.

Run the security gate locally with:

```powershell
cargo xtask check static
```

The normal repository verification entry point (`cargo xtask check static`) includes this
audit in its `static` group.

## Update and release integrity

The current pre-provider v4 release policy is the temporary `unsigned-zero-budget` state: shipped
project PE files and the canonical NSIS installer are intentionally unsigned for Authenticode.
Production GA should use an approved real Authenticode signer when a provider is available; PR CI
may continue to use unsigned fixtures and must not receive production signing credentials. Windows
may show Unknown Publisher or a SmartScreen warning while the temporary policy is active; this is a
publisher-identity/UX trade-off, not a bypass of update trust.
The Rust-owned `UpdateService` selects the fixed v4 authority and the official Tauri updater
verifies the detached Ed25519 signature over the exact NSIS update artifact before installation.
V4 has no bundled custom updater executable, portable ZIP updater contract, or `MANIFEST.json.sig`
protocol. It must also preserve its HTTPS allow-list, exact artifact SHA-256, bounded provenance,
and user-triggered execution model. Release artifacts retain integrity, Ed25519
updater signatures, OIDC provenance, and SPDX SBOM verification, but are not
antivirus-scanned by project CI/CD (Owner Decision D23; rationale and risk
acceptance in [`docs/v4-release-authority.md`](docs/v4-release-authority.md)).
The current normative contract is [`docs/distribution-and-update.md`](docs/distribution-and-update.md).

Changes to updater trust, release provenance, allowed download origins, preserved user data, or
transaction integrity are security-sensitive and require direct tests/evidence for that boundary.

### Protected v4 release authority

Production updater signing secrets belong only to the protected `v4-production-release`
Environment and the `sign_qualify` job in `.github/workflows/release-v4.yml`. The pinned Rust
control executable is built and source/hash checked before the secrets are mapped; the signing step
invokes that executable directly and does not run Cargo. Every Bun child in the secret-bearing
signing phase, including the Tauri CLI version probe and local-key challenge, clears inherited
environment state and receives only the bounded Windows runtime allowlist plus the temporary key
path/passphrase required by Tauri. Git identity subprocesses, including the Git queries reached
while `sign-candidate` reads and validates release context, use the same runtime-only policy. A
spawned fake-Git regression exercises the release entrypoint with synthetic updater secrets and
tokens and verifies the actual child environment. This reduces secret propagation to children;
the protected ephemeral hosted job remains the signing trust boundary.

The production updater public root remains Key ID `19AABD2E7838818C`. Never place updater signing
secrets in repository/organization scope, pull-request CI, test-key proof jobs, artifacts, command
arguments, or logs. The separate metadata App private key is consumed only by its token-mint action
in the normal release workflow or the manually dispatched metadata-recovery workflow; its token is
scoped to this repository and `contents: write`.

`.github/workflows/v4-metadata-recovery.yml` is limited to an already immutable, valid stable
release. A read-only plan binds the original successful release run, release ID/tag/source SHA,
asset inventory and digests, version-bound production signature, attestations, GitHub Latest,
stable/beta metadata, and the public endpoint. Apply requires the operator-reviewed plan hash,
explicit confirmation, and protected Environment approval. It can write only
`channels/stable/latest.json` once, then requires exact readback, unchanged beta/Latest state, and
public endpoint convergence. It cannot rebuild, sign, replace assets, change a release/tag, or roll
metadata backward. Unknown write results are read back and never blindly retried. Beta auto-update
remains disabled.

The recovery `plan` and `apply` jobs explicitly grant `actions: read`, `attestations: read`, and
`contents: read`. In apply, `GH_TOKEN` is the workflow token and is used for Actions run/job,
release/asset, Contents readback, and attestation verification. After the recovery executable is
built and verified and Environment approval is granted, a separate repository App token has only
`contents: write`; Rust selects it only for the single canonical Contents `PUT` to
`channels/stable/latest.json`. Every GitHub API GET, including post-write Contents readback, uses
the read-only token; the public raw stable endpoint is checked without credentials. The App token
remains in `V4_METADATA_WRITE_TOKEN` and is passed only to the selected write child; runtime-only
child environments prevent it from reaching unrelated subprocesses. The operator procedure and
recovery limits are in
[`v4-release-authority.md`](docs/v4-release-authority.md).

## Reporting a Vulnerability

If you discover a way to bypass these mandates or abuse Sky Auto Player through memory tampering,
hooks, DLL/code injection, anti-cheat evasion, update-integrity bypass, or a comparable security
issue:

- Email **pumni.dev@gmail.com** and encrypt sensitive material at the PGP key linked from the
  publisher profile.
- Do **not** open a public issue containing reproducer steps.
- Expect an acknowledgement within 7 days and a triage decision within 14 days.

Reports are appreciated; coordinated disclosure is the norm.

## Out of Scope

- Sky Auto Player must never be used to violate Thatgamecompany's
  [Sky Terms of Service](https://www.thatskygame.com/terms-of-service/). Automated playback may
  itself be prohibited; the user assumes that risk.
- Behavior caused by running the binary outside its intended environment (for example unsupported
  Windows builds, broken permissions, or simulated anti-cheat environments) is out of scope.

## Recognition

Credit is given in the next published GitHub Release notes unless the reporter opts out.
