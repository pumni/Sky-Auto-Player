# V4 Updater Key Custody, Rotation, and Recovery Runbook

This runbook defines the operational lifecycle, physical and cryptographic custody,
backup procedures, loss and compromise response, scheduled rotation, and disaster
recovery for the production v4 Tauri updater trust root.

This runbook is governed by [SECURITY.md](../SECURITY.md), the current
[release authority](v4-release-authority.md), and the
[distribution and update contract](distribution-and-update.md). The
[historical ADR-0006 rationale](https://github.com/pumni/Sky-Auto-Player/blob/536f7fb2a7f1e180684e0211c26bef22d6ee1b77/docs/adr/ADR-0006-v4-distribution-installation-update.md)
is retained only at its pinned Git revision.

## 1. Trust Root Architecture and Inventory

The production v4 update pipeline uses an independent Minisign/Ed25519 trust root,
completely isolated from legacy v3 release keys (`release-2026`).

The canonical production v4 updater public trust root is:

```text
Key ID: 19AABD2E7838818C
Algorithm: Ed25519 (Minisign)
Public Key (Base64):
dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDE5QUFCRDJFNzgzODgxOEMKUldTTWdUaDRMcjJxR2JxeE5kTUx5VlIxS1dhOHRrSTEzY2FMeE8wYldtckM2TjV2KzRwQUNaTEUK
```

### Verified repository locations

The canonical public root is committed in exactly three authoritative locations:
1. `apps/desktop/src-tauri/tauri.conf.json` (`plugins.updater.pubkey`)
2. `apps/desktop/src-tauri/src/native_update.rs` (`V4_TAURI_UPDATER_PUBLIC_KEY`)
3. `xtask/src/tauri_bundle.rs` (`V4_TAURI_UPDATER_PUBLIC_KEY`)

To inventory and verify that all three locations match byte-for-byte and that no
extraneous public keys or legacy keys exist:

```powershell
cargo xtask updater-trust inventory
```

## 2. Key Custody

1. **Storage Isolation**:
   - The production private updater key must NEVER be committed to Git, sent through email/chat,
     placed in repository or organization secrets, or written into workflow artifacts.
   - The current encrypted key may be configured only as GitHub Environment secret
     `V4_TAURI_UPDATER_PRIVATE_KEY` in `v4-production-release`. Its passphrase is the separate
     Environment secret `V4_TAURI_UPDATER_PRIVATE_KEY_PASSWORD`. GitHub stores Environment secret
     values encrypted at rest; the values must never appear in logs, code, release notes, or chat.
   - **Pinned Tauri v2.12.3 private-key wire contract:** the output of
     `tauri signer generate -w <offline-private-key-file>` is already **one
     standard Base64 encoding of the entire two-line encrypted secret-key box**.
     Tauri-generated inner text starts with
     `untrusted comment: rsign encrypted secret key`, followed by its own
     Base64 payload. A legacy encrypted
     `untrusted comment: minisign encrypted secret key` box is accepted only
     subject to the same exact bounds and cryptographic production-root challenge.
     The GitHub Environment secret should contain the entire original
     Tauri-generated Base64 string unchanged, including padding. For backward
     compatibility the Rust adapter also accepts inner two-line text, then
     encodes it back into the canonical Tauri Base64 file representation.
     **`tauri signer sign --private-key-path` requires this outer Base64 in
     the file**, not the decoded inner box; the adapter always writes the
     canonical encoded file after validation. Reject public keys, detached
     signatures, payload-only strings, nested encodings, malformed and
     unencrypted material. Do not print any private-key representation.
   - Keep the independent encrypted offline backup outside the repository and workspace. An HSM or
     paid key service is not required.

2. **Access Control**:
   - Only authorized Release Operators may configure the Environment secrets or access the
     independent backup and its decryption passphrase.
   - Before a production cutover, a maintainer must verify that `v4-production-release` allows
     deployment from `main` only and requires the intended human review/approval. The workflow
     checks `main` in Rust and YAML; code review cannot prove the live Environment settings.

3. **Passphrase Standards**:
   - The private key passphrase must be strong and managed separately from the key file.
   - The passphrase must be managed via a dedicated password manager and never stored in
     plaintext scripts or shell history.

4. **In-Memory & Ephemeral Signing Rules**:
   - When signing candidate update artifacts for release qualification, the key file or
     passphrase must only be loaded into ephemeral process memory.
   - Release and verifier processes never print secret values to stdout, stderr, or log files.
     External automation is responsible for its own secret-management and log-masking controls;
     the child release or verifier process does not need to emit the secret or a masking command.
   - This is an output-secrecy guarantee only. PowerShell/.NET managed strings are not claimed
     to be cryptographically zeroized by this runbook.

5. **Production Release Secret Delivery (Protected GitHub Environment)**:
   - `.github/workflows/release-v4.yml` is `workflow_dispatch` only and guards canonical `main` in
     both the workflow and Rust. Its `sign_qualify` job references `v4-production-release`; the
     encrypted updater key and passphrase are mapped only to the `Sign the independently verified
     exact candidate` step.
   - Before mapping either updater secret, the job builds the pinned release-mode Rust `xtask.exe`,
     records the exact source SHA and executable SHA-256, and verifies those identities. The secret-
     bearing signing step, the secret-free `qualify-candidate` step, and post-build secret-free
     cleanup steps verify the executable digest and source identity again and invoke `xtask.exe`
     directly; the signing step must not invoke Cargo or compile build scripts with production
     signing secrets in its environment, and cleanup falls back to `cargo xtask` only on an early
     failure before the release-mode executable digest was recorded.
   - Before Rust starts the Tauri signer, it removes inherited environment variables except the
     bounded Windows runtime allowlist. The child receives only that runtime context, the temporary
     key path, and the passphrase required by Tauri; raw workflow secret names and unrelated tokens
     are removed.
   - The Rust `sign-candidate` adapter bounds both values, validates the
     encrypted Tauri `rsign` (or approved legacy `minisign`) two-line box
     inside one outer Base64 layer, and writes **only the canonical outer Base64
     representation Tauri CLI expects** beneath run-owned `RUNNER_TEMP`.
     It then independently verifies that the private key matches Key ID
     `19AABD2E7838818C` before signing. Neither a plausible header nor
     Base64 padding substitutes for the nonce challenge.
   - The passphrase is supplied only to the bounded Tauri signer child process environment. It is
     never passed as a command-line argument. The signing command exits before `qualify-candidate`
     starts; that later qualification step receives neither updater secret.
   - Rust removes the temporary key when the signing command exits. An unconditional workflow
     cleanup step validates its run/attempt ownership marker and removes leftover signing material
     after success or failure. Candidate artifacts contain no key or passphrase.
   - Do not configure either updater secret at repository or organization scope. These GitHub
     Environment secrets are not available to pull-request, fork, or general CI workflows.
   - The Rust credential CLI and Windows Credential Manager helpers remain available to local
     maintenance consumers, but the hosted production workflow has no Credential Manager
     requirement. Their local session credentials are not a fallback for production signing.

6. **Pre-publication Metadata App Capability**:
   - Before immutable release publication, the protected metadata-probe job requests a short-lived
     App token scoped to the canonical repository with `contents: write`, the same permission needed
     for metadata promotion. GitHub's token-mint action must succeed; the probe fails closed if it
     cannot mint that permission.
   - Rust verifies that the canonical repository is accessible to the token and can read the metadata
     branch, bootstrap contract and both channel files. Every pre-publication API request is GET-only;
     this capability check never writes `release-metadata`. The job's `GITHUB_TOKEN` remains
     read-only.
   - Metadata promotion mints a fresh `contents: write` token after the release is immutable. A
     failed mint or read-only probe blocks the dependent publication job before the release becomes
     public.

7. **Child Environment Isolation and Hosted Trust Boundary**:
   - Before any updater secret is mapped, the signing job builds the pinned Rust release executable,
     binds it to the exact source SHA and executable SHA-256, and verifies both. The secret-bearing
     step invokes this exact executable directly; it does not call Cargo.
   - All Bun children in the signing phase (Tauri CLI version probe, private-key challenge and
     final signer) clear inherited environment state. They receive only the Windows runtime
     allowlist and, where required, the temporary encrypted key path and passphrase. Rust Git
     identity subprocesses, including the Git queries reached while `sign-candidate` loads release
     context, follow the same runtime-only policy. A fake-Git regression exercises the release
     entrypoint with synthetic signing secrets and tokens and verifies the actual child environment.
   - Environment filtering is a child-process boundary, not isolation from the runner itself. The
     protected hosted Windows job remains responsible for handling the mapped secrets, and the
     ephemeral runner VM is the trust boundary. Do not run unreviewed code in that job.
   - Neither updater secret is used by metadata recovery. The recovery job builds its Rust control
     executable before minting the separate metadata App token; that token can update only the
     stable metadata Contents file after protected Environment approval.

8. **Metadata-only Incident Recovery**:
   - For an immutable, valid stable release whose normal transaction stopped after publication,
     first dispatch `.github/workflows/v4-metadata-recovery.yml` from `main` with `operation=plan`.
     The plan reads and verifies the exact original workflow attempt, immutable release, exact public assets,
     production signature, source-bound attestations, GitHub Latest, stable/beta files and stable
     raw endpoint. It does not mint a write-capable token or mutate GitHub.
     Every job through immutable publication must have succeeded. Overall workflow failure is
     accepted only when metadata promotion failed or timed out after publication and final
     verification was skipped; failed/cancelled publication and ambiguous job history are rejected.
   - Review the plan artifact and SHA-256. Apply downloads the named artifact from the selected run;
     Rust verifies its run ID, attempt, source SHA, artifact name, and digest. Apply requires a
     second manual dispatch with the same tag, plan run ID and SHA-256, explicit `confirm=true`, and protected `v4-production-release`
     Environment approval. Rust recomputes the plan immediately before a single stable metadata PUT.
   - Both jobs declare `actions: read`, `attestations: read`, and `contents: read`. Apply uses the
     workflow token (`GH_TOKEN`) for Actions run/job queries, release and asset reads, Contents
     reads, and attestation verification. The separate App token has only `contents: write` and is
     passed as `V4_METADATA_WRITE_TOKEN`; Rust selects it only for the canonical stable metadata
     PUT. Readback uses the workflow token, and runtime-only child environments keep the App token
     out of unrelated commands.
   - Recovery cannot rebuild or resign the installer, alter the release or tag, change beta, or
     decrement the stable SemVer. Unknown outcomes require read-only reconciliation and are never
     retried blindly. A defective or unverified published installer is handled through the
     incident-containment procedure or a new greater SemVer release after qualification.
   - Before cutover, the release owner should verify that the protected environment only permits
     `main`, requires human approval, and contains the documented secret names. Review the pinned
     actionlint CI result and the Rust recovery fake-transport tests. Do not verify readiness by
     dispatching the production release or recovery workflow during code review.

### Release-operator secret transport preflight

Before a protected production dispatch, the authorized key custodian should
verify the **original encoded Tauri `.key` file** and its passphrase locally
as described in Section 3, then configure `v4-production-release` with the
file's complete Base64 text (not the public `.pub`, updater `.sig`,
decoded inner box, its Base64 second line alone, a nested encoding, or a
path). The signer also accepts raw inner text only by re-encoding it into the
Tauri-compatible file internally. The secret value is write-only and cannot
be confirmed by reviewers from GitHub source or logs. Hosted disposable-key
proof validates the adapter and Tauri wire contract, but it does **not**
establish the live protected secret's correct private key or passphrase.

Any format or private/public-key mismatch must stop before release publication;
do not change the pinned updater public root or skip verification to satisfy CI.
No private-key values, Base64 wrappers or passphrases may be pasted into issue
comments, chat, logs, shell arguments or repository files.

## 3. Local Private Key Verification

Release Operators must verify that their local private key matches the canonical public root
prior to initiating release packaging. The verification tool signs an ephemeral cryptographic
nonce and verifies the resulting signature against the compiled public root, without ever
printing private key material or passphrases to stdout, stderr, or log files.

The canonical public Key ID enforced by the verifier is:
```text
Key ID: 19AABD2E7838818C
```

To prevent password exposure in shell history (such as `PSReadLine` history files) or process listings,
the verification tools avoid command-line password flags.

### Interactive Operator Verification (Recommended)

For interactive operator use, run the PowerShell verifier. It performs a non-echoing secure
interactive prompt via `Read-Host -AsSecureString` to prevent passphrase exposure in terminal
logs or history files:

```powershell
# Prompts securely for passphrase if the private key is encrypted:
pwsh scripts/verify_v4_updater_private_key.ps1 -KeyPath "E:\secure\v4-updater.key"
```

### Verification via Rust Credential Manager Owner (Pre-Release / Non-Release Proof)

To verify the private key against the provisioned session credential without interactive prompts:

```powershell
# 1. Provision session credential as operator:
pwsh scripts/set_v4_updater_session_credential.ps1

# 2. Verify private key through the Rust one-shot action boundary:
pwsh scripts/verify_v4_updater_private_key.ps1 -KeyPath "E:\secure\v4-updater.key" -UseCredentialBroker

# 3. Clean up the local session credential when finished:
pwsh scripts/remove_v4_updater_session_credential.ps1
```

### Non-Interactive / Automation Verification via xtask

`cargo xtask updater-trust verify-private-key` is designed for automated, non-interactive environments
and does not read from stdin. Passphrases must be supplied via an in-memory environment variable:

```powershell
# Reads from custom environment variable name:
cargo xtask updater-trust verify-private-key --key-file "E:\secure\v4-updater.key" --password-env MY_KEY_PASS

# Or reads from standard TAURI_SIGNING_PRIVATE_KEY_PASSWORD:
cargo xtask updater-trust verify-private-key --key-file "E:\secure\v4-updater.key"
```

Expected output:
```text
[xtask] Local updater private key matches canonical production v4 root (Key ID: 19AABD2E7838818C)
[PASS] Local updater private key matches canonical production v4 root
```

If the key does not match or the password is wrong, the tool exits with code 1 and emits a
sanitized error without leaking secret bytes.

## 4. Backup Procedures

1. **Independent Encrypted Backup**:
   - At least one independent backup of the private updater key must be readable when needed and
     encrypted at rest. It must be stored outside the repository/workspace under separate access
     control from the working copy.
   - The maintainer should periodically perform a local read/integrity check without copying the
     key into repository files, CI, or logs.

2. **Periodic Integrity Audit**:
   - Annually, operators must perform an air-gapped read test of backup media to ensure data
     retention and media integrity, using `cargo xtask updater-trust verify-private-key`.

## 5. Key Loss Incident Response

If the operational private updater key is permanently lost (e.g., physical destruction
without accessible backups):

1. **Pre-GA Key Loss**:
   - An unrecoverable pre-GA key requires replacing the committed public root across
     `apps/desktop/src-tauri/tauri.conf.json`, `apps/desktop/src-tauri/src/native_update.rs`, and
     `xtask/src/tauri_bundle.rs`, followed by full re-qualification of the release
     trust chain before the first production v4 release.

2. **Post-GA Key Loss Assessment**:
   - Confirm key unrecoverability across all backup vaults.
   - Deployed v4 clients will continue functioning normally and will reject any forged updates
     because they verify signatures against the trusted public root. However, no new
     automatic updates can be signed with the lost key.

3. **Post-GA Replacement Root and Out-of-Band Recovery**:
   - Generate a new v4 updater key pair under clean, documented custody:
     ```powershell
     Push-Location apps/desktop
     bun run tauri signer generate -w "E:\secure\v4-updater-replacement.key"
     Pop-Location
     ```
   - Update `tauri.conf.json`, `native_update.rs`, and `tauri_bundle.rs` with the new public root.
   - Because existing clients cannot auto-update to a package signed with an unknown root,
     the recovery release must be published as a standalone NSIS installer under the
     `unsigned-zero-budget` Authenticode policy; the new Tauri updater signature is the update
     authorization gate.
   - Publish a security notice on GitHub and project channels directing users to perform a
     manual update via the official installer.

## 6. Key Compromise Incident Response

### Threat Model and Architecture Boundary

Current runtime auto-update trust in Sky Auto Player v4 relies on Tauri updater signature
verification at download time, followed immediately by `Update::install(bytes)`.
Windows Authenticode is an OS / SmartScreen / install-time gate during manual installation;
**it is not currently a client-side authorization gate during background auto-update**.

Consequently, an attacker who possesses the private updater key could forge update signatures
that deployed client instances would accept as valid if the attacker can serve them via an
update channel. Therefore, **the primary and immediate authorization gate against updater key
compromise is the protected `release-metadata` channel freeze**.

### Incident Response Procedure

If the private updater key is suspected or confirmed to be compromised:

1. **Severity 1 Incident Declaration**:
   - Immediately invoke the security process in `SECURITY.md`.

2. **Freeze `release-metadata` Channels (Critical Containment)**:
   - Immediately delete or overwrite `channels/stable/latest.json` and `channels/beta/latest.json`
     in the `release-metadata` branch of `pumni/Sky-Auto-Player` with emergency quarantine metadata
     (empty or revoked).
   - This immediately halts all background update polling by existing clients, preventing them
     from fetching attacker-signed payloads.

3. **Generate Clean Trust Root**:
   - On an uncompromised, air-gapped machine, generate a new key pair:
     ```powershell
     Push-Location apps/desktop
     bun run tauri signer generate -w "E:\secure\v4-updater-emergency.key"
     Pop-Location
     ```

4. **Publish Emergency Standalone Installer**:
   - Build a new release containing the new public trust root and qualify its exact unsigned
     Authenticode state under `unsigned-zero-budget`.
   - The installer may produce an Unknown Publisher or SmartScreen warning; this does not weaken
     the Tauri updater signature check for the migrated trust root.
   - Direct all users to install the emergency update manually to migrate to the new trust root.

## 7. Scheduled Key Rotation

Scheduled rotation occurs every 24 months or upon operational requirement. Rotation follows
the two-phase Bridge/Cutover model:

### Phase 1: Bridge Release (`v4.N`)

1. Generate new updater key pair `new.key` / `new.key.pub`.
2. Update `native_update.rs` to carry dual trust roots: `[old_root, new_root]`.
3. Sign the updater artifact for the `v4.N` installer with the `old.key` so that existing `v4.N-1`
   clients (which only trust `old_root`) successfully verify and download the update. The NSIS and
   project-owned PE files remain Authenticode-unsigned under the project policy.
4. Once installed, `v4.N` clients trust both `old_root` and `new_root`.

### Phase 2: Cutover Release (`v4.N+1`)

1. Update `tauri.conf.json`, `native_update.rs`, and `tauri_bundle.rs` to carry only `[new_root]`.
2. Sign the updater artifact for `v4.N+1` exclusively with `new.key`; keep the project-owned PE
   files Authenticode-unsigned under the project policy.
3. `v4.N` bridge clients verify the update against `new_root` and install successfully.
4. Old root `old.key` is permanently retired.

### Rehearsal and Evidence

Rotation procedures are validated by the disposable Windows updater job in
`.github/workflows/ci.yml`. The Rust harness consumes the exact current
candidate and bridge artifacts; local development uses synthetic tests and
does not install packages into the workstation profile. The former PowerShell
entrypoint was retired after its CI/release callers moved to Rust.

```powershell
cargo xtask ci candidate validate --candidate-root $env:SKY_CANDIDATE_ROOT --source-sha $env:GITHUB_SHA
cargo xtask ci bridge validate --bridge-root $env:SKY_BRIDGE_ROOT --source-sha $env:GITHUB_SHA
cargo xtask ci updater-fixture run --candidate-root $env:SKY_CANDIDATE_ROOT --bridge-root $env:SKY_BRIDGE_ROOT --source-sha $env:GITHUB_SHA --fixture-root (Join-Path $env:RUNNER_TEMP ([guid]::NewGuid().ToString('N'))) --allow-hosted-disposable-runner
```

These commands perform real install/update operations and must run only in the
guarded disposable CI job or the exact protected release workflow. They are
not workstation acceptance commands.
