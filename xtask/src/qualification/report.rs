use super::{MAX_REPORT_BYTES, SourceIdentity, is_git_object_id};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LifecycleReportV4 {
    pub(super) schema_version: u64,
    pub(super) report_kind: String,
    pub(super) result: String,
    pub(super) provenance: Provenance,
    pub(super) timing: Timing,
    pub(super) live_scheduler: LiveScheduler,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Provenance {
    pub(super) source_sha: String,
    pub(super) source_tree_sha: String,
    pub(super) execution: String,
    pub(super) transport_kind: String,
    pub(super) native_sendinput_calls: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Timing {
    pub(super) fps: u64,
    pub(super) frame_us: u64,
    pub(super) hold_frames: u64,
    pub(super) timing_margin_us: u64,
    pub(super) min_hold_us: u64,
    pub(super) qpc_frequency_hz: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LiveScheduler {
    pub(super) generation_accounting_owner: String,
    pub(super) no_pause_control: NoPauseControl,
    pub(super) pause_cleanup_resume: PauseCleanupResume,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NoPauseControl {
    pub(super) pause_requested: bool,
    pub(super) sender_attempts: u64,
    pub(super) musical_sender_attempts: u64,
    pub(super) cleanup_sender_attempts: u64,
    pub(super) total_mock_send_attempts: u64,
    pub(super) final_release_obligation_mask: u64,
    pub(super) passed: bool,
    pub(super) generation_accounting_owner: String,
    pub(super) accounting_stages: Vec<AccountingStage>,
    pub(super) packets: Vec<Packet>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PauseCleanupResume {
    pub(super) pause_requested: bool,
    pub(super) sender_attempts: u64,
    pub(super) musical_sender_attempts: u64,
    pub(super) cleanup_sender_attempts: u64,
    pub(super) total_mock_send_attempts: u64,
    pub(super) final_release_obligation_mask: u64,
    pub(super) passed: bool,
    pub(super) generation_accounting_owner: String,
    pub(super) accounting_stages: Vec<AccountingStage>,
    pub(super) packets: Vec<Packet>,
    pub(super) cleanup_captures: CleanupCaptures,
    pub(super) verified_cleanup_before_resume: bool,
    pub(super) send_attempts_while_paused: u64,
    pub(super) resume_control_committed: bool,
    pub(super) resume_commit_qpc_ticks: u64,
    pub(super) resumed_epoch_qpc_ticks: u64,
    pub(super) resumed_authored_target_qpc_ticks: u64,
    pub(super) candidate_packet_not_before_qpc_ticks: u64,
    pub(super) resumed_sender_start_qpc_ticks: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AccountingStage {
    pub(super) phase: String,
    pub(super) generation_accounting_owner: String,
    pub(super) total: u64,
    pub(super) scheduled: u64,
    pub(super) activated: u64,
    pub(super) released: u64,
    pub(super) cancelled: u64,
    pub(super) active: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Packet {
    pub(super) up_mask: u64,
    pub(super) down_mask: u64,
    pub(super) requested_mask: u64,
    pub(super) confirmed_mask: u64,
    pub(super) first_inserted: u64,
    pub(super) attempts: u64,
    pub(super) started_qpc_ticks: u64,
    pub(super) completed_qpc_ticks: u64,
    pub(super) worker_outcome: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CleanupCaptures {
    pub(super) pause: CleanupCapture,
    #[serde(rename = "final")]
    pub(super) final_capture: CleanupCapture,
    pub(super) total_attempts: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CleanupCapture {
    pub(super) attempts: u64,
    pub(super) up_attempts: u64,
    pub(super) down_attempts: u64,
    pub(super) up_events: u64,
    pub(super) down_events: u64,
    pub(super) packets: Vec<CleanupPacket>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CleanupPacket {
    pub(super) scan_codes: Vec<u64>,
    pub(super) key_up: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ValidationSummary {
    pub(super) source_sha: String,
    pub(super) source_tree_sha: String,
    pub(super) schema_version: u64,
    pub(super) evidence_class: &'static str,
}

pub(super) fn validate_report_bytes(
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
