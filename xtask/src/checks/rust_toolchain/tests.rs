use super::*;
use crate::ci_artifacts;

const FIXTURE_PIN: &str = "[toolchain]\nchannel = \"7.8.9\"\nprofile = \"minimal\"\ntargets = [\"x86_64-pc-windows-msvc\"]\ncomponents = [\"clippy\"]\n";
const VALID_ACTION: &str = "inputs:\n  targets:\n    description: Targets\n    required: false\n    default: \"\"\n  components:\n    description: Components\n    required: false\n    default: \"\"\nruns:\n  using: composite\n  steps:\n    - name: Install\n      shell: pwsh\n      run: |\n        $resolved = & node scripts/rust-pin.mjs read\n        $readExit = $LASTEXITCODE\n        if ($readExit -ne 0) { exit $readExit }\n        $version = (@($resolved) -join \"`n\").Trim()\n        & rustup @rustupInstallArgs 'toolchain', 'install', $version\n        $installExit = $LASTEXITCODE\n        if ($installExit -ne 0) { exit $installExit }\n        \"RUSTUP_TOOLCHAIN=$version\" | Add-Content -LiteralPath $env:GITHUB_ENV\n    - name: Verify\n      shell: pwsh\n      run: |\n        & node scripts/rust-pin.mjs verify\n        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }\n";
const VALID_WORKFLOW: &str = "jobs:\n  check:\n    steps:\n      - name: Checkout\n        uses: actions/checkout@0123456789abcdef0123456789abcdef01234567\n        with:\n          ref: ${{ github.sha }}\n      - name: Rust setup\n        uses: ./.github/actions/setup-rust-pinned\n        with:\n          targets: x86_64-pc-windows-msvc\n      - name: Run checks\n        run: cargo xtask check static\n";

fn assert_rejected<T>(result: Result<T>, label: &str) {
    assert!(result.is_err(), "{label}");
}

#[test]
fn accepts_exact_root_rust_pin_and_ordered_shared_setup() {
    assert_eq!(canonical_rust_version(FIXTURE_PIN).unwrap(), "7.8.9");
    validate_action_source(VALID_ACTION).unwrap();
    assert_eq!(
        validate_workflow_source(VALID_WORKFLOW, Path::new("fixture.yml")).unwrap(),
        1
    );
}

#[test]
fn action_input_parser_accepts_lf_and_crlf_but_rejects_reordered_or_malformed_sections() {
    let crlf = VALID_ACTION.replace('\n', "\r\n");
    assert_eq!(
        section_inputs(VALID_ACTION).unwrap(),
        BTreeSet::from(["components".to_owned(), "targets".to_owned()])
    );
    assert_eq!(
        section_inputs(&crlf).unwrap(),
        BTreeSet::from(["components".to_owned(), "targets".to_owned()])
    );

    let reordered = VALID_ACTION
        .replace("inputs:\n", "__INPUTS__\n")
        .replace("runs:\n", "inputs:\n")
        .replace("__INPUTS__", "runs:");
    for malformed in [
        reordered,
        VALID_ACTION.replace("inputs:\n", "input:\n"),
        VALID_ACTION.replace("runs:\n", "run:\n"),
    ] {
        assert_rejected(
            section_inputs(&malformed),
            "malformed or reordered action sections",
        );
    }
}

#[test]
fn rejects_missing_floating_duplicate_and_ambiguous_pins() {
    for source in [
        "",
        "[toolchain]\nchannel = \"stable\"\nprofile = \"minimal\"\ntargets = [\"x86_64-pc-windows-msvc\"]\ncomponents = [\"clippy\"]\n",
        "[toolchain]\nchannel = \"7.8\"\nprofile = \"minimal\"\ntargets = [\"x86_64-pc-windows-msvc\"]\ncomponents = [\"clippy\"]\n",
        "[toolchain]\nchannel = \"7.8.9\"\nchannel = \"7.8.10\"\nprofile = \"minimal\"\ntargets = [\"x86_64-pc-windows-msvc\"]\ncomponents = [\"clippy\"]\n",
        "[toolchain]\nchannel = \"7.8.9\"\nprofile = \"minimal\"\ntargets = [\"x86_64-pc-windows-msvc\"]\ncomponents = [\"clippy\"]\n\n[toolchain]\nchannel = \"7.8.9\"\n",
        "[toolchain]\nchannel = \"7.8.9-beta.1\"\nprofile = \"minimal\"\ntargets = [\"x86_64-pc-windows-msvc\"]\ncomponents = [\"clippy\"]\n",
        "[toolchain]\nchannel = \"7.8.9\"\nprofile = \"complete\"\ntargets = [\"x86_64-pc-windows-msvc\"]\ncomponents = [\"clippy\"]\n",
        "[toolchain]\nchannel = \"7.8.9\"\nprofile = \"minimal\"\ntargets = []\ncomponents = [\"clippy\"]\n",
        "[toolchain]\nchannel = \"7.8.9\"\nprofile = \"minimal\"\ntargets = [\"x86_64-pc-windows-msvc\"]\ncomponents = [\"clippy\", \"clippy\"]\n",
    ] {
        assert_rejected(canonical_rust_version(source), source);
    }
}

#[test]
fn rejects_missing_or_ambiguous_setup_and_stale_selection() {
    let missing = VALID_WORKFLOW.replace(LOCAL_SETUP, "uses: actions/checkout@deadbeef");
    assert_rejected(
        validate_workflow_source(&missing, Path::new("missing.yml")),
        "missing setup",
    );
    let duplicate = VALID_WORKFLOW.replace(
        "      - name: Run checks",
        "      - name: Second Rust setup\n        uses: ./.github/actions/setup-rust-pinned\n      - name: Run checks",
    );
    assert_rejected(
        validate_workflow_source(&duplicate, Path::new("duplicate.yml")),
        "duplicate setup",
    );
    let conditional = VALID_WORKFLOW.replace(
        "      - name: Rust setup\n",
        "      - name: Rust setup\n        if: false\n",
    );
    assert_rejected(
        validate_workflow_source(&conditional, Path::new("conditional.yml")),
        "conditional setup",
    );
    let ignored = VALID_WORKFLOW.replace(
        "      - name: Rust setup\n",
        "      - name: Rust setup\n        continue-on-error: true\n",
    );
    assert_rejected(
        validate_workflow_source(&ignored, Path::new("ignored.yml")),
        "ignored setup failure",
    );
    let unsupported_input = VALID_WORKFLOW.replace(
        "          targets: x86_64-pc-windows-msvc",
        "          targets: x86_64-pc-windows-msvc\n          version: 7.8.9",
    );
    assert_rejected(
        validate_workflow_source(&unsupported_input, Path::new("override.yml")),
        "unsupported version override",
    );
    let wrong_source = VALID_WORKFLOW.replace("${{ github.sha }}", "refs/heads/main");
    assert_rejected(
        validate_workflow_source(&wrong_source, Path::new("wrong-source.yml")),
        "non-exact checkout",
    );
    let setup_before_checkout = "jobs:\n  check:\n    steps:\n      - name: Rust setup\n        uses: ./.github/actions/setup-rust-pinned\n      - name: Checkout\n        uses: actions/checkout@0123456789abcdef0123456789abcdef01234567\n        with:\n          ref: ${{ github.sha }}\n      - name: Run checks\n        run: cargo xtask check static\n";
    assert_rejected(
        validate_workflow_source(setup_before_checkout, Path::new("order.yml")),
        "setup before exact checkout",
    );
    for stale in [
        VALID_WORKFLOW.replace(
            "run: cargo xtask",
            "env:\n          RUSTUP_TOOLCHAIN: stable\n        run: cargo xtask",
        ),
        VALID_WORKFLOW.replace("run: cargo xtask", "run: cargo +stable xtask"),
        VALID_WORKFLOW.replace("run: cargo xtask", "run: rustup toolchain install nightly"),
        VALID_WORKFLOW.replace(
            "run: cargo xtask",
            "run: cargo --config build.rustc=other xtask",
        ),
    ] {
        assert_rejected(
            validate_workflow_source(&stale, Path::new("stale.yml")),
            "stale selection",
        );
    }
}

#[test]
fn accepts_only_the_checkout_guarded_rust_security_setup() {
    let valid = VALID_WORKFLOW
        .replace("jobs:\n  check:", "jobs:\n  rust_security:")
        .replace(
            "      - name: Checkout\n",
            "      - name: Checkout\n        id: checkout\n",
        )
        .replace(
            "      - name: Rust setup\n",
            "      - name: Rust setup\n        id: setup_rust\n        if: ${{ !cancelled() && steps.checkout.outcome == 'success' && steps.source_identity.outcome == 'success' }}\n",
        );
    validate_workflow_source(&valid, Path::new(".github/workflows/ci.yml")).expect(
        "the reusable Rust security setup is guarded by successful checkout and cancellation",
    );

    let wrong_condition = valid.replace(
        "!cancelled() && steps.checkout.outcome == 'success'",
        "success()",
    );
    assert_rejected(
        validate_workflow_source(&wrong_condition, Path::new(".github/workflows/ci.yml")),
        "Rust security setup must check its explicit checkout prerequisite",
    );

    let missing_checkout_id = valid.replace("        id: checkout\n", "");
    assert_rejected(
        validate_workflow_source(&missing_checkout_id, Path::new(".github/workflows/ci.yml")),
        "Rust security checkout must expose its stable outcome id",
    );
}

#[test]
fn rejects_unrecognized_rust_setup_workflow_consumers() {
    let path = Path::new(".github/workflows/future-rust.yml");
    for source in [
        "jobs:\n  build:\n    steps:\n      - uses: actions-rust-lang/setup-rust@v1\n",
        "jobs:\n  build:\n    steps:\n      - run: cargo test\n",
    ] {
        assert_rejected(
            validate_unrecognized_workflow(path, source),
            "unrecognized Rust consumer workflow",
        );
    }
    validate_unrecognized_workflow(
        Path::new(".github/workflows/non-rust.yml"),
        "jobs:\n  build:\n    steps:\n      - run: npm run build\n",
    )
    .unwrap();
}

#[test]
fn rejects_rust_setup_split_across_job_boundaries() {
    let split = "jobs:\n  cargo_job:\n    steps:\n      - name: Checkout\n        uses: actions/checkout@0123456789abcdef0123456789abcdef01234567\n        with:\n          ref: ${{ github.sha }}\n      - name: Cargo\n        run: cargo test\n  setup_job:\n    steps:\n      - name: Checkout\n        uses: actions/checkout@0123456789abcdef0123456789abcdef01234567\n        with:\n          ref: ${{ github.sha }}\n      - name: Rust setup\n        uses: ./.github/actions/setup-rust-pinned\n      - name: Rust verifier\n        run: rustc --version\n";
    assert!(validate_workflow_source(split, Path::new("split.yml")).is_err());
}

#[test]
fn canonical_root_toolchain_is_accepted_and_legacy_or_compiler_overrides_are_rejected() {
    let root = ci_artifacts::unique_sibling(&std::env::temp_dir().join("sky-rust-pin"), "test");
    fs::create_dir_all(root.join(".cargo")).unwrap();
    fs::write(root.join("rust-toolchain.toml"), FIXTURE_PIN).unwrap();
    validate_root_overrides(&root).unwrap();
    fs::write(root.join("rust-toolchain"), "7.8.10\n").unwrap();
    assert_rejected(validate_root_overrides(&root), "root legacy toolchain file");
    fs::remove_file(root.join("rust-toolchain")).unwrap();
    fs::create_dir_all(root.join("rust")).unwrap();
    fs::write(root.join("rust/rust-toolchain.toml"), FIXTURE_PIN).unwrap();
    assert!(validate_root_overrides(&root).is_err());
    fs::remove_file(root.join("rust/rust-toolchain.toml")).unwrap();
    fs::write(root.join("rust/rust-toolchain"), "7.8.10\n").unwrap();
    assert!(validate_root_overrides(&root).is_err());
    fs::remove_dir_all(root.join("rust")).unwrap();
    for (label, source) in [
        ("env toolchain", "[env]\nRUSTUP_TOOLCHAIN=\"stable\""),
        ("build rustc", "[build]\nrustc=\"rustc.exe\""),
        // Alternative spellings that a line scan would miss.
        ("quoted dotted key", "\"build\".\"rustc\" = \"rustc.exe\""),
        ("inline table", "build = { rustc = \"rustc.exe\" }"),
        ("lowercase env key", "[env]\nrustup_toolchain = \"stable\""),
        (
            "cargo build rustc env",
            "[env]\nCARGO_BUILD_RUSTC = \"other-rustc\"",
        ),
    ] {
        fs::write(root.join(".cargo/config.toml"), source).unwrap();
        assert_rejected(validate_root_overrides(&root), label);
    }
    // The trusted local config may carry unrelated settings.
    fs::write(
        root.join(".cargo/config.toml"),
        "[env]\nTS_RS_LARGE_INT = \"number\"",
    )
    .unwrap();
    validate_root_overrides(&root).unwrap();
    fs::remove_file(root.join(".cargo/config.toml")).unwrap();
    fs::write(root.join(".cargo/config"), "[build]\nrustc=\"rustc.exe\"").unwrap();
    assert!(validate_root_overrides(&root).is_err());
    fs::remove_dir_all(root).unwrap();
}

/// The runtime preflight runs groups that compile Rust, and it must reject a
/// root configuration that selects another compiler *before* trusting version
/// probes of the PATH tools. This uses the same guard, so the assertion is that
/// the override is reported rather than a toolchain/probe failure.
#[test]
fn runtime_toolchain_entry_rejects_alternate_toml_compiler_override_first() {
    let root = ci_artifacts::unique_sibling(&std::env::temp_dir().join("sky-rust-pin"), "runtime");
    fs::create_dir_all(root.join(".cargo")).unwrap();
    fs::write(root.join("rust-toolchain.toml"), FIXTURE_PIN).unwrap();
    fs::write(
        root.join(".cargo/config.toml"),
        "build = { rustc = \"other-rustc\" }",
    )
    .unwrap();
    let error = verify_runtime_toolchain(&root)
        .expect_err("an alternate TOML compiler override must be rejected");
    assert!(
        error
            .to_string()
            .contains("conflicting Rust compiler override"),
        "unexpected rejection reason: {error}"
    );
    fs::remove_file(root.join(".cargo/config.toml")).unwrap();
    // Without the override the guard passes, so the assertion above is not a
    // permanently failing path.
    let missing =
        verify_runtime_toolchain(&root).expect_err("the fixture has no resolver script to run");
    assert!(
        missing
            .to_string()
            .contains("canonical Rust toolchain verifier"),
        "unexpected second-stage failure: {missing}"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn resolver_tests_are_wired_once_and_cover_their_modules() {
    let root = ci_artifacts::unique_sibling(&std::env::temp_dir().join("sky-rust-pin"), "wiring");
    fs::create_dir_all(root.join("scripts")).unwrap();
    fs::write(root.join("scripts/rust-pin.mjs"), "export const x = 1;\n").unwrap();
    fs::write(root.join("scripts/bun-pin.mjs"), "export const y = 1;\n").unwrap();
    fs::write(
        root.join("scripts/rust-pin.test.mjs"),
        "import { x } from './rust-pin.mjs';\n",
    )
    .unwrap();
    fs::write(
        root.join("scripts/bun-pin.test.mjs"),
        "import { y } from './bun-pin.mjs';\n",
    )
    .unwrap();
    let ci = "        run: node --test scripts/rust-pin.test.mjs scripts/bun-pin.test.mjs\n";
    validate_resolver_test_wiring(&root, ci).unwrap();
    assert_rejected(
        validate_resolver_test_wiring(&root, "        run: node --test other.test.mjs\n"),
        "resolver tests not wired into CI",
    );
    assert_rejected(
        validate_resolver_test_wiring(&root, &format!("{ci}{ci}")),
        "resolver tests wired twice",
    );
    fs::remove_file(root.join("scripts/bun-pin.test.mjs")).unwrap();
    assert_rejected(
        validate_resolver_test_wiring(&root, ci),
        "resolver test file removed",
    );
    fs::write(
        root.join("scripts/bun-pin.test.mjs"),
        "import { y } from './bun-pin.mjs';\n",
    )
    .unwrap();
    fs::write(
        root.join("scripts/toolchain-pin.mjs"),
        "export const z = 1;\n",
    )
    .unwrap();
    assert_rejected(
        validate_resolver_test_wiring(&root, ci),
        "retired command wrapper reintroduced",
    );
    fs::remove_file(root.join("scripts/toolchain-pin.mjs")).unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn setup_action_cannot_bypass_pin_install_or_verification() {
    for (label, invalid) in [
        (
            "missing source read",
            VALID_ACTION.replace("node scripts/rust-pin.mjs read", "echo 7.8.9"),
        ),
        (
            "missing environment export",
            VALID_ACTION.replace("RUSTUP_TOOLCHAIN=$version", "echo skipped"),
        ),
        (
            "missing runtime verification",
            VALID_ACTION.replace("node scripts/rust-pin.mjs verify", "Write-Host ready"),
        ),
        (
            "unsupported input",
            VALID_ACTION.replace("  components:\n", "  components:\n  version: 7.8.9\n"),
        ),
        (
            "non-failing read",
            VALID_ACTION.replace("if ($readExit -ne 0) { exit $readExit }", ""),
        ),
        (
            "verification before export",
            VALID_ACTION.replace(
                "\"RUSTUP_TOOLCHAIN=$version\" | Add-Content -LiteralPath $env:GITHUB_ENV\n",
                "",
            ),
        ),
    ] {
        assert_rejected(validate_action_source(&invalid), label);
    }
}
