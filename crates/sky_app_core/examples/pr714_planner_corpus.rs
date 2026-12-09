use serde::Serialize;
use sha2::{Digest, Sha256};
use sky_app_core::catalog::BuiltinCatalogManifest;
use sky_app_core::song::{
    PianoPlannerOptions, PlanStatus, ScheduleMetadata, SongPlan, build_song_plan,
};
use sky_app_core::timing::MaterializedTimingPolicy;
use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Clone, Copy)]
struct Profile {
    name: &'static str,
    fps: u16,
    hold_frames: f64,
    tempo_scale: f64,
    margin_us: u64,
}

#[derive(Serialize)]
struct Corpus {
    manifest_sha256: String,
    catalog_rows: usize,
    profiles: Vec<(&'static str, u16, f64, f64, u64, u64)>,
    rows: Vec<Row>,
}

#[derive(Serialize)]
struct Row {
    profile: &'static str,
    id: String,
    path: String,
    title: String,
    source_sha256: String,
    plan_status: &'static str,
    physical_admission: &'static str,
    onset_count: usize,
    generation_count: u64,
    impossible_same_key_repeats: usize,
    same_key_repeat_count: usize,
    zero_slack_repeat_count: usize,
    min_same_key_interval_us: Option<u64>,
    min_same_key_slack_us: Option<u64>,
    min_adjacent_chord_gap_us: Option<u64>,
    max_adjacent_chord_gap_us: Option<u64>,
    max_chord_size: usize,
    max_polyphony: usize,
    overlapping_onset_count: usize,
    same_key_interval_digest: String,
    adjacent_chord_gap_digest: String,
    canonical_chords_sha256: String,
}

const PROFILES: [Profile; 10] = [
    Profile {
        name: "inventory_zero_margin",
        fps: 60,
        hold_frames: 1.0,
        tempo_scale: 1.0,
        margin_us: 0,
    },
    Profile {
        name: "default",
        fps: 60,
        hold_frames: 1.0,
        tempo_scale: 1.0,
        margin_us: 500,
    },
    Profile {
        name: "min_fps",
        fps: 30,
        hold_frames: 1.0,
        tempo_scale: 1.0,
        margin_us: 0,
    },
    Profile {
        name: "max_fps_min_hold",
        fps: 240,
        hold_frames: 1.0,
        tempo_scale: 1.0,
        margin_us: 0,
    },
    Profile {
        name: "max_hold",
        fps: 60,
        hold_frames: 1.5,
        tempo_scale: 1.0,
        margin_us: 500,
    },
    Profile {
        name: "min_tempo",
        fps: 60,
        hold_frames: 1.0,
        tempo_scale: 0.9,
        margin_us: 500,
    },
    Profile {
        name: "max_tempo",
        fps: 60,
        hold_frames: 1.0,
        tempo_scale: 1.1,
        margin_us: 500,
    },
    Profile {
        name: "max_margin",
        fps: 60,
        hold_frames: 1.0,
        tempo_scale: 1.0,
        margin_us: 3_000,
    },
    Profile {
        name: "hmax",
        fps: 30,
        hold_frames: 1.5,
        tempo_scale: 1.0,
        margin_us: 3_000,
    },
    Profile {
        name: "hmax_max_tempo",
        fps: 30,
        hold_frames: 1.5,
        tempo_scale: 1.1,
        margin_us: 3_000,
    },
];

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let root = args.next().map(PathBuf::from).ok_or(
        "usage: cargo run --locked --manifest-path crates/sky_app_core/Cargo.toml --example pr714_planner_corpus -- <repository-root> <output-json>",
    )?;
    let output = args.next().map(PathBuf::from).ok_or(
        "usage: cargo run --locked --manifest-path crates/sky_app_core/Cargo.toml --example pr714_planner_corpus -- <repository-root> <output-json>",
    )?;
    if args.next().is_some() {
        return Err("unexpected extra argument".into());
    }

    let manifest_path = root.join("builtin-songs/manifest.json");
    let manifest_bytes = fs::read(&manifest_path)?;
    let manifest: BuiltinCatalogManifest = serde_json::from_slice(&manifest_bytes)?;
    manifest.validate()?;
    let manifest_sha256 = sha256_hex(&manifest_bytes);
    let mut rows = Vec::with_capacity(manifest.songs.len() * PROFILES.len());
    let mut profile_rows = Vec::with_capacity(PROFILES.len());

    for profile in PROFILES {
        let policy = MaterializedTimingPolicy::from_user_margin(
            profile.fps,
            profile.hold_frames,
            profile.margin_us,
        )?;
        profile_rows.push((
            profile.name,
            profile.fps,
            profile.hold_frames,
            profile.tempo_scale,
            profile.margin_us,
            policy.min_hold_us,
        ));

        for song in &manifest.songs {
            let source_path = source_path(&root, &song.path)?;
            let source_bytes = fs::read(&source_path)?;
            let source_sha256 = sha256_hex(&source_bytes);
            if source_sha256 != song.sha256 {
                return Err(format!(
                    "source hash mismatch for {}: manifest {}, actual {}",
                    song.path, song.sha256, source_sha256
                )
                .into());
            }
            let fallback_name = Path::new(&song.path)
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or(&song.title);
            let plan = build_song_plan(
                &source_bytes,
                fallback_name,
                &PianoPlannerOptions {
                    tempo_scale: profile.tempo_scale,
                    ..PianoPlannerOptions::default()
                },
                &policy,
            )?;
            let (status, schedule) = plan_schedule(&plan)?;
            let ready = status == "ready" && schedule.impossible_same_key_repeats == 0;
            let gaps = adjacent_gaps(schedule);
            let onset_count = schedule.chords.len();
            // Match sky_dispatch_core::plan::build_onset_plan: each distinct
            // canonical key membership contributes one physical generation.
            let generation_count = schedule.chords.iter().try_fold(0_u64, |total, chord| {
                let chord_generations = u64::try_from(chord.scan_codes.len())
                    .map_err(|_| "canonical chord size does not fit u64")?;
                total
                    .checked_add(chord_generations)
                    .ok_or("canonical physical generation count overflow")
            })?;
            if usize::try_from(generation_count)? != schedule.deduplicated_note_count {
                return Err(format!(
                    "canonical chord membership count ({generation_count}) differs from deduplicated physical note count ({}) for {} under {}",
                    schedule.deduplicated_note_count, song.id, profile.name
                )
                .into());
            }

            rows.push(Row {
                profile: profile.name,
                id: song.id.clone(),
                path: song.path.clone(),
                title: song.title.clone(),
                source_sha256,
                plan_status: status,
                physical_admission: if ready { "ready" } else { "blocked" },
                onset_count,
                generation_count,
                impossible_same_key_repeats: schedule.impossible_same_key_repeats,
                same_key_repeat_count: schedule.same_key_repeat_count,
                zero_slack_repeat_count: schedule.zero_slack_repeat_count,
                min_same_key_interval_us: schedule.shortest_same_key_interval_us,
                min_same_key_slack_us: schedule.min_same_key_slack_us,
                min_adjacent_chord_gap_us: gaps.iter().copied().min(),
                max_adjacent_chord_gap_us: gaps.iter().copied().max(),
                max_chord_size: schedule
                    .chords
                    .iter()
                    .map(|chord| chord.scan_codes.len())
                    .max()
                    .unwrap_or_default(),
                max_polyphony: schedule.max_polyphony,
                overlapping_onset_count: overlapping_onsets(schedule),
                same_key_interval_digest: same_key_interval_digest(schedule)?,
                adjacent_chord_gap_digest: digest_json(&gaps)?,
                canonical_chords_sha256: digest_json(&schedule.chords)?,
            });
        }
    }

    let corpus = Corpus {
        manifest_sha256,
        catalog_rows: manifest.songs.len(),
        profiles: profile_rows,
        rows,
    };
    let mut bytes = serde_json::to_vec_pretty(&corpus)?;
    bytes.push(b'\n');
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&output, &bytes)?;
    println!(
        "planner corpus: PASS catalog_rows={} profiles={} records={} manifest_sha256={} output_bytes={} output_sha256={} output={}",
        corpus.catalog_rows,
        PROFILES.len(),
        corpus.rows.len(),
        corpus.manifest_sha256,
        bytes.len(),
        sha256_hex(&bytes),
        output.display()
    );
    Ok(())
}

fn source_path(root: &Path, manifest_path: &str) -> Result<PathBuf> {
    let relative = manifest_path
        .strip_prefix("sheets/")
        .ok_or_else(|| format!("unexpected built-in sheet path: {manifest_path}"))?;
    Ok(root.join("songs").join(relative))
}

fn plan_schedule(plan: &SongPlan) -> Result<(&'static str, &ScheduleMetadata)> {
    match plan {
        SongPlan::LegacyCompatibility(plan) => Ok((status_name(plan.status), &plan.schedule)),
        SongPlan::PianoConversion(plan) => {
            let schedule = plan
                .schedule
                .as_ref()
                .ok_or("catalog planner produced no physical schedule")?;
            Ok((status_name(plan.status), schedule))
        }
    }
}

fn status_name(status: PlanStatus) -> &'static str {
    match status {
        PlanStatus::Ready => "ready",
        PlanStatus::RequiresConfirmation => "requires_confirmation",
        PlanStatus::Unsupported => "unsupported",
    }
}

fn adjacent_gaps(schedule: &ScheduleMetadata) -> Vec<u64> {
    schedule
        .chords
        .windows(2)
        .map(|pair| pair[1].at_us - pair[0].at_us)
        .collect()
}

fn overlapping_onsets(schedule: &ScheduleMetadata) -> usize {
    let mut release_by_scan = BTreeMap::<u16, u64>::new();
    let mut overlaps = 0;
    for chord in &schedule.chords {
        release_by_scan.retain(|_, release_at| *release_at > chord.at_us);
        if !release_by_scan.is_empty() {
            overlaps += 1;
        }
        let release_at = chord.at_us.saturating_add(schedule.hold_us);
        for scan_code in &chord.scan_codes {
            release_by_scan.insert(*scan_code, release_at);
        }
    }
    overlaps
}

fn same_key_interval_digest(schedule: &ScheduleMetadata) -> Result<String> {
    let mut times_by_scan = BTreeMap::<u16, Vec<u64>>::new();
    for chord in &schedule.chords {
        for scan_code in &chord.scan_codes {
            times_by_scan
                .entry(*scan_code)
                .or_default()
                .push(chord.at_us);
        }
    }
    let mut intervals = Vec::new();
    for (scan_code, times) in times_by_scan {
        for pair in times.windows(2) {
            intervals.push((scan_code, pair[1] - pair[0]));
        }
    }
    digest_json(&intervals)
}

fn digest_json(value: &impl Serialize) -> Result<String> {
    Ok(sha256_hex(&serde_json::to_vec(value)?))
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
