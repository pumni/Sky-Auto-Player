use super::{
    AppearanceMode, NominalTimingStatus, NominalTimingSummaryDto, PlaybackCommandAckDto,
    PlaybackConfigDto, PlaybackDecision, PlaybackPlanVariantDto, SettingsDto, SettingsPatch,
};
use serde_json::json;

#[test]
fn playback_command_ack_is_typed_and_rejects_unknown_fields() {
    let value = serde_json::from_value::<PlaybackCommandAckDto>(json!({
        "accepted": true,
        "session_id": "a".repeat(32),
        "state": "playing",
        "pending_command": "pause",
        "control": { "pause_generation": 4, "resume_pending": false },
        "reason": null,
    }))
    .expect("valid playback acknowledgement");
    assert!(value.accepted);

    let unknown = serde_json::from_value::<PlaybackCommandAckDto>(json!({
        "accepted": true,
        "session_id": "a".repeat(32),
        "state": "playing",
        "pending_command": null,
        "control": { "pause_generation": 4, "resume_pending": false },
        "reason": null,
        "extra": true,
    }));
    assert!(unknown.is_err());
}

#[test]
fn playback_session_command_requires_an_explicit_pause_generation() {
    use super::PlaybackSessionCommandRequest;

    let request = serde_json::from_value::<PlaybackSessionCommandRequest>(json!({
        "sessionId": "a".repeat(32),
        "pauseGeneration": 7,
    }))
    .expect("generation-bound command request");
    assert_eq!(request.pause_generation, 7);

    let missing_generation = serde_json::from_value::<PlaybackSessionCommandRequest>(json!({
        "sessionId": "a".repeat(32),
    }));
    assert!(missing_generation.is_err());
}

#[test]
fn settings_patch_accepts_legacy_theme_input_but_serializes_palette() {
    let patch: SettingsPatch =
        serde_json::from_value(json!({"theme": "slate"})).expect("legacy patch input");
    assert_eq!(patch.palette.as_deref(), Some("slate"));
    let serialized = serde_json::to_value(&patch).expect("serialize canonical patch");
    assert_eq!(serialized["palette"], "slate");
    assert!(serialized.get("theme").is_none());
}

#[test]
fn settings_patch_accepts_canonical_palette_input() {
    let patch: SettingsPatch =
        serde_json::from_value(json!({"palette": "classic"})).expect("canonical patch input");
    assert_eq!(patch.palette.as_deref(), Some("classic"));
}

#[test]
fn appearance_mode_uses_only_the_generated_wire_values() {
    for (wire, expected) in [
        ("system", AppearanceMode::System),
        ("light", AppearanceMode::Light),
        ("dark", AppearanceMode::Dark),
    ] {
        let patch: SettingsPatch = serde_json::from_value(json!({"appearanceMode": wire}))
            .expect("valid appearance patch");
        assert_eq!(patch.appearance_mode, Some(expected));
        let encoded = serde_json::to_value(&patch).expect("serialize appearance patch");
        assert_eq!(encoded["appearanceMode"], wire);
    }

    assert!(
        serde_json::from_value::<SettingsPatch>(json!({
            "appearanceMode": "sepia",
            "telemetryEnabled": true
        }))
        .is_err()
    );
}

#[test]
fn settings_patch_rejects_unknown_fields() {
    let unknown = serde_json::from_value::<SettingsPatch>(json!({
        "palette": "aurora",
        "unexpected": true,
    }));
    assert!(unknown.is_err());
}

#[test]
fn settings_patch_rejects_ambiguous_palette_and_theme_input() {
    let duplicate = serde_json::from_value::<SettingsPatch>(json!({
        "palette": "classic",
        "theme": "slate",
    }));
    assert!(duplicate.is_err());
}

#[test]
fn settings_patch_accepts_empty_and_partial_input() {
    let empty: SettingsPatch = serde_json::from_value(json!({})).expect("empty patch input");
    assert_eq!(empty.palette, None);
    assert_eq!(empty.telemetry_enabled, None);

    let partial: SettingsPatch =
        serde_json::from_value(json!({"verboseHud": true})).expect("partial patch input");
    assert_eq!(partial.palette, None);
    assert_eq!(partial.verbose_hud, Some(true));
}

#[test]
fn settings_dto_serializes_canonical_palette_field() {
    let dto = SettingsDto {
        appearance_mode: super::AppearanceMode::Dark,
        palette: "classic".into(),
        ui_background_mode: "transparent".into(),
        playback_defaults: super::PlaybackDefaultsDto {
            hold_frames: 1.0,
            tempo_scale: 1.0,
            fps: 60,
            timing_margin_us: 500,
            dry_run: false,
        },
        auto_play: true,
        telemetry_enabled: false,
        verbose_hud: false,
        update_preferences: super::UpdatePreferencesDto {
            auto_check: true,
            channel: super::UpdateChannel::Stable,
            skip_version: String::new(),
            check_interval_s: 86_400,
            last_check_ts: 0,
            last_error_ts: 0,
        },
    };
    let serialized = serde_json::to_value(dto).expect("serialize settings DTO");
    assert_eq!(serialized["appearance_mode"], "dark");
    assert_eq!(serialized["palette"], "classic");
    assert!(serialized.get("theme").is_none());
}

#[test]
fn playback_variant_requires_nominal_timing_and_rejects_retired_model_fields() {
    let config = PlaybackConfigDto {
        hold_frames: 1.0,
        timing_margin_us: 800,
        tempo_scale: 1.0,
        fps: 60,
        dry_run: false,
    };
    let variant = PlaybackPlanVariantDto {
        decision: PlaybackDecision::Proceed,
        config: config.clone(),
        plan_fingerprint: "plan-a".into(),
        nominal_timing: NominalTimingSummaryDto {
            status: NominalTimingStatus::Analyzed,
            generation_count: Some(2),
            hold_us: 17_467,
            min_same_key_slack_us: Some(0),
            same_key_repeat_count: 1,
            zero_slack_repeat_count: 1,
            dry_run_is_hypothetical: false,
        },
    };
    assert_eq!(
        serde_json::to_value(&variant).expect("serialize nominal timing summary"),
        json!({
            "decision": "proceed",
            "config": {
                "hold_frames": 1.0,
                "timing_margin_us": 800,
                "tempo_scale": 1.0,
                "fps": 60,
                "dry_run": false
            },
            "plan_fingerprint": "plan-a",
            "nominal_timing": {
                "status": "analyzed",
                "generation_count": 2,
                "hold_us": 17_467,
                "min_same_key_slack_us": 0,
                "same_key_repeat_count": 1,
                "zero_slack_repeat_count": 1,
                "dry_run_is_hypothetical": false
            }
        })
    );
    assert!(
        serde_json::from_value::<PlaybackPlanVariantDto>(json!({
            "decision": "proceed",
            "config": {
                "hold_frames": 1.0,
                "timing_margin_us": 800,
                "tempo_scale": 1.0,
                "fps": 60,
                "dry_run": false
            },
            "plan_fingerprint": "plan-a"
        }))
        .is_err()
    );
    let mut retired_field = serde_json::to_value(&variant).expect("variant JSON");
    retired_field["timing_advisory"] = json!(null);
    assert!(serde_json::from_value::<PlaybackPlanVariantDto>(retired_field).is_err());
    assert_eq!(
        serde_json::to_value(NominalTimingStatus::Analyzed).expect("serialize analyzed status"),
        json!("analyzed")
    );
}
