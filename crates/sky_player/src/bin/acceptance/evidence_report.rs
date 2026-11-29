use super::RunArgs;
use serde_json::{Map, Value, json};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Verdict {
    Pass,
    NonQualifying,
    Fail,
    Inconclusive,
}

impl Verdict {
    const fn label(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::NonQualifying => "NON_QUALIFYING",
            Self::Fail => "FAIL",
            Self::Inconclusive => "INCONCLUSIVE",
        }
    }

    pub(super) const fn exit_code(self) -> i32 {
        match self {
            Self::Pass => 0,
            Self::NonQualifying => 3,
            Self::Fail => 1,
            Self::Inconclusive => 2,
        }
    }
}

pub(super) fn attach_pilot_geometry(object: &mut Map<String, Value>, args: &RunArgs) {
    if args.scenario == super::Scenario::ChordWidthPilotV1 {
        object.insert("pilot_chord_width".into(), json!(args.pilot_chord_width));
        object.insert(
            "pilot_cadence_us".into(),
            json!(super::scenarios::PILOT_CADENCE_US),
        );
        object.insert(
            "pilot_onset_count".into(),
            json!(super::scenarios::PILOT_CHORD_ONSET_COUNT),
        );
    }
}

pub(super) fn lifecycle_identity(
    args: &RunArgs,
    frequency_hz: Option<u64>,
    armed_ticks: Option<u64>,
    joined_ticks: Option<u64>,
) -> Map<String, Value> {
    Map::from_iter([
        ("schema_version".into(), json!(2)),
        (
            "native_session_identity".into(),
            json!({ "run_id": args.run_id, "scenario": args.scenario.label() }),
        ),
        ("qpc_frequency_hz".into(), json!(frequency_hz)),
        ("playback_armed_qpc_ticks".into(), json!(armed_ticks)),
        ("worker_joined_qpc_ticks".into(), json!(joined_ticks)),
    ])
}

pub(super) fn write_report(args: &RunArgs, verdict: Verdict, reason: &str, details: Value) -> i32 {
    let report = json!({
        "status": verdict.label(),
        "scenario": args.scenario.label(),
        "admission_variant": args.admission_variant.label(),
        "run_id": args.run_id,
        "timing_margin_us": args.timing_margin_us,
        "sample_seconds": args.sample_seconds,
        "game_fps": args.game_fps,
        "min_hold_us": super::scenarios::scenario_min_hold_us_for_fps(args.scenario, args.timing_margin_us, args.game_fps),
        "reason": reason,
        "details": details
    });
    let serialized = serde_json::to_string(&report).unwrap_or_else(|_| {
        format!(
            r#"{{"status":"{}","reason":"report serialization failed"}}"#,
            verdict.label()
        )
    });
    println!("{serialized}");
    if let Err(error) = append_json_line(&args.evidence, &serialized) {
        eprintln!("failed to write evidence: {error}");
        return Verdict::Inconclusive.exit_code();
    }
    verdict.exit_code()
}

fn append_json_line(path: &Path, line: &str) -> io::Result<()> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{line}")
}
