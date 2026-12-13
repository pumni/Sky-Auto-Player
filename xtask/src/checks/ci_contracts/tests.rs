use super::*;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;

const CLASSIFIER_SELECTOR_ENV: &[&str] = &[
    "RUST_REQUIRED",
    "DESKTOP_REQUIRED",
    "DESKTOP_NATIVE_REQUIRED",
    "DESKTOP_E2E_REQUIRED",
    "PACKAGE_REQUIRED",
    "UPDATER_REQUIRED",
    "RELEASE_REQUIRED",
    "SIGNING_PROOF_REQUIRED",
    "RUST_SECURITY_REQUIRED",
    "DESKTOP_SECURITY_REQUIRED",
    "SITE_SECURITY_REQUIRED",
    "SITE_REQUIRED",
    "STATIC_REQUIRED",
];

const AGGREGATE_SELECTOR_ENV: &[&str] = &[
    "RUST_REQUIRED",
    "DESKTOP_REQUIRED",
    "DESKTOP_NATIVE_REQUIRED",
    "PACKAGE_REQUIRED",
    "UPDATER_REQUIRED",
    "RELEASE_REQUIRED",
    "SIGNING_PROOF_REQUIRED",
    "RUST_SECURITY_REQUIRED",
    "DESKTOP_SECURITY_REQUIRED",
    "SITE_SECURITY_REQUIRED",
    "SITE_REQUIRED",
    "STATIC_REQUIRED",
    "CANDIDATE_REQUIRED",
    "UPDATER_BRIDGE_REQUIRED",
    "UPDATER_CONTRACT_REQUIRED",
    "DESKTOP_WEB_REQUIRED",
];

const AGGREGATE_RESULT_ENV: &[&str] = &[
    "STATIC_RESULT",
    "RELEASE_CONTRACT_RESULT",
    "LINUX_PROCESS_RESULT",
    "RUST_SECURITY_RESULT",
    "DESKTOP_SECURITY_RESULT",
    "SITE_SECURITY_RESULT",
    "VALIDATE_RESULT",
    "DESKTOP_NATIVE_RESULT",
    "CANDIDATE_RESULT",
    "UPDATER_BRIDGE_RESULT",
    "UPDATER_CONTRACT_RESULT",
    "UPDATER_E2E_RESULT",
    "PACKAGED_RESULT",
    "DESKTOP_WEB_RESULT",
    "SITE_RESULT",
    "SIGNING_PROOF_RESULT",
];

const SECURITY_SUMMARY_ENV: &[&str] = &[
    "JOB_STATUS",
    "CHECKOUT_OUTCOME",
    "SOURCE_IDENTITY_OUTCOME",
    "RUST_SETUP_OUTCOME",
    "CARGO_AUDIT_PREPARE_OUTCOME",
    "CARGO_AUDIT_OUTCOME",
    "CARGO_VET_PREPARE_OUTCOME",
    "CARGO_VET_OUTCOME",
];

const JAVASCRIPT_SECURITY_SUMMARY_ENV: &[&str] = &[
    "JOB_STATUS",
    "ECOSYSTEM",
    "CHECKOUT_OUTCOME",
    "SOURCE_IDENTITY_OUTCOME",
    "OSV_OUTCOME",
];

fn bash_executable() -> Option<PathBuf> {
    let mut candidates = vec![PathBuf::from("bash")];
    if cfg!(windows) {
        for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(root) = std::env::var_os(variable) {
                let root = PathBuf::from(root);
                candidates.push(root.join("Git/bin/bash.exe"));
                candidates.push(root.join("Git/usr/bin/bash.exe"));
            }
        }
    }
    for candidate in candidates {
        match Command::new(&candidate).arg("--version").output() {
            Ok(output) if output.status.success() => return Some(candidate),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => panic!("could not probe {}: {error}", candidate.display()),
        }
    }
    None
}

fn run_bash(
    script: &str,
    environment: &BTreeMap<String, String>,
    removed: &[&str],
) -> std::process::Output {
    static BASH_EXECUTABLE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let bash = BASH_EXECUTABLE.get_or_init(|| {
        bash_executable().expect("Bash must be available when the behavior fixture is run")
    });
    let mut command = Command::new(bash);
    command.arg("-c").arg(script);
    for key in removed {
        command.env_remove(key);
    }
    for (key, value) in environment {
        command.env(key, value);
    }
    command.env("GITHUB_STEP_SUMMARY", "/dev/null");
    command
        .output()
        .expect("Bash must be available when the behavior fixture is run")
}

fn workflow_shell(root: &Path, job_id: &str, step_name: &str) -> String {
    let ci = fs::read_to_string(root.join(".github/workflows/ci.yml"))
        .expect("CI workflow fixture must exist")
        .replace("\r\n", "\n");
    let job = workflow_job_by_id(&ci, job_id).expect("workflow job");
    let step = workflow_named_step(&job, step_name).expect("workflow step");
    workflow_step_run(step, step_name).expect("workflow inline Bash guard")
}

fn reverse_workflow_job_blocks(workflow: &str) -> String {
    let normalized = workflow.replace("\r\n", "\n");
    let (prefix, _) = normalized
        .split_once("\njobs:\n")
        .expect("workflow fixture has a jobs mapping");
    let jobs = workflow_job_blocks_strict(&normalized).expect("workflow jobs are well formed");
    let reversed = jobs
        .into_iter()
        .rev()
        .map(|(id, block)| format!("  {id}:\n{block}"))
        .collect::<String>();
    format!("{prefix}\njobs:\n{reversed}")
}

fn workflow_file_shell(root: &Path, relative: &str, step_name: &str) -> String {
    let workflow = fs::read_to_string(root.join(relative)).expect("workflow fixture must exist");
    let workflow = workflow.replace("\r\n", "\n");
    let step = workflow_named_step(&workflow, step_name).expect("workflow step");
    workflow_step_run(step, step_name).expect("workflow inline Bash guard")
}

fn classifier_environment() -> BTreeMap<String, String> {
    CLASSIFIER_SELECTOR_ENV
        .iter()
        .map(|key| ((*key).to_owned(), "true".to_owned()))
        .collect()
}

fn aggregate_environment() -> BTreeMap<String, String> {
    let mut environment = BTreeMap::new();
    environment.insert("CHANGES_RESULT".to_owned(), "success".to_owned());
    for key in AGGREGATE_SELECTOR_ENV {
        environment.insert((*key).to_owned(), "false".to_owned());
    }
    for key in AGGREGATE_RESULT_ENV {
        environment.insert((*key).to_owned(), "skipped".to_owned());
    }
    environment
}

fn security_summary_environment() -> BTreeMap<String, String> {
    [
        ("JOB_STATUS", "success"),
        ("CHECKOUT_OUTCOME", "success"),
        ("SOURCE_IDENTITY_OUTCOME", "success"),
        ("RUST_SETUP_OUTCOME", "success"),
        ("CARGO_AUDIT_PREPARE_OUTCOME", "success"),
        ("CARGO_AUDIT_OUTCOME", "success"),
        ("CARGO_VET_PREPARE_OUTCOME", "success"),
        ("CARGO_VET_OUTCOME", "success"),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value.to_owned()))
    .collect()
}

fn javascript_security_summary_environment() -> BTreeMap<String, String> {
    [
        ("JOB_STATUS", "success"),
        ("ECOSYSTEM", "site"),
        ("CHECKOUT_OUTCOME", "success"),
        ("SOURCE_IDENTITY_OUTCOME", "success"),
        ("OSV_OUTCOME", "success"),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value.to_owned()))
    .collect()
}

#[test]
fn updater_bridge_feature_contract_requires_candidate_feature_set() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let source = fs::read_to_string(root.join("xtask/src/updater_fixture.rs"))
        .expect("updater fixture source must exist");
    let lf = super::super::normalize_source_line_endings(&source);
    let crlf = lf.replace('\n', "\r\n");

    for source in [&lf, &crlf] {
        updater_bridge_feature_contract(source)
            .expect("LF and CRLF bridge sources must use normal product features");

        for feature in ["desktop-runtime,", ",packaged-assets"] {
            let missing_feature = source.replace(feature, "");
            assert_ne!(missing_feature, *source, "{feature} must be present");
            assert!(
                updater_bridge_feature_contract(&missing_feature).is_err(),
                "bridge contract must reject omission of {feature} for either newline style"
            );
        }

        let extended_target = source.replace(
            "let target = ordinary_fixture_root.join(\"target\");",
            "let target = fixture_root.join(\"target\");",
        );
        assert_ne!(extended_target, *source);
        assert!(
            updater_bridge_feature_contract(&extended_target).is_err(),
            "bridge contract must reject Cargo target paths derived from canonical extended paths"
        );

        let reordered_features = source.replace(
            "desktop-runtime,packaged-assets,tauri-update-fixture",
            "packaged-assets,desktop-runtime,tauri-update-fixture",
        );
        assert_ne!(reordered_features, *source);
        updater_bridge_feature_contract(&reordered_features)
            .expect("Cargo feature ordering does not change the selected feature set");

        let fixture_only = source.replace(
            "desktop-runtime,packaged-assets,tauri-update-fixture",
            "tauri-update-fixture",
        );
        assert!(
            updater_bridge_feature_contract(&fixture_only).is_err(),
            "bridge contract must reject fixture-only feature activation"
        );

        let unexpected_feature = source.replace(
            "desktop-runtime,packaged-assets,tauri-update-fixture",
            "desktop-runtime,packaged-assets,tauri-update-fixture,unexpected",
        );
        assert!(
            updater_bridge_feature_contract(&unexpected_feature).is_err(),
            "bridge contract must reject an unreviewed feature in the fixture build"
        );
    }
}

#[test]
fn ci_control_plane_uses_job_ids_and_rejects_a_missing_scoped_proof() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let source = fs::read_to_string(root.join(".github/workflows/ci.yml"))
        .expect("CI workflow fixture must exist");
    let reordered = reverse_workflow_job_blocks(&source);
    assert_ne!(reordered, source);
    ci_control_plane_contract_source(&root, &reordered)
        .expect("valid workflow job declaration order must not affect the contract");
    packaged_ci_build_once_contract_source(&reordered)
        .expect("candidate, updater, and packaged contracts must follow job IDs");

    let permissions_after_jobs = reordered.replacen("permissions:\n  contents: read\n", "", 1)
        + "\npermissions:\n  contents: read\n";
    assert_ne!(permissions_after_jobs, reordered);
    packaged_ci_build_once_contract_source(&permissions_after_jobs)
        .expect("ordinary CI must retain and accept root permissions after jobs");

    let missing_candidate_creation = reordered.replace(
        "cargo xtask ci candidate create",
        "cargo xtask ci candidate inspect",
    );
    assert_ne!(missing_candidate_creation, reordered);
    let error = packaged_ci_build_once_contract_source(&missing_candidate_creation)
        .expect_err("the candidate producer must retain its source-bound creation command");
    assert!(
        error
            .to_string()
            .contains("current-candidate producer is missing its required marker: cargo xtask ci candidate create"),
        "unexpected diagnostic: {error}"
    );

    let widened_permissions = permissions_after_jobs.replacen(
        "permissions:\n  contents: read\n",
        "permissions:\n  contents: read\n  attestations: write\n",
        1,
    );
    assert_ne!(widened_permissions, permissions_after_jobs);
    assert!(
        packaged_ci_build_once_contract_source(&widened_permissions)
            .expect_err("ordinary CI attestation permissions must remain forbidden")
            .to_string()
            .contains("ordinary CI must not create or verify GitHub attestations")
    );

    let missing_bridge_validation = reordered.replace(
        "cargo xtask ci bridge validate",
        "cargo xtask ci bridge inspect",
    );
    assert_ne!(missing_bridge_validation, reordered);
    let error = ci_control_plane_contract_source(&root, &missing_bridge_validation)
        .expect_err("the updater bridge must retain its validating command");
    assert!(
        error.to_string().contains(
            "updater_bridge producer is missing its marker: cargo xtask ci bridge validate"
        ),
        "unexpected diagnostic: {error}"
    );
}

#[test]
fn process_tree_boundary_contract_normalizes_line_endings_and_keeps_negative_checks() {
    let lf = "#[cfg(not(windows))]\n    pub fn terminate() {}\nWindows process-tree termination is unavailable\n";
    let crlf = lf.replace('\n', "\r\n");
    process_tree_boundary_contract(lf).expect("LF source must satisfy the boundary contract");
    process_tree_boundary_contract(&crlf)
        .expect("CRLF source must satisfy the same boundary contract");

    for invalid in [
        lf.replace("Windows process-tree termination is unavailable", "removed"),
        crlf.replace("pub fn terminate", "pub fn removed"),
    ] {
        assert!(
            process_tree_boundary_contract(&invalid).is_err(),
            "line-ending normalization must not weaken fail-closed markers"
        );
    }
}

#[test]
fn active_github_hosted_ubuntu_contract_accepts_latest() {
    validate_active_github_hosted_ubuntu_labels(
        ".github/workflows/ci.yml",
        "jobs:\n  build:\n    runs-on: ubuntu-latest\n",
    )
    .expect("active GitHub-hosted Ubuntu jobs should use ubuntu-latest");
}

#[test]
fn active_github_hosted_ubuntu_contract_rejects_numbered_labels() {
    for (path, job) in [
        (".github/workflows/ci.yml", "build"),
        (".github/workflows/release-v4.yml", "attest"),
    ] {
        let error = validate_active_github_hosted_ubuntu_labels(
            path,
            &format!("jobs:\n  {job}:\n    runs-on: ubuntu-24.04\n"),
        )
        .expect_err("numbered GitHub-hosted Ubuntu labels must be rejected");
        assert!(error.to_string().contains("ubuntu-latest"));
    }
}

#[test]
fn packaged_ci_build_once_contract_accepts_locked_workflow() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    packaged_ci_contract(&root).expect("locked build-once CI contract must pass");

    let source = fs::read_to_string(root.join(".github/workflows/ci.yml"))
        .expect("locked CI workflow fixture must exist");
    for (current_pin, previous_pin, action) in [
        (
            "actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9",
            "actions/upload-artifact@043fb46d1a93c77aae656e7c1c64a875d1fc6a0a",
            "upload-artifact",
        ),
        (
            "actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333",
            "actions/download-artifact@3e5f45b2cfb9172054b4087a40e8e0b5a5461e7c",
            "download-artifact",
        ),
    ] {
        let stale_pin = source.replace(current_pin, previous_pin);
        assert_ne!(stale_pin, source, "{action} current pin must be present");
        assert!(
            packaged_ci_contract_source(&stale_pin).is_err(),
            "packaged CI contract must reject the previous {action} SHA"
        );
    }

    let duplicate_candidate_builder = source.replacen(
        "bun run tauri build --ci --config $configPath -- --locked --profile dist",
        "bun run tauri build --ci --config $configPath -- --locked --profile dist\n              bun run tauri build --ci --config $configPath -- --locked --profile dist",
        1,
    );
    assert_ne!(duplicate_candidate_builder, source);
    assert!(packaged_ci_contract_source(&duplicate_candidate_builder).is_err());

    let wrong_candidate_selector = source.replace(
        "if: needs.changes.outputs.package_required == 'true' || needs.changes.outputs.updater_required == 'true'",
        "if: false",
    );
    assert_ne!(wrong_candidate_selector, source);
    assert!(packaged_ci_contract_source(&wrong_candidate_selector).is_err());

    let unbound_bridge_root = source.replace(
        "--bridge-root $env:SKY_BRIDGE_ROOT",
        "--bridge-root $env:UNBOUND_BRIDGE_ROOT",
    );
    assert_ne!(unbound_bridge_root, source);
    assert!(packaged_ci_contract_source(&unbound_bridge_root).is_err());

    let native_job_disabled = source.replace(
        "if: needs.changes.outputs.desktop_native_required == 'true'",
        "if: false",
    );
    assert_ne!(native_job_disabled, source);
    assert!(ci_control_plane_contract_source(&root, &native_job_disabled).is_err());

    let missing_native_proof = source.replace(
        "run: cargo xtask check desktop-native",
        "run: cargo xtask check desktop",
    );
    assert_ne!(missing_native_proof, source);
    assert!(ci_control_plane_contract_source(&root, &missing_native_proof).is_err());

    let missing_native_result = source.replace(
        "DESKTOP_NATIVE_RESULT: ${{ needs.desktop_native.result }}",
        "UNBOUND_DESKTOP_NATIVE_RESULT: ${{ needs.desktop_native.result }}",
    );
    assert_ne!(missing_native_result, source);
    assert!(ci_control_plane_contract_source(&root, &missing_native_result).is_err());
}

#[test]
fn packaged_ci_contract_requires_the_isolated_fixture_job() {
    let source = r#"
name: CI
on:
  push:
    branches: [main]
jobs:
  candidate:
    needs: changes
  packaged:
    needs: [changes, static, candidate]
"#;
    assert!(packaged_ci_contract_source(source).is_err());
}

#[test]
fn packaged_candidate_contract_requires_verified_sccache_before_cargo() {
    let valid = r#"
      - name: Set up sccache
        with:
          version: "v0.17.0"
      - name: Fail fast on package qualification dependencies
      - name: Validate exact current candidate contract
        run: cargo xtask ci candidate validate
"#;
    packaged_sccache_precedes_cargo_contract(valid)
        .expect("pinned sccache setup and verification must precede Cargo");

    let missing_setup = valid.replace("name: Set up sccache", "name: missing sccache");
    assert!(
        packaged_sccache_precedes_cargo_contract(&missing_setup).is_err(),
        "packaged contract must reject a missing sccache setup"
    );

    let late_setup = r#"
      - name: Validate exact current candidate contract
        run: cargo xtask ci candidate validate
      - name: Set up sccache
        with:
          version: "v0.17.0"
      - name: Fail fast on package qualification dependencies
"#;
    assert!(
        packaged_sccache_precedes_cargo_contract(late_setup).is_err(),
        "packaged contract must reject Cargo before sccache setup"
    );

    let early_cargo = valid.replace(
            "      - name: Set up sccache",
            "      - name: Earlier Cargo command\n        run: cargo metadata\n      - name: Set up sccache",
        );
    assert!(
        packaged_sccache_precedes_cargo_contract(&early_cargo).is_err(),
        "packaged contract must reject any Cargo command before sccache"
    );
}

#[test]
fn updater_consumer_requires_verified_sccache_before_cargo() {
    let valid = r#"
      RUSTC_WRAPPER: sccache
      - name: Set up sccache
        uses: mozilla-actions/sccache-action@fc920bf0ec8de6ee65d409111f7ec508035751ba
        with:
          version: "v0.17.0"
      - name: Set up Bun for updater fixture frontend
      - name: Fail fast on updater fixture dependencies
        run: pwsh scripts/ci_require_windows_tools.ps1 -Tool cargo,rustc,rustup,git,bun,bunx,sccache,signtool.exe
      - name: Rust cache
      - name: Validate and bind exact current candidate
        run: cargo xtask ci candidate validate
"#;
    updater_sccache_precedes_cargo_contract(valid)
        .expect("pinned sccache setup and tool verification must precede Cargo");

    let missing_setup = valid.replace("name: Set up sccache", "name: missing sccache");
    assert!(
        updater_sccache_precedes_cargo_contract(&missing_setup).is_err(),
        "updater contract must reject a missing sccache setup"
    );

    let missing_verification = valid.replace(
        "name: Fail fast on updater fixture dependencies",
        "name: missing updater dependency verification",
    );
    assert!(
        updater_sccache_precedes_cargo_contract(&missing_verification).is_err(),
        "updater contract must reject missing pre-Cargo tool verification"
    );

    let late_setup = valid.replace(
            "      - name: Set up sccache",
            "      - name: Earlier Cargo validation\n        run: cargo metadata\n      - name: Set up sccache",
        );
    assert!(
        updater_sccache_precedes_cargo_contract(&late_setup).is_err(),
        "updater contract must reject Cargo before sccache setup"
    );

    let wrong_pin = valid.replace("version: \"v0.17.0\"", "version: \"v0.18.0\"");
    assert!(
        updater_sccache_precedes_cargo_contract(&wrong_pin).is_err(),
        "updater contract must retain the pinned sccache version"
    );

    let wrong_action = valid.replace(
        "mozilla-actions/sccache-action@fc920bf0ec8de6ee65d409111f7ec508035751ba",
        "mozilla-actions/sccache-action@unreviewed",
    );
    assert!(
        updater_sccache_precedes_cargo_contract(&wrong_action).is_err(),
        "updater contract must retain the pinned sccache action"
    );

    let missing_tool_check = valid.replace(
            "pwsh scripts/ci_require_windows_tools.ps1 -Tool cargo,rustc,rustup,git,bun,bunx,sccache,signtool.exe",
            "pwsh scripts/ci_require_windows_tools.ps1 -Tool cargo,rustc,rustup,git,bun,bunx",
        );
    assert!(
        updater_sccache_precedes_cargo_contract(&missing_tool_check).is_err(),
        "updater contract must require sccache in the pre-Cargo tool verification"
    );
}

#[test]
fn updater_consumer_binds_exact_source_and_validated_candidate_root() {
    let valid = r#"
      SKY_CI_SOURCE_SHA: ${{ github.event.pull_request.head.sha || github.sha }}
      - name: Validate and bind exact current candidate
        run: |
          $candidateRoot = Join-Path $env:RUNNER_TEMP "sky-auto-player-current-candidate"
          cargo xtask ci candidate validate `
            --candidate-root $candidateRoot `
            --source-sha $env:SKY_CI_SOURCE_SHA
          if ($LASTEXITCODE -ne 0) { throw "candidate validation failed" }
          "SKY_CANDIDATE_ROOT=$candidateRoot" | Add-Content $env:GITHUB_ENV -Encoding UTF8
      - name: Validate and bind exact updater bridge
        run: |
          cargo xtask ci bridge validate `
            --source-sha $env:SKY_CI_SOURCE_SHA `
            --version $metadata.version
      - name: Install provided bridge and qualify packaged Tauri updater rotation
        run: |
          cargo xtask ci updater-fixture run `
            --candidate-root $env:SKY_CANDIDATE_ROOT `
            --bridge-root $env:SKY_BRIDGE_ROOT `
            --source-sha $env:SKY_CI_SOURCE_SHA
"#;
    updater_e2e_bindings_contract(valid)
        .expect("updater consumer must bind validated job-local inputs");
    let crlf = valid.replace('\n', "\r\n");
    updater_e2e_bindings_contract(&crlf)
        .expect("updater input contract must accept LF and CRLF source");

    let missing_source = valid.replace(
        "      SKY_CI_SOURCE_SHA: ${{ github.event.pull_request.head.sha || github.sha }}\n",
        "",
    );
    assert!(
        updater_e2e_bindings_contract(&missing_source).is_err(),
        "updater contract must reject a missing job-local source SHA"
    );

    let changed_source = valid.replace(
        "      SKY_CI_SOURCE_SHA: ${{ github.event.pull_request.head.sha || github.sha }}",
        "      SKY_CI_SOURCE_SHA: ${{ github.sha }}",
    );
    assert!(
        updater_e2e_bindings_contract(&changed_source).is_err(),
        "updater contract must bind the PR head SHA for pull requests"
    );

    let missing_candidate_root = valid.replace(
            "          \"SKY_CANDIDATE_ROOT=$candidateRoot\" | Add-Content $env:GITHUB_ENV -Encoding UTF8\n",
            "",
        );
    assert!(
        updater_e2e_bindings_contract(&missing_candidate_root).is_err(),
        "updater contract must reject a missing validated candidate-root export"
    );

    let wrong_candidate_path = valid.replace(
        "$candidateRoot = Join-Path $env:RUNNER_TEMP \"sky-auto-player-current-candidate\"",
        "$candidateRoot = Join-Path $env:GITHUB_WORKSPACE \"candidate\"",
    );
    assert!(
        updater_e2e_bindings_contract(&wrong_candidate_path).is_err(),
        "updater contract must retain the exact runner-local downloaded candidate root"
    );

    let candidate_root_before_validation = valid.replace(
            "          if ($LASTEXITCODE -ne 0) { throw \"candidate validation failed\" }\n          \"SKY_CANDIDATE_ROOT=$candidateRoot\" | Add-Content $env:GITHUB_ENV -Encoding UTF8",
            "          \"SKY_CANDIDATE_ROOT=$candidateRoot\" | Add-Content $env:GITHUB_ENV -Encoding UTF8\n          if ($LASTEXITCODE -ne 0) { throw \"candidate validation failed\" }",
        );
    assert!(
        updater_e2e_bindings_contract(&candidate_root_before_validation).is_err(),
        "updater contract must reject exporting a candidate root before validation succeeds"
    );

    let changed_runtime_source = valid.replace(
            "            --bridge-root $env:SKY_BRIDGE_ROOT `\n            --source-sha $env:SKY_CI_SOURCE_SHA",
            "            --bridge-root $env:SKY_BRIDGE_ROOT `\n            --source-sha ${{ github.sha }}",
        );
    assert!(
        updater_e2e_bindings_contract(&changed_runtime_source).is_err(),
        "updater runtime must use the validated source binding"
    );
}

#[test]
fn ci_hardening_contract_rejects_condition_and_scope_regressions() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let source = fs::read_to_string(root.join(".github/workflows/ci.yml"))
        .expect("CI workflow fixture must exist")
        .replace("\r\n", "\n");
    ci_hardening_workflow_contract(&source, &root)
        .expect("hardening workflow must retain its pinned prerequisites and guards");

    let javascript = fs::read_to_string(root.join(".github/workflows/javascript-security.yml"))
        .expect("JavaScript security workflow fixture must exist")
        .replace("\r\n", "\n");
    let wrong_osv_prerequisite = javascript.replace(
        "if: ${{ !cancelled() && steps.checkout.outcome == 'success' && steps.source_identity.outcome == 'success' }}\n        uses: google/osv-scanner-action",
        "if: ${{ !cancelled() && steps.checkout.outcome == 'success' && steps.source_identity.outcome == 'success' && steps.setup_rust.outcome == 'success' }}\n        uses: google/osv-scanner-action",
    );
    assert_ne!(wrong_osv_prerequisite, javascript);
    assert!(javascript_security_workflow_contract(&wrong_osv_prerequisite).is_err());

    let rust = fs::read_to_string(root.join(".github/workflows/rust-security.yml"))
        .expect("Rust security workflow fixture must exist")
        .replace("\r\n", "\n");
    let coupled_cargo_vet = rust.replace(
        "steps.prepare_cargo_vet.outcome == 'success' }}\n        run: |\n          set -euo pipefail\n          cargo vet",
        "steps.prepare_cargo_vet.outcome == 'success' && steps.cargo_audit_check.outcome == 'success' }}\n        run: |\n          set -euo pipefail\n          cargo vet",
    );
    assert_ne!(coupled_cargo_vet, rust);
    assert!(rust_security_workflow_contract(&coupled_cargo_vet).is_err());

    let cache_restore_as_prerequisite = rust.replace(
        "id: prepare_cargo_audit\n        if: ${{ !cancelled() && steps.checkout.outcome == 'success' && steps.source_identity.outcome == 'success' && steps.setup_rust.outcome == 'success' }}",
        "id: prepare_cargo_audit\n        if: ${{ !cancelled() && steps.checkout.outcome == 'success' && steps.source_identity.outcome == 'success' && steps.setup_rust.outcome == 'success' && steps.cargo_audit_cache.outcome == 'success' }}",
    );
    assert_ne!(cache_restore_as_prerequisite, rust);
    assert!(rust_security_workflow_contract(&cache_restore_as_prerequisite).is_err());

    let cache_restore_as_vet_prerequisite = rust.replace(
        "steps.prepare_cargo_vet.outcome == 'success' }}\n        run: |\n          set -euo pipefail\n          cargo vet",
        "steps.prepare_cargo_vet.outcome == 'success' && steps.cargo_vet_cache.outcome == 'success' }}\n        run: |\n          set -euo pipefail\n          cargo vet",
    );
    assert_ne!(cache_restore_as_vet_prerequisite, rust);
    assert!(rust_security_workflow_contract(&cache_restore_as_vet_prerequisite).is_err());

    let pull_request_cache_save = rust.replace("github.event_name != 'pull_request' && ", "");
    assert_ne!(pull_request_cache_save, rust);
    assert!(rust_security_workflow_contract(&pull_request_cache_save).is_err());

    let desktop_scope_to_site = source.replace(
        "needs.changes.outputs.desktop_security_required == 'true'",
        "needs.changes.outputs.site_security_required == 'true'",
    );
    assert_ne!(desktop_scope_to_site, source);
    assert!(ci_hardening_workflow_contract(&desktop_scope_to_site, &root).is_err());

    let missing_derived_selector_check = source.replace(
        "          validate_selector validate_required \"$validate_required\"\n",
        "",
    );
    assert_ne!(missing_derived_selector_check, source);
    assert!(ci_hardening_workflow_contract(&missing_derived_selector_check, &root).is_err());

    let missing_raw_selector = source.replace(
        "          validate_selector desktop_e2e_required \"${DESKTOP_E2E_REQUIRED-}\"\n",
        "",
    );
    assert_ne!(missing_raw_selector, source);
    assert!(ci_hardening_workflow_contract(&missing_raw_selector, &root).is_err());

    let unscoped_artifact = source.replace(
        "path: apps/desktop/test-results/development-e2e",
        "path: apps/desktop",
    );
    assert_ne!(unscoped_artifact, source);
    assert!(ci_hardening_workflow_contract(&unscoped_artifact, &root).is_err());

    let upload_on_success = source.replace(
        "if: ${{ !cancelled() && failure() && steps.desktop_e2e.outcome == 'failure' }}",
        "if: ${{ always() }}",
    );
    assert_ne!(upload_on_success, source);
    assert!(ci_hardening_workflow_contract(&upload_on_success, &root).is_err());
}

#[test]
fn reusable_security_workflow_contracts_accept_lf_and_crlf() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let rust = super::super::normalize_source_line_endings(
        &fs::read_to_string(root.join(".github/workflows/rust-security.yml"))
            .expect("Rust security workflow fixture must exist"),
    );
    let javascript = super::super::normalize_source_line_endings(
        &fs::read_to_string(root.join(".github/workflows/javascript-security.yml"))
            .expect("JavaScript security workflow fixture must exist"),
    );
    let rust_crlf = rust.replace('\n', "\r\n");
    let javascript_crlf = javascript.replace('\n', "\r\n");

    for (line_endings, rust_source, javascript_source) in [
        ("LF", rust.as_str(), javascript.as_str()),
        ("CRLF", rust_crlf.as_str(), javascript_crlf.as_str()),
    ] {
        rust_security_workflow_contract(rust_source)
            .unwrap_or_else(|error| panic!("{line_endings} Rust workflow contract: {error}"));
        javascript_security_workflow_contract(javascript_source)
            .unwrap_or_else(|error| panic!("{line_endings} JavaScript workflow contract: {error}"));
    }
}

#[test]
fn reusable_security_workflow_contracts_reject_regressions_under_lf_and_crlf() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let rust = super::super::normalize_source_line_endings(
        &fs::read_to_string(root.join(".github/workflows/rust-security.yml"))
            .expect("Rust security workflow fixture must exist"),
    );
    let javascript = super::super::normalize_source_line_endings(
        &fs::read_to_string(root.join(".github/workflows/javascript-security.yml"))
            .expect("JavaScript security workflow fixture must exist"),
    );
    let invalid_rust = rust.replace(
        "git rev-parse --verify 'HEAD^{commit}'",
        "git rev-parse HEAD",
    );
    let invalid_javascript = javascript.replace(
        "site) lockfile=\"apps/website/bun.lock\"",
        "site) lockfile=\"apps/desktop/bun.lock\"",
    );
    assert_ne!(
        invalid_rust, rust,
        "Rust source-identity mutation must apply"
    );
    assert_ne!(
        invalid_javascript, javascript,
        "JavaScript lockfile-owner mutation must apply"
    );
    let to_crlf = |source: &str| source.replace('\n', "\r\n");

    for (line_endings, rust_source, javascript_source) in [
        ("LF", invalid_rust.clone(), invalid_javascript.clone()),
        ("CRLF", to_crlf(&invalid_rust), to_crlf(&invalid_javascript)),
    ] {
        assert!(
            rust_security_workflow_contract(&rust_source).is_err(),
            "{line_endings} Rust workflow accepted a broken exact-source script"
        );
        assert!(
            javascript_security_workflow_contract(&javascript_source).is_err(),
            "{line_endings} JavaScript workflow accepted a wrong lockfile owner"
        );
    }
}

#[test]
fn classifier_bash_guard_rejects_missing_empty_uppercase_and_malformed_raw_selectors() {
    if bash_executable().is_none() {
        eprintln!("SKIP: classifier Bash behavior fixture requires an available Bash executable");
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let script = workflow_shell(&root, "changes", "Validate classifier selector outputs");
    let valid = classifier_environment();
    let valid_output = run_bash(&script, &valid, CLASSIFIER_SELECTOR_ENV);
    assert!(
        valid_output.status.success(),
        "{}",
        String::from_utf8_lossy(&valid_output.stderr)
    );

    let mixed = CLASSIFIER_SELECTOR_ENV
        .iter()
        .enumerate()
        .map(|(index, key)| {
            (
                (*key).to_owned(),
                if index % 2 == 0 { "true" } else { "false" }.to_owned(),
            )
        })
        .collect();
    let mixed_output = run_bash(&script, &mixed, CLASSIFIER_SELECTOR_ENV);
    assert!(
        mixed_output.status.success(),
        "{}",
        String::from_utf8_lossy(&mixed_output.stderr)
    );

    for selector in CLASSIFIER_SELECTOR_ENV {
        for invalid in [None, Some(""), Some("TRUE"), Some("true-ish")] {
            let mut environment = classifier_environment();
            if let Some(value) = invalid {
                environment.insert((*selector).to_owned(), value.to_owned());
            } else {
                environment.remove(*selector);
            }
            let output = run_bash(&script, &environment, CLASSIFIER_SELECTOR_ENV);
            assert!(!output.status.success(), "{selector} accepted {invalid:?}");
            assert!(
                String::from_utf8_lossy(&output.stderr).contains(&format!(
                    "Invalid classifier selector {}",
                    selector.to_lowercase()
                )),
                "{selector} diagnostic: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

#[test]
fn aggregate_bash_guard_requires_exact_selectors_and_job_results() {
    if bash_executable().is_none() {
        eprintln!("SKIP: aggregate Bash behavior fixture requires an available Bash executable");
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let script = workflow_shell(&root, "status", "Require relevant gates to pass");
    let mut base = aggregate_environment();
    let baseline = run_bash(
        &script,
        &base,
        &[AGGREGATE_SELECTOR_ENV, AGGREGATE_RESULT_ENV].concat(),
    );
    assert!(
        baseline.status.success(),
        "{}",
        String::from_utf8_lossy(&baseline.stderr)
    );

    let mut all_selected = base.clone();
    for selector in AGGREGATE_SELECTOR_ENV {
        all_selected.insert((*selector).to_owned(), "true".to_owned());
    }
    for result in AGGREGATE_RESULT_ENV {
        all_selected.insert((*result).to_owned(), "success".to_owned());
    }
    let selected_output = run_bash(
        &script,
        &all_selected,
        &[AGGREGATE_SELECTOR_ENV, AGGREGATE_RESULT_ENV].concat(),
    );
    assert!(
        selected_output.status.success(),
        "{}",
        String::from_utf8_lossy(&selected_output.stderr)
    );

    for (rust_required, native_required, validate_result, native_result) in [
        ("false", "false", "skipped", "skipped"),
        ("true", "false", "success", "skipped"),
        ("false", "true", "success", "success"),
        ("true", "true", "success", "success"),
    ] {
        let mut environment = aggregate_environment();
        environment.insert("RUST_REQUIRED".to_owned(), rust_required.to_owned());
        environment.insert(
            "DESKTOP_NATIVE_REQUIRED".to_owned(),
            native_required.to_owned(),
        );
        environment.insert("VALIDATE_RESULT".to_owned(), validate_result.to_owned());
        environment.insert("DESKTOP_NATIVE_RESULT".to_owned(), native_result.to_owned());
        let output = run_bash(
            &script,
            &environment,
            &[AGGREGATE_SELECTOR_ENV, AGGREGATE_RESULT_ENV].concat(),
        );
        assert!(
            output.status.success(),
            "Rust={rust_required}, native={native_required} should accept validate={validate_result}, native={native_result}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    for (rust_required, native_required, validate_result, native_result) in [
        ("false", "false", "success", "skipped"),
        ("true", "false", "skipped", "skipped"),
        ("false", "true", "skipped", "success"),
        ("false", "true", "success", "skipped"),
        ("false", "false", "skipped", "success"),
    ] {
        let mut environment = aggregate_environment();
        environment.insert("RUST_REQUIRED".to_owned(), rust_required.to_owned());
        environment.insert(
            "DESKTOP_NATIVE_REQUIRED".to_owned(),
            native_required.to_owned(),
        );
        environment.insert("VALIDATE_RESULT".to_owned(), validate_result.to_owned());
        environment.insert("DESKTOP_NATIVE_RESULT".to_owned(), native_result.to_owned());
        let output = run_bash(
            &script,
            &environment,
            &[AGGREGATE_SELECTOR_ENV, AGGREGATE_RESULT_ENV].concat(),
        );
        assert!(
            !output.status.success(),
            "Rust={rust_required}, native={native_required} incorrectly accepted validate={validate_result}, native={native_result}"
        );
    }

    let mut mixed_desktop_release = aggregate_environment();
    for (selector, result) in [
        ("RUST_REQUIRED", "VALIDATE_RESULT"),
        ("DESKTOP_REQUIRED", "DESKTOP_WEB_RESULT"),
        ("RELEASE_REQUIRED", "RELEASE_CONTRACT_RESULT"),
        ("RELEASE_REQUIRED", "LINUX_PROCESS_RESULT"),
        ("RUST_SECURITY_REQUIRED", "RUST_SECURITY_RESULT"),
        ("DESKTOP_SECURITY_REQUIRED", "DESKTOP_SECURITY_RESULT"),
        ("SITE_SECURITY_REQUIRED", "SITE_SECURITY_RESULT"),
        ("SITE_REQUIRED", "SITE_RESULT"),
        ("SIGNING_PROOF_REQUIRED", "SIGNING_PROOF_RESULT"),
    ] {
        mixed_desktop_release.insert(selector.to_owned(), "true".to_owned());
        mixed_desktop_release.insert(result.to_owned(), "success".to_owned());
    }
    mixed_desktop_release.insert("STATIC_REQUIRED".to_owned(), "true".to_owned());
    mixed_desktop_release.insert("STATIC_RESULT".to_owned(), "success".to_owned());
    mixed_desktop_release.insert("DESKTOP_WEB_REQUIRED".to_owned(), "true".to_owned());
    let mixed_output = run_bash(
        &script,
        &mixed_desktop_release,
        &[AGGREGATE_SELECTOR_ENV, AGGREGATE_RESULT_ENV].concat(),
    );
    assert!(
        mixed_output.status.success(),
        "{}",
        String::from_utf8_lossy(&mixed_output.stderr)
    );

    let mut mixed_updater_package = aggregate_environment();
    for selector in [
        "PACKAGE_REQUIRED",
        "UPDATER_REQUIRED",
        "STATIC_REQUIRED",
        "CANDIDATE_REQUIRED",
        "UPDATER_BRIDGE_REQUIRED",
        "UPDATER_CONTRACT_REQUIRED",
    ] {
        mixed_updater_package.insert(selector.to_owned(), "true".to_owned());
    }
    for result in [
        "STATIC_RESULT",
        "CANDIDATE_RESULT",
        "UPDATER_BRIDGE_RESULT",
        "UPDATER_CONTRACT_RESULT",
        "UPDATER_E2E_RESULT",
        "PACKAGED_RESULT",
    ] {
        mixed_updater_package.insert(result.to_owned(), "success".to_owned());
    }
    let updater_output = run_bash(
        &script,
        &mixed_updater_package,
        &[AGGREGATE_SELECTOR_ENV, AGGREGATE_RESULT_ENV].concat(),
    );
    assert!(
        updater_output.status.success(),
        "{}",
        String::from_utf8_lossy(&updater_output.stderr)
    );

    for selector in AGGREGATE_SELECTOR_ENV {
        for invalid in [None, Some(""), Some("TRUE"), Some("unsupported")] {
            let mut environment = aggregate_environment();
            if let Some(value) = invalid {
                environment.insert((*selector).to_owned(), value.to_owned());
            } else {
                environment.remove(*selector);
            }
            let output = run_bash(
                &script,
                &environment,
                &[AGGREGATE_SELECTOR_ENV, AGGREGATE_RESULT_ENV].concat(),
            );
            assert!(!output.status.success(), "{selector} accepted {invalid:?}");
            assert!(
                String::from_utf8_lossy(&output.stderr).contains("Invalid required CI selector"),
                "{selector} diagnostic: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }

    assert_ne!(
        base.get("CHANGES_RESULT").map(String::as_str),
        Some("failure")
    );
    for changes_result in [Some("failure"), Some("cancelled"), Some(""), None] {
        match changes_result {
            Some(value) => {
                base.insert("CHANGES_RESULT".to_owned(), value.to_owned());
            }
            None => {
                base.remove("CHANGES_RESULT");
            }
        }
        let output = run_bash(
            &script,
            &base,
            &[
                AGGREGATE_SELECTOR_ENV,
                AGGREGATE_RESULT_ENV,
                &["CHANGES_RESULT"],
            ]
            .concat(),
        );
        assert!(
            !output.status.success(),
            "classifier result {changes_result:?} passed"
        );
    }

    let result_to_selector = [
        ("STATIC_RESULT", "STATIC_REQUIRED"),
        ("RELEASE_CONTRACT_RESULT", "RELEASE_REQUIRED"),
        ("LINUX_PROCESS_RESULT", "RELEASE_REQUIRED"),
        ("RUST_SECURITY_RESULT", "RUST_SECURITY_REQUIRED"),
        ("DESKTOP_SECURITY_RESULT", "DESKTOP_SECURITY_REQUIRED"),
        ("SITE_SECURITY_RESULT", "SITE_SECURITY_REQUIRED"),
        ("VALIDATE_RESULT", "RUST_REQUIRED"),
        ("DESKTOP_NATIVE_RESULT", "DESKTOP_NATIVE_REQUIRED"),
        ("CANDIDATE_RESULT", "CANDIDATE_REQUIRED"),
        ("UPDATER_BRIDGE_RESULT", "UPDATER_BRIDGE_REQUIRED"),
        ("UPDATER_CONTRACT_RESULT", "UPDATER_CONTRACT_REQUIRED"),
        ("UPDATER_E2E_RESULT", "UPDATER_REQUIRED"),
        ("PACKAGED_RESULT", "PACKAGE_REQUIRED"),
        ("DESKTOP_WEB_RESULT", "DESKTOP_WEB_REQUIRED"),
        ("SITE_RESULT", "SITE_REQUIRED"),
        ("SIGNING_PROOF_RESULT", "SIGNING_PROOF_REQUIRED"),
    ];
    for (result, selector) in result_to_selector {
        for invalid in [Some("failure"), Some("cancelled"), Some(""), None] {
            let mut environment = aggregate_environment();
            if let Some(value) = invalid {
                environment.insert(result.to_owned(), value.to_owned());
            } else {
                environment.remove(result);
            }
            let output = run_bash(
                &script,
                &environment,
                &[AGGREGATE_SELECTOR_ENV, AGGREGATE_RESULT_ENV].concat(),
            );
            assert!(
                !output.status.success(),
                "job {result} with unselected {selector} and {invalid:?} passed"
            );
        }

        let mut unexpected_success = aggregate_environment();
        unexpected_success.insert(result.to_owned(), "success".to_owned());
        let output = run_bash(
            &script,
            &unexpected_success,
            &[AGGREGATE_SELECTOR_ENV, AGGREGATE_RESULT_ENV].concat(),
        );
        assert!(
            !output.status.success(),
            "unselected job {result} unexpectedly passed"
        );
    }

    let mut selected_but_skipped = all_selected;
    for result in AGGREGATE_RESULT_ENV {
        selected_but_skipped.insert((*result).to_owned(), "skipped".to_owned());
        let output = run_bash(
            &script,
            &selected_but_skipped,
            &[AGGREGATE_SELECTOR_ENV, AGGREGATE_RESULT_ENV].concat(),
        );
        assert!(
            !output.status.success(),
            "selected job {result} skipped successfully"
        );
        selected_but_skipped.insert((*result).to_owned(), "success".to_owned());
    }
}

#[test]
fn rust_security_summary_preserves_independent_audit_and_vet_failures() {
    if bash_executable().is_none() {
        eprintln!(
            "SKIP: Rust security Bash behavior fixture requires an available Bash executable"
        );
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let script = workflow_file_shell(
        &root,
        ".github/workflows/rust-security.yml",
        "Summarize Rust security check outcomes",
    );
    for failed_tool in ["CARGO_AUDIT_OUTCOME", "CARGO_VET_OUTCOME"] {
        let mut environment = security_summary_environment();
        environment.insert("JOB_STATUS".to_owned(), "failure".to_owned());
        environment.insert(failed_tool.to_owned(), "failure".to_owned());
        let output = run_bash(&script, &environment, SECURITY_SUMMARY_ENV);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains("failure"),
            "missing {failed_tool} failure: {stdout}"
        );
        assert!(stdout.contains("Cargo Audit 0.22.2"));
        assert!(stdout.contains("Cargo-vet 0.10.2"));
    }

    let mut checkout_failure = security_summary_environment();
    checkout_failure.insert("JOB_STATUS".to_owned(), "failure".to_owned());
    checkout_failure.insert("CHECKOUT_OUTCOME".to_owned(), "failure".to_owned());
    for key in [
        "SOURCE_IDENTITY_OUTCOME",
        "RUST_SETUP_OUTCOME",
        "CARGO_AUDIT_PREPARE_OUTCOME",
        "CARGO_AUDIT_OUTCOME",
        "CARGO_VET_PREPARE_OUTCOME",
        "CARGO_VET_OUTCOME",
    ] {
        checkout_failure.insert(key.to_owned(), "skipped".to_owned());
    }
    assert!(
        run_bash(&script, &checkout_failure, SECURITY_SUMMARY_ENV)
            .status
            .success()
    );

    let mut identity_failure = security_summary_environment();
    identity_failure.insert("JOB_STATUS".to_owned(), "failure".to_owned());
    identity_failure.insert("SOURCE_IDENTITY_OUTCOME".to_owned(), "failure".to_owned());
    for key in [
        "RUST_SETUP_OUTCOME",
        "CARGO_AUDIT_PREPARE_OUTCOME",
        "CARGO_AUDIT_OUTCOME",
        "CARGO_VET_PREPARE_OUTCOME",
        "CARGO_VET_OUTCOME",
    ] {
        identity_failure.insert(key.to_owned(), "skipped".to_owned());
    }
    assert!(
        run_bash(&script, &identity_failure, SECURITY_SUMMARY_ENV)
            .status
            .success()
    );

    let mut rust_setup_failure = security_summary_environment();
    rust_setup_failure.insert("JOB_STATUS".to_owned(), "failure".to_owned());
    rust_setup_failure.insert("RUST_SETUP_OUTCOME".to_owned(), "failure".to_owned());
    for key in [
        "CARGO_AUDIT_PREPARE_OUTCOME",
        "CARGO_AUDIT_OUTCOME",
        "CARGO_VET_PREPARE_OUTCOME",
        "CARGO_VET_OUTCOME",
    ] {
        rust_setup_failure.insert(key.to_owned(), "skipped".to_owned());
    }
    let rust_output = run_bash(&script, &rust_setup_failure, SECURITY_SUMMARY_ENV);
    assert!(
        rust_output.status.success(),
        "{}",
        String::from_utf8_lossy(&rust_output.stderr)
    );
    assert!(String::from_utf8_lossy(&rust_output.stdout).contains("Rust setup=failure"));

    let mut audit_preparation_failure = security_summary_environment();
    audit_preparation_failure.insert("JOB_STATUS".to_owned(), "failure".to_owned());
    audit_preparation_failure.insert(
        "CARGO_AUDIT_PREPARE_OUTCOME".to_owned(),
        "failure".to_owned(),
    );
    audit_preparation_failure.insert("CARGO_AUDIT_OUTCOME".to_owned(), "skipped".to_owned());
    let prep_output = run_bash(&script, &audit_preparation_failure, SECURITY_SUMMARY_ENV);
    assert!(
        prep_output.status.success(),
        "{}",
        String::from_utf8_lossy(&prep_output.stderr)
    );
    assert!(String::from_utf8_lossy(&prep_output.stdout).contains("preparation=failure"));

    let mut audit_skip = security_summary_environment();
    audit_skip.insert("CARGO_AUDIT_OUTCOME".to_owned(), "skipped".to_owned());
    let output = run_bash(&script, &audit_skip, SECURITY_SUMMARY_ENV);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("did not run"));

    let mut vet_missing = security_summary_environment();
    vet_missing.remove("CARGO_VET_OUTCOME");
    let output = run_bash(&script, &vet_missing, SECURITY_SUMMARY_ENV);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("did not run"));
}

#[test]
fn javascript_security_summary_rejects_missing_or_unexpectedly_skipped_scan() {
    if bash_executable().is_none() {
        eprintln!(
            "SKIP: JavaScript security Bash behavior fixture requires an available Bash executable"
        );
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let script = workflow_file_shell(
        &root,
        ".github/workflows/javascript-security.yml",
        "Summarize JavaScript security outcome",
    );
    for ecosystem in ["desktop", "site"] {
        let mut failed = javascript_security_summary_environment();
        failed.insert("ECOSYSTEM".to_owned(), ecosystem.to_owned());
        failed.insert("JOB_STATUS".to_owned(), "failure".to_owned());
        failed.insert("OSV_OUTCOME".to_owned(), "failure".to_owned());
        let output = run_bash(&script, &failed, JAVASCRIPT_SECURITY_SUMMARY_ENV);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains(ecosystem));
        assert!(String::from_utf8_lossy(&output.stdout).contains("failure"));
    }

    for outcome in [None, Some("skipped"), Some("cancelled"), Some("")] {
        let mut environment = javascript_security_summary_environment();
        match outcome {
            Some(value) => {
                environment.insert("OSV_OUTCOME".to_owned(), value.to_owned());
            }
            None => {
                environment.remove("OSV_OUTCOME");
            }
        }
        let output = run_bash(&script, &environment, JAVASCRIPT_SECURITY_SUMMARY_ENV);
        assert!(
            !output.status.success(),
            "unexpected OSV outcome {outcome:?} passed"
        );
    }

    let mut identity_failure = javascript_security_summary_environment();
    identity_failure.insert("JOB_STATUS".to_owned(), "failure".to_owned());
    identity_failure.insert("SOURCE_IDENTITY_OUTCOME".to_owned(), "failure".to_owned());
    identity_failure.insert("OSV_OUTCOME".to_owned(), "skipped".to_owned());
    assert!(
        run_bash(&script, &identity_failure, JAVASCRIPT_SECURITY_SUMMARY_ENV)
            .status
            .success()
    );

    let mut unexpected_scan = identity_failure.clone();
    unexpected_scan.insert("OSV_OUTCOME".to_owned(), "success".to_owned());
    assert!(
        !run_bash(&script, &unexpected_scan, JAVASCRIPT_SECURITY_SUMMARY_ENV)
            .status
            .success()
    );

    let mut cancelled = javascript_security_summary_environment();
    cancelled.insert("JOB_STATUS".to_owned(), "cancelled".to_owned());
    cancelled.insert("OSV_OUTCOME".to_owned(), "skipped".to_owned());
    assert!(
        run_bash(&script, &cancelled, JAVASCRIPT_SECURITY_SUMMARY_ENV)
            .status
            .success()
    );
}

#[test]
fn windows_rust_ci_invokes_an_isolated_xtask_copy() {
    let valid = r#"
          cargo build --manifest-path Cargo.toml --locked -p sky_xtask --bin xtask
          if ($LASTEXITCODE -ne 0) { throw "Locked xtask build failed" }
          Copy-Item -LiteralPath "target/debug/xtask.exe" -Destination $isolatedXtask
          try {
            & $isolatedXtask check rust
          } finally {
            Remove-Item -LiteralPath $isolatedXtask -Force
          }
"#;
    isolated_xtask_rust_runner_step_contract(valid).expect(
        "the locked xtask must be built, copied, run, and cleaned up outside Cargo's target path",
    );

    let missing_build = valid.replace(
            "cargo build --manifest-path Cargo.toml --locked -p sky_xtask --bin xtask\n          if ($LASTEXITCODE -ne 0) { throw \"Locked xtask build failed\" }",
            "# build removed",
        );
    assert!(
        isolated_xtask_rust_runner_step_contract(&missing_build).is_err(),
        "Rust CI contract must reject copying the xtask without a clean-runner build"
    );

    let missing_copy = valid.replace(
        "Copy-Item -LiteralPath \"target/debug/xtask.exe\" -Destination $isolatedXtask",
        "# copy removed",
    );
    assert!(
        isolated_xtask_rust_runner_step_contract(&missing_copy).is_err(),
        "Rust CI contract must reject removal of the isolated copy"
    );

    let cargo_alias = valid.replace("& $isolatedXtask check rust", "cargo xtask check rust");
    assert!(
        isolated_xtask_rust_runner_step_contract(&cargo_alias).is_err(),
        "Rust CI contract must reject the self-locking cargo alias"
    );

    let no_finally = valid.replace("} finally {", "} else {");
    assert!(
        isolated_xtask_rust_runner_step_contract(&no_finally).is_err(),
        "Rust CI contract must require cleanup on every exit path"
    );
}
