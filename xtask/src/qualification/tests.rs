use super::report::LifecycleReportV4;
use super::*;

const FIXTURE: &str = include_str!("../../tests/fixtures/dispatch-lifecycle-v4.json");
fn fixture_identity() -> SourceIdentity {
    SourceIdentity {
        sha: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned(),
        tree: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_owned(),
    }
}

fn fixture_report() -> LifecycleReportV4 {
    serde_json::from_str(FIXTURE).expect("independent lifecycle v4 fixture parses")
}

fn fixture_bytes(report: &LifecycleReportV4) -> Vec<u8> {
    serde_json::to_vec(report).expect("lifecycle fixture serializes for a mutation test")
}

fn reject(report: &LifecycleReportV4, reason: &str) {
    let identity = fixture_identity();
    let error = validate_report_bytes(&fixture_bytes(report), &identity)
        .expect_err("mutated lifecycle fixture must fail closed");
    assert!(!error.is_empty(), "{reason}");
}

fn unique_temp_dir(label: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    for _ in 0..100 {
        let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "xtask-qualification-{label}-{}-{serial}",
            std::process::id()
        ));
        match fs::create_dir(&path) {
            Ok(()) => return path,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => panic!("create test directory: {error}"),
        }
    }
    panic!("could not allocate unique test directory")
}

fn clean_test_repository(label: &str) -> (PathBuf, SourceIdentity) {
    let root = unique_temp_dir(label);
    let init = std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(&root)
        .status()
        .unwrap();
    assert!(init.success());
    fs::write(root.join("tracked.txt"), "committed\n").unwrap();
    let add = std::process::Command::new("git")
        .args(["add", "tracked.txt"])
        .current_dir(&root)
        .status()
        .unwrap();
    assert!(add.success());
    let commit = std::process::Command::new("git")
        .args([
            "-c",
            "user.name=Qualification Test",
            "-c",
            "user.email=qualification@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "fixture",
        ])
        .current_dir(&root)
        .status()
        .unwrap();
    assert!(commit.success());
    let identity = current_source_identity(&root).unwrap();
    (root, identity)
}

fn fixture_bytes_for_identity(identity: &SourceIdentity) -> Vec<u8> {
    let mut report = fixture_report();
    report.provenance.source_sha = identity.sha.clone();
    report.provenance.source_tree_sha = identity.tree.clone();
    fixture_bytes(&report)
}

#[test]
fn validates_independent_complete_v4_fixture() {
    let identity = fixture_identity();
    let summary = validate_report_bytes(FIXTURE.as_bytes(), &identity).unwrap();
    assert_eq!(summary.schema_version, 4);
    assert_eq!(
        summary.evidence_class,
        "verified_cleanup_resume_live_scheduler"
    );
    assert_eq!(summary.source_sha, identity.sha);
    assert_eq!(summary.source_tree_sha, identity.tree);

    let windows_checkout = FIXTURE.replace('\n', "\r\n");
    let windows_summary = validate_report_bytes(windows_checkout.as_bytes(), &identity).unwrap();
    assert_eq!(windows_summary, summary);
}

#[test]
fn rejects_unsupported_lifecycle_versions() {
    for version in [1, 2, 3, 5] {
        let mut report = fixture_report();
        report.schema_version = version;
        reject(&report, "unsupported schema version");
    }
}

#[test]
fn rejects_unknown_missing_and_duplicate_fields_independent_of_checkout_eol() {
    let identity = fixture_identity();
    let mut top_unknown: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
    top_unknown
        .as_object_mut()
        .unwrap()
        .insert("unexpected".into(), serde_json::Value::Bool(true));
    let error =
        validate_report_bytes(&serde_json::to_vec(&top_unknown).unwrap(), &identity).unwrap_err();
    assert!(
        error.contains("unknown field") && error.contains("unexpected"),
        "{error}"
    );

    let mut nested_unknown: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
    nested_unknown["timing"]
        .as_object_mut()
        .unwrap()
        .insert("unexpected".into(), serde_json::Value::Bool(true));
    let error = validate_report_bytes(&serde_json::to_vec(&nested_unknown).unwrap(), &identity)
        .unwrap_err();
    assert!(
        error.contains("unknown field") && error.contains("unexpected"),
        "{error}"
    );

    let mut missing_top: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
    missing_top.as_object_mut().unwrap().remove("result");
    let error =
        validate_report_bytes(&serde_json::to_vec(&missing_top).unwrap(), &identity).unwrap_err();
    assert!(
        error.contains("missing field") && error.contains("result"),
        "{error}"
    );

    let mut missing_nested: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
    missing_nested["timing"]
        .as_object_mut()
        .unwrap()
        .remove("fps");
    let error = validate_report_bytes(&serde_json::to_vec(&missing_nested).unwrap(), &identity)
        .unwrap_err();
    assert!(
        error.contains("missing field") && error.contains("fps"),
        "{error}"
    );

    for (needle, duplicate, expected_field) in [
        (
            "\"schema_version\": 4",
            "\"schema_version\": 4, \"schema_version\": 4",
            "schema_version",
        ),
        ("\"fps\": 60", "\"fps\": 60, \"fps\": 60", "fps"),
    ] {
        assert_eq!(
            FIXTURE.matches(needle).count(),
            1,
            "fixture anchor {needle}"
        );
        let duplicated = FIXTURE.replacen(needle, duplicate, 1);
        assert_ne!(duplicated, FIXTURE, "duplicate mutation must change input");
        let error = validate_report_bytes(duplicated.as_bytes(), &identity).unwrap_err();
        assert!(
            error.contains("duplicate field") && error.contains(expected_field),
            "{error}"
        );
    }
}

#[test]
fn rejects_trailing_junk_and_missing_required_fields() {
    let mut with_junk = FIXTURE.as_bytes().to_vec();
    with_junk.extend_from_slice(b" not-json");
    assert!(validate_report_bytes(&with_junk, &fixture_identity()).is_err());
    let missing =
        validate_report_bytes(br#"{"schema_version":4}"#, &fixture_identity()).unwrap_err();
    assert!(missing.contains("missing field"), "{missing}");
    assert!(validate_report_bytes(b"", &fixture_identity()).is_err());
}

#[test]
fn rejects_wrong_types_numeric_strings_floats_null_and_truthy_strings() {
    for (needle, replacement) in [
        ("\"fps\": 60", "\"fps\": \"60\""),
        ("\"hold_frames\": 1", "\"hold_frames\": 1.25"),
        (
            "\"pause_requested\": false",
            "\"pause_requested\": \"false\"",
        ),
        (
            "\"native_sendinput_calls\": 0",
            "\"native_sendinput_calls\": null",
        ),
    ] {
        let malformed = FIXTURE.replacen(needle, replacement, 1);
        assert!(
            validate_report_bytes(malformed.as_bytes(), &fixture_identity()).is_err(),
            "{needle}"
        );
    }
}

#[test]
fn rejects_wrong_report_status_provenance_and_source_identity() {
    let mut report = fixture_report();
    report.result = "INCOMPLETE".into();
    reject(&report, "incomplete report status");
    let mut report = fixture_report();
    report.provenance.execution = "native".into();
    reject(&report, "execution kind");
    let mut report = fixture_report();
    report.provenance.native_sendinput_calls = 1;
    reject(&report, "native send count");
    let mut report = fixture_report();
    report.provenance.source_sha = "c".repeat(40);
    reject(&report, "wrong source revision");
    let mut report = fixture_report();
    report.provenance.source_tree_sha = "c".repeat(40);
    reject(&report, "wrong source tree");
    let mut report = fixture_report();
    report.provenance.source_sha = "A".repeat(40);
    reject(&report, "uppercase identity is not canonical");
}

#[test]
fn rejects_bad_timing_and_checked_arithmetic_overflow() {
    let mut report = fixture_report();
    report.timing.hold_frames = 2;
    reject(&report, "hold frame count");
    let mut report = fixture_report();
    report.timing.fps = 0;
    reject(&report, "zero FPS");
    let mut report = fixture_report();
    report.timing.qpc_frequency_hz = u64::MAX;
    reject(&report, "QPC ceiling does not fit u64");
    let mut report = fixture_report();
    report.timing.timing_margin_us = u64::MAX;
    reject(&report, "one-frame H overflow or mismatch");
    let mut report = fixture_report();
    report.live_scheduler.no_pause_control.packets[0].completed_qpc_ticks = u64::MAX;
    reject(&report, "completion plus H overflows u64");
}

#[test]
fn preserves_lossless_qpc_u64_values_above_f64_integer_precision() {
    let mut report = fixture_report();
    let base = 9_007_199_254_740_992u64;
    for packet in &mut report.live_scheduler.no_pause_control.packets {
        packet.started_qpc_ticks = packet.started_qpc_ticks.checked_add(base).unwrap();
        packet.completed_qpc_ticks = packet.completed_qpc_ticks.checked_add(base).unwrap();
    }
    for packet in &mut report.live_scheduler.pause_cleanup_resume.packets {
        packet.started_qpc_ticks = packet.started_qpc_ticks.checked_add(base).unwrap();
        packet.completed_qpc_ticks = packet.completed_qpc_ticks.checked_add(base).unwrap();
    }
    let pause = &mut report.live_scheduler.pause_cleanup_resume;
    pause.resume_commit_qpc_ticks += base;
    pause.resumed_epoch_qpc_ticks += base;
    pause.resumed_authored_target_qpc_ticks += base;
    pause.candidate_packet_not_before_qpc_ticks += base;
    pause.resumed_sender_start_qpc_ticks += base;
    let bytes = fixture_bytes(&report);
    let parsed = validate_report_bytes(&bytes, &fixture_identity()).unwrap();
    assert_eq!(parsed.source_sha, fixture_identity().sha);
    report.live_scheduler.no_pause_control.packets[1].started_qpc_ticks -= 1;
    reject(&report, "one-tick mutation above 2^53 remains visible");
}

#[test]
fn rejects_send_while_paused_future_resume_and_resume_alias_mismatches() {
    let mut report = fixture_report();
    report
        .live_scheduler
        .pause_cleanup_resume
        .send_attempts_while_paused = 1;
    reject(&report, "send while paused");
    let mut report = fixture_report();
    report
        .live_scheduler
        .pause_cleanup_resume
        .resumed_authored_target_qpc_ticks = 171_871;
    report
        .live_scheduler
        .pause_cleanup_resume
        .candidate_packet_not_before_qpc_ticks = 171_871;
    reject(&report, "future Resume target");
    let mut report = fixture_report();
    report
        .live_scheduler
        .pause_cleanup_resume
        .resumed_epoch_qpc_ticks = 0;
    reject(&report, "resumed epoch must be positive");
    let mut report = fixture_report();
    report
        .live_scheduler
        .pause_cleanup_resume
        .resumed_epoch_qpc_ticks += 1;
    assert!(validate_report_bytes(&fixture_bytes(&report), &fixture_identity()).is_ok());
    let mut report = fixture_report();
    report.live_scheduler.pause_cleanup_resume.packets[1].started_qpc_ticks += 1;
    reject(&report, "captured sender-start alias mismatch");
    let mut report = fixture_report();
    report.live_scheduler.pause_cleanup_resume.packets[1].started_qpc_ticks = 171_869;
    report.live_scheduler.pause_cleanup_resume.packets[1].completed_qpc_ticks = 171_869;
    report
        .live_scheduler
        .pause_cleanup_resume
        .resumed_sender_start_qpc_ticks = 171_869;
    reject(&report, "resumed send before control commit");
}

#[test]
fn rejects_accounting_owner_phase_and_counter_mismatches() {
    let mut report = fixture_report();
    let stage = &mut report.live_scheduler.pause_cleanup_resume.accounting_stages[4];
    stage.cancelled = 0;
    stage.active = 2;
    reject(&report, "active obligation after final cleanup");
    let mut report = fixture_report();
    report.live_scheduler.pause_cleanup_resume.accounting_stages[3].phase =
        "after_pause_cleanup".into();
    reject(&report, "duplicate/out-of-order phase");
    let mut report = fixture_report();
    report.live_scheduler.no_pause_control.accounting_stages[4].total = 1;
    reject(&report, "total counter mismatch");
    let mut report = fixture_report();
    report.live_scheduler.pause_cleanup_resume.accounting_stages[1].generation_accounting_owner =
        "legacy_fixture".into();
    reject(&report, "mixed accounting owner");
}

#[test]
fn rejects_packet_timing_and_cleanup_capture_mismatches() {
    let mut report = fixture_report();
    report.live_scheduler.no_pause_control.packets[1].started_qpc_ticks = 281_670;
    report.live_scheduler.no_pause_control.packets[1].completed_qpc_ticks = 281_670;
    reject(&report, "Up one tick before Down completion plus H");
    let mut report = fixture_report();
    report.live_scheduler.no_pause_control.packets[2].started_qpc_ticks = 289_999;
    report.live_scheduler.no_pause_control.packets[2].completed_qpc_ticks = 289_999;
    reject(&report, "same-key Down before prior Up commit");
    let mut report = fixture_report();
    report
        .live_scheduler
        .pause_cleanup_resume
        .cleanup_captures
        .pause
        .packets[0]
        .key_up = false;
    reject(&report, "cleanup Down event");
    let mut report = fixture_report();
    report
        .live_scheduler
        .pause_cleanup_resume
        .cleanup_captures
        .pause
        .up_events = 2;
    reject(&report, "extra cleanup Up event");
    let mut report = fixture_report();
    report
        .live_scheduler
        .pause_cleanup_resume
        .cleanup_captures
        .pause
        .packets[0]
        .scan_codes[0] = 0x39;
    reject(&report, "cleanup for wrong scan slot");
    let mut report = fixture_report();
    report
        .live_scheduler
        .pause_cleanup_resume
        .cleanup_captures
        .final_capture
        .packets[0]
        .key_up = false;
    reject(&report, "final cleanup Down event");
    let mut report = fixture_report();
    report.live_scheduler.no_pause_control.packets[0].down_mask = 0;
    reject(&report, "missing first musical Down");
}

#[test]
fn rejects_output_paths_that_are_relative_inside_existing_or_unconfined() {
    assert!(validate_json_absolute_path(Path::new("relative/report.json"), "--output").is_err());
    assert!(validate_json_absolute_path(Path::new("C:/temp/../report.json"), "--output").is_err());
    assert!(validate_json_absolute_path(Path::new("C:/temp/report.txt"), "--output").is_err());
    let root = repo::root();
    assert!(validate_output_target(&root, &root.join("target/new-report.json")).is_err());

    let dir = unique_temp_dir("output-path");
    let target = dir.join("new-report.json");
    assert!(validate_output_target(&root, &target).is_ok());
    fs::write(&target, b"existing").unwrap();
    assert!(validate_output_target(&root, &target).is_err());
    assert!(validate_output_target(&root, &dir.join("missing-parent/report.json")).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn invalid_report_failure_leaves_no_accepted_output_or_staging_file() {
    let root = repo::root();
    let dir = unique_temp_dir("no-output-on-failure");
    let target = dir.join("invalid-report.json");
    let output = OutputTarget {
        path: target.clone(),
        parent: dir.clone(),
    };
    let malformed = b"{\"schema_version\":4}";
    let identity = SourceIdentity {
        sha: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned(),
        tree: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_owned(),
    };
    assert!(write_report_atomically(&root, &output, malformed, &identity).is_err());
    assert!(!target.exists());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn output_collision_preserves_existing_identical_and_different_bytes() {
    let (root, identity) = clean_test_repository("output-collision-source");
    let dir = unique_temp_dir("output-collision");
    let bytes = fixture_bytes_for_identity(&identity);

    for (label, existing) in [
        ("identical", bytes.as_slice()),
        ("different", b"pre-existing report bytes".as_slice()),
    ] {
        let destination = dir.join(format!("{label}.json"));
        fs::write(&destination, existing).unwrap();
        let staged_path = dir.join(format!(".{label}.stage"));
        let staged = stage_report_with_writer(&staged_path, |file| {
            file.write_all(&bytes)?;
            file.sync_all()
        })
        .unwrap();
        let mut output_created = false;

        let error = create_output_link(&staged, &bytes, &destination, &mut output_created)
            .expect_err("a destination collision must fail at the no-clobber hard link");
        assert!(error.to_string().contains("without clobbering"));
        assert!(
            !output_created,
            "failed hard_link does not confer ownership"
        );
        cleanup_output_link(&destination, output_created).unwrap();
        drop(staged.file);
        remove_owned_file(&staged.path, true).unwrap();

        assert_eq!(fs::read(&destination).unwrap(), existing);
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    fs::remove_dir_all(root).unwrap();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn partial_staging_write_failure_removes_the_owned_partial_file() {
    let dir = unique_temp_dir("partial-stage");
    let staged_path = dir.join("partial.tmp");
    let error = stage_report_with_writer(&staged_path, |file| {
        file.write_all(b"partial bytes")?;
        Err(std::io::Error::other("injected write failure"))
    })
    .expect_err("injected staging failure must be returned");
    assert!(error.to_string().contains("injected write failure"));
    assert!(!staged_path.exists());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn successful_lifecycle_output_has_exact_bytes_and_no_staging_residue() {
    let (root, identity) = clean_test_repository("output-success-source");
    let dir = unique_temp_dir("output-success");
    let target = validate_output_target(&root, &dir.join("report.json")).unwrap();
    let bytes = fixture_bytes_for_identity(&identity);

    let written = write_report_atomically(&root, &target, &bytes, &identity).unwrap();

    assert_eq!(written.path, target.path);
    assert_eq!(fs::read(&written.path).unwrap(), bytes);
    assert_eq!(written.sha256, digest_bytes(&bytes));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    fs::remove_dir_all(root).unwrap();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn wrong_source_identity_leaves_no_output_or_staging_file() {
    let (root, identity) = clean_test_repository("output-identity-source");
    let dir = unique_temp_dir("output-identity-mismatch");
    let target = validate_output_target(&root, &dir.join("report.json")).unwrap();
    let wrong_identity = fixture_identity();
    let bytes = fixture_bytes_for_identity(&wrong_identity);

    let error = write_report_atomically(&root, &target, &bytes, &identity)
        .expect_err("a report bound to another source must be rejected");
    assert!(error.to_string().contains("source identity mismatch"));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    fs::remove_dir_all(root).unwrap();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn parser_exposes_only_two_approved_operations_and_exact_flags() {
    let root = repo::root();
    assert!(run(&root, &[]).is_err());
    assert!(run(&root, &["unsupported-operation".into()]).is_err());
    assert!(run(&root, &["lifecycle".into(), "--output".into()]).is_err());
    assert!(
        run(
            &root,
            &[
                "validate".into(),
                "--report".into(),
                "x.json".into(),
                "--expected-sha".into(),
                "x".into()
            ]
        )
        .is_err()
    );
}

#[test]
fn source_identity_check_rejects_dirty_and_untracked_disposable_repositories() {
    let dir = unique_temp_dir("identity");
    let init = std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(&dir)
        .status()
        .unwrap();
    assert!(init.success());
    fs::write(dir.join("tracked.txt"), "committed\n").unwrap();
    let add = std::process::Command::new("git")
        .args(["add", "tracked.txt"])
        .current_dir(&dir)
        .status()
        .unwrap();
    assert!(add.success());
    let commit = std::process::Command::new("git")
        .args([
            "-c",
            "user.name=Qualification Test",
            "-c",
            "user.email=qualification@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "fixture",
        ])
        .current_dir(&dir)
        .status()
        .unwrap();
    assert!(commit.success());
    let identity = current_source_identity(&dir).unwrap();
    assert!(is_git_object_id(&identity.sha) && is_git_object_id(&identity.tree));
    fs::write(dir.join("tracked.txt"), "modified\n").unwrap();
    assert!(current_source_identity(&dir).is_err());
    fs::write(dir.join("tracked.txt"), "committed\n").unwrap();
    assert!(current_source_identity(&dir).is_ok());
    fs::write(dir.join("untracked.txt"), "untracked\n").unwrap();
    assert!(current_source_identity(&dir).is_err());
    fs::remove_dir_all(dir).unwrap();
}
