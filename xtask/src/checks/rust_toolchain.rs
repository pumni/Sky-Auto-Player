use crate::Result;
use crate::process;
use semver::Version;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use walkdir::WalkDir;

const TOOLCHAIN_FILE: &str = "rust-toolchain.toml";
const SETUP_ACTION: &str = ".github/actions/setup-rust-pinned/action.yml";
const LOCAL_SETUP: &str = "uses: ./.github/actions/setup-rust-pinned";
const WORKFLOWS: &[&str] = &[
    ".github/workflows/ci.yml",
    ".github/workflows/release-v4.yml",
    ".github/workflows/rust-security.yml",
    ".github/workflows/v4-metadata-recovery.yml",
];

fn contract_error<T>(message: impl Into<String>) -> Result<T> {
    Err(message.into().into())
}

fn canonical_rust_version(source: &str) -> Result<String> {
    let document: toml::Value = toml::from_str(source)?;
    let root = document
        .as_table()
        .ok_or("Rust toolchain file must be a TOML table")?;
    if root.len() != 1 || !root.contains_key("toolchain") {
        return contract_error("rust-toolchain.toml must contain only one [toolchain] table");
    }
    let toolchain = root["toolchain"]
        .as_table()
        .ok_or("Rust toolchain [toolchain] must be a table")?;
    let expected = BTreeSet::from(["channel", "profile", "targets", "components"]);
    let actual = toolchain
        .keys()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    if actual != expected {
        return contract_error(format!(
            "Rust toolchain pin must define exactly channel/profile/targets/components (found {actual:?})"
        ));
    }

    let channel = toolchain["channel"]
        .as_str()
        .ok_or("Rust toolchain channel must be a quoted exact version")?;
    let version = Version::parse(channel)
        .map_err(|error| format!("Rust toolchain channel is invalid: {error}"))?;
    if !version.pre.is_empty() || !version.build.is_empty() || version.to_string() != channel {
        return contract_error("Rust toolchain channel must be an exact stable numeric patch");
    }
    if toolchain["profile"].as_str() != Some("minimal") {
        return contract_error("Rust toolchain profile must remain minimal");
    }
    for key in ["targets", "components"] {
        let values = toolchain[key]
            .as_array()
            .ok_or_else(|| format!("Rust toolchain {key} must be a string array"))?;
        if values.is_empty()
            || values.iter().any(|value| {
                value.as_str().is_none_or(|text| {
                    text.trim().is_empty() || text.chars().any(char::is_whitespace)
                })
            })
        {
            return contract_error(format!(
                "Rust toolchain {key} must contain nonempty strings"
            ));
        }
        let unique = values
            .iter()
            .filter_map(toml::Value::as_str)
            .collect::<BTreeSet<_>>();
        if unique.len() != values.len() {
            return contract_error(format!("Rust toolchain {key} contains duplicate entries"));
        }
    }
    Ok(version.to_string())
}

// Parse the root Cargo configuration instead of scanning lines so alternative
// TOML spellings (quoted keys, inline tables, dotted keys) cannot hide a
// compiler selection. Only the repository-root config is in scope; Cargo also
// reads user-level, parent-directory, and `--config` overrides, so this guard
// does not prove that no override exists outside the trusted local checkout.
fn cargo_config_selects_compiler(source: &str) -> Result<bool> {
    let document: toml::Value = toml::from_str(source)?;
    if document
        .get("build")
        .and_then(toml::Value::as_table)
        .is_some_and(|build| build.contains_key("rustc"))
    {
        return Ok(true);
    }
    // Same explicit policy as the inherited environment at runtime: naming any
    // of these compiler-selection keys in the trusted root config is a conflict.
    const COMPILER_ENV_KEYS: [&str; 3] = ["RUSTUP_TOOLCHAIN", "RUSTC", "CARGO_BUILD_RUSTC"];
    Ok(document
        .get("env")
        .and_then(toml::Value::as_table)
        .is_some_and(|env| {
            env.keys().any(|key| {
                COMPILER_ENV_KEYS
                    .iter()
                    .any(|candidate| key.eq_ignore_ascii_case(candidate))
            })
        }))
}

fn validate_root_overrides(root: &Path) -> Result<()> {
    for candidate in [
        "rust-toolchain",
        "rust/rust-toolchain.toml",
        "rust/rust-toolchain",
    ] {
        if root.join(candidate).exists() {
            return contract_error(format!(
                "conflicting Rust toolchain configuration: {candidate}"
            ));
        }
    }
    for config_name in [".cargo/config.toml", ".cargo/config"] {
        let config_path = root.join(config_name);
        if !config_path.exists() {
            continue;
        }
        let config = fs::read_to_string(&config_path)?;
        if cargo_config_selects_compiler(&config)? {
            return contract_error(format!(
                "{config_name} contains a conflicting Rust compiler override"
            ));
        }
    }
    Ok(())
}

fn section_inputs(source: &str) -> Result<BTreeSet<String>> {
    let normalized = source.replace("\r\n", "\n");
    let inputs = normalized
        .split_once("inputs:\n")
        .and_then(|(_, tail)| tail.split_once("runs:\n").map(|(inputs, _)| inputs))
        .ok_or("setup-rust-pinned action must define inputs before runs")?;
    Ok(inputs
        .lines()
        .filter_map(|line| {
            let (key, _) = line.trim().split_once(':')?;
            (line.starts_with("  ") && !line.starts_with("    ")).then(|| key.to_owned())
        })
        .collect())
}

fn validate_action_source(source: &str) -> Result<()> {
    let input_names = section_inputs(source)?;
    if input_names != BTreeSet::from(["components".to_owned(), "targets".to_owned()]) {
        return contract_error(format!(
            "setup-rust-pinned must accept only per-job targets/components (found {input_names:?})"
        ));
    }
    let read_pin = source
        .find("node scripts/rust-pin.mjs read")
        .ok_or("setup-rust-pinned must read the checked-out Rust pin")?;
    let install = source
        .find("'toolchain', 'install', $version")
        .ok_or("setup-rust-pinned must install the parsed Rust version")?;
    let export = source
        .find("RUSTUP_TOOLCHAIN=$version")
        .ok_or("setup-rust-pinned must export the parsed Rust version through GITHUB_ENV")?;
    let verify = source
        .find("node scripts/rust-pin.mjs verify")
        .ok_or("setup-rust-pinned must verify Rustup/rustc/Cargo")?;
    if !(read_pin < install && install < export && export < verify)
        || !source.contains("shell: pwsh")
        || !source.contains("$env:GITHUB_ENV")
        || !source.contains("if ($readExit -ne 0) { exit $readExit }")
        || !source.contains("if ($installExit -ne 0) { exit $installExit }")
        || !source.contains("if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }")
    {
        return contract_error(
            "setup-rust-pinned must fail closed in read/install/export/verify order",
        );
    }
    Ok(())
}

fn first_rust_command(source: &str) -> Option<usize> {
    ["cargo ", "rustc ", "rustup ", "RUSTUP_TOOLCHAIN"]
        .iter()
        .filter_map(|marker| source.find(marker))
        .min()
}

fn is_rust_consumer(source: &str) -> bool {
    first_rust_command(source).is_some() || source.contains(LOCAL_SETUP)
}

fn job_id(line: &str) -> Option<&str> {
    let tail = line.strip_prefix("  ")?;
    if tail.starts_with(' ') {
        return None;
    }
    let (name, value) = tail.split_once(':')?;
    (value.trim().is_empty()
        && !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'))
    .then_some(name)
}

fn workflow_jobs(source: &str) -> Result<Vec<(String, String)>> {
    let normalized = source.replace("\r\n", "\n").replace('\r', "\n");
    let lines = normalized.lines().collect::<Vec<_>>();
    let jobs_start = lines
        .iter()
        .position(|line| *line == "jobs:")
        .ok_or("workflow must contain a jobs: map")?;
    let mut starts = Vec::new();
    for (index, line) in lines.iter().enumerate().skip(jobs_start + 1) {
        if line.starts_with(' ') {
            if let Some(id) = job_id(line) {
                starts.push((index, id.to_owned()));
            }
        } else if !line.trim().is_empty() {
            break;
        }
    }
    if starts.is_empty() {
        return contract_error("workflow jobs: map must not be empty");
    }
    Ok(starts
        .iter()
        .enumerate()
        .map(|(position, (start, id))| {
            let end = starts
                .get(position + 1)
                .map_or(lines.len(), |(next, _)| *next);
            (id.clone(), lines[*start..end].join("\n"))
        })
        .collect())
}

fn step_fields<'a>(
    lines: &[&'a str],
    step_start: usize,
    step_end: usize,
) -> Result<BTreeSet<&'a str>> {
    let mut fields = BTreeSet::new();
    for line in &lines[step_start + 1..step_end] {
        if line.bytes().take_while(|byte| *byte == b' ').count() != 8 {
            continue;
        }
        let Some((key, _)) = line.trim().split_once(':') else {
            return contract_error("workflow step contains an unsupported YAML field");
        };
        if !fields.insert(key) || !matches!(key, "name" | "uses" | "with" | "id" | "if") {
            return contract_error(format!(
                "workflow step has duplicate/unsupported field {key}"
            ));
        }
    }
    Ok(fields)
}

fn block_inputs<'a>(lines: &[&'a str], start: usize, end: usize) -> Vec<(&'a str, &'a str)> {
    lines[start + 1..end]
        .iter()
        .filter_map(|line| {
            if line.starts_with("          ") && !line.starts_with("            ") {
                line.trim()
                    .split_once(':')
                    .map(|(key, value)| (key, value.trim()))
            } else {
                None
            }
        })
        .collect()
}

fn validate_setup_use(job: &str, path: &Path) -> Result<()> {
    let lines = job.lines().collect::<Vec<_>>();
    let uses = lines
        .iter()
        .position(|line| line.trim() == LOCAL_SETUP)
        .ok_or_else(|| {
            format!(
                "{} Rust consumer job is missing local setup action",
                path.display()
            )
        })?;
    let step_start = (0..uses)
        .rev()
        .find(|index| lines[*index].starts_with("      - name:"))
        .ok_or("Rust setup action must be inside a named workflow step")?;
    let step_end = (uses + 1..lines.len())
        .find(|index| lines[*index].starts_with("      - name:"))
        .unwrap_or(lines.len());
    let setup_fields = step_fields(&lines, step_start, step_end)?;
    let is_rust_security_job = job.lines().any(|line| line.trim() == "rust_security:");
    let setup_id = lines[step_start..step_end]
        .iter()
        .find_map(|line| line.trim().strip_prefix("id:").map(str::trim));
    let setup_condition = lines[step_start..step_end]
        .iter()
        .find_map(|line| line.trim().strip_prefix("if:").map(str::trim));
    const RUST_SECURITY_SETUP_IF: &str = "${{ !cancelled() && steps.checkout.outcome == 'success' && steps.source_identity.outcome == 'success' }}";
    if (is_rust_security_job && setup_id != Some("setup_rust"))
        || (!is_rust_security_job && setup_id.is_some())
        || (is_rust_security_job && setup_condition != Some(RUST_SECURITY_SETUP_IF))
        || (!is_rust_security_job && setup_condition.is_some())
        || (setup_fields.contains("if") != is_rust_security_job)
    {
        return contract_error(format!(
            "{} Rust setup step has an unexpected id or prerequisite condition",
            path.display()
        ));
    }
    if lines[step_start..step_end]
        .iter()
        .filter(|line| line.trim() == "with:")
        .count()
        > 1
    {
        return contract_error(format!(
            "{} Rust setup step has ambiguous duplicate with: blocks",
            path.display()
        ));
    }
    if let Some(with_start) = (uses + 1..step_end).find(|index| lines[*index].trim() == "with:") {
        let input_names = block_inputs(&lines, with_start, step_end)
            .into_iter()
            .map(|(key, _)| key)
            .collect::<Vec<_>>();
        let unique = input_names.iter().copied().collect::<BTreeSet<_>>();
        if unique.len() != input_names.len()
            || input_names
                .iter()
                .any(|key| !matches!(*key, "targets" | "components"))
        {
            return contract_error(format!(
                "{} Rust setup action has unsupported inputs: {input_names:?}",
                path.display()
            ));
        }
    }
    Ok(())
}

fn exact_checkout_position(job: &str, path: &Path, id: &str) -> Result<usize> {
    let lines = job.lines().collect::<Vec<_>>();
    let checkout_use = lines
        .iter()
        .position(|line| line.trim().starts_with("uses: actions/checkout@"))
        .ok_or_else(|| format!("{} job {id} must check out exact source", path.display()))?;
    let step_start = (0..checkout_use)
        .rev()
        .find(|index| lines[*index].starts_with("      - name:"))
        .ok_or("checkout action must be inside a named workflow step")?;
    let step_end = (checkout_use + 1..lines.len())
        .find(|index| lines[*index].starts_with("      - name:"))
        .unwrap_or(lines.len());
    let checkout_fields = step_fields(&lines, step_start, step_end)?;
    if checkout_fields.contains("if") {
        return contract_error(format!(
            "{} job {id} must not conditionally skip exact-source checkout",
            path.display()
        ));
    }
    let checkout_id = lines[step_start..step_end]
        .iter()
        .find_map(|line| line.trim().strip_prefix("id:").map(str::trim));
    if (id == "rust_security" && checkout_id != Some("checkout"))
        || (id != "rust_security" && checkout_id.is_some())
    {
        return contract_error(format!(
            "{} job {id} has an unexpected checkout step id",
            path.display()
        ));
    }
    let refs = block_inputs(&lines, checkout_use, step_end)
        .into_iter()
        .filter(|(key, _)| *key == "ref")
        .map(|(_, value)| value)
        .collect::<Vec<_>>();
    if refs.len() != 1
        || !matches!(
            refs[0],
            "${{ github.sha }}"
                | "${{ github.event.pull_request.head.sha || github.sha }}"
                | "${{ inputs.source_sha }}"
        )
    {
        return contract_error(format!(
            "{} job {id} must check out its exact event/source SHA before Rust setup",
            path.display()
        ));
    }
    Ok(job
        .find("uses: actions/checkout@")
        .ok_or("checkout step position is missing")?)
}

fn validate_workflow_source(source: &str, path: &Path) -> Result<usize> {
    let normalized = source.replace("\r\n", "\n").replace('\r', "\n");
    for line in normalized.lines() {
        let code = line.split('#').next().unwrap_or_default();
        let lower = code.to_ascii_lowercase();
        if code.contains("RUSTUP_TOOLCHAIN:")
            || lower.contains("rustup toolchain install")
            || lower.contains("cargo +")
            || (lower.contains("--config") && lower.contains("rustc"))
        {
            return contract_error(format!(
                "{} contains an independent Rust toolchain selection: {}",
                path.display(),
                line.trim()
            ));
        }
    }

    let mut action_count = 0;
    for (id, job) in workflow_jobs(&normalized)? {
        let has_action = job.matches(LOCAL_SETUP).count();
        let rust_consumer = is_rust_consumer(&job);
        let expected_non_rust = match path.to_string_lossy().replace('\\', "/").as_str() {
            ".github/workflows/ci.yml" => [
                "rust_security",
                "desktop_security",
                "site_security",
                "desktop_web",
                "site",
                "status",
                "deploy_pages",
            ]
            .contains(&id.as_str()),
            ".github/workflows/release-v4.yml" => {
                ["rust_security", "desktop_security"].contains(&id.as_str())
            }
            ".github/workflows/v4-metadata-recovery.yml" => id == "validate",
            _ => false,
        };
        if !rust_consumer && !expected_non_rust {
            return contract_error(format!(
                "{} job {id} is not classified as a Rust consumer; update the explicit job inventory",
                path.display()
            ));
        }
        if rust_consumer || !expected_non_rust {
            if has_action != 1 {
                return contract_error(format!(
                    "{} Rust consumer job {id} must use setup-rust-pinned exactly once (found {has_action})",
                    path.display()
                ));
            }
            let checkout = exact_checkout_position(&job, path, &id)?;
            let setup = job
                .find(LOCAL_SETUP)
                .ok_or_else(|| format!("{} job {id} is missing Rust setup", path.display()))?;
            let command = first_rust_command(&job).ok_or_else(|| {
                format!(
                    "{} job {id} has no recognizable Rust command",
                    path.display()
                )
            })?;
            if !(checkout < setup && setup < command) {
                return contract_error(format!(
                    "{} job {id} must check out exact source, set up Rust, then run Rust commands",
                    path.display()
                ));
            }
            validate_setup_use(&job, path)?;
            action_count += 1;
        } else if has_action != 0 {
            return contract_error(format!(
                "{} non-Rust job {id} unexpectedly installs the Rust toolchain",
                path.display()
            ));
        }
    }
    if action_count == 0 {
        return contract_error(format!(
            "{} contains no checked Rust setup consumers",
            path.display()
        ));
    }
    Ok(action_count)
}

fn validate_resolver_test_wiring(root: &Path, ci: &str) -> Result<()> {
    const COMMAND: &str = "node --test scripts/rust-pin.test.mjs scripts/bun-pin.test.mjs";
    if ci.matches(COMMAND).count() != 1 {
        return contract_error(
            "CI must run the Rust and Bun pin resolver tests exactly once against the checked-out sources",
        );
    }
    for path in [
        "scripts/rust-pin.mjs",
        "scripts/rust-pin.test.mjs",
        "scripts/bun-pin.mjs",
        "scripts/bun-pin.test.mjs",
    ] {
        if !root.join(path).is_file() {
            return contract_error(format!("pin resolver file is missing: {path}"));
        }
    }
    for retired in [
        "scripts/toolchain-pin.mjs",
        "scripts/toolchain-pin.test.mjs",
    ] {
        if root.join(retired).exists() {
            return contract_error(format!(
                "the retired command wrapper must not return: {retired}"
            ));
        }
    }
    Ok(())
}

fn validate_cache_keys(source: &str) -> Result<()> {
    for (name, expected) in [("cargo-audit", 2), ("cargo-vet", 2)] {
        let keys = source
            .lines()
            .filter(|line| line.trim_start().starts_with(&format!("key: {name}-")))
            .collect::<Vec<_>>();
        if keys.len() != expected
            || keys
                .iter()
                .any(|line| !line.contains("hashFiles('rust-toolchain.toml')"))
        {
            return contract_error(format!(
                "{name} cache restore/save keys must bind to rust-toolchain.toml"
            ));
        }
    }
    Ok(())
}

fn is_yaml(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|extension| extension.to_str()),
        Some("yml" | "yaml")
    )
}

fn workflow_has_rust_consumer(source: &str) -> bool {
    is_rust_consumer(source)
        || source.to_ascii_lowercase().contains("setup-rust")
        || source.contains("RUSTUP_TOOLCHAIN")
}

fn validate_unrecognized_workflow(path: &Path, source: &str) -> Result<()> {
    let relative = path.to_string_lossy().replace('\\', "/");
    if !WORKFLOWS.contains(&relative.as_str()) && workflow_has_rust_consumer(source) {
        return contract_error(format!(
            "unrecognized Rust toolchain consumer workflow: {relative}"
        ));
    }
    Ok(())
}

fn validate_repository(root: &Path) -> Result<usize> {
    validate_root_overrides(root)?;
    let version = canonical_rust_version(&fs::read_to_string(root.join(TOOLCHAIN_FILE))?)?;
    validate_action_source(&fs::read_to_string(root.join(SETUP_ACTION))?)?;

    let mut consumers = 0;
    for relative in WORKFLOWS {
        consumers += validate_workflow_source(
            &fs::read_to_string(root.join(relative))?,
            Path::new(relative),
        )?;
    }
    validate_cache_keys(&fs::read_to_string(root.join(WORKFLOWS[2]))?)?;
    validate_resolver_test_wiring(root, &fs::read_to_string(root.join(WORKFLOWS[0]))?)?;

    for entry in WalkDir::new(root.join(".github/workflows")).follow_links(false) {
        let entry = entry?;
        if !is_yaml(entry.path()) {
            continue;
        }
        if entry.file_type().is_symlink() {
            return contract_error(format!(
                "Rust toolchain audit does not follow workflow symlinks: {}",
                entry.path().display()
            ));
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(root)
            .map_err(|_| "workflow path escaped repository root")?;
        let source = fs::read_to_string(entry.path())?;
        validate_unrecognized_workflow(relative, &source)?;
    }
    println!(
        "[xtask] Rust toolchain pin contract: PASS (Rust {version}; {consumers} workflow consumers verified)"
    );
    Ok(consumers)
}

pub(crate) fn rust_toolchain_contract(root: &Path) -> Result<()> {
    validate_repository(root)?;
    Ok(())
}

/// Verify, once at canonical check entry, that the process that will run the
/// Rust leaves actually selected the pinned compiler. Rustup resolves the
/// version from `rust-toolchain.toml`; reading `rustup show active-toolchain`
/// and the tool versions reports the compiler in use rather than the contents
/// of the pin file. The root configuration guard runs first, so a config that
/// selects another compiler fails closed before any version probe. The same
/// resolver script backs the hosted bootstrap so there is one definition of
/// "pinned" in both places. This requires Node, but only for `check` groups that
/// compile Rust; direct `cargo fmt`, `cargo test`, and `cargo build` invocations
/// stay Node-free.
const RUST_PIN_VERIFIER: &str = "scripts/rust-pin.mjs";

pub(crate) fn verify_runtime_toolchain(root: &Path) -> Result<()> {
    // Reuse the static guard here, before the Node probe, so groups that compile
    // Rust reject a root configuration that selects another compiler even when
    // the resolver's version probes of the PATH tools would succeed. This is the
    // same TOML-level check, not a second parser or a wider config scan.
    validate_root_overrides(root)?;
    let script = root.join(RUST_PIN_VERIFIER);
    if !script.is_file() {
        return contract_error(format!(
            "canonical Rust toolchain verifier is missing: {RUST_PIN_VERIFIER}"
        ));
    }
    let output = process::capture("node", &[RUST_PIN_VERIFIER, "verify"], root, &[])?;
    if !output.status.success() {
        return Err(format!(
            "Rust toolchain verification failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "rust_toolchain/tests.rs"]
mod tests;
