use super::*;

fn line_ending_variants(source: &str) -> Vec<(&'static str, String)> {
    let lf = super::super::normalize_source_line_endings(source);
    let crlf = lf.replace('\n', "\r\n");
    let mut mixed = String::with_capacity(lf.len());
    for (index, line) in lf.split_inclusive('\n').enumerate() {
        if let Some(contents) = line.strip_suffix('\n') {
            mixed.push_str(contents);
            mixed.push_str(if index % 2 == 0 { "\r\n" } else { "\n" });
        } else {
            mixed.push_str(line);
        }
    }
    vec![("LF", lf), ("CRLF", crlf), ("mixed", mixed)]
}

#[test]
fn website_validation_contract_requires_direct_checks_and_rejects_removed_guards() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let action = fs::read_to_string(root.join(".github/actions/site-validate/action.yml"))
        .expect("website action fixture must exist");
    let package = fs::read_to_string(root.join("apps/website/package.json"))
        .expect("website package fixture must exist");
    website_validation_contract(&action, &package)
        .expect("the direct website validation pipeline must satisfy its contract");

    let missing_seo_guard = action.replace("run: bun run verify:seo", "run: bun run verify:dist");
    assert_ne!(
        missing_seo_guard, action,
        "SEO guard fixture mutation must apply"
    );
    assert!(
        website_validation_contract(&missing_seo_guard, &package).is_err(),
        "the website action contract must fail when its required SEO guard is removed"
    );

    let unvalidated_metadata = action.replace("run: bun run test:unit", "run: bun run check");
    assert_ne!(unvalidated_metadata, action);
    assert!(website_validation_contract(&unvalidated_metadata, &package).is_err());

    let wrong_build = action.replace("run: bun run build", "run: bun run build:ci");
    assert_ne!(wrong_build, action);
    assert!(website_validation_contract(&wrong_build, &package).is_err());

    let missing_build = action.replace("run: bun run build", "run: bun run verify:dist");
    assert_ne!(missing_build, action);
    assert!(website_validation_contract(&missing_build, &package).is_err());

    let disabled_check = action.replace(
        "      run: bun run check",
        "      if: false\n      run: bun run check",
    );
    assert_ne!(disabled_check, action);
    assert!(website_validation_contract(&disabled_check, &package).is_err());

    let resurrected_hook = action.replace(
        "      run: bun run test:unit",
        "      run: cargo xtask version sync",
    );
    assert_ne!(resurrected_hook, action);
    assert!(website_validation_contract(&resurrected_hook, &package).is_err());

    let package_with_hook = package.replace(
        "  \"scripts\": {",
        "  \"scripts\": {\n    \"prebuild\": \"cargo xtask version sync\",",
    );
    assert_ne!(package_with_hook, package);
    assert!(website_validation_contract(&action, &package_with_hook).is_err());
}

#[test]
fn website_artifact_and_required_status_contracts_fail_closed() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let ci_source = fs::read_to_string(root.join(".github/workflows/ci.yml"))
        .expect("CI workflow fixture must exist");
    for (line_endings, fixture) in line_ending_variants(&ci_source) {
        let ci = super::super::normalize_source_line_endings(&fixture);
        website_pages_deploy_contract(&fixture).unwrap_or_else(|error| {
            panic!("{line_endings} raw Pages deployment contract: {error}")
        });
        let site_start = ci.find("\n  site:\n").expect("site job must exist");
        let status_start = ci.find("\n  status:\n").expect("status gate must exist");
        let site = &ci[site_start..status_start];
        website_artifact_upload_contract(site, "CI fixture")
            .unwrap_or_else(|error| panic!("{line_endings} CI artifact contract: {error}"));

        let misplaced_path = site.replace("path: apps/website/dist", "path: site/dist");
        assert_ne!(misplaced_path, site, "{line_endings}");
        assert!(website_artifact_upload_contract(&misplaced_path, "CI fixture").is_err());

        let missing_upload = site.replace(
            "actions/upload-pages-artifact@fc324d3547104276b827a68afc52ff2a11cc49c9",
            "actions/upload-artifact@fixture",
        );
        assert_ne!(missing_upload, site, "{line_endings}");
        assert!(website_artifact_upload_contract(&missing_upload, "CI fixture").is_err());

        let duplicated_upload = site.replace(
            "actions/upload-pages-artifact@fc324d3547104276b827a68afc52ff2a11cc49c9",
            "actions/upload-pages-artifact@fc324d3547104276b827a68afc52ff2a11cc49c9\n        # actions/upload-pages-artifact@duplicate",
        );
        assert_ne!(duplicated_upload, site, "{line_endings}");
        assert!(website_artifact_upload_contract(&duplicated_upload, "CI fixture").is_err());

        let misplaced_upload =
            "path: apps/website/dist\nuses: actions/upload-pages-artifact@fixture";
        assert!(website_artifact_upload_contract(misplaced_upload, "fixture").is_err());

        let status_end = ci.find("\n  deploy_pages:\n").unwrap();
        let status = &ci[status_start..status_end];
        aggregate_gate_contract(status)
            .unwrap_or_else(|error| panic!("{line_endings} required status contract: {error}"));
        website_pages_deploy_contract(&ci)
            .unwrap_or_else(|error| panic!("{line_endings} Pages deployment contract: {error}"));

        let deploy_step = "      - name: Deploy to GitHub Pages";
        let line_ending = if fixture.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        for (label, insertion) in [
            ("checkout", "uses: actions/checkout@fixture"),
            (
                "Pages artifact upload",
                "uses: actions/upload-pages-artifact@fixture",
            ),
            ("website rebuild", "run: bun run build"),
            ("Bun setup", "uses: oven-sh/setup-bun@fixture"),
            ("Bun install", "run: bun install --frozen-lockfile"),
            (
                "website validation action",
                "uses: ./.github/actions/site-validate",
            ),
            (
                "artifact download",
                "uses: actions/download-artifact@fixture",
            ),
        ] {
            let replacement = format!(
                "      - name: Injected forbidden operation{line_ending}        {insertion}{line_ending}{line_ending}{deploy_step}"
            );
            let mutant = fixture.replacen(deploy_step, &replacement, 1);
            assert_ne!(
                mutant, fixture,
                "{line_endings} {label} mutation must apply"
            );
            let error = website_pages_deploy_contract(&mutant)
                .unwrap_err()
                .to_string();
            assert_eq!(
                error,
                "automatic Pages deployment must consume the artifact uploaded by the exact-source validated site job",
                "{line_endings} {label} failed for the wrong reason"
            );
        }

        let reject = |mutant: String, expected: &str, label: &str| {
            assert_ne!(mutant, status, "{line_endings} {label} mutation must apply");
            let error = aggregate_gate_contract(&mutant).unwrap_err().to_string();
            assert!(
                error.contains(expected),
                "{line_endings} {label} failed for the wrong reason: {error}"
            );
        };
        reject(
            status.replace(
                "SITE_RESULT: ${{ needs.site.result }}",
                "SITE_RESULT: removed",
            ),
            "result mapping for site",
            "website result mapping",
        );
        reject(
            status.replace(
                "require_job_result site \"$SITE_REQUIRED\" \"${SITE_RESULT-}\"",
                "require_job_result site \"$PACKAGE_REQUIRED\" \"${SITE_RESULT-}\"",
            ),
            "exact job result mapping",
            "website selector mapping",
        );
        reject(
            status.replace(
                "require_job_result site \"$SITE_REQUIRED\" \"${SITE_RESULT-}\"",
                "echo website result removed",
            ),
            "missing exact job result mapping: require_job_result site",
            "missing website result command",
        );
        reject(
            status.replace(
                "require_job_result site \"$SITE_REQUIRED\" \"${SITE_RESULT-}\"",
                "# require_job_result site \"$SITE_REQUIRED\" \"${SITE_RESULT-}\"",
            ),
            "missing exact job result mapping: require_job_result site",
            "commented website result command",
        );
        reject(
            status.replace(
                "require_job_result site_security \"$SITE_SECURITY_REQUIRED\" \"${SITE_SECURITY_RESULT-}\"",
                "# require_job_result site_security \"$SITE_SECURITY_REQUIRED\" \"${SITE_SECURITY_RESULT-}\"",
            ),
            "missing exact job result mapping: require_job_result site_security",
            "commented website security result command",
        );
        reject(
            status.replace(
                "require_job_result site \"$SITE_REQUIRED\" \"${SITE_RESULT-}\"",
                "echo 'require_job_result site \"$SITE_REQUIRED\" \"${SITE_RESULT-}\"'",
            ),
            "missing exact job result mapping: require_job_result site",
            "echoed website result command",
        );
        reject(
            status.replace("site_security, validate", "validate"),
            "dependencies",
            "website security dependency",
        );
        reject(
            status.replace(
                "require_job_result site_security \"$SITE_SECURITY_REQUIRED\" \"${SITE_SECURITY_RESULT-}\"",
                "echo website security result removed",
            ),
            "exact job result mapping",
            "website security result check",
        );
        reject(
            status.replace(
                "SITE_SECURITY_RESULT: ${{ needs.site_security.result }}",
                "SITE_SECURITY_RESULT: removed",
            ),
            "result mapping for site_security",
            "website security result mapping",
        );
        reject(
            status.replace("if: always()", "if: true"),
            "always condition",
            "status always condition",
        );
        reject(
            status.replace(
                "      - name: Require relevant gates to pass",
                "      - name: Require relevant gates to pass\n        continue-on-error: true",
            ),
            "without bypasses",
            "status step bypass",
        );
        reject(
            status.replace(
                "require_job_result linux_process_runtime \"$RELEASE_REQUIRED\" \"${LINUX_PROCESS_RESULT-}\"",
                "require_job_result linux_process_runtime \"$SIGNING_PROOF_REQUIRED\" \"${LINUX_PROCESS_RESULT-}\"",
            ),
            "exact job result mapping",
            "Linux result selector",
        );
        reject(
            status.replace(
                "require_job_result linux_process_runtime \"$RELEASE_REQUIRED\" \"${LINUX_PROCESS_RESULT-}\"",
                "echo linux result removed",
            ),
            "missing exact job result mapping: require_job_result linux_process_runtime",
            "missing Linux result command",
        );
        reject(
            status.replace(
                "LINUX_PROCESS_RESULT: ${{ needs.linux_process_runtime.result }}\n",
                "",
            ),
            "result mapping for linux_process_runtime",
            "Linux result dependency",
        );
        reject(
            status.replace(
                "require_job_result signing_proof \"$SIGNING_PROOF_REQUIRED\" \"${SIGNING_PROOF_RESULT-}\"",
                "echo signing result removed",
            ),
            "missing exact job result mapping: require_job_result signing_proof",
            "missing signing result command",
        );
        reject(
            status.replace(
                "SIGNING_PROOF_RESULT: ${{ needs.signing_proof.result }}\n",
                "",
            ),
            "result mapping for signing_proof",
            "signing result dependency",
        );
        reject(
            status.replace(
                "validate_selector site_required \"${SITE_REQUIRED-}\"",
                "# validate_selector site_required \"${SITE_REQUIRED-}\"",
            ),
            "does not strictly validate site_required",
            "commented website selector command",
        );
        reject(
            status.replace(
                "linux_process_runtime, signing_proof]",
                "linux_process_runtime]",
            ),
            "dependencies",
            "signing proof dependency",
        );

        let missing_site_security = ci.replace(
            "needs.site_security.result == 'success' &&\n      needs.site.result == 'success'",
            "needs.site.result == 'success'",
        );
        assert_ne!(missing_site_security, ci, "{line_endings}");
        assert!(website_pages_deploy_contract(&missing_site_security).is_err());

        let unbound_artifact_source = ci.replace(
            "EXPECTED_SOURCE_SHA: ${{ github.event.pull_request.head.sha || github.sha }}",
            "EXPECTED_SOURCE_SHA: ${{ github.sha }}",
        );
        assert_ne!(unbound_artifact_source, ci, "{line_endings}");
        assert!(website_pages_deploy_contract(&unbound_artifact_source).is_err());

        let stale_deploy_action = ci.replace(
            "actions/deploy-pages@368f82528645a54fb793d4d04e342629a3f51346 # v5.0.1",
            "actions/deploy-pages@unreviewed # v5.0.1",
        );
        assert_ne!(stale_deploy_action, ci, "{line_endings}");
        assert!(website_pages_deploy_contract(&stale_deploy_action).is_err());

        let changed_version_comment = ci.replace(
            "actions/deploy-pages@368f82528645a54fb793d4d04e342629a3f51346 # v5.0.1",
            "actions/deploy-pages@368f82528645a54fb793d4d04e342629a3f51346 # version comment is not policy",
        );
        assert_ne!(changed_version_comment, ci, "{line_endings}");
        website_pages_deploy_contract(&changed_version_comment)
            .expect("the full deploy action SHA remains the policy pin");

        let deploy_without_status = ci.replace(
            "needs.status.result == 'success'",
            "needs.site.result == 'success'",
        );
        assert_ne!(deploy_without_status, ci, "{line_endings}");
        assert!(website_pages_deploy_contract(&deploy_without_status).is_err());
    }
}

#[test]
fn pages_recovery_contract_rejects_missing_seo_duplicate_build_and_bad_artifact() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let pages_source = fs::read_to_string(root.join(".github/workflows/pages.yml"))
        .expect("Pages recovery workflow fixture must exist");
    for (line_endings, fixture) in line_ending_variants(&pages_source) {
        let pages = super::super::normalize_source_line_endings(&fixture);
        website_recovery_workflow_contract(&pages)
            .unwrap_or_else(|error| panic!("{line_endings} Pages contract: {error}"));

        let missing_seo = pages.replace("run: bun run verify:seo", "run: bun run verify:dist");
        assert_ne!(missing_seo, pages, "{line_endings}");
        assert!(website_recovery_workflow_contract(&missing_seo).is_err());

        let duplicate_build = pages.replace("  deploy:\n", "  deploy:\n    run: bun run build\n");
        assert_ne!(duplicate_build, pages, "{line_endings}");
        assert!(website_recovery_workflow_contract(&duplicate_build).is_err());

        let bad_artifact = pages.replace("path: apps/website/dist", "path: apps/desktop/dist");
        assert_ne!(bad_artifact, pages, "{line_endings}");
        assert!(website_recovery_workflow_contract(&bad_artifact).is_err());

        let missing_gate = pages.replace("needs: build", "needs: []");
        assert_ne!(missing_gate, pages, "{line_endings}");
        assert!(website_recovery_workflow_contract(&missing_gate).is_err());

        let missing_security = pages.replace("needs: website_security", "needs: []");
        assert_ne!(missing_security, pages, "{line_endings}");
        assert!(website_recovery_workflow_contract(&missing_security).is_err());

        let missing_main_guard = pages.replace(
            "test \"$GITHUB_REF\" = \"refs/heads/main\" || { echo \"Manual Pages recovery requires canonical main\" >&2; exit 1; }",
            "true",
        );
        assert_ne!(missing_main_guard, pages, "{line_endings}");
        assert!(website_recovery_workflow_contract(&missing_main_guard).is_err());
    }
}
