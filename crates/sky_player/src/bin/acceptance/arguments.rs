use std::path::PathBuf;

use super::{
    ACCEPTANCE_TIMING_MARGIN_MAX_US, ACCEPTANCE_TIMING_MARGIN_MIN_US,
    ACCEPTANCE_TIMING_MARGIN_STEP_US, ACCEPTANCE_TIMING_MARGIN_US, MAX_PATH_BYTES,
    MAX_RUN_ID_BYTES, usage,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AdmissionVariantChoice {
    ControlA,
}

impl AdmissionVariantChoice {
    pub(super) fn parse(value: &str) -> Result<Self, String> {
        match value {
            "control-a" => Ok(Self::ControlA),
            "candidate-b-up-diagnostic" => Err(
                "candidate-b-up-diagnostic has been retired following LAB4 evaluation: Candidate B-Up was rejected/unqualified for shipping".to_string(),
            ),
            _ => Err("--admission-variant must be control-a (candidate-b-up-diagnostic is retired)".to_string()),
        }
    }

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::ControlA => "control-a",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Scenario {
    CanonicalSingle,
    CanonicalChord,
    CanonicalMaxChord,
    Hold,
    LongSingleSequence,
    DenseAlternating,
    ChordSweep,
    NearMinimumRetrigger,
    RapidRetrigger,
    ShortUpGapStress,
    MixedUpDown,
    AmbiguousPacket,
    PreflightUserHeld,
    ModifierHeldFinalBoundary,
    ModifierHeldAfterOwned,
    CleanupFullRelease,
    FocusLoss,
    FocusReturnNoResume,
    FocusLossBackgroundResume,
    TargetHwndChange,
    OwnerMismatch,
    OwnerQueryFailure,
    OwnerProcessTermination,
    PauseResume,
    PauseResumeActiveCleanup,
    SuspendResume,
    StopCleanup,
    SkipCleanup,
    SupervisorLeaseExpiry,
    LeaseAgeWatchdogDelayed,
    NoncanonicalProfile,
    TimingMarginSweep,
    LongIdle,
    HolInterleaved,
    ChordWidthPilotV1,
}

impl Scenario {
    pub(super) fn parse(value: &str) -> Result<Self, String> {
        match value {
            "canonical-single" => Ok(Self::CanonicalSingle),
            "canonical-chord" => Ok(Self::CanonicalChord),
            "canonical-max-chord" => Ok(Self::CanonicalMaxChord),
            "hold" => Ok(Self::Hold),
            "long-single-sequence" => Ok(Self::LongSingleSequence),
            "dense-alternating" => Ok(Self::DenseAlternating),
            "chord-sweep" => Ok(Self::ChordSweep),
            "near-minimum-retrigger" => Ok(Self::NearMinimumRetrigger),
            "rapid-retrigger" => Ok(Self::RapidRetrigger),
            "short-up-gap-stress" => Ok(Self::ShortUpGapStress),
            "mixed-up-down" => Ok(Self::MixedUpDown),
            "ambiguous-packet" => Ok(Self::AmbiguousPacket),
            "preflight-user-held" => Ok(Self::PreflightUserHeld),
            "modifier-held-final-boundary" => Ok(Self::ModifierHeldFinalBoundary),
            "modifier-held-after-owned" => Ok(Self::ModifierHeldAfterOwned),
            "cleanup-full-release" => Ok(Self::CleanupFullRelease),
            "focus-loss" => Ok(Self::FocusLoss),
            "focus-return-no-resume" => Ok(Self::FocusReturnNoResume),
            "focus-loss-background-resume" => Ok(Self::FocusLossBackgroundResume),
            "target-hwnd-change" => Ok(Self::TargetHwndChange),
            "owner-mismatch" => Ok(Self::OwnerMismatch),
            "owner-query-failure" => Ok(Self::OwnerQueryFailure),
            "owner-process-termination" => Ok(Self::OwnerProcessTermination),
            "pause-resume" => Ok(Self::PauseResume),
            "pause-resume-active-cleanup" => Ok(Self::PauseResumeActiveCleanup),
            "suspend-resume" => Ok(Self::SuspendResume),
            "stop-cleanup" => Ok(Self::StopCleanup),
            "skip-cleanup" => Ok(Self::SkipCleanup),
            "supervisor-lease-expiry" => Ok(Self::SupervisorLeaseExpiry),
            "lease-age-watchdog-delayed" => Ok(Self::LeaseAgeWatchdogDelayed),
            "noncanonical-profile" => Ok(Self::NoncanonicalProfile),
            "timing-margin-sweep" => Ok(Self::TimingMarginSweep),
            "long-idle" => Ok(Self::LongIdle),
            "hol-interleaved" => Ok(Self::HolInterleaved),
            "chord-width-pilot-v1" => Ok(Self::ChordWidthPilotV1),
            _ => Err(format!("unsupported scenario: {value}")),
        }
    }

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::CanonicalSingle => "canonical-single",
            Self::CanonicalChord => "canonical-chord",
            Self::CanonicalMaxChord => "canonical-max-chord",
            Self::Hold => "hold",
            Self::LongSingleSequence => "long-single-sequence",
            Self::DenseAlternating => "dense-alternating",
            Self::ChordSweep => "chord-sweep",
            Self::NearMinimumRetrigger => "near-minimum-retrigger",
            Self::RapidRetrigger => "rapid-retrigger",
            Self::ShortUpGapStress => "short-up-gap-stress",
            Self::MixedUpDown => "mixed-up-down",
            Self::AmbiguousPacket => "ambiguous-packet",
            Self::PreflightUserHeld => "preflight-user-held",
            Self::ModifierHeldFinalBoundary => "modifier-held-final-boundary",
            Self::ModifierHeldAfterOwned => "modifier-held-after-owned",
            Self::CleanupFullRelease => "cleanup-full-release",
            Self::FocusLoss => "focus-loss",
            Self::FocusReturnNoResume => "focus-return-no-resume",
            Self::FocusLossBackgroundResume => "focus-loss-background-resume",
            Self::TargetHwndChange => "target-hwnd-change",
            Self::OwnerMismatch => "owner-mismatch",
            Self::OwnerQueryFailure => "owner-query-failure",
            Self::OwnerProcessTermination => "owner-process-termination",
            Self::PauseResume => "pause-resume",
            Self::PauseResumeActiveCleanup => "pause-resume-active-cleanup",
            Self::SuspendResume => "suspend-resume",
            Self::StopCleanup => "stop-cleanup",
            Self::SkipCleanup => "skip-cleanup",
            Self::SupervisorLeaseExpiry => "supervisor-lease-expiry",
            Self::LeaseAgeWatchdogDelayed => "lease-age-watchdog-delayed",
            Self::NoncanonicalProfile => "noncanonical-profile",
            Self::TimingMarginSweep => "timing-margin-sweep",
            Self::LongIdle => "long-idle",
            Self::HolInterleaved => "hol-interleaved",
            Self::ChordWidthPilotV1 => "chord-width-pilot-v1",
        }
    }

    pub(super) const fn needs_focus_probe(self) -> bool {
        matches!(
            self,
            Self::FocusLoss | Self::FocusReturnNoResume | Self::FocusLossBackgroundResume
        )
    }

    pub(super) const fn uses_operator_focus(self) -> bool {
        matches!(self, Self::FocusReturnNoResume | Self::FocusLossBackgroundResume)
    }

    pub(super) const fn supports_timed_sample(self) -> bool {
        matches!(
            self,
            Self::CanonicalMaxChord
                | Self::DenseAlternating
                | Self::MixedUpDown
                | Self::NearMinimumRetrigger
                | Self::LongIdle
                | Self::HolInterleaved
                | Self::ChordWidthPilotV1
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RunArgs {
    pub(super) run_id: String,
    pub(super) sink_ready: PathBuf,
    pub(super) sink_events: PathBuf,
    pub(super) minimal_receiver_image: Option<PathBuf>,
    pub(super) target_hwnd: isize,
    pub(super) scenario: Scenario,
    pub(super) pilot_chord_width: Option<u8>,
    pub(super) admission_variant: AdmissionVariantChoice,
    pub(super) timing_observer_for_qualification: bool,
    pub(super) evidence: PathBuf,
    pub(super) timing_margin_us: u64,
    pub(super) sample_seconds: Option<u8>,
    pub(super) game_fps: u16,
    pub(super) focus_probe_ready: Option<PathBuf>,
    pub(super) focus_probe_events: Option<PathBuf>,
    pub(super) focus_probe_hwnd: Option<isize>,
    pub(super) focus_activation_request: Option<PathBuf>,
    pub(super) operator_foreground_only: bool,
    pub(super) hol_stall_us: u64,
    pub(super) hol_cycles: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ParsedCommand {
    Help,
    Run(Box<RunArgs>),
}

fn validate_run_id(value: &str) -> Result<String, String> {
    if value.is_empty()
        || value.len() > MAX_RUN_ID_BYTES
        || value
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
    {
        return Err("run ID must be 1..128 non-whitespace, non-control characters".to_string());
    }
    Ok(value.to_string())
}

fn bounded_path(value: &str, flag: &str) -> Result<PathBuf, String> {
    if value.is_empty() || value.len() > MAX_PATH_BYTES || value.chars().any(char::is_control) {
        return Err(format!("{flag} must be a bounded nonempty path"));
    }
    Ok(PathBuf::from(value))
}

fn parse_hwnd(value: &str) -> Result<isize, String> {
    let value = value.trim();
    let parsed = if let Some(hex) = value.strip_prefix("0x") {
        u64::from_str_radix(hex, 16)
    } else if let Some(hex) = value.strip_prefix("0X") {
        u64::from_str_radix(hex, 16)
    } else {
        value.parse::<u64>()
    }
    .map_err(|_| "target HWND must be a decimal or 0x-prefixed hexadecimal integer".to_string())?;
    if parsed == 0 {
        return Err("target HWND must be nonzero".to_string());
    }
    let max = isize::MAX as u64;
    if parsed > max {
        return Err("target HWND is outside the positive isize range".to_string());
    }
    Ok(parsed as isize)
}

fn parse_timing_margin_us(value: &str) -> Result<u64, String> {
    let parsed = value
        .parse::<u64>()
        .map_err(|_| "--timing-margin-us must be 0..3000 in 100 us steps".to_string())?;
    if (ACCEPTANCE_TIMING_MARGIN_MIN_US..=ACCEPTANCE_TIMING_MARGIN_MAX_US).contains(&parsed)
        && parsed % ACCEPTANCE_TIMING_MARGIN_STEP_US == 0
    {
        Ok(parsed)
    } else {
        Err("--timing-margin-us must be 0..3000 in 100 us steps".to_string())
    }
}

pub(super) fn parse_args<I>(arguments: I) -> Result<ParsedCommand, String>
where
    I: IntoIterator<Item = String>,
{
    let mut arguments = arguments.into_iter();
    let Some(command) = arguments.next() else {
        return Err(usage().to_string());
    };
    if command == "--help" || command == "-h" {
        return Ok(ParsedCommand::Help);
    }
    if command != "run" {
        return Err(format!("expected subcommand run, got {command:?}"));
    }
    let mut allow_real_input = false;
    let mut run_id = None;
    let mut sink_ready = None;
    let mut sink_events = None;
    let mut target_hwnd = None;
    let mut scenario = None;
    let mut pilot_chord_width = None;
    let mut minimal_receiver_image = None;
    let mut admission_variant = None;
    let mut timing_observer_for_qualification = false;
    let mut evidence = None;
    let mut timing_margin_us = None;
    let mut sample_seconds = None;
    let mut game_fps = None;
    let mut focus_probe_ready = None;
    let mut focus_probe_events = None;
    let mut focus_probe_hwnd = None;
    let mut focus_activation_request = None;
    let mut operator_foreground_only = false;
    let mut hol_stall_us = 0u64;
    let mut hol_cycles = None;
    let mut guard_mode = None;
    let mut arguments = arguments.peekable();
    while let Some(flag) = arguments.next() {
        macro_rules! next_value {
            ($name:literal) => {
                arguments
                    .next()
                    .ok_or_else(|| format!("{} requires a value", $name))?
            };
        }
        macro_rules! unique {
            ($slot:ident, $name:literal) => {{
                if $slot.is_some() {
                    return Err(format!("duplicate {}", $name));
                }
            }};
        }
        if flag == "--allow-real-input" {
            if allow_real_input {
                return Err("duplicate --allow-real-input".to_string());
            }
            allow_real_input = true;
            continue;
        }
        if flag == "--timing-observer-for-qualification" {
            if timing_observer_for_qualification {
                return Err("duplicate --timing-observer-for-qualification".to_string());
            }
            timing_observer_for_qualification = true;
            continue;
        }
        if flag == "--operator-foreground-only" {
            if operator_foreground_only {
                return Err("duplicate --operator-foreground-only".to_string());
            }
            operator_foreground_only = true;
            continue;
        }
        match flag.as_str() {
            "--run-id" => {
                unique!(run_id, "--run-id");
                run_id = Some(validate_run_id(&next_value!("--run-id"))?);
            }
            "--sink-ready" => {
                unique!(sink_ready, "--sink-ready");
                let value = next_value!("--sink-ready");
                sink_ready = Some(bounded_path(&value, "--sink-ready")?);
            }
            "--sink-events" => {
                unique!(sink_events, "--sink-events");
                let value = next_value!("--sink-events");
                sink_events = Some(bounded_path(&value, "--sink-events")?);
            }
            "--target-hwnd" => {
                unique!(target_hwnd, "--target-hwnd");
                target_hwnd = Some(parse_hwnd(&next_value!("--target-hwnd"))?);
            }
            "--scenario" => {
                unique!(scenario, "--scenario");
                scenario = Some(Scenario::parse(&next_value!("--scenario"))?);
            }
            "--minimal-receiver-image" => {
                unique!(minimal_receiver_image, "--minimal-receiver-image");
                minimal_receiver_image = Some(bounded_path(
                    &next_value!("--minimal-receiver-image"),
                    "--minimal-receiver-image",
                )?);
            }
            "--pilot-chord-width" => {
                unique!(pilot_chord_width, "--pilot-chord-width");
                let value = next_value!("--pilot-chord-width");
                let parsed = value.parse::<u8>().map_err(|_| {
                    "--pilot-chord-width must be 1, 5, or 15 for chord-width-pilot-v1".to_string()
                })?;
                if !matches!(parsed, 1 | 5 | 15) {
                    return Err(
                        "--pilot-chord-width must be 1, 5, or 15 for chord-width-pilot-v1"
                            .to_string(),
                    );
                }
                pilot_chord_width = Some(parsed);
            }
            "--admission-variant" => {
                unique!(admission_variant, "--admission-variant");
                admission_variant = Some(AdmissionVariantChoice::parse(&next_value!(
                    "--admission-variant"
                ))?);
            }
            "--evidence" => {
                unique!(evidence, "--evidence");
                let value = next_value!("--evidence");
                evidence = Some(bounded_path(&value, "--evidence")?);
            }
            "--timing-margin-us" => {
                unique!(timing_margin_us, "--timing-margin-us");
                timing_margin_us =
                    Some(parse_timing_margin_us(&next_value!("--timing-margin-us"))?);
            }
            "--sample-seconds" => {
                unique!(sample_seconds, "--sample-seconds");
                let value = next_value!("--sample-seconds");
                let parsed = value.parse::<u8>().map_err(|_| {
                    "--sample-seconds must be 15 for timed benchmark workloads".to_string()
                })?;
                if parsed != 15 {
                    return Err(
                        "--sample-seconds must be 15 for timed benchmark workloads".to_string()
                    );
                }
                sample_seconds = Some(parsed);
            }
            "--game-fps" => {
                unique!(game_fps, "--game-fps");
                let value = next_value!("--game-fps");
                let parsed = value
                    .parse::<u16>()
                    .map_err(|_| "--game-fps must be 60 or 120".to_string())?;
                if !matches!(parsed, 60 | 120) {
                    return Err("--game-fps must be 60 or 120".to_string());
                }
                game_fps = Some(parsed);
            }
            "--focus-probe-ready" => {
                unique!(focus_probe_ready, "--focus-probe-ready");
                let value = next_value!("--focus-probe-ready");
                focus_probe_ready = Some(bounded_path(&value, "--focus-probe-ready")?);
            }
            "--focus-probe-events" => {
                unique!(focus_probe_events, "--focus-probe-events");
                let value = next_value!("--focus-probe-events");
                focus_probe_events = Some(bounded_path(&value, "--focus-probe-events")?);
            }
            "--focus-probe-hwnd" => {
                unique!(focus_probe_hwnd, "--focus-probe-hwnd");
                focus_probe_hwnd = Some(parse_hwnd(&next_value!("--focus-probe-hwnd"))?);
            }
            "--focus-activation-request" => {
                unique!(focus_activation_request, "--focus-activation-request");
                let value = next_value!("--focus-activation-request");
                focus_activation_request = Some(bounded_path(&value, "--focus-activation-request")?);
            }
            "--hol-stall-us" => {
                let value = next_value!("--hol-stall-us");
                hol_stall_us = value
                    .parse::<u64>()
                    .map_err(|_| "--hol-stall-us must be an integer".to_string())?;
            }
            "--hol-cycles" => {
                let value = next_value!("--hol-cycles");
                hol_cycles = Some(
                    value
                        .parse::<u32>()
                        .map_err(|_| "--hol-cycles must be an integer".to_string())?,
                );
            }
            "--guard-mode" => {
                unique!(guard_mode, "--guard-mode");
                guard_mode = Some(sky_dispatch_win32::wait::WaitGuardMode::parse(
                    &next_value!("--guard-mode"),
                )?);
            }
            "--help" | "-h" => return Ok(ParsedCommand::Help),
            _ => return Err(format!("unknown argument {flag:?}")),
        }
    }
    if !allow_real_input {
        return Err("--allow-real-input is required".to_string());
    }
    // Keep the historical CLI/environment input accepted for qualification
    // harness compatibility. Runtime wait guard policy is fixed to Frozen.
    let _compatibility_only_guard_mode = match guard_mode {
        Some(mode) => mode,
        None => match std::env::var("SHIPPING_WAIT") {
            Ok(val) => sky_dispatch_win32::wait::WaitGuardMode::parse(&val).unwrap_or_default(),
            Err(_) => sky_dispatch_win32::wait::WaitGuardMode::default(),
        },
    };
    let scenario = scenario.ok_or_else(|| "--scenario is required".to_string())?;
    let run = RunArgs {
        run_id: run_id.ok_or_else(|| "--run-id is required".to_string())?,
        sink_ready: sink_ready.ok_or_else(|| "--sink-ready is required".to_string())?,
        sink_events: sink_events.ok_or_else(|| "--sink-events is required".to_string())?,
        minimal_receiver_image,
        target_hwnd: target_hwnd.ok_or_else(|| "--target-hwnd is required".to_string())?,
        scenario,
        pilot_chord_width,
        admission_variant: admission_variant.unwrap_or(AdmissionVariantChoice::ControlA),
        timing_observer_for_qualification,
        evidence: evidence.ok_or_else(|| "--evidence is required".to_string())?,
        timing_margin_us: timing_margin_us.unwrap_or(ACCEPTANCE_TIMING_MARGIN_US),
        sample_seconds,
        game_fps: game_fps.unwrap_or(60),
        focus_probe_ready,
        focus_probe_events,
        focus_probe_hwnd,
        focus_activation_request,
        operator_foreground_only,
        hol_stall_us,
        hol_cycles,
    };
    if run.minimal_receiver_image.is_some() && run.scenario != Scenario::ChordWidthPilotV1 {
        return Err("minimal receiver is restricted to chord-width-pilot-v1".into());
    }
    let probe_count = [
        run.focus_probe_ready.is_some(),
        run.focus_probe_events.is_some(),
        run.focus_probe_hwnd.is_some(),
    ]
    .into_iter()
    .filter(|present| *present)
    .count();
    if run.scenario.needs_focus_probe() && probe_count != 3 {
        return Err(
            "focus-loss requires --focus-probe-ready, --focus-probe-events, and --focus-probe-hwnd"
                .to_string(),
        );
    }
    let activation_request_expected = run.scenario.needs_focus_probe() && !run.scenario.uses_operator_focus();
    if activation_request_expected != run.focus_activation_request.is_some() {
        return Err(
            "automated focus-loss requires --focus-activation-request; operator focus scenarios forbid it"
                .to_string(),
        );
    }
    if run.scenario.uses_operator_focus() && !run.operator_foreground_only {
        return Err(
            "--operator-foreground-only is required for the operator-driven focus scenarios"
                .to_string(),
        );
    }
    if run.operator_foreground_only && run.scenario == Scenario::FocusLoss {
        return Err(
            "operator-only foreground admission cannot be combined with automated focus-loss"
                .to_string(),
        );
    }
    if !run.scenario.needs_focus_probe() && probe_count != 0 {
        return Err("focus-probe arguments are valid only for focus-loss scenarios".to_string());
    }
    if run.sample_seconds.is_some() && !run.scenario.supports_timed_sample() {
        return Err(
            "--sample-seconds is valid only for canonical-max-chord, dense-alternating, near-minimum-retrigger, mixed-up-down, long-idle, hol-interleaved, and chord-width-pilot-v1"
                .to_string(),
        );
    }
    if run.scenario == Scenario::ChordWidthPilotV1 {
        if !matches!(run.pilot_chord_width, Some(1 | 5 | 15)) {
            return Err(
                "chord-width-pilot-v1 requires --pilot-chord-width with value 1, 5, or 15"
                    .to_string(),
            );
        }
        if run.game_fps != 60 {
            return Err("chord-width-pilot-v1 requires fixed --game-fps 60".to_string());
        }
        if run.timing_margin_us != 500 {
            return Err("chord-width-pilot-v1 requires fixed --timing-margin-us 500".to_string());
        }
        if run.sample_seconds != Some(15) {
            return Err("chord-width-pilot-v1 requires --sample-seconds 15".to_string());
        }
        if run.admission_variant != AdmissionVariantChoice::ControlA {
            return Err("chord-width-pilot-v1 requires --admission-variant control-a".to_string());
        }
        if !run.timing_observer_for_qualification {
            return Err(
                "chord-width-pilot-v1 requires --timing-observer-for-qualification".to_string(),
            );
        }
        if run.hol_stall_us != 0 || run.hol_cycles.is_some() {
            return Err(
                "chord-width-pilot-v1 does not allow --hol-stall-us or --hol-cycles".to_string(),
            );
        }
    } else if run.pilot_chord_width.is_some() {
        return Err(
            "--pilot-chord-width is valid only for scenario chord-width-pilot-v1".to_string(),
        );
    }
    Ok(ParsedCommand::Run(Box::new(run)))
}

#[cfg(test)]
mod tests {
    use super::{ParsedCommand, parse_args};

    fn args(guard_mode: &str) -> Vec<String> {
        [
            "run",
            "--allow-real-input",
            "--run-id",
            "wait-guard-compatibility",
            "--sink-ready",
            "sink-ready.json",
            "--sink-events",
            "sink-events.jsonl",
            "--target-hwnd",
            "123",
            "--scenario",
            "canonical-single",
            "--evidence",
            "evidence.json",
            "--guard-mode",
            guard_mode,
        ]
        .into_iter()
        .map(str::to_string)
        .collect()
    }

    #[test]
    fn frozen_guard_cli_input_remains_accepted_for_harness_compatibility() {
        assert!(matches!(
            parse_args(args("frozen")),
            Ok(ParsedCommand::Run(_))
        ));
    }

    #[test]
    fn retired_adaptive_guard_cli_input_is_rejected() {
        let error = parse_args(args("adaptive")).expect_err("adaptive mode is retired");
        assert!(error.contains("adaptive guard mode is retired"));
    }

    fn pilot_args(
        width: &str,
        fps: &str,
        margin: &str,
        sample_seconds: Option<&str>,
        include_observer: bool,
    ) -> Vec<String> {
        let mut out = vec![
            "run",
            "--allow-real-input",
            "--run-id",
            "pilot-parse-check",
            "--sink-ready",
            "sink-ready.json",
            "--sink-events",
            "sink-events.jsonl",
            "--target-hwnd",
            "123",
            "--scenario",
            "chord-width-pilot-v1",
            "--pilot-chord-width",
            width,
            "--game-fps",
            fps,
            "--timing-margin-us",
            margin,
            "--evidence",
            "evidence.json",
        ]
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
        if include_observer {
            out.push("--timing-observer-for-qualification".to_string());
        }
        if let Some(secs) = sample_seconds {
            out.push("--sample-seconds".to_string());
            out.push(secs.to_string());
        }
        out
    }

    fn operator_focus_args(scenario: &str) -> Vec<String> {
        [
            "run",
            "--allow-real-input",
            "--run-id",
            "wp4-manual-focus-check",
            "--sink-ready",
            "sink-ready.json",
            "--sink-events",
            "sink-events.jsonl",
            "--target-hwnd",
            "123",
            "--scenario",
            scenario,
            "--evidence",
            "evidence.json",
            "--focus-probe-ready",
            "focus-ready.json",
            "--focus-probe-events",
            "focus-events.jsonl",
            "--focus-probe-hwnd",
            "456",
        ]
        .into_iter()
        .map(str::to_string)
        .collect()
    }

    #[test]
    fn wp4_operator_focus_scenarios_require_only_exact_probe_identity_arguments() {
        for scenario in ["focus-return-no-resume", "focus-loss-background-resume"] {
            assert!(parse_args(operator_focus_args(scenario)).is_err());
            let mut manual_foreground = operator_focus_args(scenario);
            manual_foreground.push("--operator-foreground-only".to_string());
            let ParsedCommand::Run(run) =
                parse_args(manual_foreground).expect("valid manual focus args")
            else {
                panic!("expected run");
            };
            assert!(run.scenario.needs_focus_probe());
            assert!(run.scenario.uses_operator_focus());
            assert!(run.focus_activation_request.is_none());
            assert!(run.operator_foreground_only);

            let mut with_automation = operator_focus_args(scenario);
            with_automation.extend([
                "--focus-activation-request".to_string(),
                "activate.request".to_string(),
            ]);
            assert!(parse_args(with_automation).is_err());
        }

        let ParsedCommand::Run(normal) = parse_args(args("frozen"))
            .expect("ordinary scenario does not require a focus activation request")
        else {
            panic!("expected run");
        };
        assert!(!normal.operator_foreground_only);

        let mut v4_row = args("frozen");
        v4_row.push("--operator-foreground-only".to_string());
        let ParsedCommand::Run(v4_row) =
            parse_args(v4_row).expect("ordinary V4 rows can forbid focus activation")
        else {
            panic!("expected run");
        };
        assert!(v4_row.operator_foreground_only);

        let mut historical = operator_focus_args("focus-loss");
        historical.extend([
            "--focus-activation-request".to_string(),
            "activate.request".to_string(),
        ]);
        assert!(parse_args(historical).is_ok());
    }

    #[test]
    fn chord_width_pilot_v1_accepts_only_bounded_widths_and_fixed_settings() {
        for width in ["1", "5", "15"] {
            let ParsedCommand::Run(run) =
                parse_args(pilot_args(width, "60", "500", Some("15"), true))
                    .expect("valid pilot args")
            else {
                panic!("expected run");
            };
            assert_eq!(run.pilot_chord_width, Some(width.parse::<u8>().unwrap()));
            assert_eq!(run.game_fps, 60);
            assert_eq!(run.timing_margin_us, 500);
            assert_eq!(run.sample_seconds, Some(15));
            assert!(run.timing_observer_for_qualification);
        }
        for bad_width in ["0", "2", "3", "8", "16"] {
            assert!(parse_args(pilot_args(bad_width, "60", "500", Some("15"), true)).is_err());
        }
        assert!(parse_args(pilot_args("5", "120", "500", Some("15"), true)).is_err());
        assert!(parse_args(pilot_args("5", "60", "0", Some("15"), true)).is_err());
        assert!(parse_args(pilot_args("5", "60", "1000", Some("15"), true)).is_err());
        assert!(parse_args(pilot_args("5", "60", "500", None, true)).is_err());
        assert!(parse_args(pilot_args("5", "60", "500", Some("15"), false)).is_err());
        let mut with_hol = pilot_args("5", "60", "500", Some("15"), true);
        with_hol.extend(["--hol-stall-us".to_string(), "1000".to_string()]);
        assert!(parse_args(with_hol).is_err());
        let mut dup = pilot_args("5", "60", "500", Some("15"), true);
        dup.extend(["--pilot-chord-width".to_string(), "5".to_string()]);
        assert!(parse_args(dup).is_err());
        let mut wrong_scenario = args("frozen");
        wrong_scenario.extend(["--pilot-chord-width".to_string(), "5".to_string()]);
        assert!(parse_args(wrong_scenario).is_err());
    }
}
