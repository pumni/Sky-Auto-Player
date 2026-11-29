use super::*;

#[test]
fn desktop_dispatch_owns_commands_and_reports_coverage() {
    use std::cell::RefCell;

    let calls = RefCell::new(Vec::new());
    let root = repo::root();
    let install: &[&str] = &["bun", "install", "--frozen-lockfile"];
    let check: &[&str] = &["bun", "run", "check"];
    let e2e: &[&str] = &["bun", "run", "test:e2e"];
    let native: &[&str] = &["desktop-native"];
    for (group, skip, fail, expected_calls, expected_groups, expected_leaves) in [
        (
            "desktop-native",
            false,
            false,
            vec![native],
            vec!["group-desktop-native"],
            vec![("desktop-native", "passed")],
        ),
        (
            "desktop",
            false,
            false,
            vec![install, check, e2e, native],
            vec!["group-desktop"],
            vec![
                ("desktop-install", "passed"),
                ("desktop-check", "passed"),
                ("desktop-e2e", "passed"),
                ("desktop-native", "passed"),
            ],
        ),
        (
            "all",
            true,
            false,
            vec![install, check, native],
            vec!["group-static", "group-rust", "group-desktop"],
            vec![
                ("desktop-install", "passed"),
                ("desktop-check", "passed"),
                ("desktop-e2e", "skipped"),
                ("desktop-native", "passed"),
            ],
        ),
        (
            "desktop",
            false,
            true,
            vec![install, check],
            vec!["group-desktop"],
            vec![
                ("desktop-install", "passed"),
                ("desktop-check", "failed"),
                ("desktop-e2e", "not-run"),
                ("desktop-native", "not-run"),
            ],
        ),
    ] {
        let operations = CheckOperations {
            static_group: |skip, session| {
                assert!(!skip);
                for name in STATIC_LEAF_CHECKS {
                    session.record_leaf(name, "passed", None);
                }
                Ok(())
            },
            rust_group: |session| {
                for name in RUST_LEAF_CHECKS {
                    session.record_leaf(name, "passed", None);
                }
                Ok(())
            },
            desktop_command: &|program, args, cwd, env| {
                assert_eq!(cwd, root.join("apps/desktop"));
                assert!(env.is_empty());
                let argv = std::iter::once(program).chain(args.iter().copied());
                let failed = fail && argv.clone().eq(check.iter().copied());
                calls
                    .borrow_mut()
                    .push(argv.map(str::to_owned).collect::<Vec<_>>());
                if failed {
                    Err("injected desktop check failure".into())
                } else {
                    Ok(())
                }
            },
            desktop_native: &|cwd| {
                assert_eq!(cwd, root);
                calls.borrow_mut().push(vec!["desktop-native".to_owned()]);
                Ok(())
            },
        };
        let mut session = CheckSession::default();
        assert_eq!(
            dispatch_checks(group, false, skip, &mut session, &operations).is_err(),
            fail
        );
        let calls = calls.take();
        let calls = calls
            .iter()
            .map(|argv| argv.iter().map(String::as_str).collect::<Vec<_>>())
            .collect::<Vec<_>>();
        assert_eq!(calls, expected_calls);
        assert_eq!(
            session
                .groups
                .iter()
                .map(|group| group.name.as_str())
                .collect::<Vec<_>>(),
            expected_groups
        );
        let desktop = session.groups.last().unwrap();
        assert_eq!(
            desktop
                .checks
                .iter()
                .map(|leaf| (leaf.name.as_str(), leaf.status.as_str()))
                .collect::<Vec<_>>(),
            expected_leaves
        );
        if skip {
            assert_eq!(
                desktop.checks[2].reason.as_deref(),
                Some("explicit-desktop-browser-skip")
            );
        }
    }
}

#[test]
fn rust_test_worker_count_is_bounded_to_two_and_never_zero() {
    assert_eq!(bounded_rust_test_threads(0), 1);
    assert_eq!(bounded_rust_test_threads(1), 1);
    assert_eq!(bounded_rust_test_threads(2), 2);
    assert_eq!(bounded_rust_test_threads(12), 2);
}

#[test]
fn static_check_inventory_includes_locked_tauri_builder_contract() {
    assert!(STATIC_LEAF_CHECKS.contains(&"tauri-locked-build-contract"));
}

#[test]
fn check_session_reuses_only_a_successful_verification() {
    let mut completed = false;
    let attempts = std::cell::Cell::new(0);

    assert!(
        run_once_per_check_session(&mut completed, || {
            attempts.set(attempts.get() + 1);
            Ok(())
        })
        .unwrap()
    );
    assert!(
        !run_once_per_check_session(&mut completed, || {
            attempts.set(attempts.get() + 1);
            Ok(())
        })
        .unwrap()
    );
    assert_eq!(attempts.get(), 1);

    let mut independent_session = CheckSession::default();
    assert!(
        run_once_per_check_session(&mut independent_session.builtin_catalog_verified, || {
            attempts.set(attempts.get() + 1);
            Ok(())
        })
        .unwrap()
    );
    assert_eq!(attempts.get(), 2);
}

#[test]
fn failed_check_session_verification_is_retried() {
    let mut completed = false;
    let failed = run_once_per_check_session(&mut completed, || {
        Err(std::io::Error::other("fixture failure").into())
    });
    assert!(failed.is_err());
    assert!(!completed);

    assert!(run_once_per_check_session(&mut completed, || Ok(())).unwrap());
    assert!(completed);
}

#[test]
fn should_skip_supply_chain_fails_closed() {
    assert!(!should_skip_supply_chain(false, None));
    assert!(should_skip_supply_chain(true, None));
    assert!(should_skip_supply_chain(true, Some("0")));
    assert!(should_skip_supply_chain(true, Some("false")));
    assert!(should_skip_supply_chain(false, Some("1")));
    assert!(should_skip_supply_chain(false, Some(" 1 ")));
    assert!(!should_skip_supply_chain(false, Some("0")));
    assert!(!should_skip_supply_chain(false, Some("false")));
    assert!(!should_skip_supply_chain(false, Some("FALSE")));
    assert!(!should_skip_supply_chain(false, Some("true")));
    assert!(!should_skip_supply_chain(false, Some("")));
    assert!(!should_skip_supply_chain(false, Some("yes")));
    assert!(!should_skip_supply_chain(false, Some("2")));
}

#[test]
fn check_session_records_leaves_failures_and_not_run() {
    let mut session = CheckSession::default();
    session.start_group("group-test", &["step-a", "step-b", "step-c"]);

    assert!(record_step(&mut session, "step-a", || Ok(())).is_ok());
    let fail = record_step(&mut session, "step-b", || Err("injected error".into()));
    assert!(fail.is_err());
    let _ = session.finish_group(fail);

    let group = &session.groups[0];
    assert_eq!(group.name, "group-test");
    assert_eq!(group.status, "failed");
    assert_eq!(group.checks.len(), 3);

    assert_eq!(group.checks[0].name, "step-a");
    assert_eq!(group.checks[0].status, "passed");

    assert_eq!(group.checks[1].name, "step-b");
    assert_eq!(group.checks[1].status, "failed");
    assert_eq!(group.checks[1].reason.as_deref(), Some("check-failed"));

    assert_eq!(group.checks[2].name, "step-c");
    assert_eq!(group.checks[2].status, "not-run");
}

#[test]
fn check_session_summary_schema_free_of_secrets_and_absolute_paths() {
    let mut session = CheckSession::default();
    session.start_group("group-static", STATIC_LEAF_CHECKS);

    // Inject failure containing absolute path and secret credentials
    let sensitive_err = "failed at C:\\Users\\Administrator\\secret_token\\private.key with password=SuperSecret123!";
    let _ = record_step(&mut session, "app-boundaries", || Err(sensitive_err.into()));
    session.record_leaf(
        "supply-chain",
        "skipped",
        Some("supply-chain-skipped".to_owned()),
    );
    let _ = session.finish_group(Err("sensitive error".into()));

    let json = serde_json::to_string(&session.groups).unwrap();
    assert!(!json.contains("Administrator"));
    assert!(!json.contains("secret_token"));
    assert!(!json.contains("SuperSecret123"));
    assert!(!json.contains("C:\\"));
    assert!(!json.contains("D:\\"));
    assert!(json.contains("group-static"));
    assert!(json.contains("app-boundaries"));
    assert!(json.contains("check-failed: docs/architecture.md"));
    assert!(json.contains("supply-chain"));
    assert!(json.contains("supply-chain-skipped"));
}

#[test]
fn verify_builtin_catalog_failure_is_recorded_as_failed() {
    let mut session = CheckSession::default();
    session.start_group("group-rust", RUST_LEAF_CHECKS);

    // Simulate catalog verify failure
    let res = record_step(&mut session, "builtin-catalog", || {
        Err("corrupted catalog manifest".into())
    });
    assert!(res.is_err());
    let _ = session.finish_group(res);

    let group = &session.groups[0];
    let catalog_check = group
        .checks
        .iter()
        .find(|c| c.name == "builtin-catalog")
        .unwrap();
    assert_eq!(catalog_check.status, "failed");
    assert_eq!(
        catalog_check.reason.as_deref(),
        Some("check-failed: docs/architecture.md")
    );
}

#[test]
#[should_panic(expected = "Unexpected unlisted check leaf 'unknown-check'")]
fn record_leaf_rejects_unlisted_check_leaf() {
    let mut session = CheckSession::default();
    session.start_group("group-test", &["step-a"]);
    session.record_leaf("unknown-check", "passed", None);
}

#[test]
fn observe_git_state_distinguishes_clean_and_dirty() {
    let temp = temp_dir_fixture("git-observation-test");
    let _ = std::process::Command::new("git")
        .args(["init"])
        .current_dir(&temp)
        .output();
    let _ = std::process::Command::new("git")
        .args(["config", "user.name", "Test"])
        .current_dir(&temp)
        .output();
    let _ = std::process::Command::new("git")
        .args(["config", "user.email", "test@example.invalid"])
        .current_dir(&temp)
        .output();

    let initial_file = temp.join("init.txt");
    std::fs::write(&initial_file, "initial").unwrap();
    let _ = std::process::Command::new("git")
        .args(["add", "."])
        .current_dir(&temp)
        .output();
    let _ = std::process::Command::new("git")
        .args(["commit", "-m", "initial commit"])
        .current_dir(&temp)
        .output();

    let clean_obs = observe_git_state(&temp);
    assert_eq!(clean_obs.status, "clean");
    assert!(clean_obs.head.is_some());
    assert!(clean_obs.tree.is_some());

    // Create dirty working tree change
    let dirty_file = temp.join("dirty.txt");
    std::fs::write(&dirty_file, "uncommitted").unwrap();

    let dirty_obs = observe_git_state(&temp);
    assert_eq!(dirty_obs.status, "dirty");

    std::fs::remove_dir_all(temp).unwrap();
}

#[test]
fn contract_pointers_defined_for_critical_checks() {
    assert_eq!(
        contract_pointer("app-boundaries"),
        Some("docs/architecture.md")
    );
    assert_eq!(contract_pointer("security"), Some("SECURITY.md"));
    assert_eq!(
        contract_pointer("desktop-native"),
        Some("docs/architecture.md")
    );
    assert_eq!(
        contract_pointer("desktop-e2e"),
        Some("docs/desktop-tooling.md")
    );
    assert_eq!(
        contract_pointer("workspace-tests"),
        Some("docs/desktop-tooling.md")
    );
    assert_eq!(
        contract_pointer("desktop-no-default-tests"),
        Some("docs/desktop-tooling.md")
    );
}

#[test]
#[should_panic(expected = "Duplicate leaf check execution recorded for 'step-a'")]
fn record_leaf_rejects_duplicate_execution() {
    let mut session = CheckSession::default();
    session.start_group("group-test", &["step-a"]);
    session.record_leaf("step-a", "passed", None);
    session.record_leaf("step-a", "passed", None);
}

#[test]
fn finish_group_fails_if_unexecuted_leaves_remain() {
    let mut session = CheckSession::default();
    session.start_group("group-test", &["step-a", "step-b"]);
    session.record_leaf("step-a", "passed", None);
    // step-b is left not-run; even if caller passed Ok(()), finish_group must return Err
    let res = session.finish_group(Ok(()));
    assert!(
        res.is_err(),
        "finish_group must return Err when unexecuted leaves remain"
    );
    assert_eq!(session.groups[0].status, "failed");
}

#[test]
fn evaluate_source_observation_distinguishes_honest_states() {
    let sha1 = "0123456789abcdef0123456789abcdef01234567".to_string();
    let tree1 = "fedcba9876543210fedcba9876543210fedcba98".to_string();
    let sha2 = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string();

    let clean_a = GitObservation {
        head: Some(sha1.clone()),
        tree: Some(tree1.clone()),
        status: "clean".to_string(),
    };
    let clean_b = clean_a.clone();
    let (status, ident) = evaluate_source_observation(&clean_a, &clean_b);
    assert_eq!(status, "clean");
    assert_eq!(ident, sha1);

    // Dirty start or end
    let dirty = GitObservation {
        head: Some(sha1.clone()),
        tree: Some(tree1.clone()),
        status: "dirty".to_string(),
    };
    let (status, ident) = evaluate_source_observation(&clean_a, &dirty);
    assert_eq!(status, "dirty");
    assert_eq!(ident, "unqualified-dirty-working-tree");

    // Changed HEAD
    let changed = GitObservation {
        head: Some(sha2.clone()),
        tree: Some(tree1.clone()),
        status: "clean".to_string(),
    };
    let (status, ident) = evaluate_source_observation(&clean_a, &changed);
    assert_eq!(status, "changed-head-or-tree");
    assert!(ident.contains(&sha1));
    assert!(ident.contains(&sha2));

    // Invalid 40-char SHA or unknown
    let invalid = GitObservation {
        head: Some("short-sha".to_string()),
        tree: Some(tree1.clone()),
        status: "clean".to_string(),
    };
    let (status, ident) = evaluate_source_observation(&invalid, &clean_a);
    assert_eq!(status, "unknown");
    assert_eq!(ident, "unqualified-unknown-source");
}

#[test]
fn desktop_browser_skip_setting_accepts_only_documented_boolean_values() {
    assert!(!parse_desktop_browser_skip(None).unwrap());
    assert!(!parse_desktop_browser_skip(Some("0")).unwrap());
    assert!(!parse_desktop_browser_skip(Some(" false ")).unwrap());
    assert!(!parse_desktop_browser_skip(Some("FALSE")).unwrap());
    assert!(parse_desktop_browser_skip(Some("1")).unwrap());
    assert!(parse_desktop_browser_skip(Some(" true ")).unwrap());
    assert!(parse_desktop_browser_skip(Some("TRUE")).unwrap());
    assert!(parse_desktop_browser_skip(Some("")).is_err());
    assert!(parse_desktop_browser_skip(Some(" ")).is_err());
    assert!(parse_desktop_browser_skip(Some("yes")).is_err());
    assert!(parse_desktop_browser_skip(Some("2")).is_err());
}

#[test]
fn summary_reports_execution_coverage_and_leaf_timings_independently() {
    let clean = GitObservation {
        head: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
        tree: Some("fedcba9876543210fedcba9876543210fedcba98".to_owned()),
        status: "clean".to_owned(),
    };
    let source = SummarySource::observe(&clean, &clean);
    let preflight = serde_json::json!({
        "status": "passed",
        "desktop_browser": "run",
        "duration_ms": 1
    });

    let mut passed = CheckSession::default();
    passed.start_group("group-fixture", &["leaf-pass"]);
    assert!(record_step(&mut passed, "leaf-pass", || Ok(())).is_ok());
    assert!(passed.finish_group(Ok(())).is_ok());
    let passed_summary =
        build_summary_json("fixture", "passed", 7, &source, &preflight, &passed.groups);
    assert_eq!(passed_summary["schema_version"], 1);
    assert_eq!(passed_summary["status"], "passed");
    assert_eq!(passed_summary["coverage"], "complete");
    assert_eq!(passed_summary["groups"][0]["coverage"], "complete");
    assert_eq!(passed_summary["groups"][0]["checks"][0]["status"], "passed");
    assert!(passed_summary["groups"][0]["checks"][0]["duration_ms"].is_number());

    let mut failed = CheckSession::default();
    failed.start_group("group-fixture", &["leaf-failed"]);
    let failure = record_step(&mut failed, "leaf-failed", || {
        Err("fixture failure".to_owned().into())
    });
    assert!(failure.is_err());
    assert!(failed.finish_group(failure).is_err());
    let failed_summary =
        build_summary_json("fixture", "failed", 8, &source, &preflight, &failed.groups);
    assert_eq!(failed_summary["status"], "failed");
    assert_eq!(failed_summary["coverage"], "complete");
    assert_eq!(failed_summary["groups"][0]["checks"][0]["status"], "failed");

    let mut partial = CheckSession::default();
    partial.start_group("group-fixture", &["leaf-run", "leaf-skipped"]);
    assert!(record_step(&mut partial, "leaf-run", || Ok(())).is_ok());
    record_skipped_leaf(&mut partial, "leaf-skipped", "fixture-explicit-skip");
    assert!(partial.finish_group(Ok(())).is_ok());
    let partial_summary =
        build_summary_json("fixture", "passed", 9, &source, &preflight, &partial.groups);
    assert_eq!(partial_summary["status"], "passed");
    assert_eq!(partial_summary["coverage"], "partial");
    assert_eq!(partial_summary["groups"][0]["status"], "passed");
    assert_eq!(partial_summary["groups"][0]["coverage"], "partial");
    assert!(
        partial_summary["groups"][0]["checks"][1]
            .get("duration_ms")
            .is_none()
    );
}

#[test]
fn invalid_browser_preflight_stops_work_and_reports_not_run_coverage() {
    let invalid = parse_desktop_browser_skip(Some("synthetic-secret"));
    let (skip_browser, preflight, error) = build_preflight(invalid, None, 2);
    assert!(!skip_browser);
    assert!(error.is_some());

    let mut session = CheckSession::default();
    add_requested_groups_not_run("desktop", &mut session);
    let source = GitObservation {
        head: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
        tree: Some("fedcba9876543210fedcba9876543210fedcba98".to_owned()),
        status: "clean".to_owned(),
    };
    let source_summary = SummarySource::observe(&source, &source);
    let summary = build_summary_json(
        "desktop",
        "failed",
        2,
        &source_summary,
        &preflight,
        &session.groups,
    );
    let rendered = summary.to_string();
    assert_eq!(summary["status"], "failed");
    assert_eq!(summary["coverage"], "not-run");
    assert_eq!(summary["preflight"]["status"], "failed");
    assert_eq!(
        summary["preflight"]["reason"],
        "invalid-desktop-browser-skip-setting"
    );
    assert_eq!(summary["groups"][0]["status"], "not-run");
    assert_eq!(summary["groups"][0]["coverage"], "not-run");
    assert!(!rendered.contains("synthetic-secret"));
}

#[test]
fn toolchain_preflight_failure_is_nonzero_with_not_run_leaves_and_no_value_leak() {
    let failure: Result<()> = Err(
        "RUSTUP_TOOLCHAIN conflicts with rust-toolchain.toml (stable)"
            .to_owned()
            .into(),
    );
    let (skip_browser, preflight, error) = build_preflight(Ok(false), Some(failure), 3);
    assert!(!skip_browser);
    assert!(error.is_some());
    assert_eq!(preflight["status"], "failed");
    assert_eq!(preflight["rust_toolchain"], "failed");
    assert_eq!(preflight["reason"], "rust-toolchain-verification-failed");

    let mut session = CheckSession::default();
    add_requested_groups_not_run("rust", &mut session);
    let source = GitObservation {
        head: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
        tree: Some("fedcba9876543210fedcba9876543210fedcba98".to_owned()),
        status: "clean".to_owned(),
    };
    let source_summary = SummarySource::observe(&source, &source);
    let summary = build_summary_json(
        "rust",
        "failed",
        3,
        &source_summary,
        &preflight,
        &session.groups,
    );
    let rendered = summary.to_string();
    assert_eq!(summary["status"], "failed");
    assert_eq!(summary["coverage"], "not-run");
    assert_eq!(summary["preflight"]["rust_toolchain"], "failed");
    assert_eq!(summary["groups"][0]["status"], "not-run");
    assert!(
        summary["groups"][0]["checks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|leaf| leaf["status"] == "not-run")
    );
    assert!(!rendered.contains("stable"));
}

#[test]
fn toolchain_preflight_is_source_only_for_static_and_passes_cleanly_otherwise() {
    let (_, static_preflight, static_error) = build_preflight(Ok(false), None, 1);
    assert!(static_error.is_none());
    assert_eq!(static_preflight["status"], "passed");
    assert_eq!(static_preflight["rust_toolchain"], "source-only");

    let (_, rust_preflight, rust_error) = build_preflight(Ok(false), Some(Ok(())), 1);
    assert!(rust_error.is_none());
    assert_eq!(rust_preflight["status"], "passed");
    assert_eq!(rust_preflight["rust_toolchain"], "passed");
}

#[test]
fn only_groups_that_compile_rust_run_the_runtime_toolchain_probe() {
    for group in ["all", "rust", "desktop", "desktop-native"] {
        assert!(group_compiles_rust(group), "{group}");
    }
    for group in ["static", "unknown-group"] {
        assert!(!group_compiles_rust(group), "{group}");
    }
}

#[test]
fn incomplete_and_unqualified_sources_never_claim_complete_coverage() {
    let mut incomplete = CheckSession::default();
    incomplete.start_group("group-fixture", &["leaf-run", "leaf-not-run"]);
    incomplete.record_leaf("leaf-run", "passed", None);
    assert!(incomplete.finish_group(Ok(())).is_err());
    assert_eq!(incomplete.groups[0].status, "failed");
    assert_eq!(incomplete.groups[0].coverage, "partial");
    assert_eq!(incomplete.groups[0].checks[1].status, "not-run");

    let clean = GitObservation {
        head: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
        tree: Some("fedcba9876543210fedcba9876543210fedcba98".to_owned()),
        status: "clean".to_owned(),
    };
    let preflight = serde_json::json!({ "status": "passed" });
    let clean_summary = SummarySource::observe(&clean, &clean);
    let missing_summary = build_summary_json(
        "fixture",
        "failed",
        1,
        &clean_summary,
        &preflight,
        &incomplete.groups,
    );
    assert_eq!(missing_summary["status"], "failed");
    assert_eq!(missing_summary["coverage"], "partial");
    assert_eq!(
        missing_summary["groups"][0]["checks"][1]["status"],
        "not-run"
    );

    let dirty = GitObservation {
        status: "dirty".to_owned(),
        ..clean.clone()
    };
    let dirty_source = SummarySource::observe(&clean, &dirty);
    let dirty_summary = build_summary_json(
        "fixture",
        "passed",
        1,
        &dirty_source,
        &preflight,
        &incomplete.groups,
    );
    assert_eq!(dirty_summary["coverage"], "unknown");

    let changed = GitObservation {
        head: Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned()),
        ..clean.clone()
    };
    let changed_source = SummarySource::observe(&clean, &changed);
    let changed_summary = build_summary_json(
        "fixture",
        "passed",
        1,
        &changed_source,
        &preflight,
        &incomplete.groups,
    );
    assert_eq!(changed_summary["coverage"], "unknown");
}

#[test]
fn duplicate_attempt_remains_failed_and_partial_in_serialized_summary() {
    let mut session = CheckSession::default();
    session.start_group("group-fixture", &["leaf-a", "leaf-b"]);
    session.record_leaf("leaf-a", "passed", None);
    let duplicate = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        session.record_leaf("leaf-a", "passed", None);
    }));
    assert!(duplicate.is_err());
    assert!(
        session
            .finish_group(Err("duplicate execution rejected".to_owned().into()))
            .is_err()
    );

    let source = GitObservation {
        head: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
        tree: Some("fedcba9876543210fedcba9876543210fedcba98".to_owned()),
        status: "clean".to_owned(),
    };
    let source_summary = SummarySource::observe(&source, &source);
    let summary = build_summary_json(
        "fixture",
        "failed",
        1,
        &source_summary,
        &serde_json::json!({ "status": "passed" }),
        &session.groups,
    );
    assert_eq!(summary["status"], "failed");
    assert_eq!(summary["coverage"], "partial");
    assert_eq!(summary["groups"][0]["checks"][0]["status"], "passed");
    assert_eq!(summary["groups"][0]["checks"][1]["status"], "not-run");
}

#[test]
fn unknown_leaf_status_cannot_claim_complete_coverage() {
    let mut session = CheckSession::default();
    session.start_group("group-fixture", &["leaf-a"]);
    session.record_leaf("leaf-a", "future-status", None);
    assert!(session.finish_group(Ok(())).is_ok());
    assert_eq!(session.groups[0].status, "passed");
    assert_eq!(session.groups[0].coverage, "partial");
}

fn temp_dir_fixture(prefix: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("sky-{prefix}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}
