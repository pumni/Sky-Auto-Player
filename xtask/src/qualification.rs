use crate::{Result, process, repo};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

const MAX_REPORT_BYTES: usize = 64 * 1024;
const LIFECYCLE_TIMEOUT: Duration = Duration::from_secs(30 * 60);
#[cfg(windows)]
const REPARSE_POINT_ATTRIBUTE: u32 = 0x400;

#[derive(Clone, Debug, PartialEq, Eq)]
struct SourceIdentity {
    sha: String,
    tree: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct LifecycleReportV4 {
    schema_version: u64,
    report_kind: String,
    result: String,
    provenance: Provenance,
    timing: Timing,
    live_scheduler: LiveScheduler,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Provenance {
    source_sha: String,
    source_tree_sha: String,
    execution: String,
    transport_kind: String,
    native_sendinput_calls: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Timing {
    fps: u64,
    frame_us: u64,
    hold_frames: u64,
    timing_margin_us: u64,
    min_hold_us: u64,
    qpc_frequency_hz: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct LiveScheduler {
    generation_accounting_owner: String,
    no_pause_control: NoPauseControl,
    pause_cleanup_resume: PauseCleanupResume,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct NoPauseControl {
    pause_requested: bool,
    sender_attempts: u64,
    musical_sender_attempts: u64,
    cleanup_sender_attempts: u64,
    total_mock_send_attempts: u64,
    final_release_obligation_mask: u64,
    passed: bool,
    generation_accounting_owner: String,
    accounting_stages: Vec<AccountingStage>,
    packets: Vec<Packet>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PauseCleanupResume {
    pause_requested: bool,
    sender_attempts: u64,
    musical_sender_attempts: u64,
    cleanup_sender_attempts: u64,
    total_mock_send_attempts: u64,
    final_release_obligation_mask: u64,
    passed: bool,
    generation_accounting_owner: String,
    accounting_stages: Vec<AccountingStage>,
    packets: Vec<Packet>,
    cleanup_captures: CleanupCaptures,
    verified_cleanup_before_resume: bool,
    send_attempts_while_paused: u64,
    resume_control_committed: bool,
    resume_commit_qpc_ticks: u64,
    resumed_epoch_qpc_ticks: u64,
    resumed_authored_target_qpc_ticks: u64,
    candidate_packet_not_before_qpc_ticks: u64,
    resumed_sender_start_qpc_ticks: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct AccountingStage {
    phase: String,
    generation_accounting_owner: String,
    total: u64,
    scheduled: u64,
    activated: u64,
    released: u64,
    cancelled: u64,
    active: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Packet {
    up_mask: u64,
    down_mask: u64,
    requested_mask: u64,
    confirmed_mask: u64,
    first_inserted: u64,
    attempts: u64,
    started_qpc_ticks: u64,
    completed_qpc_ticks: u64,
    worker_outcome: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CleanupCaptures {
    pause: CleanupCapture,
    #[serde(rename = "final")]
    final_capture: CleanupCapture,
    total_attempts: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CleanupCapture {
    attempts: u64,
    up_attempts: u64,
    down_attempts: u64,
    up_events: u64,
    down_events: u64,
    packets: Vec<CleanupPacket>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CleanupPacket {
    scan_codes: Vec<u64>,
    key_up: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ValidationSummary {
    source_sha: String,
    source_tree_sha: String,
    schema_version: u64,
    evidence_class: &'static str,
}

#[derive(Clone, Debug)]
struct OutputTarget {
    path: PathBuf,
    parent: PathBuf,
}

pub fn usage() -> &'static str {
    "Usage:\n  cargo xtask qualification lifecycle --output <absolute-external-new-json-path>\n  cargo xtask qualification validate --report <absolute-json-path>"
}

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("lifecycle") => {
            if args.len() != 3 || args[1] != "--output" {
                return Err(format!(
                    "qualification lifecycle requires exactly --output <absolute-external-new-json-path>\n{}",
                    usage()
                )
                .into());
            }
            run_lifecycle(root, Path::new(&args[2]))
        }
        Some("validate") => {
            if args.len() != 3 || args[1] != "--report" {
                return Err(format!(
                    "qualification validate requires exactly --report <absolute-json-path>\n{}",
                    usage()
                )
                .into());
            }
            run_validate(root, Path::new(&args[2]))
        }
        Some("--help" | "-h" | "help") if args.len() == 1 => {
            println!("{}", usage());
            Ok(())
        }
        Some(other) => Err(format!(
            "unsupported qualification operation {other:?};\n{}",
            usage()
        )
        .into()),
        None => Err(format!("qualification requires an operation;\n{}", usage()).into()),
    }
}

fn run_lifecycle(root: &Path, output: &Path) -> Result<()> {
    let identity = current_source_identity(root)?;
    let target = validate_output_target(root, output)?;

    let args = vec![
        "run".to_owned(),
        "--quiet".to_owned(),
        "--locked".to_owned(),
        "--offline".to_owned(),
        "--manifest-path".to_owned(),
        root.join("Cargo.toml").to_string_lossy().into_owned(),
        "-p".to_owned(),
        "sky_player".to_owned(),
        "--features".to_owned(),
        "test-support".to_owned(),
        "--example".to_owned(),
        "dispatch_lifecycle_evidence".to_owned(),
        "--".to_owned(),
        "--source-sha".to_owned(),
        identity.sha.clone(),
        "--source-tree".to_owned(),
        identity.tree.clone(),
    ];
    let child = process::capture_owned_timeout_runtime_only(
        OsStr::new("cargo"),
        &args,
        root,
        &[],
        LIFECYCLE_TIMEOUT,
    )?;
    if !child.status.success() {
        let code = child
            .status
            .code()
            .map_or_else(|| "signal".to_owned(), |value| value.to_string());
        return Err(format!(
            "offline lifecycle producer failed (exit={code}, status={}): {}",
            child.status,
            String::from_utf8_lossy(&child.stderr)
        )
        .into());
    }
    if child.stdout.is_empty() || child.stdout.len() >= MAX_REPORT_BYTES {
        return Err(format!(
            "offline lifecycle producer output must be a nonempty JSON report smaller than {MAX_REPORT_BYTES} bytes"
        )
        .into());
    }

    let summary = validate_report_bytes(&child.stdout, &identity).map_err(|error| {
        format!("offline lifecycle producer emitted invalid schema-v4 evidence: {error}")
    })?;
    ensure_same_identity(
        &identity,
        &current_source_identity(root)?,
        "after lifecycle production and validation",
    )?;

    let artifact = write_report_atomically(root, &target, &child.stdout, &identity)?;
    let branch = current_branch(root)?;
    print_summary(
        &summary,
        &artifact.path,
        &artifact.sha256,
        branch.as_deref(),
    );
    Ok(())
}

fn run_validate(root: &Path, report_path: &Path) -> Result<()> {
    let identity = current_source_identity(root)?;
    let report = validate_input_path(report_path)?;
    let bytes = read_bounded_file(&report.path)?;
    let summary = validate_report_bytes(&bytes, &identity).map_err(|error| {
        format!(
            "lifecycle report {} is invalid: {error}",
            report.path.display()
        )
    })?;
    ensure_same_identity(
        &identity,
        &current_source_identity(root)?,
        "after lifecycle report validation",
    )?;
    let digest = digest_bytes(&bytes);
    let branch = current_branch(root)?;
    print_summary(&summary, &report.path, &digest, branch.as_deref());
    Ok(())
}

fn current_source_identity(root: &Path) -> Result<SourceIdentity> {
    let status = process::capture_text_runtime_only(
        "git",
        &["status", "--porcelain=v1", "--untracked-files=all"],
        root,
    )?;
    if !status.is_empty() {
        return Err(format!(
            "qualification requires a clean tracked and untracked worktree; found {status}"
        )
        .into());
    }
    let sha = process::capture_text_runtime_only("git", &["rev-parse", "--verify", "HEAD"], root)?;
    let tree =
        process::capture_text_runtime_only("git", &["rev-parse", "--verify", "HEAD^{tree}"], root)?;
    if !is_git_object_id(&sha) || !is_git_object_id(&tree) {
        return Err("Git source identity must contain full lowercase SHA-1 object IDs".into());
    }
    Ok(SourceIdentity { sha, tree })
}

fn current_branch(root: &Path) -> Result<Option<String>> {
    let branch = process::capture_text_runtime_only("git", &["branch", "--show-current"], root)?;
    Ok((!branch.is_empty()).then_some(branch))
}

fn is_git_object_id(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn ensure_same_identity(
    expected: &SourceIdentity,
    actual: &SourceIdentity,
    when: &str,
) -> Result<()> {
    if expected != actual {
        return Err(format!(
            "Git source identity changed {when}: expected {} tree {}, found {} tree {}",
            expected.sha, expected.tree, actual.sha, actual.tree
        )
        .into());
    }
    Ok(())
}

fn validate_report_bytes(
    bytes: &[u8],
    expected: &SourceIdentity,
) -> std::result::Result<ValidationSummary, String> {
    if bytes.is_empty() {
        return Err("report is empty".to_owned());
    }
    if bytes.len() >= MAX_REPORT_BYTES {
        return Err(format!(
            "report must be smaller than {MAX_REPORT_BYTES} bytes"
        ));
    }
    let report: LifecycleReportV4 = serde_json::from_slice(bytes)
        .map_err(|error| format!("strict schema-v4 JSON parse failed: {error}"))?;
    validate_report(&report, expected)?;
    Ok(ValidationSummary {
        source_sha: report.provenance.source_sha,
        source_tree_sha: report.provenance.source_tree_sha,
        schema_version: 4,
        evidence_class: "verified_cleanup_resume_live_scheduler",
    })
}

fn validate_report(
    report: &LifecycleReportV4,
    expected: &SourceIdentity,
) -> std::result::Result<(), String> {
    if report.schema_version != 4 {
        return Err(format!(
            "unsupported schema_version {}; current schema v4 is required",
            report.schema_version
        ));
    }
    if report.report_kind != "dispatch_lifecycle" || report.result != "PASS" {
        return Err(
            "report_kind/result must identify a passing dispatch lifecycle report".to_owned(),
        );
    }
    if !is_git_object_id(&report.provenance.source_sha)
        || !is_git_object_id(&report.provenance.source_tree_sha)
    {
        return Err(
            "provenance source_sha and source_tree_sha must be lowercase full Git object IDs"
                .to_owned(),
        );
    }
    if report.provenance.source_sha != expected.sha
        || report.provenance.source_tree_sha != expected.tree
    {
        return Err(format!(
            "report source identity mismatch: expected {} tree {}, found {} tree {}",
            expected.sha,
            expected.tree,
            report.provenance.source_sha,
            report.provenance.source_tree_sha
        ));
    }
    if report.provenance.execution != "offline_test_support"
        || report.provenance.transport_kind != "deterministic_mock"
        || report.provenance.native_sendinput_calls != 0
    {
        return Err("schema-v4 evidence must be offline test-support deterministic-mock execution with zero native SendInput calls".to_owned());
    }
    let hold_ticks = validate_timing(&report.timing)?;
    if report.live_scheduler.generation_accounting_owner != "live_scheduler" {
        return Err("top-level generation accounting owner must be live_scheduler".to_owned());
    }
    validate_no_pause(&report.live_scheduler.no_pause_control, hold_ticks)?;
    validate_pause_cleanup_resume(&report.live_scheduler.pause_cleanup_resume)?;
    Ok(())
}

fn validate_timing(timing: &Timing) -> std::result::Result<u64, String> {
    if timing.fps == 0 || timing.hold_frames != 1 || timing.qpc_frequency_hz == 0 {
        return Err(
            "timing must have positive FPS/QPC frequency and exactly one hold frame".to_owned(),
        );
    }
    let frame_us = 1_000_000 / timing.fps + u64::from(1_000_000 % timing.fps != 0);
    if timing.frame_us != frame_us {
        return Err(format!(
            "frame_us must equal ceil(1,000,000/fps)={frame_us}"
        ));
    }
    let min_hold_us = frame_us
        .checked_mul(timing.hold_frames)
        .and_then(|value| value.checked_add(timing.timing_margin_us))
        .ok_or_else(|| "one-frame H calculation overflowed u64".to_owned())?;
    if timing.min_hold_us != min_hold_us {
        return Err(format!(
            "min_hold_us must equal one frame plus margin ({min_hold_us})"
        ));
    }
    let ticks_numerator = u128::from(timing.qpc_frequency_hz)
        .checked_mul(u128::from(timing.min_hold_us))
        .ok_or_else(|| "QPC hold-floor multiplication overflowed u128".to_owned())?;
    let ticks = ticks_numerator / 1_000_000 + u128::from(ticks_numerator % 1_000_000 != 0);
    u64::try_from(ticks).map_err(|_| "QPC hold-floor ceiling does not fit u64".to_owned())
}

#[derive(Clone, Copy)]
struct StageExpected {
    phase: &'static str,
    scheduled: u64,
    activated: u64,
    released: u64,
    cancelled: u64,
    active: u64,
}

const NO_PAUSE_STAGES: [StageExpected; 5] = [
    StageExpected {
        phase: "before_first_down",
        scheduled: 2,
        activated: 0,
        released: 0,
        cancelled: 0,
        active: 0,
    },
    StageExpected {
        phase: "after_first_down",
        scheduled: 1,
        activated: 1,
        released: 0,
        cancelled: 0,
        active: 1,
    },
    StageExpected {
        phase: "after_first_up",
        scheduled: 1,
        activated: 1,
        released: 1,
        cancelled: 0,
        active: 0,
    },
    StageExpected {
        phase: "after_second_down",
        scheduled: 0,
        activated: 2,
        released: 1,
        cancelled: 0,
        active: 1,
    },
    StageExpected {
        phase: "after_final_up",
        scheduled: 0,
        activated: 2,
        released: 2,
        cancelled: 0,
        active: 0,
    },
];

const PAUSE_STAGES: [StageExpected; 5] = [
    StageExpected {
        phase: "before_first_down",
        scheduled: 2,
        activated: 0,
        released: 0,
        cancelled: 0,
        active: 0,
    },
    StageExpected {
        phase: "after_initial_down",
        scheduled: 1,
        activated: 1,
        released: 0,
        cancelled: 0,
        active: 1,
    },
    StageExpected {
        phase: "after_pause_cleanup",
        scheduled: 1,
        activated: 1,
        released: 0,
        cancelled: 1,
        active: 0,
    },
    StageExpected {
        phase: "after_resumed_down",
        scheduled: 0,
        activated: 2,
        released: 0,
        cancelled: 1,
        active: 1,
    },
    StageExpected {
        phase: "after_final_cleanup",
        scheduled: 0,
        activated: 2,
        released: 0,
        cancelled: 2,
        active: 0,
    },
];

fn validate_accounting(
    stages: &[AccountingStage],
    expected: &[StageExpected],
) -> std::result::Result<(), String> {
    if stages.len() != expected.len() {
        return Err(format!(
            "accounting must contain exactly {} ordered phases",
            expected.len()
        ));
    }
    for (index, (stage, wanted)) in stages.iter().zip(expected).enumerate() {
        if stage.generation_accounting_owner != "live_scheduler" {
            return Err(format!(
                "accounting stage {index} has a non-live generation owner"
            ));
        }
        if stage.phase != wanted.phase {
            return Err(format!(
                "accounting stage {index} must be {}, found {}",
                wanted.phase, stage.phase
            ));
        }
        let total_expected = wanted.scheduled + wanted.activated;
        let active_expected = wanted.active + wanted.released + wanted.cancelled;
        if stage.total != 2
            || stage.total != total_expected
            || stage.scheduled != wanted.scheduled
            || stage.activated != wanted.activated
            || stage.released != wanted.released
            || stage.cancelled != wanted.cancelled
            || stage.active != wanted.active
        {
            return Err(format!(
                "accounting stage {} counters differ from the independent fixture",
                stage.phase
            ));
        }
        let accounted_total = stage
            .scheduled
            .checked_add(stage.activated)
            .ok_or_else(|| format!("accounting stage {} total overflow", stage.phase))?;
        if stage.total != accounted_total {
            return Err(format!(
                "accounting stage {} violates total = scheduled + activated",
                stage.phase
            ));
        }
        let accounted_active = stage
            .active
            .checked_add(stage.released)
            .and_then(|value| value.checked_add(stage.cancelled))
            .ok_or_else(|| format!("accounting stage {} active equation overflow", stage.phase))?;
        if stage.activated != accounted_active || stage.activated != active_expected {
            return Err(format!(
                "accounting stage {} violates activated = active + released + cancelled",
                stage.phase
            ));
        }
    }
    Ok(())
}

struct CommonBranch<'a> {
    pause_requested: bool,
    sender_attempts: u64,
    musical_sender_attempts: u64,
    cleanup_sender_attempts: u64,
    total_mock_send_attempts: u64,
    final_release_obligation_mask: u64,
    passed: bool,
    owner: &'a str,
}

struct BranchExpectation {
    expected_pause: bool,
    expected_sender_attempts: u64,
    expected_cleanup_attempts: u64,
}

fn validate_common_branch(
    branch: &CommonBranch<'_>,
    expected: BranchExpectation,
) -> std::result::Result<(), String> {
    if branch.pause_requested != expected.expected_pause
        || !branch.passed
        || branch.owner != "live_scheduler"
    {
        return Err("scheduler branch pause/pass/accounting-owner status is invalid".to_owned());
    }
    if branch.sender_attempts != expected.expected_sender_attempts
        || branch.musical_sender_attempts != expected.expected_sender_attempts
        || branch.cleanup_sender_attempts != expected.expected_cleanup_attempts
        || branch.total_mock_send_attempts
            != expected.expected_sender_attempts + expected.expected_cleanup_attempts
        || branch.final_release_obligation_mask != 0
    {
        return Err(
            "scheduler branch sender counts or final release obligation are invalid".to_owned(),
        );
    }
    Ok(())
}

fn validate_packet_sequence(
    packets: &[Packet],
    masks: &[(u64, u64)],
) -> std::result::Result<(), String> {
    if packets.len() != masks.len() {
        return Err(format!(
            "expected {} captured mock packets, found {}",
            masks.len(),
            packets.len()
        ));
    }
    for (index, (packet, (up, down))) in packets.iter().zip(masks).enumerate() {
        let mask = up | down;
        if packet.up_mask != *up
            || packet.down_mask != *down
            || packet.requested_mask != mask
            || packet.confirmed_mask != mask
            || packet.first_inserted != 1
            || packet.attempts != 1
            || packet.started_qpc_ticks == 0
            || packet.completed_qpc_ticks < packet.started_qpc_ticks
            || packet.worker_outcome != "dispatched"
        {
            return Err(format!(
                "packet capture {index} does not match the exact dispatched mask/count/outcome contract"
            ));
        }
    }
    Ok(())
}

fn assert_packet_floor(
    previous: &Packet,
    next: &Packet,
    floor_ticks: u64,
    label: &str,
) -> std::result::Result<(), String> {
    let earliest = previous
        .completed_qpc_ticks
        .checked_add(floor_ticks)
        .ok_or_else(|| format!("{label} QPC floor addition overflowed u64"))?;
    if next.started_qpc_ticks < earliest {
        return Err(format!(
            "{label} packet started before prior completion + H ({floor_ticks} QPC ticks)"
        ));
    }
    Ok(())
}

fn validate_no_pause(branch: &NoPauseControl, hold_ticks: u64) -> std::result::Result<(), String> {
    validate_common_branch(
        &CommonBranch {
            pause_requested: branch.pause_requested,
            sender_attempts: branch.sender_attempts,
            musical_sender_attempts: branch.musical_sender_attempts,
            cleanup_sender_attempts: branch.cleanup_sender_attempts,
            total_mock_send_attempts: branch.total_mock_send_attempts,
            final_release_obligation_mask: branch.final_release_obligation_mask,
            passed: branch.passed,
            owner: &branch.generation_accounting_owner,
        },
        BranchExpectation {
            expected_pause: false,
            expected_sender_attempts: 4,
            expected_cleanup_attempts: 0,
        },
    )?;
    validate_accounting(&branch.accounting_stages, &NO_PAUSE_STAGES)?;
    validate_packet_sequence(&branch.packets, &[(0, 1), (1, 0), (0, 1), (1, 0)])?;
    assert_packet_floor(
        &branch.packets[0],
        &branch.packets[1],
        hold_ticks,
        "no-pause Down→Up H",
    )?;
    if branch.packets[1].completed_qpc_ticks > branch.packets[2].started_qpc_ticks {
        return Err("same-key Down began before the prior Up transport and QPC commit".to_owned());
    }
    assert_packet_floor(
        &branch.packets[2],
        &branch.packets[3],
        hold_ticks,
        "second no-pause Down→Up H",
    )
}

fn validate_cleanup_capture(
    capture: &CleanupCapture,
    label: &str,
) -> std::result::Result<(), String> {
    if capture.attempts != 1
        || capture.up_attempts != 1
        || capture.down_attempts != 0
        || capture.up_events != 1
        || capture.down_events != 0
        || capture.packets.len() != 1
    {
        return Err(format!(
            "{label} cleanup must contain one Up-only attempt/event"
        ));
    }
    let packet = &capture.packets[0];
    if !packet.key_up || packet.scan_codes.as_slice() != [21] {
        return Err(format!(
            "{label} cleanup must release fixture scan code 21 exactly once"
        ));
    }
    Ok(())
}

fn validate_pause_cleanup_resume(branch: &PauseCleanupResume) -> std::result::Result<(), String> {
    validate_common_branch(
        &CommonBranch {
            pause_requested: branch.pause_requested,
            sender_attempts: branch.sender_attempts,
            musical_sender_attempts: branch.musical_sender_attempts,
            cleanup_sender_attempts: branch.cleanup_sender_attempts,
            total_mock_send_attempts: branch.total_mock_send_attempts,
            final_release_obligation_mask: branch.final_release_obligation_mask,
            passed: branch.passed,
            owner: &branch.generation_accounting_owner,
        },
        BranchExpectation {
            expected_pause: true,
            expected_sender_attempts: 2,
            expected_cleanup_attempts: 2,
        },
    )?;
    validate_accounting(&branch.accounting_stages, &PAUSE_STAGES)?;
    validate_packet_sequence(&branch.packets, &[(0, 1), (0, 1)])?;
    if !branch.verified_cleanup_before_resume
        || branch.send_attempts_while_paused != 0
        || !branch.resume_control_committed
    {
        return Err("Pause/Resume must prove verified cleanup, zero sends while paused, and committed Resume".to_owned());
    }
    validate_cleanup_capture(&branch.cleanup_captures.pause, "pause")?;
    validate_cleanup_capture(&branch.cleanup_captures.final_capture, "final")?;
    if branch.cleanup_captures.total_attempts != 2
        || branch.cleanup_sender_attempts != branch.cleanup_captures.total_attempts
    {
        return Err("cleanup sender and capture attempt totals differ".to_owned());
    }
    if branch.resume_commit_qpc_ticks == 0
        || branch.resumed_epoch_qpc_ticks == 0
        || branch.resumed_authored_target_qpc_ticks > branch.resume_commit_qpc_ticks
        || branch.candidate_packet_not_before_qpc_ticks != branch.resumed_authored_target_qpc_ticks
        || branch.resumed_sender_start_qpc_ticks != branch.packets[1].started_qpc_ticks
        || branch.resumed_sender_start_qpc_ticks < branch.resume_commit_qpc_ticks
    {
        return Err("Resume commit/epoch, authored due target, packet floor, and captured sender-start aliases are inconsistent".to_owned());
    }
    Ok(())
}

fn validate_output_target(root: &Path, path: &Path) -> Result<OutputTarget> {
    validate_json_absolute_path(path, "--output")?;
    let parent = path.parent().ok_or("--output has no parent directory")?;
    let file_name = path.file_name().ok_or("--output has no filename")?;
    validate_existing_directory_chain(parent, "--output parent")?;
    let canonical_parent = fs::canonicalize(parent)?;
    let canonical_root = fs::canonicalize(root)?;
    if path_is_within(&canonical_parent, &canonical_root) {
        return Err("--output must be outside the repository checkout".into());
    }
    let resolved = canonical_parent.join(file_name);
    match fs::symlink_metadata(&resolved) {
        Ok(_) => return Err("--output destination already exists".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("cannot inspect --output destination: {error}").into()),
    }
    Ok(OutputTarget {
        path: resolved,
        parent: canonical_parent,
    })
}

fn validate_input_path(path: &Path) -> Result<OutputTarget> {
    validate_json_absolute_path(path, "--report")?;
    let parent = path.parent().ok_or("--report has no parent directory")?;
    let file_name = path.file_name().ok_or("--report has no filename")?;
    validate_existing_directory_chain(parent, "--report parent")?;
    let canonical_parent = fs::canonicalize(parent)?;
    let candidate = canonical_parent.join(file_name);
    let metadata = fs::symlink_metadata(&candidate)
        .map_err(|error| format!("cannot inspect --report: {error}"))?;
    if is_reparse_point(&metadata) || !metadata.is_file() {
        return Err("--report must be a regular file without symlink/reparse indirection".into());
    }
    let canonical_report = fs::canonicalize(&candidate)?;
    if !same_path(&canonical_report, &candidate) {
        return Err("--report resolves through a path alias".into());
    }
    Ok(OutputTarget {
        path: candidate,
        parent: canonical_parent,
    })
}

fn validate_json_absolute_path(path: &Path, option: &str) -> Result<()> {
    if !path.is_absolute() {
        return Err(format!("{option} requires an absolute path").into());
    }
    if path
        .components()
        .any(|part| matches!(part, Component::CurDir | Component::ParentDir))
    {
        return Err(format!("{option} does not allow dot or parent traversal components").into());
    }
    let extension = path
        .extension()
        .and_then(OsStr::to_str)
        .ok_or_else(|| format!("{option} requires a .json filename"))?;
    if !extension.eq_ignore_ascii_case("json") {
        return Err(format!("{option} requires a .json filename").into());
    }
    if !matches!(path.file_name(), Some(name) if !name.is_empty()) {
        return Err(format!("{option} requires a normal filename").into());
    }
    Ok(())
}

fn validate_existing_directory_chain(path: &Path, label: &str) -> Result<()> {
    if !path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, Component::CurDir | Component::ParentDir))
    {
        return Err(format!("{label} must be absolute and contain no traversal components").into());
    }
    let mut current = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) => current.push(component.as_os_str()),
            Component::RootDir => current.push(component.as_os_str()),
            Component::Normal(_) => {
                current.push(component.as_os_str());
                let metadata = fs::symlink_metadata(&current).map_err(|error| {
                    format!(
                        "{label} component {} is unavailable: {error}",
                        current.display()
                    )
                })?;
                if is_reparse_point(&metadata) || !metadata.is_dir() {
                    return Err(format!(
                        "{label} component {} is not a real directory",
                        current.display()
                    )
                    .into());
                }
            }
            Component::CurDir | Component::ParentDir => {
                unreachable!("path traversal checked above")
            }
        }
    }
    let metadata = fs::symlink_metadata(path)?;
    if is_reparse_point(&metadata) || !metadata.is_dir() {
        return Err(format!("{label} is not a real directory").into());
    }
    Ok(())
}

fn is_reparse_point(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & REPARSE_POINT_ATTRIBUTE != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn path_is_within(path: &Path, root: &Path) -> bool {
    #[cfg(windows)]
    {
        let path = path.to_string_lossy().replace('/', "\\").to_lowercase();
        let root = root
            .to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase();
        path == root || path.starts_with(&(root + "\\"))
    }
    #[cfg(not(windows))]
    {
        path == root || path.starts_with(root)
    }
}

fn same_path(left: &Path, right: &Path) -> bool {
    #[cfg(windows)]
    {
        left.to_string_lossy()
            .replace('/', "\\")
            .eq_ignore_ascii_case(&right.to_string_lossy().replace('/', "\\"))
    }
    #[cfg(not(windows))]
    {
        left == right
    }
}

fn read_bounded_file(path: &Path) -> Result<Vec<u8>> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let mut file = options.open(path)?;
    let before = file.metadata()?;
    if !before.is_file() || is_reparse_point(&before) || before.len() >= MAX_REPORT_BYTES as u64 {
        return Err(
            format!("report must be a regular file smaller than {MAX_REPORT_BYTES} bytes").into(),
        );
    }
    let mut bytes = Vec::with_capacity(before.len() as usize);
    (&mut file)
        .take((MAX_REPORT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.is_empty() || bytes.len() >= MAX_REPORT_BYTES {
        return Err(
            format!("report must be nonempty and smaller than {MAX_REPORT_BYTES} bytes").into(),
        );
    }
    let after = file.metadata()?;
    if before.len() != after.len()
        || before.modified().ok() != after.modified().ok()
        || after.len() != bytes.len() as u64
    {
        return Err("report changed while it was being read".into());
    }
    Ok(bytes)
}

fn write_report_atomically(
    root: &Path,
    target: &OutputTarget,
    bytes: &[u8],
    identity: &SourceIdentity,
) -> Result<WrittenReport> {
    let mut random = [0u8; 16];
    getrandom::fill(&mut random)?;
    let temp_name = format!(".dispatch-lifecycle-{}.tmp", repo::hex_digest(random));
    let temp = target.parent.join(temp_name);
    let mut file = OpenOptions::new()
        .write(true)
        .read(true)
        .create_new(true)
        .open(&temp)
        .map_err(|error| {
            format!("cannot create lifecycle staging file without clobbering: {error}")
        })?;
    let stage_result = (|| -> Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    drop(file);
    if let Err(error) = stage_result {
        let _ = remove_if_same_file(&temp, bytes);
        return Err(error);
    }

    let commit_result = (|| -> Result<WrittenReport> {
        let staged = read_bounded_file(&temp)?;
        let staged_summary = validate_report_bytes(&staged, identity)
            .map_err(|error| format!("staged lifecycle report failed revalidation: {error}"))?;
        ensure_same_identity(
            identity,
            &current_source_identity(root)?,
            "before output commit",
        )?;
        let target_after_check = validate_output_target(root, &target.path)?;
        if !same_path(&target_after_check.path, &target.path)
            || !same_path(&target_after_check.parent, &target.parent)
        {
            return Err("--output parent identity changed before output commit".into());
        }
        fs::hard_link(&temp, &target.path).map_err(|error| {
            format!("cannot atomically create new lifecycle output without clobbering: {error}")
        })?;
        let final_metadata = fs::symlink_metadata(&target.path)?;
        if is_reparse_point(&final_metadata) || !final_metadata.is_file() {
            return Err("new lifecycle output is no longer the regular staged report".into());
        }
        let final_bytes = read_bounded_file(&target.path)?;
        let final_summary = validate_report_bytes(&final_bytes, identity)
            .map_err(|error| format!("written lifecycle output failed revalidation: {error}"))?;
        if final_summary != staged_summary || final_bytes != staged {
            return Err(
                "written lifecycle output bytes differ from the validated producer bytes".into(),
            );
        }
        ensure_same_identity(
            identity,
            &current_source_identity(root)?,
            "after output write and validation",
        )?;
        let digest = digest_bytes(&final_bytes);
        Ok(WrittenReport {
            path: target.path.clone(),
            sha256: digest,
            bytes: final_bytes,
        })
    })();

    match commit_result {
        Ok(report) => {
            if let Err(error) = fs::remove_file(&temp) {
                let _ = remove_if_same_file(&report.path, &report.bytes);
                let _ = remove_if_same_file(&temp, bytes);
                return Err(format!(
                    "lifecycle report was written but staging cleanup failed: {error}"
                )
                .into());
            }
            Ok(report)
        }
        Err(error) => {
            let _ = remove_if_same_file(&target.path, bytes);
            let _ = remove_if_same_file(&temp, bytes);
            Err(error)
        }
    }
}

#[derive(Clone, Debug)]
struct WrittenReport {
    path: PathBuf,
    sha256: String,
    bytes: Vec<u8>,
}

fn remove_if_same_file(path: &Path, expected: &[u8]) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata)
            if !is_reparse_point(&metadata)
                && metadata.is_file()
                && metadata.len() as usize == expected.len()
                && read_bounded_file(path)? == expected =>
        {
            fs::remove_file(path).map_err(Into::into)
        }
        Ok(_) => Err(format!(
            "refusing to remove replaced or aliased file {}",
            path.display()
        )
        .into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn digest_bytes(bytes: &[u8]) -> String {
    repo::hex_digest(Sha256::digest(bytes))
}

fn print_summary(summary: &ValidationSummary, path: &Path, digest: &str, branch: Option<&str>) {
    if let Some(branch) = branch {
        println!("source_branch={branch}");
    }
    println!("source_sha={}", summary.source_sha);
    println!("source_tree_sha={}", summary.source_tree_sha);
    println!(
        "schema_version={} evidence_class={}",
        summary.schema_version, summary.evidence_class
    );
    println!("report_path={}", path.display());
    println!("report_sha256={digest}");
    println!("native_sendinput_calls=0");
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../tests/fixtures/dispatch-lifecycle-v4.json");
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
    fn rejects_retired_fields_unknown_fields_and_duplicate_fields() {
        let retired = FIXTURE.replacen(
            "\"timing\": {",
            "\"timing\": {\"resume_cleanup_delay_us\":17167,",
            1,
        );
        assert!(validate_report_bytes(retired.as_bytes(), &fixture_identity()).is_err());
        let unknown = FIXTURE.replacen(
            "{\n  \"schema_version\"",
            "{\n  \"unexpected\": true,\n  \"schema_version\"",
            1,
        );
        assert!(validate_report_bytes(unknown.as_bytes(), &fixture_identity()).is_err());
        let duplicate = FIXTURE.replacen(
            "\"schema_version\": 4",
            "\"schema_version\": 4, \"schema_version\": 4",
            1,
        );
        assert!(validate_report_bytes(duplicate.as_bytes(), &fixture_identity()).is_err());
        let nested_duplicate = FIXTURE.replacen("\"fps\": 60", "\"fps\": 60, \"fps\": 60", 1);
        assert!(validate_report_bytes(nested_duplicate.as_bytes(), &fixture_identity()).is_err());
    }

    #[test]
    fn rejects_trailing_junk_and_missing_required_fields() {
        let mut with_junk = FIXTURE.as_bytes().to_vec();
        with_junk.extend_from_slice(b" not-json");
        assert!(validate_report_bytes(&with_junk, &fixture_identity()).is_err());
        assert!(validate_report_bytes(br#"{"schema_version":4}"#, &fixture_identity()).is_err());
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
        report.live_scheduler.pause_cleanup_resume.accounting_stages[1]
            .generation_accounting_owner = "legacy_fixture".into();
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
        assert!(
            validate_json_absolute_path(Path::new("relative/report.json"), "--output").is_err()
        );
        assert!(
            validate_json_absolute_path(Path::new("C:/temp/../report.json"), "--output").is_err()
        );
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
    fn parser_exposes_only_two_approved_operations_and_exact_flags() {
        let root = repo::root();
        assert!(run(&root, &[]).is_err());
        assert!(run(&root, &["plan".into(), "--manifest".into(), "x".into()]).is_err());
        assert!(run(&root, &["analyze".into()]).is_err());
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
}
