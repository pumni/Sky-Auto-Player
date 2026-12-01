use super::{ParsedCommand, parse_args, run_windows, usage};

#[cfg(feature = "playback-core-lifecycle-v4-entry")]
fn wp4b_environment_value(name: &str) -> Result<String, String> {
    std::env::var(name).map_err(|_| format!("WP4B campaign entry is missing {name}"))
}

#[cfg(feature = "playback-core-lifecycle-v4-entry")]
fn validate_wp4b_native_entry(args: &super::RunArgs) -> Result<(), String> {
    let token = wp4b_environment_value("SKY_WP4B_CAMPAIGN_TOKEN")?;
    let row = wp4b_environment_value("SKY_WP4B_ROW_ID")?;
    let run = wp4b_environment_value("SKY_WP4B_RUN_ID")?;
    let scenario = wp4b_environment_value("SKY_WP4B_SCENARIO")?;
    let plan = wp4b_environment_value("SKY_WP4B_PLAN_SHA256")?;
    let manifest = wp4b_environment_value("SKY_WP4B_MANIFEST_SHA256")?;
    let source = wp4b_environment_value("SKY_WP4B_SOURCE_REVISION")?;
    let tree = wp4b_environment_value("SKY_WP4B_SOURCE_TREE")?;
    let width_env = wp4b_environment_value("SKY_WP4B_WIDTH")?;
    let target = wp4b_environment_value("SKY_WP4B_TARGET_HWND")?;
    let hex = |value: &str, length: usize| {
        value.len() == length && value.bytes().all(|byte| byte.is_ascii_hexdigit())
    };
    let scenario_row_matches = if args.scenario == super::Scenario::ChordWidthPilotV1 {
        let pilot_width = args.pilot_chord_width.unwrap_or_default();
        matches!(pilot_width, 1 | 5 | 15)
            && row.starts_with(&format!("timing-w{pilot_width}-r"))
            && pilot_width.to_string() == width_env
    } else {
        row == format!("safety-{}", args.scenario.label())
            && width_env == "0"
            && args.pilot_chord_width.is_none()
    };
    if !hex(&token, 32)
        || !hex(&run, 32)
        || !hex(&plan, 64)
        || !hex(&manifest, 64)
        || !hex(&source, 40)
        || !hex(&tree, 40)
        || run != args.run_id
        || scenario != args.scenario.label()
        || target.parse::<isize>().ok() != Some(args.target_hwnd)
        || !scenario_row_matches
    {
        return Err("WP4B native execution is restricted to a validated ordered campaign case".to_string());
    }
    Ok(())
}

pub(crate) fn main() {
    match parse_args(std::env::args().skip(1)) {
        Ok(ParsedCommand::Help) => println!("{}", usage()),
        Ok(ParsedCommand::Run(args)) => {
            #[cfg(feature = "playback-core-lifecycle-v4-entry")]
            if let Err(error) = validate_wp4b_native_entry(&args) {
                eprintln!("{error}");
                std::process::exit(2);
            }
            std::process::exit(run_windows(*args));
        }
        Err(error) => {
            eprintln!("{error}\n{}", usage());
            std::process::exit(2);
        }
    }
}
