use super::workflow::workflow_declares_only_dispatch;
use crate::Result;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

#[cfg(test)]
#[path = "ci_contracts/website_tests.rs"]
mod website_tests;

fn packaged_ci_contract_source(source: &str) -> Result<()> {
    if source.replace("\r\n", "\n").contains("\n  candidate:\n") {
        return packaged_ci_build_once_contract_source(source);
    }
    Err("CI workflow must use the Rust candidate producer and build-once topology".into())
}

fn packaged_sccache_precedes_cargo_contract(packaged: &str) -> Result<()> {
    let setup_count = packaged.matches("name: Set up sccache").count();
    let setup_position = packaged
        .find("name: Set up sccache")
        .ok_or("packaged consumer must install sccache before invoking Cargo")?;
    let dependency_check_position = packaged
        .find("name: Fail fast on package qualification dependencies")
        .ok_or("packaged consumer must verify sccache before invoking Cargo")?;
    let first_cargo_position = packaged
        .find("cargo xtask ci candidate validate")
        .ok_or("packaged consumer must validate the exact candidate with Cargo")?;
    if setup_count != 1
        || setup_position >= dependency_check_position
        || dependency_check_position >= first_cargo_position
        || !packaged.contains("version: \"v0.17.0\"")
    {
        return Err(
            "packaged consumer must install and verify pinned sccache before its first Cargo command".into(),
        );
    }
    if packaged[..setup_position].contains("cargo ") {
        return Err("packaged consumer invoked Cargo before setting up sccache".into());
    }
    Ok(())
}

fn updater_sccache_precedes_cargo_contract(updater: &str) -> Result<()> {
    let setup_count = updater.matches("name: Set up sccache").count();
    let setup_position = updater
        .find("name: Set up sccache")
        .ok_or("updater consumer must install sccache before invoking Cargo")?;
    let dependency_check_position = updater
        .find("name: Fail fast on updater fixture dependencies")
        .ok_or("updater consumer must verify sccache before invoking Cargo")?;
    let setup_step = workflow_named_step(updater, "Set up sccache")?;
    let dependency_check =
        workflow_named_step(updater, "Fail fast on updater fixture dependencies")?;
    let first_cargo_position = updater
        .find("cargo ")
        .ok_or("updater consumer must run Cargo to validate frozen artifacts")?;
    if setup_count != 1
        || setup_position >= dependency_check_position
        || dependency_check_position >= first_cargo_position
        || !updater.contains("version: \"v0.17.0\"")
        || !setup_step.contains(
            "uses: mozilla-actions/sccache-action@fc920bf0ec8de6ee65d409111f7ec508035751ba",
        )
        || !dependency_check.contains(
            "pwsh scripts/ci_require_windows_tools.ps1 -Tool cargo,rustc,rustup,git,bun,bunx,sccache,signtool.exe",
        )
        || !updater
            .lines()
            .any(|line| line == "      RUSTC_WRAPPER: sccache")
    {
        return Err(
            "updater consumer must install and verify pinned sccache before its first Cargo command"
                .into(),
        );
    }
    if updater[..setup_position].contains("cargo ") {
        return Err("updater consumer invoked Cargo before setting up sccache".into());
    }
    Ok(())
}

fn workflow_named_step<'a>(workflow: &'a str, name: &str) -> Result<&'a str> {
    let marker = format!("      - name: {name}");
    let start = workflow
        .find(&marker)
        .ok_or_else(|| format!("workflow is missing step `{name}`"))?;
    let tail = &workflow[start..];
    let end = tail[marker.len()..]
        .find("\n      - name:")
        .map_or(tail.len(), |offset| marker.len() + offset);
    Ok(&tail[..end])
}

fn workflow_job_between<'a>(workflow: &'a str, job: &str, next_job: &str) -> Result<&'a str> {
    let start_marker = format!("\n  {job}:\n");
    let end_marker = format!("\n  {next_job}:\n");
    let start = workflow
        .find(&start_marker)
        .ok_or_else(|| format!("workflow is missing job `{job}`"))?;
    let end = workflow[start + start_marker.len()..]
        .find(&end_marker)
        .map(|offset| start + start_marker.len() + offset)
        .ok_or_else(|| format!("workflow is missing job boundary `{next_job}` after `{job}`"))?;
    Ok(&workflow[start..end])
}

fn workflow_step_run(step: &str, name: &str) -> Result<String> {
    let marker = "        run: |\n";
    let start = step
        .find(marker)
        .ok_or_else(|| format!("workflow step `{name}` is missing a block run script"))?
        + marker.len();
    let mut script = String::new();
    for line in step[start..].lines() {
        if line.trim().is_empty() {
            script.push('\n');
        } else if let Some(command) = line.strip_prefix("          ") {
            script.push_str(command);
            script.push('\n');
        } else {
            break;
        }
    }
    if script.trim().is_empty() {
        return Err(format!("workflow step `{name}` has an empty block run script").into());
    }
    Ok(script)
}

fn require_step_line(step: &str, marker: &str, label: &str) -> Result<()> {
    if step.lines().any(|line| line.trim() == marker) {
        Ok(())
    } else {
        Err(format!("CI {label} step is missing required line: {marker}").into())
    }
}

fn classifier_selector_contract(changes: &str) -> Result<()> {
    let step = workflow_named_step(changes, "Validate classifier selector outputs")?;
    require_step_line(
        step,
        "if: ${{ !cancelled() && steps.classify.outcome == 'success' }}",
        "classifier selector validation",
    )?;
    const SELECTORS: &[(&str, &str)] = &[
        ("rust_required", "RUST_REQUIRED"),
        ("desktop_required", "DESKTOP_REQUIRED"),
        ("desktop_native_required", "DESKTOP_NATIVE_REQUIRED"),
        ("desktop_e2e_required", "DESKTOP_E2E_REQUIRED"),
        ("package_required", "PACKAGE_REQUIRED"),
        ("updater_required", "UPDATER_REQUIRED"),
        ("release_required", "RELEASE_REQUIRED"),
        ("signing_proof_required", "SIGNING_PROOF_REQUIRED"),
        ("rust_security_required", "RUST_SECURITY_REQUIRED"),
        ("desktop_security_required", "DESKTOP_SECURITY_REQUIRED"),
        ("site_security_required", "SITE_SECURITY_REQUIRED"),
        ("site_required", "SITE_REQUIRED"),
        ("static_required", "STATIC_REQUIRED"),
    ];
    let script = workflow_step_run(step, "Validate classifier selector outputs")?;
    for (selector, variable) in SELECTORS {
        let mapping = format!("{variable}: ${{{{ steps.classify.outputs.{selector} }}}}");
        if !step.lines().any(|line| line.trim() == mapping) {
            return Err(format!(
                "classifier selector validation is missing environment mapping for {selector}"
            )
            .into());
        }
        let validation = format!("validate_selector {selector} \"${{{variable}-}}\"");
        if !script.lines().any(|line| line.trim() == validation) {
            return Err(format!(
                "classifier selector validation is missing strict check for {selector}"
            )
            .into());
        }
    }
    if !script.contains("expected exact true or false") || script.contains("${{") {
        return Err(
            "classifier selector validation must reject raw values without shell interpolation"
                .into(),
        );
    }
    Ok(())
}

fn rust_security_workflow_contract(source: &str) -> Result<()> {
    let normalized = super::normalize_source_line_endings(source);
    let source = normalized.as_str();
    if !source.contains("workflow_call:")
        || !source.contains("timeout-minutes: 15")
        || source.contains("continue-on-error")
    {
        return Err("Rust security workflow must be reusable, bounded, and fail normally".into());
    }
    let checkout = workflow_named_step(source, "Checkout exact source")?;
    require_step_line(checkout, "id: checkout", "Rust security checkout")?;
    if !checkout.contains("ref: ${{ inputs.source_sha }}") {
        return Err("Rust security checkout must use the caller's exact source SHA".into());
    }
    let identity = workflow_named_step(source, "Verify exact source identity")?;
    let identity_script = workflow_step_run(identity, "Verify exact source identity")?;
    for marker in [
        "git rev-parse --verify 'HEAD^{commit}'",
        "EXPECTED_SOURCE_SHA",
        "40}",
    ] {
        if !identity_script.contains(marker) {
            return Err(format!("Rust security source identity check is missing {marker}").into());
        }
    }
    let setup = workflow_named_step(source, "Set up canonical Rust toolchain")?;
    require_step_line(setup, "id: setup_rust", "Rust security setup")?;
    require_step_line(
        setup,
        "if: ${{ !cancelled() && steps.checkout.outcome == 'success' && steps.source_identity.outcome == 'success' }}",
        "Rust security setup",
    )?;

    let rust_prerequisite = "if: ${{ !cancelled() && steps.checkout.outcome == 'success' && steps.source_identity.outcome == 'success' && steps.setup_rust.outcome == 'success' }}";
    let audit_cache = workflow_named_step(source, "Restore pinned cargo-audit tool")?;
    let vet_cache = workflow_named_step(source, "Restore pinned cargo-vet tool")?;
    require_step_line(
        audit_cache,
        "id: cargo_audit_cache",
        "Cargo Audit cache restore",
    )?;
    require_step_line(audit_cache, rust_prerequisite, "Cargo Audit cache restore")?;
    require_step_line(vet_cache, "id: cargo_vet_cache", "Cargo-vet cache restore")?;
    require_step_line(vet_cache, rust_prerequisite, "Cargo-vet cache restore")?;

    let audit_prepare = workflow_named_step(source, "Prepare pinned Cargo Audit")?;
    let audit_check = workflow_named_step(source, "RustSec dependency audit")?;
    let audit_save = workflow_named_step(source, "Save pinned cargo-audit tool")?;
    require_step_line(
        audit_prepare,
        "id: prepare_cargo_audit",
        "Cargo Audit preparation",
    )?;
    require_step_line(audit_prepare, rust_prerequisite, "Cargo Audit preparation")?;
    require_step_line(audit_check, "id: cargo_audit_check", "Cargo Audit check")?;
    require_step_line(
        audit_check,
        "if: ${{ !cancelled() && steps.checkout.outcome == 'success' && steps.source_identity.outcome == 'success' && steps.setup_rust.outcome == 'success' && steps.prepare_cargo_audit.outcome == 'success' }}",
        "Cargo Audit check",
    )?;
    require_step_line(
        audit_save,
        "if: ${{ !cancelled() && github.event_name != 'pull_request' && steps.checkout.outcome == 'success' && steps.source_identity.outcome == 'success' && steps.setup_rust.outcome == 'success' && steps.prepare_cargo_audit.outcome == 'success' && steps.cargo_audit_check.outcome == 'success' && steps.cargo_audit_cache.outputs.cache-hit != 'true' }}",
        "Cargo Audit cache save",
    )?;
    let audit_prepare_script = workflow_step_run(audit_prepare, "Prepare pinned Cargo Audit")?;
    let audit_check_script = workflow_step_run(audit_check, "RustSec dependency audit")?;
    if !audit_prepare.contains("CARGO_AUDIT_VERSION: 0.22.2")
        || !audit_prepare_script.contains("cargo install cargo-audit --version \"$CARGO_AUDIT_VERSION\" --locked --root \"$tool_root\"")
        || !audit_prepare_script.contains("[[ \"$version\" == \"cargo-audit $CARGO_AUDIT_VERSION\" ]]")
        || !audit_check_script.contains("test -f .cargo/audit.toml")
        || !audit_check_script.contains("cargo audit --file Cargo.lock")
    {
        return Err("Cargo Audit must keep its pinned preparation, policy, and scan command".into());
    }

    let vet_prepare = workflow_named_step(source, "Prepare pinned Cargo-vet")?;
    let vet_check = workflow_named_step(source, "Cargo-vet dependency policy")?;
    let vet_save = workflow_named_step(source, "Save pinned cargo-vet tool")?;
    require_step_line(
        vet_prepare,
        "id: prepare_cargo_vet",
        "Cargo-vet preparation",
    )?;
    require_step_line(vet_prepare, rust_prerequisite, "Cargo-vet preparation")?;
    require_step_line(vet_check, "id: cargo_vet_check", "Cargo-vet check")?;
    require_step_line(
        vet_check,
        "if: ${{ !cancelled() && steps.checkout.outcome == 'success' && steps.source_identity.outcome == 'success' && steps.setup_rust.outcome == 'success' && steps.prepare_cargo_vet.outcome == 'success' }}",
        "Cargo-vet check",
    )?;
    require_step_line(
        vet_save,
        "if: ${{ !cancelled() && github.event_name != 'pull_request' && steps.checkout.outcome == 'success' && steps.source_identity.outcome == 'success' && steps.setup_rust.outcome == 'success' && steps.prepare_cargo_vet.outcome == 'success' && steps.cargo_vet_check.outcome == 'success' && steps.cargo_vet_cache.outputs.cache-hit != 'true' }}",
        "Cargo-vet cache save",
    )?;
    let vet_prepare_script = workflow_step_run(vet_prepare, "Prepare pinned Cargo-vet")?;
    let vet_check_script = workflow_step_run(vet_check, "Cargo-vet dependency policy")?;
    if !vet_prepare.contains("CARGO_VET_VERSION: 0.10.2")
        || !vet_prepare_script.contains("cargo install cargo-vet --version \"$CARGO_VET_VERSION\" --locked --root \"$tool_root\"")
        || !vet_prepare_script.contains("[[ \"$version\" == \"cargo-vet $CARGO_VET_VERSION\" ]]")
        || !vet_check_script.contains("cargo vet --manifest-path Cargo.toml --locked")
    {
        return Err("Cargo-vet must keep its pinned preparation, policy, and scan command".into());
    }
    for (key, count) in [
        (
            "cargo-audit-${{ runner.os }}-${{ runner.arch }}-0.22.2-${{ hashFiles('rust-toolchain.toml') }}",
            2,
        ),
        (
            "cargo-vet-${{ runner.os }}-${{ runner.arch }}-0.10.2-${{ hashFiles('rust-toolchain.toml') }}",
            2,
        ),
    ] {
        if source.matches(key).count() != count {
            return Err(format!("Rust security cache key changed or is incomplete: {key}").into());
        }
    }
    if source.contains("osv-scanner-action") {
        return Err("Rust security workflow must not scan JavaScript lockfiles".into());
    }
    let summary = workflow_named_step(source, "Summarize Rust security check outcomes")?;
    require_step_line(
        summary,
        "if: ${{ always() }}",
        "Rust security outcome summary",
    )?;
    let summary_script = workflow_step_run(summary, "Summarize Rust security check outcomes")?;
    for marker in [
        "Cargo Audit 0.22.2",
        "Cargo-vet 0.10.2",
        "GITHUB_STEP_SUMMARY",
        "Required security proof",
    ] {
        if !summary_script.contains(marker) {
            return Err(format!("Rust security summary is missing {marker}").into());
        }
    }
    Ok(())
}

fn javascript_security_workflow_contract(source: &str) -> Result<()> {
    let normalized = super::normalize_source_line_endings(source);
    let source = normalized.as_str();
    if !source.contains("workflow_call:") || !source.contains("timeout-minutes: 15") {
        return Err("JavaScript security workflow must be reusable and bounded".into());
    }
    let checkout = workflow_named_step(source, "Checkout exact source")?;
    if !checkout.contains("ref: ${{ inputs.source_sha }}") {
        return Err("JavaScript security checkout must use the caller's exact source SHA".into());
    }
    let identity = workflow_named_step(source, "Verify exact source and select owning lockfile")?;
    let identity_script =
        workflow_step_run(identity, "Verify exact source and select owning lockfile")?;
    for marker in [
        "git rev-parse --verify 'HEAD^{commit}'",
        "desktop) lockfile=\"apps/desktop/bun.lock\"",
        "site) lockfile=\"apps/website/bun.lock\"",
        "test -f \"$lockfile\"",
        "GITHUB_REF",
        "refs/heads/main",
    ] {
        if !identity_script.contains(marker) {
            return Err(
                format!("JavaScript security source/ownership guard is missing {marker}").into(),
            );
        }
    }
    let scan = workflow_named_step(source, "Scan selected lockfile with pinned OSV Scanner")?;
    require_step_line(
        scan,
        "if: ${{ !cancelled() && steps.checkout.outcome == 'success' && steps.source_identity.outcome == 'success' }}",
        "OSV Scanner",
    )?;
    if source.matches("google/osv-scanner-action/osv-scanner-action@9a96bc4d2b09685b6142bcfe25a3dc17cb2d7347 # v2.7.0").count() != 1
        || !scan.contains("--lockfile=./${{ steps.source_identity.outputs.lockfile }}")
        || source.contains("setup-rust-pinned")
        || source.contains("cargo install")
        || source.contains("bun install")
    {
        return Err("JavaScript security must run one pinned OSV scan against only its selected lockfile, without Rust or Bun installation".into());
    }
    let summary = workflow_named_step(source, "Summarize JavaScript security outcome")?;
    require_step_line(
        summary,
        "if: ${{ always() }}",
        "JavaScript security outcome summary",
    )?;
    let summary_script = workflow_step_run(summary, "Summarize JavaScript security outcome")?;
    for marker in [
        "Required security proof",
        "did not run",
        "GITHUB_STEP_SUMMARY",
        "OSV Scanner v2.7.0",
    ] {
        if !summary_script.contains(marker) {
            return Err(format!("JavaScript security summary is missing {marker}").into());
        }
    }
    Ok(())
}

fn ci_security_job_contract(ci: &str) -> Result<()> {
    for (job, next, selector, use_path, ecosystem) in [
        (
            "rust_security",
            "desktop_security",
            "rust_security_required",
            "./.github/workflows/rust-security.yml",
            None,
        ),
        (
            "desktop_security",
            "site_security",
            "desktop_security_required",
            "./.github/workflows/javascript-security.yml",
            Some("desktop"),
        ),
        (
            "site_security",
            "validate",
            "site_security_required",
            "./.github/workflows/javascript-security.yml",
            Some("site"),
        ),
    ] {
        let block = workflow_job_between(ci, job, next)?;
        if !block.contains(use_path)
            || !block.contains(&format!("needs.changes.outputs.{selector} == 'true'"))
        {
            return Err(format!(
                "CI security job {job} must use its explicit selector and reusable workflow"
            )
            .into());
        }
        if let Some(ecosystem) = ecosystem
            && !block.contains(&format!("ecosystem: {ecosystem}"))
        {
            return Err(
                format!("CI security job {job} selected the wrong JavaScript ecosystem").into(),
            );
        }
        if !block.contains("source_sha: ${{ needs.changes.outputs.source_sha }}")
            || !block.contains("contents: read")
        {
            return Err(format!(
                "CI security job {job} must bind exact source and read-only permissions"
            )
            .into());
        }
    }
    Ok(())
}

fn aggregate_gate_contract(status: &str) -> Result<()> {
    if !status.contains("name: Sky Auto Player — required CI gate")
        || !status.lines().any(|line| line.trim() == "if: always()")
        || status.contains("DESKTOP_E2E_REQUIRED:")
    {
        return Err(
            "required CI aggregate identity, always condition, or selector boundary changed".into(),
        );
    }
    let gate = workflow_named_step(status, "Require relevant gates to pass")?;
    const SELECTORS: &[(&str, &str)] = &[
        ("rust_required", "RUST_REQUIRED"),
        ("desktop_required", "DESKTOP_REQUIRED"),
        ("desktop_native_required", "DESKTOP_NATIVE_REQUIRED"),
        ("package_required", "PACKAGE_REQUIRED"),
        ("updater_required", "UPDATER_REQUIRED"),
        ("release_required", "RELEASE_REQUIRED"),
        ("signing_proof_required", "SIGNING_PROOF_REQUIRED"),
        ("rust_security_required", "RUST_SECURITY_REQUIRED"),
        ("desktop_security_required", "DESKTOP_SECURITY_REQUIRED"),
        ("site_security_required", "SITE_SECURITY_REQUIRED"),
        ("site_required", "SITE_REQUIRED"),
        ("static_required", "STATIC_REQUIRED"),
    ];
    const DERIVED: &[(&str, &str)] = &[
        ("candidate_required", "CANDIDATE_REQUIRED"),
        ("updater_bridge_required", "UPDATER_BRIDGE_REQUIRED"),
        ("updater_contract_required", "UPDATER_CONTRACT_REQUIRED"),
        ("desktop_web_required", "DESKTOP_WEB_REQUIRED"),
    ];
    for (selector, variable) in SELECTORS {
        let mapping = format!("{variable}: ${{{{ needs.changes.outputs.{selector} }}}}");
        if !gate.lines().any(|line| line.trim() == mapping) {
            return Err(format!(
                "required CI gate has a changed raw selector mapping for {selector}"
            )
            .into());
        }
    }
    for (selector, variable, expression) in [
        (
            "candidate_required",
            "CANDIDATE_REQUIRED",
            "needs.changes.outputs.package_required == 'true' || needs.changes.outputs.updater_required == 'true'",
        ),
        (
            "updater_bridge_required",
            "UPDATER_BRIDGE_REQUIRED",
            "needs.changes.outputs.updater_required",
        ),
        (
            "updater_contract_required",
            "UPDATER_CONTRACT_REQUIRED",
            "needs.changes.outputs.updater_required",
        ),
        (
            "desktop_web_required",
            "DESKTOP_WEB_REQUIRED",
            "needs.changes.outputs.desktop_required",
        ),
    ] {
        let mapping = format!("{variable}: ${{{{ {expression} }}}}");
        if !gate.lines().any(|line| line.trim() == mapping) {
            return Err(format!(
                "required CI gate has a changed derived selector mapping for {selector}"
            )
            .into());
        }
    }
    for (selector, variable) in SELECTORS.iter().chain(DERIVED) {
        let validation = format!("validate_selector {selector} \"${{{variable}-}}\"");
        if !gate.contains(&validation) {
            return Err(format!("required CI gate does not strictly validate {selector}").into());
        }
    }
    let script = workflow_step_run(gate, "Require relevant gates to pass")?;
    if !script.contains("Classifier job result must be success")
        || !script.contains("actual=%q")
        || script.contains("${{")
        || !script.contains("validate_selector validate_required \"$validate_required\"")
    {
        return Err(
            "required CI gate must fail closed with bounded diagnostics and env mappings".into(),
        );
    }
    for (variable, job) in [
        ("CHANGES_RESULT", "changes"),
        ("STATIC_RESULT", "static"),
        ("RELEASE_CONTRACT_RESULT", "release_contract"),
        ("LINUX_PROCESS_RESULT", "linux_process_runtime"),
        ("RUST_SECURITY_RESULT", "rust_security"),
        ("DESKTOP_SECURITY_RESULT", "desktop_security"),
        ("SITE_SECURITY_RESULT", "site_security"),
        ("VALIDATE_RESULT", "validate"),
        ("CANDIDATE_RESULT", "candidate"),
        ("UPDATER_BRIDGE_RESULT", "updater_bridge"),
        ("UPDATER_CONTRACT_RESULT", "updater_contract"),
        ("UPDATER_E2E_RESULT", "updater_e2e"),
        ("PACKAGED_RESULT", "packaged"),
        ("DESKTOP_WEB_RESULT", "desktop_web"),
        ("SITE_RESULT", "site"),
        ("SIGNING_PROOF_RESULT", "signing_proof"),
    ] {
        let mapping = format!("{variable}: ${{{{ needs.{job}.result }}}}");
        if !gate.lines().any(|line| line.trim() == mapping) {
            return Err(
                format!("required CI gate has a changed job result mapping for {job}").into(),
            );
        }
    }
    for marker in [
        "require_job_result static \"$STATIC_REQUIRED\" \"${STATIC_RESULT-}\"",
        "require_job_result release_contract \"$RELEASE_REQUIRED\" \"${RELEASE_CONTRACT_RESULT-}\"",
        "require_job_result linux_process_runtime \"$RELEASE_REQUIRED\" \"${LINUX_PROCESS_RESULT-}\"",
        "require_job_result rust_security \"$RUST_SECURITY_REQUIRED\" \"${RUST_SECURITY_RESULT-}\"",
        "require_job_result desktop_security \"$DESKTOP_SECURITY_REQUIRED\" \"${DESKTOP_SECURITY_RESULT-}\"",
        "require_job_result site_security \"$SITE_SECURITY_REQUIRED\" \"${SITE_SECURITY_RESULT-}\"",
        "if [[ \"$RUST_REQUIRED\" == \"true\" || \"$DESKTOP_NATIVE_REQUIRED\" == \"true\" ]]",
        "require_job_result validate \"$validate_required\" \"${VALIDATE_RESULT-}\"",
        "require_job_result desktop_web \"$DESKTOP_WEB_REQUIRED\" \"${DESKTOP_WEB_RESULT-}\"",
        "require_job_result candidate \"$CANDIDATE_REQUIRED\" \"${CANDIDATE_RESULT-}\"",
        "require_job_result updater_bridge \"$UPDATER_BRIDGE_REQUIRED\" \"${UPDATER_BRIDGE_RESULT-}\"",
        "require_job_result updater_contract \"$UPDATER_CONTRACT_REQUIRED\" \"${UPDATER_CONTRACT_RESULT-}\"",
        "require_job_result updater_e2e \"$UPDATER_REQUIRED\" \"${UPDATER_E2E_RESULT-}\"",
        "require_job_result packaged \"$PACKAGE_REQUIRED\" \"${PACKAGED_RESULT-}\"",
        "require_job_result site \"$SITE_REQUIRED\" \"${SITE_RESULT-}\"",
        "require_job_result signing_proof \"$SIGNING_PROOF_REQUIRED\" \"${SIGNING_PROOF_RESULT-}\"",
    ] {
        if !script.contains(marker) {
            return Err(
                format!("required CI gate is missing exact job result mapping: {marker}").into(),
            );
        }
    }
    Ok(())
}

fn desktop_browser_artifact_contract(desktop_web: &str, playwright: &str) -> Result<()> {
    let development = workflow_named_step(desktop_web, "Run desktop browser E2E")?;
    require_step_line(development, "id: desktop_e2e", "desktop development E2E")?;
    require_step_line(
        development,
        "PLAYWRIGHT_OUTPUT_DIR: test-results/development-e2e",
        "desktop development E2E",
    )?;
    let bundle = workflow_named_step(desktop_web, "Run production-bundle browser smoke")?;
    require_step_line(bundle, "id: bundle_smoke", "desktop bundle smoke")?;
    require_step_line(
        bundle,
        "PLAYWRIGHT_OUTPUT_DIR: test-results/production-bundle",
        "desktop bundle smoke",
    )?;

    for (name, id, path) in [
        (
            "Upload failed desktop development E2E diagnostics",
            "desktop_e2e",
            "apps/desktop/test-results/development-e2e",
        ),
        (
            "Upload failed desktop bundle smoke diagnostics",
            "bundle_smoke",
            "apps/desktop/test-results/production-bundle",
        ),
    ] {
        let upload = workflow_named_step(desktop_web, name)?;
        let condition =
            format!("if: ${{{{ !cancelled() && failure() && steps.{id}.outcome == 'failure' }}}}");
        let artifact_name = if id == "desktop_e2e" {
            "desktop-e2e-${{ github.run_id }}-${{ github.run_attempt }}"
        } else {
            "desktop-bundle-smoke-${{ github.run_id }}-${{ github.run_attempt }}"
        };
        if !upload
            .contains("actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2")
            || !upload.lines().any(|line| line.trim() == condition)
            || !upload
                .lines()
                .any(|line| line.trim() == format!("name: {artifact_name}"))
            || !upload
                .lines()
                .any(|line| line.trim() == format!("path: {path}"))
            || !upload
                .lines()
                .any(|line| line.trim() == "retention-days: 7")
            || !upload
                .lines()
                .any(|line| line.trim() == "if-no-files-found: ignore")
            || upload.contains("continue-on-error")
        {
            return Err(format!("desktop browser artifact step `{name}` has an unsafe condition, pin, name, path, or retention").into());
        }
    }
    if !playwright.contains("outputDir: process.env.PLAYWRIGHT_OUTPUT_DIR ?? './test-results'")
        || !playwright.contains("trace: 'retain-on-failure'")
        || playwright.contains("reporter:")
    {
        return Err("desktop Playwright diagnostics must use isolated result directories and failure-only traces without claiming an HTML report".into());
    }
    Ok(())
}

fn ci_hardening_workflow_contract(ci: &str, root: &Path) -> Result<()> {
    let changes = workflow_job_between(ci, "changes", "updater_bridge")?;
    classifier_selector_contract(changes)?;
    ci_security_job_contract(ci)?;
    let rust_security = fs::read_to_string(root.join(".github/workflows/rust-security.yml"))?;
    rust_security_workflow_contract(&rust_security)?;
    let javascript_security =
        fs::read_to_string(root.join(".github/workflows/javascript-security.yml"))?;
    javascript_security_workflow_contract(&javascript_security)?;
    let desktop_web = workflow_job_between(ci, "desktop_web", "candidate")?;
    let status = workflow_job_between(ci, "status", "deploy_pages")?;
    aggregate_gate_contract(status)?;
    let playwright = fs::read_to_string(root.join("apps/desktop/playwright.config.ts"))?;
    desktop_browser_artifact_contract(desktop_web, &playwright)?;
    Ok(())
}

fn updater_e2e_bindings_contract(updater: &str) -> Result<()> {
    let normalized = updater.replace("\r\n", "\n").replace('\r', "\n");
    let source_sha =
        "      SKY_CI_SOURCE_SHA: ${{ github.event.pull_request.head.sha || github.sha }}";
    if normalized.matches(source_sha).count() != 1 {
        return Err(
            "updater consumer must bind its own exact workflow source SHA at job scope".into(),
        );
    }

    let candidate = workflow_named_step(&normalized, "Validate and bind exact current candidate")?;
    if !candidate.contains(
        "$candidateRoot = Join-Path $env:RUNNER_TEMP \"sky-auto-player-current-candidate\"",
    ) {
        return Err(
            "candidate validation must use its downloaded runner-local artifact root".into(),
        );
    }
    let candidate_validation = candidate
        .find("cargo xtask ci candidate validate")
        .ok_or("updater consumer must validate the downloaded candidate before binding its root")?;
    let candidate_source = candidate
        .find("--source-sha $env:SKY_CI_SOURCE_SHA")
        .ok_or("candidate validation must bind the exact updater consumer source SHA")?;
    let candidate_success = candidate
        .find("if ($LASTEXITCODE -ne 0)")
        .ok_or("candidate validation must fail before exporting its root")?;
    let candidate_root = candidate
        .find("\"SKY_CANDIDATE_ROOT=$candidateRoot\" | Add-Content $env:GITHUB_ENV")
        .ok_or("validated candidate root must be exported to the later updater step")?;
    if candidate
        .matches("SKY_CANDIDATE_ROOT=$candidateRoot")
        .count()
        != 1
        || candidate_validation >= candidate_source
        || candidate_source >= candidate_success
        || candidate_success >= candidate_root
    {
        return Err(
            "candidate root may be exported only after exact source validation succeeds".into(),
        );
    }

    let bridge = workflow_named_step(&normalized, "Validate and bind exact updater bridge")?;
    if !bridge.contains("cargo xtask ci bridge validate")
        || !bridge.contains("--source-sha $env:SKY_CI_SOURCE_SHA")
    {
        return Err("bridge validation must bind the updater consumer's exact source SHA".into());
    }

    let runtime = workflow_named_step(
        &normalized,
        "Install provided bridge and qualify packaged Tauri updater rotation",
    )?;
    for marker in [
        "cargo xtask ci updater-fixture run",
        "--candidate-root $env:SKY_CANDIDATE_ROOT",
        "--bridge-root $env:SKY_BRIDGE_ROOT",
        "--source-sha $env:SKY_CI_SOURCE_SHA",
    ] {
        if !runtime.contains(marker) {
            return Err(format!(
                "updater runtime qualification is missing its validated job-local binding: {marker}"
            )
            .into());
        }
    }
    Ok(())
}

fn isolated_xtask_rust_runner_step_contract(step: &str) -> Result<()> {
    let build_position = step
        .find("cargo build --manifest-path Cargo.toml --locked -p sky_xtask --bin xtask")
        .ok_or("Rust verification must build the locked xtask executable on a clean runner")?;
    let build_failure_position = step
        .find("if ($LASTEXITCODE -ne 0)")
        .ok_or("Rust verification must fail if the locked xtask build fails")?;
    let copy_position = step
        .find("Copy-Item -LiteralPath \"target/debug/xtask.exe\"")
        .ok_or("Rust verification must copy the built xtask executable to an isolated path")?;
    let run_position = step
        .find("& $isolatedXtask check rust")
        .ok_or("Rust verification must invoke the isolated xtask executable")?;
    let cleanup_position = step
        .find("Remove-Item -LiteralPath $isolatedXtask")
        .ok_or("Rust verification must remove its isolated xtask executable")?;
    if build_position >= build_failure_position
        || build_failure_position >= copy_position
        || copy_position >= run_position
        || run_position >= cleanup_position
        || !step.contains("finally {")
        || step.contains("cargo xtask check rust")
    {
        return Err(
            "Rust verification must run and clean up a copied xtask without holding Cargo's target executable".into(),
        );
    }
    Ok(())
}

fn packaged_ci_build_once_contract_source(source: &str) -> Result<()> {
    let normalized = source.replace("\r\n", "\n");
    let ordinary_ci = normalized
        .split("  deploy_pages:")
        .next()
        .unwrap_or(normalized.as_str());
    if ordinary_ci.matches("actions/attest@").count() != 0
        || ordinary_ci.contains("id-token: write")
        || ordinary_ci.contains("attestations: write")
        || ordinary_ci.contains("artifact-metadata: write")
    {
        return Err("ordinary CI must not create or verify GitHub attestations or request attestation permissions".into());
    }

    let candidate_start = normalized
        .find("  candidate:\n")
        .ok_or("CI workflow is missing the current-candidate producer job")?;
    let candidate_end = normalized[candidate_start..]
        .find("\n  updater_e2e:\n")
        .map(|offset| candidate_start + offset)
        .ok_or("current-candidate producer must precede the updater consumer")?;
    let candidate = &normalized[candidate_start..candidate_end];
    for marker in [
        "name: Build current Tauri candidate",
        "needs: changes",
        "if: needs.changes.outputs.package_required == 'true' || needs.changes.outputs.updater_required == 'true'",
        "bun run tauri build --ci --config",
        "dev:build-info",
        "--profile dist",
        "cargo xtask ci candidate create",
        "--bundle-dir",
        "--public-key",
        "--output-root",
        "--source-sha",
        "actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9",
        "path: ${{ runner.temp }}/sky-auto-player-current-candidate",
    ] {
        if !candidate.contains(marker) {
            return Err(format!(
                "current-candidate producer is missing its required marker: {marker}"
            )
            .into());
        }
    }
    let cleanup_position = candidate
        .find("Remove-Item -LiteralPath $keyPath, \"$keyPath.pub\", $configPath")
        .ok_or("current-candidate producer must delete its private key and build config")?;
    let upload_position = candidate
        .find("actions/upload-artifact@")
        .ok_or("current-candidate producer must upload one workflow artifact")?;
    if cleanup_position >= upload_position {
        return Err("current-candidate private key cleanup must precede artifact upload".into());
    }

    let updater_start = candidate_end;
    let updater_end = normalized[updater_start..]
        .find("\n  packaged:\n")
        .map(|offset| updater_start + offset)
        .ok_or("CI workflow updater consumer must precede the packaged consumer")?;
    let updater = &normalized[updater_start..updater_end];
    updater_sccache_precedes_cargo_contract(updater)?;
    updater_e2e_bindings_contract(updater)?;
    for marker in [
        "name: Updater fixture qualification",
        "needs: [changes, static, candidate, updater_bridge]",
        "actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333",
        "cargo xtask ci candidate validate",
        "cargo xtask ci bridge validate",
        "--candidate-root",
        "--bridge-root",
        "Download updater bridge from this workflow run",
        "cargo xtask ci updater-fixture run",
        "--allow-hosted-disposable-runner",
    ] {
        if !updater.contains(marker) {
            return Err(
                format!("updater consumer is missing its required marker: {marker}").into(),
            );
        }
    }
    if updater.contains("bun run tauri build") {
        return Err("updater consumer must not build a current candidate".into());
    }

    let package_start = updater_end;
    let package_end = normalized[package_start..]
        .find("\n  site:\n")
        .map(|offset| package_start + offset)
        .ok_or("CI workflow packaged consumer must precede the site job")?;
    let packaged = &normalized[package_start..package_end];
    for marker in [
        "name: Packaged v4 Tauri NSIS qualification",
        "needs: [changes, static, candidate]",
        "actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333",
        "cargo xtask ci candidate validate",
        "cargo xtask verify-tauri-bundle",
        "cargo xtask sbom generate",
        "cargo xtask sbom verify",
        "--mode unsigned-zero-budget",
        "current-user install, launch, and uninstall",
        "cargo xtask ci nsis smoke",
        "--allow-hosted-disposable-runner",
        "--registry-mode fresh-install",
        "installer_sha256",
        "updater_signature_sha256",
        "updater_public_key_sha256",
        "INSTALLED_AUTHENTICODE_EVIDENCE.json",
        "actions/upload-artifact@",
    ] {
        if !packaged.contains(marker) {
            return Err(
                format!("packaged consumer is missing its required marker: {marker}").into(),
            );
        }
    }
    for forbidden in [
        "bun run tauri build",
        "TAURI_SIGNING_PRIVATE_KEY",
        "scripts/test_v4_authenticode_integrity.ps1",
        "scripts/test_v4_production_signing_contract.ps1",
        "actions/attest@",
        "id-token: write",
        "attestations: write",
        "name: Resolve GitHub CLI for artifact attestation verification",
        "tauri-update-fixture",
        "dangerousInsecureTransportProtocol",
        "127.0.0.1:17845",
        "CARGO_TARGET_DIR",
        "--features",
        "cargo xtask dist",
        "verify-dist",
        "Sky-Auto-Player-v",
        "Sky-Auto-Player-Updater.exe",
        "MANIFEST.json",
        "PORTABLE_ARTIFACT",
        "portable",
    ] {
        if packaged.contains(forbidden) {
            return Err(format!(
                "packaged consumer contains forbidden producer/attestation work: {forbidden}"
            )
            .into());
        }
    }

    let validate_position = packaged
        .find("name: Validate exact current candidate contract")
        .ok_or("packaged consumer must validate candidate.json before qualification")?;
    packaged_sccache_precedes_cargo_contract(packaged)?;
    let cache_position = packaged
        .find("name: Rust cache")
        .ok_or("packaged consumer must restore Rust cache before staging")?;
    let stage_position = packaged
        .find("name: Stage and re-hash exact current candidate after Rust cache restore")
        .ok_or("packaged consumer must stage the candidate after Rust cache restore")?;
    if validate_position >= cache_position || stage_position <= cache_position {
        return Err(
            "packaged candidate validation/staging order does not preserve the restored target tree"
                .into(),
        );
    }
    for marker in [
        "Get-FileHash -LiteralPath $stagedInstaller -Algorithm SHA256",
        "Get-FileHash -LiteralPath $stagedSignature -Algorithm SHA256",
        "Get-FileHash -LiteralPath $env:SKY_CANDIDATE_PUBLIC_KEY -Algorithm SHA256",
        "Staged candidate hashes do not match the validated candidate contract",
    ] {
        if !packaged.contains(marker) {
            return Err(format!(
                "packaged consumer is missing post-cache staging hash verification: {marker}"
            )
            .into());
        }
    }

    let nsis_harness = include_str!("../nsis_harness.rs");
    for marker in [
        "verify_retired_calibration_upgrade(",
        "RETIRED_CACHE_SENTINEL",
        "cache/input_latency.json",
        "native_calibration.exe",
        "INSTALLED_AUTHENTICODE_EVIDENCE.json",
        "installed Tauri tree contains no project PE files",
        "--selftest-update-active-playback",
        "assert_uninstall_registration_absent()",
        "fn uninstaller_working_directory(",
        "fn finish_uninstall(",
        "wait_tree_timeout(std::time::Duration::from_secs(30))",
        "bounded_install_root_inventory(",
    ] {
        if !nsis_harness.contains(marker) {
            return Err(format!(
                "Rust packaged NSIS owner is missing its required qualification marker: {marker}"
            )
            .into());
        }
    }
    if nsis_harness.contains("uninstaller.parent().ok_or(\"uninstaller has no parent directory\")")
        || !nsis_harness.contains("cwd.starts_with(&install_root)")
    {
        return Err("NSIS uninstaller must run outside the exact install root".into());
    }
    let install_position = packaged
        .find("cargo xtask ci nsis smoke")
        .ok_or("packaged consumer must invoke the Rust-owned NSIS qualification")?;
    let evidence_position = packaged
        .find("name: Emit exact Tauri qualification evidence")
        .ok_or("packaged consumer must emit qualification evidence after NSIS smoke")?;
    if install_position >= evidence_position {
        return Err("Rust NSIS qualification must precede packaging evidence emission".into());
    }

    for marker in [
        "Build bounded unsigned Authenticode PE fixture",
        "rustc --edition 2021 --target x86_64-pc-windows-msvc",
        "Get-AuthenticodeSignature",
        "SKY_AUTHENTICODE_FIXTURE",
        "Run Authenticode tamper regression on controlled unsigned PE fixture",
        "scripts/test_v4_authenticode_integrity.ps1",
        "scripts/test_v4_production_signing_contract.ps1",
        "scripts/setup_v4_test_signing.ps1",
        "scripts/cleanup_v4_test_signing.ps1",
        "linux_process_runtime:",
        "needs: [changes, static, release_contract, rust_security, desktop_security, site_security, validate, desktop_web, candidate, updater_bridge, updater_contract, updater_e2e, packaged, site, linux_process_runtime, signing_proof]",
        "LINUX_PROCESS_RESULT: ${{ needs.linux_process_runtime.result }}",
        "require_job_result release_contract \"$RELEASE_REQUIRED\" \"${RELEASE_CONTRACT_RESULT-}\"",
        "require_job_result linux_process_runtime \"$RELEASE_REQUIRED\" \"${LINUX_PROCESS_RESULT-}\"",
        "CANDIDATE_REQUIRED",
        "CANDIDATE_RESULT",
        "name: Sky Auto Player — required CI gate",
    ] {
        if !normalized.contains(marker) {
            return Err(format!(
                "CI build-once control-plane contract is missing its marker: {marker}"
            )
            .into());
        }
    }
    for forbidden in ["SystemRoot", "notepad.exe"] {
        if normalized.contains(forbidden) {
            return Err(format!(
                "release contract Authenticode fixture must not depend on a system PE: {forbidden}"
            )
            .into());
        }
    }
    Ok(())
}

fn website_action_step<'a>(action: &'a str, name: &str) -> Result<&'a str> {
    let marker = format!("    - name: {name}");
    if action.matches(&marker).count() != 1 {
        return Err(
            format!("website validation action must contain exactly one `{name}` step").into(),
        );
    }
    let start = action
        .find(&marker)
        .ok_or_else(|| format!("website validation action is missing `{name}`"))?;
    let end = action[start + marker.len()..]
        .find("\n    - name:")
        .map_or(action.len(), |offset| start + marker.len() + offset);
    Ok(&action[start..end])
}

fn website_validation_contract(action: &str, package: &str) -> Result<()> {
    let forbidden_action_markers = [
        "sync:version",
        "precheck",
        "prebuild",
        "check:ci",
        "build:ci",
        "cargo ",
        "tauri build",
    ];
    for marker in forbidden_action_markers {
        if action.contains(marker) {
            return Err(format!(
                "website validation action must not synchronize versions or invoke Cargo/Tauri: {marker}"
            )
            .into());
        }
    }

    let required_steps = [
        (
            "Install dependencies",
            "apps/website",
            "bun install --frozen-lockfile",
        ),
        (
            "Validate published release metadata",
            "apps/website",
            "bun run test:unit",
        ),
        ("Type and Astro checks", "apps/website", "bun run check"),
        ("Lint", "apps/website", "bun run lint"),
        ("Formatting", "apps/website", "bun run format:check"),
        ("Build static site", "apps/website", "bun run build"),
        (
            "Verify required output",
            "apps/website",
            "bun run verify:dist",
        ),
        ("Verify SEO contracts", "apps/website", "bun run verify:seo"),
        (
            "Install Playwright Chromium",
            "apps/website",
            "bunx playwright install chromium --with-deps",
        ),
        (
            "Run browser E2E and accessibility tests",
            "apps/website",
            "bun run test:e2e",
        ),
    ];
    let mut previous_position = None;
    for (name, working_directory, command) in required_steps {
        let step = website_action_step(action, name)?;
        let position = action
            .find(&format!("    - name: {name}"))
            .ok_or_else(|| format!("website validation action is missing `{name}`"))?;
        if previous_position.is_some_and(|previous| previous >= position) {
            return Err("website validation action steps are out of order".into());
        }
        previous_position = Some(position);

        if !step
            .lines()
            .any(|line| line.trim() == format!("working-directory: {working_directory}"))
        {
            return Err(format!(
                "website validation step `{name}` must run from {working_directory}"
            )
            .into());
        }
        let run_commands = step
            .lines()
            .filter_map(|line| line.trim().strip_prefix("run:"))
            .map(str::trim)
            .collect::<Vec<_>>();
        if run_commands.len() != 1 || run_commands[0] != command {
            return Err(
                format!("website validation step `{name}` must run only `{command}`").into(),
            );
        }
        if [
            "if:",
            "continue-on-error: true",
            "|| true",
            "exit 0",
            "echo ",
            "printf ",
        ]
        .iter()
        .any(|marker| step.contains(marker))
        {
            return Err(format!(
                "website validation step `{name}` must not be conditional, ignored, or faked"
            )
            .into());
        }
    }
    if action.matches("run: bun run test:unit").count() != 1
        || action.matches("run: bun run build").count() != 1
    {
        return Err(
            "website metadata validation and static build must each run exactly once".into(),
        );
    }

    let package: serde_json::Value = serde_json::from_str(package)
        .map_err(|error| format!("website package manifest must be valid JSON: {error}"))?;
    let scripts = package
        .get("scripts")
        .and_then(serde_json::Value::as_object)
        .ok_or("website package manifest must declare scripts")?;
    for (name, command) in [
        ("check", "astro check"),
        ("lint", "eslint ."),
        ("format:check", "prettier --check ."),
        ("build", "astro build"),
        ("verify:dist", "bun scripts/verify-dist.mjs"),
        ("verify:seo", "bun scripts/verify-seo.mjs"),
        ("test:unit", "bun test tests/unit"),
        (
            "test:e2e",
            "bun scripts/run-e2e.mjs tests/e2e/accessibility.spec.ts tests/e2e/locale-switch-contrast.spec.ts tests/e2e/navigation.spec.ts tests/e2e/site-contracts.spec.ts",
        ),
    ] {
        if scripts.get(name).and_then(serde_json::Value::as_str) != Some(command) {
            return Err(format!(
                "website package script `{name}` must remain the direct command `{command}`"
            )
            .into());
        }
    }
    for forbidden in [
        "precheck",
        "prebuild",
        "sync:version",
        "check:ci",
        "build:ci",
    ] {
        if scripts.contains_key(forbidden) {
            return Err(format!(
                "website package must not restore version-sync or CI-only hooks: {forbidden}"
            )
            .into());
        }
    }
    if scripts
        .values()
        .filter_map(serde_json::Value::as_str)
        .any(|script| {
            let script = script.to_ascii_lowercase();
            script.contains("cargo ")
                || script.contains("sync:version")
                || script.contains("tauri build")
        })
    {
        return Err(
            "website package scripts must not invoke Cargo, Tauri, or version synchronization"
                .into(),
        );
    }
    Ok(())
}

fn website_artifact_upload_contract(source: &str, owner: &str) -> Result<()> {
    if source.matches("actions/upload-pages-artifact@").count() != 1 {
        return Err(format!(
            "{owner} must upload exactly one Pages artifact from its built website"
        )
        .into());
    }
    if source.matches("path: apps/website/dist").count() != 1 {
        return Err(
            format!("{owner} must upload exactly apps/website/dist as its Pages artifact").into(),
        );
    }
    let upload = source
        .find("actions/upload-pages-artifact@")
        .ok_or_else(|| format!("{owner} is missing its Pages artifact upload"))?;
    let path = source
        .find("path: apps/website/dist")
        .ok_or_else(|| format!("{owner} is missing the built website artifact path"))?;
    if upload >= path || source.contains("path: site/dist") {
        return Err(format!(
            "{owner} must place the relocated website output under its Pages artifact upload"
        )
        .into());
    }
    Ok(())
}

fn website_recovery_workflow_contract(pages: &str) -> Result<()> {
    let normalized_pages = super::normalize_source_line_endings(pages);
    let pages = normalized_pages.as_str();
    website_artifact_upload_contract(pages, "manual Pages recovery")?;
    let security_job = workflow_job_between(pages, "website_security", "build")?;
    for marker in [
        "./.github/workflows/javascript-security.yml",
        "ecosystem: site",
        "source_sha: ${{ github.sha }}",
        "require_main: true",
    ] {
        if !security_job.contains(marker) {
            return Err(format!(
                "manual Pages recovery is missing its exact-source website security gate: {marker}"
            )
            .into());
        }
    }
    let build_job = workflow_job_between(pages, "build", "deploy")?;
    if !build_job.contains("needs: website_security")
        || !build_job.contains("ref: ${{ github.sha }}")
        || !build_job.contains("test \"$GITHUB_REF\" = \"refs/heads/main\"")
        || !build_job.contains("git rev-parse --verify 'HEAD^{commit}'")
    {
        return Err("manual Pages build must depend on the exact-source website scan and require canonical main".into());
    }
    let build = pages
        .find("run: bun run build")
        .ok_or("manual Pages recovery must build the website")?;
    let output = pages
        .find("run: bun run verify:dist")
        .ok_or("manual Pages recovery must verify built website output")?;
    let seo = pages
        .find("run: bun run verify:seo")
        .ok_or("manual Pages recovery must verify website SEO")?;
    let upload = pages
        .find("actions/upload-pages-artifact@")
        .ok_or("manual Pages recovery must upload the validated Pages artifact")?;
    let deploy = pages
        .find("\n  deploy:")
        .ok_or("manual Pages recovery must keep deployment in a gated job")?;
    if !(build < output && output < seo && seo < upload && upload < deploy) {
        return Err(
            "manual Pages recovery must build, verify output and SEO, upload one artifact, then deploy".into(),
        );
    }
    let deploy_job = &pages[deploy..];
    for marker in [
        "needs: build",
        "pages: write",
        "id-token: write",
        "actions/deploy-pages@",
    ] {
        if !deploy_job.contains(marker) {
            return Err(
                format!("manual Pages deployment gate is missing its marker: {marker}").into(),
            );
        }
    }
    if deploy_job.contains("bun run build")
        || deploy_job.contains("actions/upload-pages-artifact@")
        || deploy_job.contains("actions/download-artifact@")
    {
        return Err(
            "manual Pages deployment must consume the single validated artifact without rebuilding"
                .into(),
        );
    }
    Ok(())
}

fn website_required_status_contract(status: &str) -> Result<()> {
    for marker in [
        "SITE_REQUIRED: ${{ needs.changes.outputs.site_required }}",
        "SITE_SECURITY_REQUIRED: ${{ needs.changes.outputs.site_security_required }}",
        "SITE_RESULT: ${{ needs.site.result }}",
        "SITE_SECURITY_RESULT: ${{ needs.site_security.result }}",
    ] {
        if !status.lines().any(|line| line.trim() == marker) {
            return Err(format!(
                "required CI aggregate must fail closed on website validation: missing {marker}"
            )
            .into());
        }
    }
    let step_marker = "      - name: Require relevant gates to pass";
    let start = status
        .find(step_marker)
        .ok_or("required CI aggregate is missing its gate step")?;
    let end = status[start + step_marker.len()..]
        .find("\n      - name:")
        .map_or(status.len(), |offset| start + step_marker.len() + offset);
    let gate = &status[start..end];
    let website_result_check = "require_job_result site \"$SITE_REQUIRED\" \"${SITE_RESULT-}\"";
    let website_security_check =
        "require_job_result site_security \"$SITE_SECURITY_REQUIRED\" \"${SITE_SECURITY_RESULT-}\"";
    if !gate.lines().any(|line| line.trim() == website_result_check)
        || !gate
            .lines()
            .any(|line| line.trim() == website_security_check)
        || gate.contains("continue-on-error: true")
        || gate.contains("if: false")
        || gate.contains("|| true")
    {
        return Err(
            "required CI aggregate must execute the website success-or-skipped gate without bypasses"
                .into(),
        );
    }
    Ok(())
}

fn website_pages_deploy_contract(ci: &str) -> Result<()> {
    let site = workflow_job_between(ci, "site", "status")?;
    if !site.contains("ref: ${{ github.event.pull_request.head.sha || github.sha }}") {
        return Err("website validation must build from the exact event source".into());
    }
    let source_identity = workflow_named_step(site, "Verify exact source for Pages artifact")?;
    if !source_identity
        .contains("EXPECTED_SOURCE_SHA: ${{ github.event.pull_request.head.sha || github.sha }}")
        || !source_identity.contains("git rev-parse --verify 'HEAD^{commit}'")
    {
        return Err(
            "Pages artifact must be bound to the exact source SHA that was validated".into(),
        );
    }
    let deploy_start = ci
        .find("\n  deploy_pages:\n")
        .ok_or("CI is missing automatic Pages deployment job")?;
    let deploy = &ci[deploy_start..];
    for marker in [
        "needs: [changes, site_security, site, status]",
        "needs.changes.outputs.site_required == 'true'",
        "needs.changes.outputs.site_security_required == 'true'",
        "needs.site_security.result == 'success'",
        "needs.site.result == 'success'",
        "needs.status.result == 'success'",
        "github.event_name == 'push'",
        "github.ref == 'refs/heads/main'",
        "actions/deploy-pages@",
    ] {
        if !deploy.contains(marker) {
            return Err(format!("automatic Pages deployment is missing its exact-source security or validation gate: {marker}").into());
        }
    }
    if deploy.contains("actions/checkout@")
        || deploy.contains("actions/upload-pages-artifact@")
        || deploy.contains("bun run build")
    {
        return Err("automatic Pages deployment must consume the artifact uploaded by the exact-source validated site job".into());
    }
    Ok(())
}

pub(super) fn packaged_ci_contract(root: &Path) -> Result<()> {
    let path = root.join(".github/workflows/ci.yml");
    packaged_ci_contract_source(&fs::read_to_string(&path)?)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let candidate = fs::read_to_string(root.join("xtask/src/ci_candidate.rs"))?;
    for marker in [
        "schema_version",
        "source_sha",
        "installer_sha256",
        "updater_signature_sha256",
        "updater_public_key_sha256",
        "deny_unknown_fields",
        "direct_files",
        "sha256_file",
        "validate_public_key",
        "validate_safe_filename",
        "candidate artifact must contain exactly four files",
        "create_and_validate_preserve_candidate_v3_schema_and_exact_inventory",
        "rejects_tampered_installer_signature_public_key_and_source_identity",
        "rejects_traversal_and_unexpected_inventory",
        "rejects_unknown_candidate_manifest_fields",
        "public_key_and_safe_filename_rules_reject_private_material_and_paths",
    ] {
        if !candidate.contains(marker) {
            return Err(format!(
                "Rust current-candidate contract is missing its fail-closed marker: {marker}"
            )
            .into());
        }
    }
    let bridge = fs::read_to_string(root.join("xtask/src/ci_bridge.rs"))?;
    for marker in [
        "schema_version",
        "source_sha",
        "installer_sha256",
        "sentinel_id",
        "sentinel_content_sha256",
        "deny_unknown_fields",
        "direct_files",
        "PRIVATE KEY",
        "bridge artifact must contain exactly two files",
        "create_and_validate_preserve_bridge_v1_schema_and_exact_files",
        "rejects_tampered_installer_wrong_source_and_expected_binding_mismatch",
        "rejects_extra_private_material_signature_paths_and_unknown_json_fields",
        "operation_options_reject_unknown_names_and_duplicates",
    ] {
        if !bridge.contains(marker) {
            return Err(format!(
                "Rust updater-bridge contract is missing its fail-closed marker: {marker}"
            )
            .into());
        }
    }
    let artifacts = fs::read_to_string(root.join("xtask/src/ci_artifacts.rs"))?;
    for marker in [
        "validate_commit_sha",
        "validate_digest",
        "validate_safe_filename",
        "is_reparse_point",
        "direct_files",
        "replace_file_with_rollback",
        "replacement_restores_the_original_when_staging_rename_fails",
        "staging_directory_is_removed_after_an_error",
    ] {
        if !artifacts.contains(marker) {
            return Err(format!(
                "Rust artifact primitives are missing their fail-closed marker: {marker}"
            )
            .into());
        }
    }
    let startup_calibration = fs::read_to_string(root.join("xtask/src/startup_calibration.rs"))?;
    for marker in [
        "startup calibration project-evidence",
        "canonical_projection_bytes",
        "SHA256 {digest}",
        "startup_projection_normalizes_line_endings_and_hashes_exact_utf8_bytes",
        "startup_projection_rejects_empty_input_and_paths_without_file_names",
    ] {
        if !startup_calibration.contains(marker) {
            return Err(format!(
                "Rust startup calibration evidence projection is missing its contract marker: {marker}"
            )
            .into());
        }
    }
    let xtask_main = fs::read_to_string(root.join("xtask/src/main.rs"))?;
    for marker in [
        "cargo xtask startup-calibration project-evidence",
        "\"startup-calibration\" => startup_calibration::run(&args[1..])",
    ] {
        if !xtask_main.contains(marker) {
            return Err(format!(
                "Rust xtask help/dispatcher does not expose the live startup projection command: {marker}"
            )
            .into());
        }
    }
    let classifier = fs::read_to_string(root.join("xtask/src/ci_classifier.rs"))?;
    let classifier_tests = fs::read_to_string(root.join("xtask/src/ci_classifier/tests.rs"))?;
    ci_classifier_source_contract(&classifier, &classifier_tests)?;
    let process_tree =
        fs::read_to_string(root.join("crates/sky_windows_security/src/process_tree.rs"))?;
    process_tree_boundary_contract(&process_tree)?;
    for script in [
        "scripts/ci_classify.ps1",
        "scripts/test_ci_classify.ps1",
        "scripts/ci_validate_candidate.ps1",
        "scripts/test_ci_validate_candidate.ps1",
        "scripts/ci_validate_bridge.ps1",
        "scripts/test_ci_validate_bridge.ps1",
    ] {
        if root.join(script).exists() {
            return Err(
                format!("migrated PowerShell CI implementation remains present: {script}").into(),
            );
        }
    }
    println!("[xtask] canonical v4 packaged CI Tauri contract: PASS");
    Ok(())
}

fn process_tree_boundary_contract(source: &str) -> Result<()> {
    let source = super::normalize_source_line_endings(source);
    if !source.contains("#[cfg(not(windows))]\n    pub fn terminate")
        || !source.contains("Windows process-tree termination is unavailable")
    {
        return Err(
            "Windows process-tree boundary must expose a fail-closed cross-platform API".into(),
        );
    }
    Ok(())
}

const ACTIVE_CI_WORKFLOW_FILES: &[&str] = &[
    ".github/workflows/ci.yml",
    ".github/workflows/javascript-security.yml",
    ".github/workflows/pages.yml",
    ".github/workflows/release-v4.yml",
    ".github/workflows/rust-security.yml",
    ".github/workflows/v4-metadata-recovery.yml",
];

fn validate_active_github_hosted_ubuntu_labels(_relative: &str, source: &str) -> Result<()> {
    for line in source.lines() {
        let trimmed = line.trim_start();
        if !trimmed.starts_with("runs-on:") || !trimmed.contains("ubuntu-") {
            continue;
        }
        if trimmed != "runs-on: ubuntu-latest" {
            return Err(format!(
                "active GitHub-hosted Linux job must use ubuntu-latest: {trimmed}"
            )
            .into());
        }
    }
    Ok(())
}

pub(super) fn ci_control_plane_contract(root: &Path) -> Result<()> {
    let workflows_root = root.join(".github/workflows");
    let mut observed = BTreeSet::new();
    for entry in fs::read_dir(&workflows_root)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(root)
            .map_err(|error| error.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        if matches!(
            entry
                .path()
                .extension()
                .and_then(|extension| extension.to_str()),
            Some("yml" | "yaml")
        ) {
            observed.insert(relative);
        }
    }
    let expected = ACTIVE_CI_WORKFLOW_FILES
        .iter()
        .map(|path| (*path).to_owned())
        .collect::<BTreeSet<_>>();
    if observed != expected {
        return Err(format!(
            "active CI workflow set is not locked: observed={observed:?}, expected={expected:?}"
        )
        .into());
    }
    for relative in ACTIVE_CI_WORKFLOW_FILES {
        let source = fs::read_to_string(root.join(relative))?;
        validate_active_github_hosted_ubuntu_labels(relative, &source)
            .map_err(|error| format!("{relative}: {error}"))?;
    }

    let ci = fs::read_to_string(root.join(".github/workflows/ci.yml"))?.replace("\r\n", "\n");
    for output in [
        "rust_required",
        "desktop_required",
        "desktop_native_required",
        "desktop_e2e_required",
        "package_required",
        "updater_required",
        "release_required",
        "signing_proof_required",
        "rust_security_required",
        "desktop_security_required",
        "site_security_required",
        "site_required",
        "static_required",
        "classification_reason",
    ] {
        let marker = format!("{output}: ${{{{ steps.classify.outputs.{output} }}}}");
        if !ci.contains(&marker) {
            return Err(format!("CI is missing classifier output projection: {output}").into());
        }
    }
    for marker in [
        "cargo xtask ci classify",
        "cargo test --locked --manifest-path xtask/Cargo.toml",
        "node --test scripts/ci_metrics.test.mjs",
        "Test read-only CI metrics and offline fixtures",
        "github.event.pull_request.base.sha",
        "github.event.pull_request.head.sha",
        "github.event.pull_request.number",
        "github.event.pull_request.base.ref",
        "github.event.before",
        "classifier_args+=(--full)",
        "classifier_args+=(--diff-mode pr --base-sha",
        "classifier_args+=(--diff-mode push --base-sha",
        "17 3 * * 0",
        "cancel-in-progress: ${{ github.event_name == 'pull_request' }}",
        "static_required:",
        "desktop_e2e_required == 'true'",
        "name: Website validation",
        "if: needs.changes.outputs.site_required == 'true'",
        "if: needs.changes.outputs.rust_security_required == 'true'",
        "if: needs.changes.outputs.desktop_security_required == 'true'",
        "if: needs.changes.outputs.site_security_required == 'true'",
        "if: needs.changes.outputs.signing_proof_required == 'true'",
        "name: Sky Auto Player — required CI gate",
        "needs: [changes, static, release_contract, rust_security, desktop_security, site_security, validate, desktop_web, candidate, updater_bridge, updater_contract, updater_e2e, packaged, site, linux_process_runtime, signing_proof]",
    ] {
        if !ci.contains(marker) {
            return Err(
                format!("CI control-plane contract is missing its marker: {marker}").into(),
            );
        }
    }
    for forbidden in [
        "cargo run --manifest-path rust/tools",
        "contains(steps.classify.outputs.classification_reason",
    ] {
        if ci.contains(forbidden) {
            return Err(format!(
                "CI control-plane contract contains retired classifier wiring: {forbidden}"
            )
            .into());
        }
    }
    ci_hardening_workflow_contract(&ci, root)
        .map_err(|error| format!("CI hardening contract: {error}"))?;
    website_pages_deploy_contract(&ci)
        .map_err(|error| format!("Pages deployment contract: {error}"))?;

    let bridge_start = ci
        .find("\n  updater_bridge:\n")
        .ok_or("CI is missing the updater_bridge producer job")?;
    let static_start = ci
        .find("\n  static:\n")
        .ok_or("CI is missing the static job boundary")?;
    let updater_contract_start = ci
        .find("\n  updater_contract:\n")
        .ok_or("CI is missing the updater_contract job")?;
    if bridge_start >= updater_contract_start || updater_contract_start >= static_start {
        return Err("updater_bridge and updater_contract must fan out before static".into());
    }
    let bridge = &ci[bridge_start..updater_contract_start];
    for marker in [
        "name: Build updater bridge fixture",
        "needs: changes",
        "if: needs.changes.outputs.updater_required == 'true'",
        "runs-on: windows-latest",
        "Build exactly one updater bridge fixture",
        "cargo xtask ci bridge build-fixture",
        "cargo xtask ci bridge validate",
        "bridge.json",
        "actions/upload-artifact@",
    ] {
        if !bridge.contains(marker) {
            return Err(format!("updater_bridge producer is missing its marker: {marker}").into());
        }
    }
    let static_gate_marker = "cargo xtask check static --skip-supply-chain";
    if !ci.contains(static_gate_marker) {
        return Err(format!(
            "CI static gate is missing its failure-injection/security check: {static_gate_marker}"
        )
        .into());
    }
    if bridge.matches("bun run tauri build").count() != 0 {
        return Err(
            "updater_bridge workflow must delegate its single build to the producer script".into(),
        );
    }
    let updater_fixture = fs::read_to_string(root.join("xtask/src/updater_fixture.rs"))?;
    let updater_tests = fs::read_to_string(root.join("xtask/src/updater_fixture/tests.rs"))?;
    updater_bridge_source_contract(&updater_fixture, &updater_tests)?;
    let updater_contract = &ci[updater_contract_start..static_start];
    for marker in [
        "name: Updater key-rotation contract",
        "needs: changes",
        "if: needs.changes.outputs.updater_required == 'true'",
        "runs-on: windows-latest",
        "uses: ./.github/actions/setup-rust-pinned",
        "bun-version-file: .bun-version",
        "bun install --frozen-lockfile",
        "Test Tauri signer key pair interoperability",
        "tauri_signer_pair_is_verified_by_rust_and_rejects_malformed_or_wrong_pair",
        "cargo test --locked --manifest-path xtask/Cargo.toml updater_fixture::tests::tauri_signer_pair_is_verified_by_rust_and_rejects_malformed_or_wrong_pair -- --ignored --exact",
        "scripts/test_v4_updater_key_rotation.ps1",
        "contents: read",
    ] {
        if !updater_contract.contains(marker) {
            return Err(
                format!("updater_contract is missing its required marker: {marker}").into(),
            );
        }
    }
    if updater_contract
        .lines()
        .filter(|line| line.contains("needs.changes.outputs."))
        .count()
        != 1
        || updater_contract.contains("actions/upload-artifact@")
        || updater_contract.contains("attestations:")
        || updater_contract.contains("id-token:")
    {
        return Err(
            "updater_contract must be keyed only by updater_required and must not upload or attest"
                .into(),
        );
    }
    if updater_contract
        .matches("scripts/test_v4_updater_key_rotation.ps1")
        .count()
        != 1
    {
        return Err("updater_contract must run key rotation exactly once".into());
    }
    let candidate_start = ci
        .find("\n  candidate:\n")
        .ok_or("CI is missing the candidate producer job")?;
    let updater_start = ci
        .find("\n  updater_e2e:\n")
        .ok_or("CI is missing the updater consumer job")?;
    if bridge_start >= candidate_start || candidate_start >= updater_start {
        return Err(
            "candidate and updater_bridge producers must precede the updater consumer".into(),
        );
    }
    let candidate = &ci[candidate_start..updater_start];
    if !candidate.contains("needs: changes")
        || candidate.matches("bun run tauri build").count() != 1
    {
        return Err("candidate must have one direct current-candidate tauri build".into());
    }
    let updater_end = ci
        .find("\n  packaged:\n")
        .ok_or("CI is missing the packaged job boundary")?;
    let updater = &ci[updater_start..updater_end];
    for marker in [
        "needs: [changes, static, candidate, updater_bridge]",
        "Download current candidate from this workflow run",
        "Validate and bind exact current candidate",
        "cargo xtask ci candidate validate",
        "Download updater bridge from this workflow run",
        "cargo xtask ci bridge validate",
        "cargo xtask ci updater-fixture run",
        "--candidate-root $env:SKY_CANDIDATE_ROOT",
        "--bridge-root $env:SKY_BRIDGE_ROOT",
        "--allow-hosted-disposable-runner",
    ] {
        if !updater.contains(marker) {
            return Err(format!(
                "updater consumer is missing its provided-bridge marker: {marker}"
            )
            .into());
        }
    }
    if updater.contains("bun run tauri build") || updater.contains("bun run build") {
        return Err(
            "provided updater consumer must not build a bridge, candidate, or frontend".into(),
        );
    }
    if updater.contains("scripts/test_v4_updater_key_rotation.ps1")
        || updater.contains("updater_contract")
    {
        return Err(
            "updater_e2e must retain runtime qualification without depending on updater_contract"
                .into(),
        );
    }
    let packaged_start = updater_end;
    let status_boundary = ci
        .find("\n  status:\n")
        .ok_or("CI is missing the required aggregate gate")?;
    let packaged = &ci[packaged_start..status_boundary];
    if packaged.contains("updater_contract") {
        return Err("packaged must not depend on updater_contract".into());
    }
    if candidate.contains("updater_contract") || bridge.contains("updater_contract") {
        return Err("candidate and updater_bridge must not depend on updater_contract".into());
    }
    let validate_start = ci
        .find("\n  validate:\n")
        .ok_or("CI is missing the validate job")?;
    let desktop_web_start = ci
        .find("\n  desktop_web:\n")
        .ok_or("CI is missing the desktop_web job")?;
    if validate_start >= desktop_web_start || desktop_web_start >= candidate_start {
        return Err("desktop_web must be a separate lane before candidate qualification".into());
    }
    let validate = &ci[validate_start..desktop_web_start];
    if !validate.contains("cargo xtask check desktop-native")
        || validate.contains("oven-sh/setup-bun")
        || validate.contains("bun install")
        || validate.contains("playwright")
        || validate.contains("Chromium")
        || validate.contains("test:e2e")
    {
        return Err("Windows validation must contain native-only desktop ownership".into());
    }
    if validate
        .matches("name: Fail fast on Windows validation dependencies")
        .count()
        != 1
        || validate
            .matches(
                "pwsh scripts/ci_require_windows_tools.ps1 -Tool cargo,rustc,rustup,git,sccache",
            )
            .count()
            != 1
        || validate.contains("Fail fast on Rust validation dependencies")
        || validate.contains("Fail fast on native desktop validation dependencies")
    {
        return Err(
            "Windows validation must consolidate its shared dependency check exactly once".into(),
        );
    }
    let rust_check_position = validate
        .find("name: Repository verification — Rust")
        .ok_or("Windows validation is missing its Rust repository verification step")?;
    let rust_check_step_end = validate[rust_check_position..]
        .find("\n      - name:")
        .map_or(validate.len(), |offset| rust_check_position + offset);
    isolated_xtask_rust_runner_step_contract(&validate[rust_check_position..rust_check_step_end])?;
    let rust_cache_position = validate
        .find("name: Rust cache")
        .ok_or("Windows validation is missing its Rust cache step")?;
    let dependency_check_position = validate
        .find("name: Fail fast on Windows validation dependencies")
        .ok_or("Windows validation is missing its shared dependency check")?;
    let first_repository_check_position = validate
        .find("name: Repository verification — Rust")
        .ok_or("Windows validation is missing its first repository verification step")?;
    if rust_cache_position >= dependency_check_position
        || dependency_check_position >= first_repository_check_position
    {
        return Err("Windows validation must cache dependencies before repository checks".into());
    }
    if validate.contains("cargo xtask calibration build")
        || validate.contains("native_calibration.exe")
        || validate.contains("Stage calibration resource")
    {
        return Err(
            "Windows validation must not build or stage the retired calibration executable".into(),
        );
    }
    if validate.contains(
        "        if: needs.changes.outputs.rust_required == 'true' || needs.changes.outputs.desktop_native_required == 'true'",
    ) {
        return Err(
            "Windows validation toolchain setup must not repeat the job-level predicate".into(),
        );
    }
    for marker in [
        "      - name: Repository verification — Rust\n        if: needs.changes.outputs.rust_required == 'true'",
        "      - name: Repository verification — native desktop\n        if: needs.changes.outputs.desktop_native_required == 'true'",
    ] {
        if !validate.contains(marker) {
            return Err(format!(
                "Windows validation lost its lane-specific repository predicate: {marker}"
            )
            .into());
        }
    }
    let desktop_web_end = ci
        .find("\n  site:\n")
        .ok_or("CI is missing the site job boundary")?;
    let desktop_web = &ci[desktop_web_start..desktop_web_end];
    for marker in [
        "name: Desktop web and browser validation",
        "needs: changes",
        "if: needs.changes.outputs.desktop_required == 'true'",
        "runs-on: ubuntu-latest",
        "bun-version-file: .bun-version",
        "bun install --frozen-lockfile",
        "bun run check",
        "desktop_e2e_required == 'true'",
        "node_modules/playwright/cli.js --version",
        "node_modules/playwright/cli.js install chromium",
        "bun run test:e2e",
    ] {
        if !desktop_web.contains(marker) {
            return Err(format!("desktop_web job is missing its marker: {marker}").into());
        }
    }
    let status_start = ci
        .find("\n  status:\n")
        .ok_or("CI is missing the required aggregate gate")?;
    let deploy_start = ci
        .find("\n  deploy_pages:\n")
        .ok_or("CI is missing the deploy_pages job")?;
    if desktop_web_end >= status_start || status_start >= deploy_start {
        return Err("CI site validation, status, and Pages deployment must remain ordered".into());
    }
    let status = &ci[status_start..deploy_start];
    website_required_status_contract(status)?;
    for marker in [
        "UPDATER_BRIDGE_REQUIRED",
        "UPDATER_BRIDGE_RESULT",
        "LINUX_PROCESS_RESULT",
        "needs.linux_process_runtime.result",
        "SIGNING_PROOF_REQUIRED",
        "SIGNING_PROOF_RESULT",
        "needs.signing_proof.result",
        "UPDATER_CONTRACT_REQUIRED",
        "UPDATER_CONTRACT_RESULT",
        "DESKTOP_WEB_REQUIRED",
        "DESKTOP_WEB_RESULT",
        "require_job_result updater_bridge \"$UPDATER_BRIDGE_REQUIRED\" \"${UPDATER_BRIDGE_RESULT-}\"",
        "require_job_result updater_contract \"$UPDATER_CONTRACT_REQUIRED\" \"${UPDATER_CONTRACT_RESULT-}\"",
        "require_job_result desktop_web \"$DESKTOP_WEB_REQUIRED\" \"${DESKTOP_WEB_RESULT-}\"",
        "require_job_result signing_proof \"$SIGNING_PROOF_REQUIRED\" \"${SIGNING_PROOF_RESULT-}\"",
        "require_job_result linux_process_runtime \"$RELEASE_REQUIRED\" \"${LINUX_PROCESS_RESULT-}\"",
        "Sky Auto Player — required CI gate",
    ] {
        if !status.contains(marker) {
            return Err(format!(
                "required aggregate gate is missing its fail-closed marker: {marker}"
            )
            .into());
        }
    }
    if status.contains("DESKTOP_E2E_REQUIRED") {
        return Err(
            "required aggregate gate must not project the unused DESKTOP_E2E_REQUIRED variable"
                .into(),
        );
    }
    if status.contains("deploy_pages") {
        return Err("required CI status gate must not depend on deploy_pages".into());
    }
    let site = &ci[desktop_web_end..status_start];
    website_artifact_upload_contract(site, "CI website validation job")?;
    for marker in [
        "name: Website validation",
        "uses: ./.github/actions/site-validate",
        "name: Upload validated Pages artifact",
        "actions/upload-pages-artifact@fc324d3547104276b827a68afc52ff2a11cc49c9",
        "path: apps/website/dist",
    ] {
        if !site.contains(marker) {
            return Err(
                format!("CI site artifact contract is missing its marker: {marker}").into(),
            );
        }
    }
    for forbidden in [
        "pages: write",
        "id-token: write",
        "oven-sh/setup-bun",
        "bun install",
        "bun run build",
        "actions/download-artifact@",
    ] {
        if site.contains(forbidden) {
            return Err(
                format!("CI site validation job contains deploy-only work: {forbidden}").into(),
            );
        }
    }
    let deploy = &ci[deploy_start..];
    for marker in [
        "name: Deploy validated website",
        "needs: [changes, site_security, site, status]",
        "always() &&",
        "github.event_name == 'push'",
        "github.ref == 'refs/heads/main'",
        "needs.changes.outputs.site_required == 'true'",
        "needs.changes.outputs.site_security_required == 'true'",
        "needs.site_security.result == 'success'",
        "needs.site.result == 'success'",
        "needs.status.result == 'success'",
        "contents: read",
        "pages: write",
        "id-token: write",
        "name: github-pages",
        "url: ${{ steps.deployment.outputs.page_url }}",
        "actions/configure-pages@45bfe0192ca1faeb007ade9deae92b16b8254a0d",
        "id: deployment",
        "actions/deploy-pages@368f82528645a54fb793d4d04e342629a3f51346",
    ] {
        if !deploy.contains(marker) {
            return Err(
                format!("CI Pages deployment contract is missing its marker: {marker}").into(),
            );
        }
    }
    for forbidden in [
        "actions/checkout@",
        "oven-sh/setup-bun",
        "bun install",
        "bun run build",
        "site-validate",
        "actions/download-artifact@",
    ] {
        if deploy.contains(forbidden) {
            return Err(format!("CI Pages deployment job must not contain: {forbidden}").into());
        }
    }
    let site_action = fs::read_to_string(root.join(".github/actions/site-validate/action.yml"))?;
    let site_package = fs::read_to_string(root.join("apps/website/package.json"))?;
    website_validation_contract(&site_action, &site_package)?;
    let topology = fs::read_to_string(root.join("docs/ci-validation-topology.md"))?;
    for marker in [
        "# CI validation topology",
        "## Triggers",
        "## Classifier outputs",
        "## Representative path matrix",
        "## Build-once boundaries",
        "## Deliberate non-deduplication",
        "## Safe classifier extension procedure",
        "docs/releases/**",
        "apps/website/dist",
        "workflow_dispatch",
        "Unknown paths",
    ] {
        if !topology.contains(marker) {
            return Err(format!(
                "CI validation topology documentation is missing its marker: {marker}"
            )
            .into());
        }
    }
    let pages = fs::read_to_string(root.join(".github/workflows/pages.yml"))?;
    website_recovery_workflow_contract(&pages)?;
    if !workflow_declares_only_dispatch(&pages) {
        return Err(
            "Pages recovery workflow must retain workflow_dispatch as its only trigger".into(),
        );
    }
    if pages.contains("./.github/actions/site-validate") || pages.contains("test:e2e") {
        return Err("Pages deploy workflow must not repeat the full site validation suite".into());
    }

    let release = fs::read_to_string(root.join(".github/workflows/release-v4.yml"))?;
    if release.contains("inputs:") || release.contains("inputs.") {
        return Err("production release workflow must have zero semantic dispatch inputs".into());
    }
    if root.join(".github/workflows/rehearse-v4.yml").exists() {
        return Err("duplicate production rehearsal workflow must be retired".into());
    }

    println!("[xtask] CI/release control-plane contract: PASS");
    Ok(())
}

fn updater_bridge_feature_contract(source: &str) -> Result<()> {
    let normalized_source = super::normalize_source_line_endings(source);
    let source = normalized_source.as_str();
    if !source.contains("let target = ordinary_fixture_root.join(\"target\");")
        || source.contains("let target = fixture_root.join(\"target\");")
    {
        return Err(
            "updater bridge Cargo target must use the verified ordinary Windows fixture path"
                .into(),
        );
    }
    let build_args = source
        .split_once("let build_args = vec![")
        .and_then(|(_, remaining)| remaining.split_once("];"))
        .map(|(args, _)| args)
        .ok_or("Rust updater bridge build arguments are not bounded")?;
    let feature_args = build_args.matches("\"--features\".to_owned()").count();
    let product_features = "\"--features\".to_owned(),\n            \"desktop-runtime,packaged-assets,tauri-update-fixture\".to_owned(),";
    if feature_args != 1
        || !build_args.contains(product_features)
        || build_args.contains("\"tauri-update-fixture\".to_owned()")
    {
        return Err("updater bridge build must explicitly enable the normal Tauri product features and its fixture feature".into());
    }
    Ok(())
}

fn updater_bridge_configuration_contract(source: &str) -> Result<()> {
    let normalized_source = super::normalize_source_line_endings(source);
    let source = normalized_source.as_str();
    let builder = source
        .split_once("fn build_bridge_internal(")
        .and_then(|(_, remaining)| {
            remaining.split_once("\n#[cfg(windows)]\nfn verified_ordinary_windows_path(")
        })
        .map(|(body, _)| body)
        .ok_or("Rust updater bridge builder boundary is missing")?;
    let prepare = builder
        .find("prepare_bridge_tauri_config(&mut config, publisher)?;")
        .ok_or("updater bridge must prepare its isolated Tauri bundle identity")?;
    let persist = builder
        .find("persist_bridge_tauri_config(&worktree, &config_source_path, &config, publisher)?;")
        .ok_or(
            "updater bridge must persist the validated config into its temporary Git worktree",
        )?;
    let build_args = builder
        .find("let build_args = vec![")
        .ok_or("updater bridge Tauri build arguments are missing")?;
    let build = builder
        .find("run_bun(\n            &desktop,\n            &build_args,")
        .ok_or("updater bridge must run its bounded Tauri build")?;
    if !(prepare < persist && persist < build_args && build_args < build) {
        return Err(
            "updater bridge must prepare and persist its scoped identity before invoking Tauri build"
                .into(),
        );
    }

    let preparation = source
        .split_once("fn prepare_bridge_tauri_config(")
        .and_then(|(_, remaining)| remaining.split_once("\nfn persist_bridge_tauri_config("))
        .map(|(body, _)| body)
        .ok_or("bridge Tauri configuration preparation helper is missing")?;
    for marker in [
        "get(\"windows\")",
        "get(\"nsis\")",
        "get(\"installerHooks\")",
        "remove(\"installerHooks\")",
        "CURRENT_NSIS_INSTALLER_HOOK",
        "validate_bridge_tauri_config(config, publisher)",
    ] {
        if !preparation.contains(marker) {
            return Err(format!(
                "bridge config must validate the exact nested NSIS hook path: missing {marker}"
            )
            .into());
        }
    }

    for marker in [
        "assert_publisher_state(\n        &bridge.manifest.publisher,\n        &bridge.manifest.version,\n        &install_root,",
        "details.bridge = serde_json::json!",
        "\"installer_sha256\": &bridge.installer_sha256",
        "\"Publisher\": &bridge_registry.publisher",
        "\"DisplayVersion\": &bridge_registry.version",
        "\"InstallLocation\": &bridge_registry.install_location_raw",
        "\"InstallLocationNormalized\": &bridge_registry.install_root",
        "\"UninstallString\": &bridge_registry.uninstall_string",
    ] {
        if !source.contains(marker) {
            return Err(format!(
                "hosted updater fixture must prove installed bridge identity from bridge.json: missing {marker}"
            )
            .into());
        }
    }
    Ok(())
}

fn updater_bridge_source_contract(fixture: &str, tests: &str) -> Result<()> {
    let normalized_fixture = super::normalize_source_line_endings(fixture);
    let fixture = normalized_fixture.as_str();
    let normalized_tests = super::normalize_source_line_endings(tests);
    let tests = normalized_tests.as_str();
    updater_bridge_feature_contract(fixture)?;
    updater_bridge_configuration_contract(fixture)?;
    for marker in [
        "fn build_bridge_internal(",
        "git",
        "worktree",
        "--detach",
        "RUNNER_TEMP",
        "tauri-update-fixture",
        "run_bun(",
        "crate::ci_bridge::create_bridge",
        "crate::ci_bridge::read_bridge",
        "source SHA must match the checked-out Git HEAD",
        "BRIDGE_SIGNER_CHALLENGE",
        "verify_signature_text_with_public_key",
        "bridge Tauri signer key pair failed Rust Minisign verification",
        "prepare_bridge_tauri_config",
        "persist_bridge_tauri_config",
        "validate_historical_bridge_manifest_identity",
        "parse_windows_install_location",
        "validate_registry_install_location",
    ] {
        if !fixture.contains(marker) {
            return Err(format!(
                "Rust updater bridge implementation is missing its required marker: {marker}"
            )
            .into());
        }
    }
    for marker in [
        "tauri_signer_pair_is_verified_by_rust_and_rejects_malformed_or_wrong_pair",
        "bridge_tauri_config_persists_historical_identity_and_removes_nested_migration_hook",
        "bridge_tauri_config_preserves_current_candidate_migration_hook",
        "bridge_tauri_config_rejects_wrong_hook_path_and_mismatched_manifest_identity",
        "windows_install_location_parser_accepts_absolute_nsis_paths_with_optional_quotes",
        "windows_install_location_parser_rejects_relative_or_malformed_paths",
        "registry_install_location_quotes_resolve_only_to_managed_fixture_root",
    ] {
        if !tests.contains(marker) {
            return Err(format!(
                "Rust updater bridge regression suite is missing selector: {marker}"
            )
            .into());
        }
    }
    if fixture.contains("!private_key.contains(\"PRIVATE KEY\")") {
        return Err(
            "Rust updater bridge must validate the generated Tauri key through signing, not a PEM marker"
                .into(),
        );
    }
    if fixture.matches("bun run tauri build").count() != 0
        || !fixture.contains("\"tauri\".to_owned(),\n            \"build\".to_owned()")
    {
        return Err("Rust updater bridge producer must own one isolated tauri-update-fixture build and typed contract validation".into());
    }
    Ok(())
}

fn ci_classifier_source_contract(classifier: &str, tests: &str) -> Result<()> {
    for marker in [
        "rust_required",
        "desktop_e2e_required",
        "classification_reason",
        "fn changed_paths_from_git(",
        "fn classify_git_paths(",
        "fn decode_git_paths(",
        "--depth=1",
        "DiffMode",
        "merge-base",
        "SHALLOW_DEEPEN_STEPS",
        "fn source_head_matches(",
        "refs/pull/",
        "--pr-number",
        "--base-ref",
        "empty changed-path diff requires full validation",
    ] {
        if !classifier.contains(marker) {
            return Err(format!(
                "Rust CI classifier implementation is missing its required marker: {marker}"
            )
            .into());
        }
    }
    for marker in [
        "git_paths_are_exact_and_malformed_names_fail_closed",
        "git_path_decoding_preserves_trailing_space_and_rejects_invalid_utf8",
        "preserves_exact_lane_output_shape_and_reason_golden",
        "matches_positive_and_union_classifier_matrix",
        "windows_tauri_integration_frontend_paths_select_package_qualification",
        "production_tauri_runtime_imports_are_windows_package_qualified",
        "unknown_or_malformed_paths_fail_closed_and_workflow_dispatch_is_full",
        "pr_uses_merge_base_when_base_advances_and_diff_keeps_both_rename_paths",
        "fork_head_uses_bounded_pull_request_ref_and_keeps_frontend_pr_narrow",
        "shallow_history_without_a_merge_base_fails_closed_after_bounded_fetches",
    ] {
        if !tests.contains(marker) {
            return Err(format!(
                "Rust CI classifier regression suite is missing selector: {marker}"
            )
            .into());
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "ci_contracts/tests.rs"]
mod tests;
