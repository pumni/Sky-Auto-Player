mod bindings;
mod bun_pin;
mod ci_contracts;
mod hosted_signing;
mod recovery_auth;
mod release_pipeline;
mod release_runner;
mod rust_toolchain;
mod tauri_metadata;
mod trust;
pub(crate) mod workflow;

use crate::{Result, audits, branding, builtin_catalog, process, repo, supply_chain, tauri_bundle};
use serde::Serialize;
use std::path::Path;
use std::time::Instant;

pub(crate) use bindings::{bindings, bindings_generate};

pub(super) fn normalize_source_line_endings(source: &str) -> String {
    source.replace("\r\n", "\n").replace('\r', "\n")
}

pub(crate) fn should_skip_supply_chain(flag: bool, env_val: Option<&str>) -> bool {
    flag || env_val.map(|v| v.trim()) == Some("1")
}

pub(crate) const STATIC_LEAF_CHECKS: &[&str] = &[
    "app-boundaries",
    "docs-integrity",
    "architecture",
    "security",
    "tauri-feature-contract",
    "tauri-locked-build-contract",
    "supply-chain",
    "branding",
    "tauri-config",
    "tauri-build-freshness",
    "builtin-catalog",
    "trust-material",
    "bun-pin",
    "rust-toolchain",
    "ci-control-plane",
    "release-metadata",
    "release-runner",
    "hosted-signing",
    "release-pipeline",
    "packaged-ci",
    "legacy-updater-retirement",
];

pub(crate) const RUST_LEAF_CHECKS: &[&str] = &[
    "builtin-catalog",
    "rust-fmt",
    "rust-clippy",
    "workspace-tests",
    "desktop-no-default-tests",
    "desktop-default-tests",
];

pub(crate) const DESKTOP_LEAF_CHECKS: &[&str] = &[
    "desktop-install",
    "desktop-check",
    "desktop-e2e",
    "desktop-native",
];

pub(crate) const DESKTOP_NATIVE_LEAF_CHECKS: &[&str] = &["desktop-native"];

fn contract_pointer(check_name: &str) -> Option<&'static str> {
    match check_name {
        "app-boundaries" => Some("docs/architecture.md"),
        "docs-integrity" => Some("docs/INDEX.md"),
        "architecture" => Some("docs/architecture.md"),
        "security" => Some("SECURITY.md"),
        "tauri-feature-contract" => Some("docs/architecture.md"),
        "supply-chain" => Some("supply-chain/config.toml"),
        "branding" => Some("branding/README.md"),
        "tauri-config" => Some("apps/desktop/src-tauri/tauri.conf.json"),
        "tauri-build-freshness" => Some("docs/v4-tauri-packaging.md"),
        "builtin-catalog" => Some("docs/architecture.md"),
        "trust-material" => Some("docs/v4-release-authority.md"),
        "bun-pin" => Some(".bun-version"),
        "rust-toolchain" => Some("rust-toolchain.toml"),
        "ci-control-plane" => Some("docs/ci-validation-topology.md"),
        "release-metadata" => Some("docs/distribution-and-update.md"),
        "release-runner" => Some("docs/v4-release-authority.md"),
        "hosted-signing" => Some("docs/v4-release-authority.md"),
        "release-pipeline" => Some("docs/v4-release-authority.md"),
        "packaged-ci" => Some("docs/ci-validation-topology.md"),
        "legacy-updater-retirement" => Some("docs/distribution-and-update.md"),
        "rust-fmt" => Some("rust-toolchain.toml"),
        "rust-clippy" => Some("rust-toolchain.toml"),
        "desktop-install" => Some(".bun-version"),
        "desktop-check" => Some("docs/desktop-tooling.md"),
        "desktop-e2e" => Some("docs/desktop-tooling.md"),
        "desktop-native" => Some("docs/architecture.md"),
        "workspace-tests" => Some("docs/desktop-tooling.md"),
        "desktop-no-default-tests" => Some("docs/desktop-tooling.md"),
        "desktop-default-tests" => Some("docs/desktop-tooling.md"),
        _ => None,
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CheckEntry {
    pub name: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct GroupEntry {
    pub name: String,
    pub status: String,
    pub coverage: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    pub checks: Vec<CheckEntry>,
}

#[derive(Default)]
pub struct CheckSession {
    pub builtin_catalog_verified: bool,
    pub groups: Vec<GroupEntry>,
    current_group: Option<GroupEntry>,
    current_group_started: Option<Instant>,
}

impl CheckSession {
    pub fn start_group(&mut self, name: &'static str, planned_leaves: &[&str]) {
        if self.current_group.is_some() {
            panic!("Cannot start check group '{name}' before finishing the current group");
        }
        eprintln!("[xtask-group] START name={name} planned_leaves={planned_leaves:?}");
        self.current_group = Some(GroupEntry {
            name: name.to_owned(),
            status: "not-run".to_owned(),
            coverage: "not-run".to_owned(),
            duration_ms: None,
            checks: planned_leaves
                .iter()
                .map(|&leaf| CheckEntry {
                    name: leaf.to_owned(),
                    status: "not-run".to_owned(),
                    reason: None,
                    duration_ms: None,
                })
                .collect(),
        });
        self.current_group_started = Some(Instant::now());
    }

    pub fn record_leaf(&mut self, name: &str, status: &str, reason: Option<String>) {
        self.record_leaf_timed(name, status, reason, None);
    }

    fn record_leaf_timed(
        &mut self,
        name: &str,
        status: &str,
        reason: Option<String>,
        duration_ms: Option<u64>,
    ) {
        if let Some(group) = &mut self.current_group {
            if let Some(entry) = group.checks.iter_mut().find(|c| c.name == name) {
                if entry.status != "not-run" {
                    panic!(
                        "Duplicate leaf check execution recorded for '{name}' in group '{}'",
                        group.name
                    );
                }
                entry.status = status.to_owned();
                entry.reason = reason;
                entry.duration_ms = duration_ms;
            } else {
                panic!(
                    "Unexpected unlisted check leaf '{name}' for group '{}'",
                    group.name
                );
            }
        }
    }

    pub fn finish_group(&mut self, execution_result: Result<()>) -> Result<()> {
        if let Some(mut group) = self.current_group.take() {
            group.duration_ms = self
                .current_group_started
                .take()
                .map(|started| started.elapsed().as_millis() as u64);
            let unexecuted: Vec<&str> = group
                .checks
                .iter()
                .filter(|c| c.status == "not-run")
                .map(|c| c.name.as_str())
                .collect();

            let has_any_recorded_leaf = group.checks.iter().any(|check| check.status != "not-run");
            let has_incomplete_or_skipped_leaf = group
                .checks
                .iter()
                .any(|check| !matches!(check.status.as_str(), "passed" | "failed" | "reused"));
            group.coverage = if !has_any_recorded_leaf {
                "not-run".to_owned()
            } else if has_incomplete_or_skipped_leaf {
                "partial".to_owned()
            } else {
                "complete".to_owned()
            };

            if execution_result.is_ok() && !unexecuted.is_empty() {
                group.status = "failed".to_owned();
                let err_msg = format!(
                    "Incomplete check inventory in group '{}': unexecuted leaves: {}",
                    group.name,
                    unexecuted.join(", ")
                );
                eprintln!(
                    "[xtask-group] END name={} execution=failed coverage={} duration_ms={}",
                    group.name,
                    group.coverage,
                    group.duration_ms.unwrap_or_default()
                );
                self.groups.push(group);
                return Err(err_msg.into());
            }

            group.status = if execution_result.is_ok() {
                "passed".to_owned()
            } else {
                "failed".to_owned()
            };
            eprintln!(
                "[xtask-group] END name={} execution={} coverage={} duration_ms={}",
                group.name,
                group.status,
                group.coverage,
                group.duration_ms.unwrap_or_default()
            );
            self.groups.push(group);
        }
        execution_result
    }

    pub fn add_not_run_group(&mut self, name: &'static str, planned_leaves: &[&str]) {
        self.groups.push(GroupEntry {
            name: name.to_owned(),
            status: "not-run".to_owned(),
            coverage: "not-run".to_owned(),
            duration_ms: None,
            checks: planned_leaves
                .iter()
                .map(|&leaf| CheckEntry {
                    name: leaf.to_owned(),
                    status: "not-run".to_owned(),
                    reason: None,
                    duration_ms: None,
                })
                .collect(),
        });
    }
}

#[cfg(test)]
fn run_once_per_check_session(
    completed: &mut bool,
    check: impl FnOnce() -> Result<()>,
) -> Result<bool> {
    if *completed {
        return Ok(false);
    }
    check()?;
    *completed = true;
    Ok(true)
}

fn verify_builtin_catalog(root: &Path, session: &mut CheckSession) -> Result<()> {
    if session.builtin_catalog_verified {
        eprintln!("[xtask-leaf] START name=builtin-catalog execution=reused");
        session.record_leaf(
            "builtin-catalog",
            "reused",
            Some("reused-prior-step".to_owned()),
        );
        eprintln!("[xtask-leaf] END name=builtin-catalog status=reused duration_ms=not-measured");
        println!("Built-in catalog verification: REUSED (already verified in this check session)");
        return Ok(());
    }
    match record_step(session, "builtin-catalog", || {
        builtin_catalog::run(root, "verify", &[])
    }) {
        Ok(()) => {
            session.builtin_catalog_verified = true;
            Ok(())
        }
        Err(e) => Err(e),
    }
}

// Keep production targets separate from the all-features/dev-target lint pass.
// Cargo feature unification would otherwise make test-only consumers visible
// and hide dead production code. Use the shipped profile's cfg settings.
const PRODUCTION_LIBRARY_PACKAGES: &[&str] = &[
    "sky_app_core",
    "sky_dispatch_core",
    "sky_dispatch_win32",
    "sky_native_adapters",
    "sky_player",
    "sky_windows_security",
];

fn check_production_rust(root: &Path) -> Result<()> {
    for package in PRODUCTION_LIBRARY_PACKAGES {
        process::run_development_cargo(
            &[
                "clippy",
                "--manifest-path",
                "Cargo.toml",
                "-p",
                package,
                "--lib",
                "--no-default-features",
                "--profile",
                "dist",
                "--locked",
                "--",
                "-D",
                "warnings",
            ],
            root,
            &[],
        )?;
    }
    process::run_development_cargo(
        &[
            "clippy",
            "--manifest-path",
            "Cargo.toml",
            "-p",
            "sky_xtask",
            "--bin",
            "xtask",
            "--no-default-features",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
        root,
        &[],
    )
}

fn check_desktop_native(root: &Path) -> Result<()> {
    const NATIVE_TAURI_CONFIG: &str = r#"{"build":{"frontendDist":null}}"#;
    let native_env = [("TAURI_CONFIG", NATIVE_TAURI_CONFIG)];
    // Check both development-runtime and packaged production configurations
    // without tauri-test, test-support, or dev targets.
    process::run_development_cargo(
        &[
            "clippy",
            "--manifest-path",
            "Cargo.toml",
            "-p",
            "sky_desktop_shell",
            "--lib",
            "--bin",
            "sky_desktop_shell",
            "--no-default-features",
            "--features",
            "desktop-runtime",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
        root,
        &native_env,
    )?;
    process::run_development_cargo(
        &[
            "clippy",
            "--manifest-path",
            "Cargo.toml",
            "-p",
            "sky_desktop_shell",
            "--lib",
            "--bin",
            "sky_desktop_shell",
            "--no-default-features",
            "--features",
            "desktop-runtime,packaged-assets",
            "--profile",
            "dist",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
        root,
        &native_env,
    )?;
    process::run_development_cargo(
        &[
            "check",
            "--manifest-path",
            "Cargo.toml",
            "-p",
            "sky_desktop_shell",
            "--all-features",
            "--locked",
        ],
        root,
        &native_env,
    )?;
    bindings::bindings_with_env(&native_env)
}

const RUST_TEST_THREAD_CAP: usize = 2;

fn bounded_rust_test_threads(available: usize) -> usize {
    available.clamp(1, RUST_TEST_THREAD_CAP)
}

fn rust_test_thread_count() -> usize {
    bounded_rust_test_threads(
        std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get),
    )
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct GitObservation {
    pub head: Option<String>,
    pub tree: Option<String>,
    pub status: String, // "clean", "dirty", or "unknown"
}

pub(crate) fn is_valid_hex_40(s: &str) -> bool {
    s.len() == 40 && s.chars().all(|c| c.is_ascii_hexdigit())
}

pub fn observe_git_state(root: &Path) -> GitObservation {
    let head = match std::process::Command::new("git")
        .args(["rev-parse", "--verify", "HEAD"])
        .current_dir(root)
        .output()
    {
        Ok(out) if out.status.success() => {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if is_valid_hex_40(&s) { Some(s) } else { None }
        }
        _ => None,
    };

    let tree = match std::process::Command::new("git")
        .args(["rev-parse", "--verify", "HEAD^{tree}"])
        .current_dir(root)
        .output()
    {
        Ok(out) if out.status.success() => {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if is_valid_hex_40(&s) { Some(s) } else { None }
        }
        _ => None,
    };

    let status = match std::process::Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=all"])
        .current_dir(root)
        .output()
    {
        Ok(out) if out.status.success() => {
            if out.stdout.is_empty() {
                "clean".to_owned()
            } else {
                "dirty".to_owned()
            }
        }
        _ => "unknown".to_owned(),
    };

    GitObservation { head, tree, status }
}

pub fn evaluate_source_observation(
    start: &GitObservation,
    end: &GitObservation,
) -> (&'static str, String) {
    let start_head_valid = start.head.as_deref().is_some_and(is_valid_hex_40);
    let start_tree_valid = start.tree.as_deref().is_some_and(is_valid_hex_40);
    let end_head_valid = end.head.as_deref().is_some_and(is_valid_hex_40);
    let end_tree_valid = end.tree.as_deref().is_some_and(is_valid_hex_40);

    if !start_head_valid
        || !start_tree_valid
        || !end_head_valid
        || !end_tree_valid
        || start.status == "unknown"
        || end.status == "unknown"
    {
        return ("unknown", "unqualified-unknown-source".to_owned());
    }

    if start.status == "dirty" || end.status == "dirty" {
        return ("dirty", "unqualified-dirty-working-tree".to_owned());
    }

    if start.head != end.head || start.tree != end.tree {
        return (
            "changed-head-or-tree",
            format!(
                "unqualified-changed-head-or-tree:{}-to-{}",
                start.head.as_deref().unwrap_or("none"),
                end.head.as_deref().unwrap_or("none")
            ),
        );
    }

    let head = start.head.clone().unwrap();
    ("clean", head)
}

fn parse_desktop_browser_skip(value: Option<&str>) -> Result<bool> {
    match value.map(str::trim) {
        None | Some("0") => Ok(false),
        Some(value) if value.eq_ignore_ascii_case("false") => Ok(false),
        Some("1") => Ok(true),
        Some(value) if value.eq_ignore_ascii_case("true") => Ok(true),
        Some(_) => Err(
            "SKY_DESKTOP_SKIP_BROWSER must be absent, 0/false, or 1/true"
                .to_owned()
                .into(),
        ),
    }
}

fn desktop_browser_skip_from_env() -> Result<bool> {
    let value = match std::env::var("SKY_DESKTOP_SKIP_BROWSER") {
        Ok(value) => Some(value),
        Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(_)) => {
            return Err("SKY_DESKTOP_SKIP_BROWSER is not valid Unicode".into());
        }
    };
    parse_desktop_browser_skip(value.as_deref())
}

fn build_preflight_result(
    result: Result<bool>,
    duration_ms: u64,
) -> (bool, serde_json::Value, Option<String>) {
    match result {
        Ok(skip) => (
            skip,
            serde_json::json!({
                "status": "passed",
                "desktop_browser": if skip { "skip" } else { "run" },
                "duration_ms": duration_ms
            }),
            None,
        ),
        Err(error) => (
            false,
            serde_json::json!({
                "status": "failed",
                "desktop_browser": "invalid",
                "duration_ms": duration_ms,
                "reason": "invalid-desktop-browser-skip-setting"
            }),
            Some(error.to_string()),
        ),
    }
}

/// Groups whose leaves compile Rust. The runtime compiler check runs once here,
/// before any leaf, so a conflicting selection fails the whole invocation instead
/// of surfacing midway. `static` is a source-only contract and skips the
/// compiler probe, so an already-built `xtask` can run it without a compiler.
fn group_compiles_rust(group: &str) -> bool {
    matches!(group, "all" | "rust" | "desktop" | "desktop-native")
}

fn build_preflight(
    browser: Result<bool>,
    toolchain: Option<Result<()>>,
    duration_ms: u64,
) -> (bool, serde_json::Value, Option<String>) {
    let (skip_browser, mut preflight, mut error) = build_preflight_result(browser, duration_ms);
    let toolchain_status = match toolchain {
        None => "source-only",
        Some(Ok(())) => "passed",
        Some(Err(_)) => "failed",
    };
    if let Some(object) = preflight.as_object_mut() {
        object.insert("rust_toolchain".to_owned(), toolchain_status.into());
    }
    if error.is_none()
        && let Some(Err(toolchain_error)) = toolchain
    {
        // Keep toolchain names out of the serialized summary; the verifier's
        // stderr already carries the exact conflicting value for the operator.
        eprintln!("[xtask-preflight] Rust toolchain rejected: {toolchain_error}");
        if let Some(object) = preflight.as_object_mut() {
            object.insert("status".to_owned(), "failed".into());
            object.insert(
                "reason".to_owned(),
                "rust-toolchain-verification-failed".into(),
            );
        }
        error = Some(toolchain_error.to_string());
    }
    (skip_browser, preflight, error)
}

fn add_requested_groups_not_run(group: &str, session: &mut CheckSession) {
    match group {
        "static" => session.add_not_run_group("group-static", STATIC_LEAF_CHECKS),
        "rust" => session.add_not_run_group("group-rust", RUST_LEAF_CHECKS),
        "desktop" => session.add_not_run_group("group-desktop", DESKTOP_LEAF_CHECKS),
        "desktop-native" => {
            session.add_not_run_group("group-desktop-native", DESKTOP_NATIVE_LEAF_CHECKS)
        }
        "all" => {
            session.add_not_run_group("group-static", STATIC_LEAF_CHECKS);
            session.add_not_run_group("group-rust", RUST_LEAF_CHECKS);
            session.add_not_run_group("group-desktop", DESKTOP_LEAF_CHECKS);
        }
        _ => (),
    }
}

fn summary_coverage(source_status: &str, groups: &[GroupEntry]) -> &'static str {
    if source_status != "clean" {
        return "unknown";
    }
    if groups.is_empty() || groups.iter().all(|group| group.coverage == "not-run") {
        return "not-run";
    }
    if groups.iter().any(|group| group.coverage != "complete") {
        return "partial";
    }
    "complete"
}

struct SummarySource<'a> {
    identity: String,
    status: &'static str,
    start: &'a GitObservation,
    end: &'a GitObservation,
}

impl<'a> SummarySource<'a> {
    fn observe(start: &'a GitObservation, end: &'a GitObservation) -> Self {
        let (status, identity) = evaluate_source_observation(start, end);
        Self {
            identity,
            status,
            start,
            end,
        }
    }
}

fn build_summary_json(
    group: &str,
    execution_status: &str,
    duration_ms: u64,
    source: &SummarySource<'_>,
    preflight: &serde_json::Value,
    groups: &[GroupEntry],
) -> serde_json::Value {
    serde_json::json!({
        "schema_version": 1,
        "group": group,
        "status": execution_status,
        "coverage": summary_coverage(source.status, groups),
        "duration_ms": duration_ms,
        "source_identity": source.identity,
        "source": {
            "start": source.start,
            "end": source.end,
            "overall_status": source.status
        },
        "preflight": preflight,
        "groups": groups,
        "unlisted_checks": "not-run or outside requested group",
        "merge_readiness": "not assessed"
    })
}

pub fn run(group: &str, skip_supply_chain: bool, json_summary: bool) -> Result<()> {
    let root = repo::root();
    let start_obs = if json_summary {
        Some(observe_git_state(&root))
    } else {
        None
    };
    let start_instant = std::time::Instant::now();
    eprintln!("[xtask-preflight] START name=desktop-browser-skip-config");
    let preflight_started = Instant::now();
    let browser_skip = desktop_browser_skip_from_env();
    let toolchain = if browser_skip.is_ok() && group_compiles_rust(group) {
        eprintln!("[xtask-preflight] START name=rust-toolchain-runtime");
        Some(rust_toolchain::verify_runtime_toolchain(&root))
    } else {
        None
    };
    let preflight_duration_ms = preflight_started.elapsed().as_millis() as u64;

    let mut session = CheckSession::default();
    let (skip_browser, preflight, preflight_error) =
        build_preflight(browser_skip, toolchain, preflight_duration_ms);
    eprintln!(
        "[xtask-preflight] END status={} desktop_browser={} rust_toolchain={} duration_ms={preflight_duration_ms}",
        preflight["status"].as_str().unwrap_or("unknown"),
        preflight["desktop_browser"].as_str().unwrap_or("unknown"),
        preflight["rust_toolchain"].as_str().unwrap_or("unknown")
    );

    let result = if let Some(error) = preflight_error {
        add_requested_groups_not_run(group, &mut session);
        eprintln!("[xtask-preflight] failed: {error}");
        Err(error.into())
    } else {
        dispatch_checks(
            group,
            skip_supply_chain,
            skip_browser,
            &mut session,
            &CHECK_OPERATIONS,
        )
    };

    let elapsed_ms = start_instant.elapsed().as_millis() as u64;

    if json_summary {
        let start = start_obs.unwrap();
        let end = observe_git_state(&root);
        let source = SummarySource::observe(&start, &end);
        let summary = build_summary_json(
            group,
            if result.is_ok() { "passed" } else { "failed" },
            elapsed_ms,
            &source,
            &preflight,
            &session.groups,
        );
        println!("[xtask-summary] {summary}");
    }
    result
}

fn record_step(
    session: &mut CheckSession,
    name: &'static str,
    check: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let started = Instant::now();
    eprintln!("[xtask-leaf] START name={name}");
    let result = check();
    let duration_ms = started.elapsed().as_millis() as u64;
    match result {
        Ok(()) => {
            session.record_leaf_timed(name, "passed", None, Some(duration_ms));
            eprintln!("[xtask-leaf] END name={name} status=passed duration_ms={duration_ms}");
            Ok(())
        }
        Err(error) => {
            let error_msg = error.to_string();
            eprintln!("[xtask-failure] check: {name}");
            eprintln!("  cause: {error_msg}");
            if let Some(ptr) = contract_pointer(name) {
                eprintln!("  contract pointer: {ptr}");
            }
            let reason_code = match contract_pointer(name) {
                Some(ptr) => format!("check-failed: {ptr}"),
                None => "check-failed".to_owned(),
            };
            session.record_leaf_timed(name, "failed", Some(reason_code), Some(duration_ms));
            eprintln!("[xtask-leaf] END name={name} status=failed duration_ms={duration_ms}");
            Err(error)
        }
    }
}

fn record_skipped_leaf(session: &mut CheckSession, name: &str, reason: &'static str) {
    session.record_leaf(name, "skipped", Some(reason.to_owned()));
    eprintln!("[xtask-leaf] SKIP name={name} reason={reason}");
}

type DesktopCommand<'a> = dyn Fn(&str, &[&str], &Path, &[(&str, &str)]) -> Result<()> + 'a;

struct CheckOperations<'a> {
    static_group: fn(bool, &mut CheckSession) -> Result<()>,
    rust_group: fn(&mut CheckSession) -> Result<()>,
    desktop_command: &'a DesktopCommand<'a>,
    desktop_native: &'a dyn Fn(&Path) -> Result<()>,
}

const CHECK_OPERATIONS: CheckOperations<'static> = CheckOperations {
    static_group: run_static_group,
    rust_group: run_rust_group,
    desktop_command: &process::run_development_streaming,
    desktop_native: &check_desktop_native,
};

fn dispatch_checks(
    group: &str,
    skip_supply_chain: bool,
    skip_browser: bool,
    session: &mut CheckSession,
    operations: &CheckOperations<'_>,
) -> Result<()> {
    match group {
        "static" => {
            session.start_group("group-static", STATIC_LEAF_CHECKS);
            let res = (operations.static_group)(skip_supply_chain, session);
            session.finish_group(res)
        }
        "rust" => {
            session.start_group("group-rust", RUST_LEAF_CHECKS);
            let res = (operations.rust_group)(session);
            session.finish_group(res)
        }
        "desktop-native" => {
            session.start_group("group-desktop-native", DESKTOP_NATIVE_LEAF_CHECKS);
            let root = repo::root();
            let res = record_step(session, "desktop-native", || {
                (operations.desktop_native)(&root)
            });
            session.finish_group(res)
        }
        "desktop" => {
            session.start_group("group-desktop", DESKTOP_LEAF_CHECKS);
            let res = (|| -> Result<()> {
                let root = repo::root();
                record_step(session, "desktop-install", || {
                    (operations.desktop_command)(
                        "bun",
                        &["install", "--frozen-lockfile"],
                        &root.join("apps/desktop"),
                        &[],
                    )
                })?;
                record_step(session, "desktop-check", || {
                    (operations.desktop_command)(
                        "bun",
                        &["run", "check"],
                        &root.join("apps/desktop"),
                        &[],
                    )
                })?;
                if !skip_browser {
                    record_step(session, "desktop-e2e", || {
                        (operations.desktop_command)(
                            "bun",
                            &["run", "test:e2e"],
                            &root.join("apps/desktop"),
                            &[],
                        )
                    })?;
                } else {
                    record_skipped_leaf(session, "desktop-e2e", "explicit-desktop-browser-skip");
                    println!("[xtask] desktop browser E2E: SKIP (explicitly requested)");
                }
                record_step(session, "desktop-native", || {
                    (operations.desktop_native)(&root)
                })?;
                Ok(())
            })();
            session.finish_group(res)
        }
        "all" => {
            session.start_group("group-static", STATIC_LEAF_CHECKS);
            let static_res = (operations.static_group)(skip_supply_chain, session);
            let static_res = session.finish_group(static_res);
            if let Err(e) = static_res {
                session.add_not_run_group("group-rust", RUST_LEAF_CHECKS);
                session.add_not_run_group("group-desktop", DESKTOP_LEAF_CHECKS);
                return Err(e);
            }

            session.start_group("group-rust", RUST_LEAF_CHECKS);
            let rust_res = (operations.rust_group)(session);
            let rust_res = session.finish_group(rust_res);
            if let Err(e) = rust_res {
                session.add_not_run_group("group-desktop", DESKTOP_LEAF_CHECKS);
                return Err(e);
            }

            dispatch_checks(
                "desktop",
                skip_supply_chain,
                skip_browser,
                session,
                operations,
            )
        }
        other => Err(format!("unknown check group: {other}").into()),
    }
}

fn run_static_group(skip_supply_chain: bool, session: &mut CheckSession) -> Result<()> {
    let root = repo::root();
    let env_val = std::env::var("SKY_CHECK_SKIP_SUPPLY_CHAIN").ok();
    let skip_supply_chain = should_skip_supply_chain(skip_supply_chain, env_val.as_deref());

    record_step(session, "app-boundaries", || {
        audits::app_boundaries::run(&root)
    })?;
    record_step(session, "docs-integrity", || {
        audits::docs_integrity::run(&root)
    })?;
    record_step(session, "architecture", || audits::architecture::run(&root))?;
    record_step(session, "security", || audits::security::run(&root))?;
    record_step(session, "tauri-feature-contract", || {
        tauri_metadata::tauri_feature_contract(&root)
    })?;
    record_step(session, "tauri-locked-build-contract", || {
        tauri_metadata::tauri_locked_build_contract(&root)
    })?;
    if !skip_supply_chain {
        record_step(session, "supply-chain", || supply_chain::run(None))?;
    } else {
        record_skipped_leaf(
            session,
            "supply-chain",
            "verified-by-dedicated-hosted-gate-or-explicit-skip",
        );
        println!("[xtask] Rust dependency checks: SKIP (dedicated hosted gate or explicit skip)");
    }
    record_step(session, "branding", || branding::validate(&root))?;
    record_step(session, "tauri-config", || {
        tauri_bundle::validate_config(&root)
    })?;
    record_step(session, "tauri-build-freshness", || {
        tauri_metadata::tauri_build_freshness_contract(&root)
    })?;
    verify_builtin_catalog(&root, session)?;
    record_step(session, "trust-material", || {
        trust::v4_trust_material_contract(&root)
    })?;
    record_step(session, "bun-pin", || bun_pin::bun_pin_contract(&root))?;
    record_step(session, "rust-toolchain", || {
        rust_toolchain::rust_toolchain_contract(&root)
    })?;
    record_step(session, "ci-control-plane", || {
        ci_contracts::ci_control_plane_contract(&root)
    })?;
    record_step(session, "release-metadata", || {
        tauri_metadata::release_metadata_contract(&root)
    })?;
    record_step(session, "release-runner", || {
        release_runner::release_runner_contract(&root)
    })?;
    record_step(session, "hosted-signing", || {
        hosted_signing::hosted_v4_signing_workflow_contract(&root)
    })?;
    record_step(session, "release-pipeline", || {
        release_pipeline::v4_release_pipeline_contract(&root)
    })?;
    record_step(session, "packaged-ci", || {
        ci_contracts::packaged_ci_contract(&root)
    })?;
    record_step(session, "legacy-updater-retirement", || {
        tauri_metadata::v4_legacy_updater_retirement(&root)
    })?;
    Ok(())
}

fn run_rust_group(session: &mut CheckSession) -> Result<()> {
    let root = repo::root();
    verify_builtin_catalog(&root, session)?;
    let test_threads = rust_test_thread_count().to_string();
    let test_thread_arg = format!("--test-threads={test_threads}");
    let test_args = ["--", test_thread_arg.as_str(), "--skip", "export_bindings_"];
    let test_env = [("CARGO_TARGET_DIR", "target/check-all-rust-tests")];

    record_step(session, "rust-fmt", || {
        process::run_development_cargo(
            &[
                "fmt",
                "--manifest-path",
                "Cargo.toml",
                "--all",
                "--",
                "--check",
            ],
            &root,
            &[],
        )
    })?;

    record_step(session, "rust-clippy", || {
        check_production_rust(&root)?;
        process::run_development_cargo(
            &[
                "clippy",
                "--manifest-path",
                "Cargo.toml",
                "--workspace",
                "--all-targets",
                "--all-features",
                "--locked",
                "--",
                "-D",
                "warnings",
            ],
            &root,
            &[],
        )
    })?;

    record_step(session, "workspace-tests", || {
        process::run_development_cargo(
            &[
                "test",
                "--manifest-path",
                "Cargo.toml",
                "--workspace",
                "--all-features",
                "--locked",
                test_args[0],
                test_args[1],
                test_args[2],
                test_args[3],
            ],
            &root,
            &test_env,
        )
    })?;

    record_step(session, "desktop-no-default-tests", || {
        process::run_development_cargo(
            &[
                "test",
                "--manifest-path",
                "Cargo.toml",
                "-p",
                "sky_desktop_shell",
                "--lib",
                "--no-default-features",
                "--features",
                "tauri-test",
                "--locked",
                test_args[0],
                test_args[1],
                test_args[2],
                test_args[3],
            ],
            &root,
            &test_env,
        )
    })?;

    record_step(session, "desktop-default-tests", || {
        process::run_development_cargo(
            &[
                "test",
                "--manifest-path",
                "Cargo.toml",
                "-p",
                "sky_desktop_shell",
                "--lib",
                "--features",
                "tauri-test",
                "--locked",
                test_args[0],
                test_args[1],
                test_args[2],
                test_args[3],
            ],
            &root,
            &test_env,
        )
    })?;

    Ok(())
}

#[cfg(test)]
#[path = "checks/tests.rs"]
mod tests;
