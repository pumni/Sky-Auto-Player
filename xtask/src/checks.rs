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
mod workflow;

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
        process::run_development_streaming(
            "cargo",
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
    process::run_development_streaming(
        "cargo",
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
    process::run_development_streaming(
        "cargo",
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
    process::run_development_streaming(
        "cargo",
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
    process::run_development_streaming(
        "cargo",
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
    let preflight_duration_ms = preflight_started.elapsed().as_millis() as u64;

    let mut session = CheckSession::default();
    let (skip_browser, preflight, preflight_error) =
        build_preflight_result(browser_skip, preflight_duration_ms);
    eprintln!(
        "[xtask-preflight] END status={} desktop_browser={} duration_ms={preflight_duration_ms}",
        preflight["status"].as_str().unwrap_or("unknown"),
        preflight["desktop_browser"].as_str().unwrap_or("unknown")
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
        process::run_development_streaming(
            "cargo",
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
        process::run_development_streaming(
            "cargo",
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
        process::run_development_streaming(
            "cargo",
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
        process::run_development_streaming(
            "cargo",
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
        process::run_development_streaming(
            "cargo",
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
mod tests {
    use super::*;

    #[test]
    fn desktop_dispatch_owns_commands_and_reports_coverage() {
        use std::cell::RefCell;

        let calls = RefCell::new(Vec::new());
        let root = repo::root();
        let install: &[&str] = &["bun", "install", "--frozen-lockfile"];
        let check: &[&str] = &["bun", "run", "check"];
        let e2e: &[&str] = &["bun", "run", "test:e2e"];
        let native: &[&str] = &["desktop-native"];
        for (group, skip, fail, expected_calls, expected_groups, expected_leaves) in [
            (
                "desktop-native",
                false,
                false,
                vec![native],
                vec!["group-desktop-native"],
                vec![("desktop-native", "passed")],
            ),
            (
                "desktop",
                false,
                false,
                vec![install, check, e2e, native],
                vec!["group-desktop"],
                vec![
                    ("desktop-install", "passed"),
                    ("desktop-check", "passed"),
                    ("desktop-e2e", "passed"),
                    ("desktop-native", "passed"),
                ],
            ),
            (
                "all",
                true,
                false,
                vec![install, check, native],
                vec!["group-static", "group-rust", "group-desktop"],
                vec![
                    ("desktop-install", "passed"),
                    ("desktop-check", "passed"),
                    ("desktop-e2e", "skipped"),
                    ("desktop-native", "passed"),
                ],
            ),
            (
                "desktop",
                false,
                true,
                vec![install, check],
                vec!["group-desktop"],
                vec![
                    ("desktop-install", "passed"),
                    ("desktop-check", "failed"),
                    ("desktop-e2e", "not-run"),
                    ("desktop-native", "not-run"),
                ],
            ),
        ] {
            let operations = CheckOperations {
                static_group: |skip, session| {
                    assert!(!skip);
                    for name in STATIC_LEAF_CHECKS {
                        session.record_leaf(name, "passed", None);
                    }
                    Ok(())
                },
                rust_group: |session| {
                    for name in RUST_LEAF_CHECKS {
                        session.record_leaf(name, "passed", None);
                    }
                    Ok(())
                },
                desktop_command: &|program, args, cwd, env| {
                    assert_eq!(cwd, root.join("apps/desktop"));
                    assert!(env.is_empty());
                    let argv = std::iter::once(program).chain(args.iter().copied());
                    let failed = fail && argv.clone().eq(check.iter().copied());
                    calls
                        .borrow_mut()
                        .push(argv.map(str::to_owned).collect::<Vec<_>>());
                    if failed {
                        Err("injected desktop check failure".into())
                    } else {
                        Ok(())
                    }
                },
                desktop_native: &|cwd| {
                    assert_eq!(cwd, root);
                    calls.borrow_mut().push(vec!["desktop-native".to_owned()]);
                    Ok(())
                },
            };
            let mut session = CheckSession::default();
            assert_eq!(
                dispatch_checks(group, false, skip, &mut session, &operations).is_err(),
                fail
            );
            let calls = calls.take();
            let calls = calls
                .iter()
                .map(|argv| argv.iter().map(String::as_str).collect::<Vec<_>>())
                .collect::<Vec<_>>();
            assert_eq!(calls, expected_calls);
            assert_eq!(
                session
                    .groups
                    .iter()
                    .map(|group| group.name.as_str())
                    .collect::<Vec<_>>(),
                expected_groups
            );
            let desktop = session.groups.last().unwrap();
            assert_eq!(
                desktop
                    .checks
                    .iter()
                    .map(|leaf| (leaf.name.as_str(), leaf.status.as_str()))
                    .collect::<Vec<_>>(),
                expected_leaves
            );
            if skip {
                assert_eq!(
                    desktop.checks[2].reason.as_deref(),
                    Some("explicit-desktop-browser-skip")
                );
            }
        }
    }

    #[test]
    fn rust_test_worker_count_is_bounded_to_two_and_never_zero() {
        assert_eq!(bounded_rust_test_threads(0), 1);
        assert_eq!(bounded_rust_test_threads(1), 1);
        assert_eq!(bounded_rust_test_threads(2), 2);
        assert_eq!(bounded_rust_test_threads(12), 2);
    }

    #[test]
    fn static_check_inventory_includes_locked_tauri_builder_contract() {
        assert!(STATIC_LEAF_CHECKS.contains(&"tauri-locked-build-contract"));
    }

    #[test]
    fn check_session_reuses_only_a_successful_verification() {
        let mut completed = false;
        let attempts = std::cell::Cell::new(0);

        assert!(
            run_once_per_check_session(&mut completed, || {
                attempts.set(attempts.get() + 1);
                Ok(())
            })
            .unwrap()
        );
        assert!(
            !run_once_per_check_session(&mut completed, || {
                attempts.set(attempts.get() + 1);
                Ok(())
            })
            .unwrap()
        );
        assert_eq!(attempts.get(), 1);

        let mut independent_session = CheckSession::default();
        assert!(
            run_once_per_check_session(&mut independent_session.builtin_catalog_verified, || {
                attempts.set(attempts.get() + 1);
                Ok(())
            })
            .unwrap()
        );
        assert_eq!(attempts.get(), 2);
    }

    #[test]
    fn failed_check_session_verification_is_retried() {
        let mut completed = false;
        let failed = run_once_per_check_session(&mut completed, || {
            Err(std::io::Error::other("fixture failure").into())
        });
        assert!(failed.is_err());
        assert!(!completed);

        assert!(run_once_per_check_session(&mut completed, || Ok(())).unwrap());
        assert!(completed);
    }

    #[test]
    fn should_skip_supply_chain_fails_closed() {
        assert!(!should_skip_supply_chain(false, None));
        assert!(should_skip_supply_chain(true, None));
        assert!(should_skip_supply_chain(true, Some("0")));
        assert!(should_skip_supply_chain(true, Some("false")));
        assert!(should_skip_supply_chain(false, Some("1")));
        assert!(should_skip_supply_chain(false, Some(" 1 ")));
        assert!(!should_skip_supply_chain(false, Some("0")));
        assert!(!should_skip_supply_chain(false, Some("false")));
        assert!(!should_skip_supply_chain(false, Some("FALSE")));
        assert!(!should_skip_supply_chain(false, Some("true")));
        assert!(!should_skip_supply_chain(false, Some("")));
        assert!(!should_skip_supply_chain(false, Some("yes")));
        assert!(!should_skip_supply_chain(false, Some("2")));
    }

    #[test]
    fn check_session_records_leaves_failures_and_not_run() {
        let mut session = CheckSession::default();
        session.start_group("group-test", &["step-a", "step-b", "step-c"]);

        assert!(record_step(&mut session, "step-a", || Ok(())).is_ok());
        let fail = record_step(&mut session, "step-b", || Err("injected error".into()));
        assert!(fail.is_err());
        let _ = session.finish_group(fail);

        let group = &session.groups[0];
        assert_eq!(group.name, "group-test");
        assert_eq!(group.status, "failed");
        assert_eq!(group.checks.len(), 3);

        assert_eq!(group.checks[0].name, "step-a");
        assert_eq!(group.checks[0].status, "passed");

        assert_eq!(group.checks[1].name, "step-b");
        assert_eq!(group.checks[1].status, "failed");
        assert_eq!(group.checks[1].reason.as_deref(), Some("check-failed"));

        assert_eq!(group.checks[2].name, "step-c");
        assert_eq!(group.checks[2].status, "not-run");
    }

    #[test]
    fn check_session_summary_schema_free_of_secrets_and_absolute_paths() {
        let mut session = CheckSession::default();
        session.start_group("group-static", STATIC_LEAF_CHECKS);

        // Inject failure containing absolute path and secret credentials
        let sensitive_err = "failed at C:\\Users\\Administrator\\secret_token\\private.key with password=SuperSecret123!";
        let _ = record_step(&mut session, "app-boundaries", || Err(sensitive_err.into()));
        session.record_leaf(
            "supply-chain",
            "skipped",
            Some("supply-chain-skipped".to_owned()),
        );
        let _ = session.finish_group(Err("sensitive error".into()));

        let json = serde_json::to_string(&session.groups).unwrap();
        assert!(!json.contains("Administrator"));
        assert!(!json.contains("secret_token"));
        assert!(!json.contains("SuperSecret123"));
        assert!(!json.contains("C:\\"));
        assert!(!json.contains("D:\\"));
        assert!(json.contains("group-static"));
        assert!(json.contains("app-boundaries"));
        assert!(json.contains("check-failed: docs/architecture.md"));
        assert!(json.contains("supply-chain"));
        assert!(json.contains("supply-chain-skipped"));
    }

    #[test]
    fn verify_builtin_catalog_failure_is_recorded_as_failed() {
        let mut session = CheckSession::default();
        session.start_group("group-rust", RUST_LEAF_CHECKS);

        // Simulate catalog verify failure
        let res = record_step(&mut session, "builtin-catalog", || {
            Err("corrupted catalog manifest".into())
        });
        assert!(res.is_err());
        let _ = session.finish_group(res);

        let group = &session.groups[0];
        let catalog_check = group
            .checks
            .iter()
            .find(|c| c.name == "builtin-catalog")
            .unwrap();
        assert_eq!(catalog_check.status, "failed");
        assert_eq!(
            catalog_check.reason.as_deref(),
            Some("check-failed: docs/architecture.md")
        );
    }

    #[test]
    #[should_panic(expected = "Unexpected unlisted check leaf 'unknown-check'")]
    fn record_leaf_rejects_unlisted_check_leaf() {
        let mut session = CheckSession::default();
        session.start_group("group-test", &["step-a"]);
        session.record_leaf("unknown-check", "passed", None);
    }

    #[test]
    fn observe_git_state_distinguishes_clean_and_dirty() {
        let temp = temp_dir_fixture("git-observation-test");
        let _ = std::process::Command::new("git")
            .args(["init"])
            .current_dir(&temp)
            .output();
        let _ = std::process::Command::new("git")
            .args(["config", "user.name", "Test"])
            .current_dir(&temp)
            .output();
        let _ = std::process::Command::new("git")
            .args(["config", "user.email", "test@example.invalid"])
            .current_dir(&temp)
            .output();

        let initial_file = temp.join("init.txt");
        std::fs::write(&initial_file, "initial").unwrap();
        let _ = std::process::Command::new("git")
            .args(["add", "."])
            .current_dir(&temp)
            .output();
        let _ = std::process::Command::new("git")
            .args(["commit", "-m", "initial commit"])
            .current_dir(&temp)
            .output();

        let clean_obs = observe_git_state(&temp);
        assert_eq!(clean_obs.status, "clean");
        assert!(clean_obs.head.is_some());
        assert!(clean_obs.tree.is_some());

        // Create dirty working tree change
        let dirty_file = temp.join("dirty.txt");
        std::fs::write(&dirty_file, "uncommitted").unwrap();

        let dirty_obs = observe_git_state(&temp);
        assert_eq!(dirty_obs.status, "dirty");

        std::fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn contract_pointers_defined_for_critical_checks() {
        assert_eq!(
            contract_pointer("app-boundaries"),
            Some("docs/architecture.md")
        );
        assert_eq!(contract_pointer("security"), Some("SECURITY.md"));
        assert_eq!(
            contract_pointer("desktop-native"),
            Some("docs/architecture.md")
        );
        assert_eq!(
            contract_pointer("desktop-e2e"),
            Some("docs/desktop-tooling.md")
        );
        assert_eq!(
            contract_pointer("workspace-tests"),
            Some("docs/desktop-tooling.md")
        );
        assert_eq!(
            contract_pointer("desktop-no-default-tests"),
            Some("docs/desktop-tooling.md")
        );
    }

    #[test]
    #[should_panic(expected = "Duplicate leaf check execution recorded for 'step-a'")]
    fn record_leaf_rejects_duplicate_execution() {
        let mut session = CheckSession::default();
        session.start_group("group-test", &["step-a"]);
        session.record_leaf("step-a", "passed", None);
        session.record_leaf("step-a", "passed", None);
    }

    #[test]
    fn finish_group_fails_if_unexecuted_leaves_remain() {
        let mut session = CheckSession::default();
        session.start_group("group-test", &["step-a", "step-b"]);
        session.record_leaf("step-a", "passed", None);
        // step-b is left not-run; even if caller passed Ok(()), finish_group must return Err
        let res = session.finish_group(Ok(()));
        assert!(
            res.is_err(),
            "finish_group must return Err when unexecuted leaves remain"
        );
        assert_eq!(session.groups[0].status, "failed");
    }

    #[test]
    fn evaluate_source_observation_distinguishes_honest_states() {
        let sha1 = "0123456789abcdef0123456789abcdef01234567".to_string();
        let tree1 = "fedcba9876543210fedcba9876543210fedcba98".to_string();
        let sha2 = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string();

        let clean_a = GitObservation {
            head: Some(sha1.clone()),
            tree: Some(tree1.clone()),
            status: "clean".to_string(),
        };
        let clean_b = clean_a.clone();
        let (status, ident) = evaluate_source_observation(&clean_a, &clean_b);
        assert_eq!(status, "clean");
        assert_eq!(ident, sha1);

        // Dirty start or end
        let dirty = GitObservation {
            head: Some(sha1.clone()),
            tree: Some(tree1.clone()),
            status: "dirty".to_string(),
        };
        let (status, ident) = evaluate_source_observation(&clean_a, &dirty);
        assert_eq!(status, "dirty");
        assert_eq!(ident, "unqualified-dirty-working-tree");

        // Changed HEAD
        let changed = GitObservation {
            head: Some(sha2.clone()),
            tree: Some(tree1.clone()),
            status: "clean".to_string(),
        };
        let (status, ident) = evaluate_source_observation(&clean_a, &changed);
        assert_eq!(status, "changed-head-or-tree");
        assert!(ident.contains(&sha1));
        assert!(ident.contains(&sha2));

        // Invalid 40-char SHA or unknown
        let invalid = GitObservation {
            head: Some("short-sha".to_string()),
            tree: Some(tree1.clone()),
            status: "clean".to_string(),
        };
        let (status, ident) = evaluate_source_observation(&invalid, &clean_a);
        assert_eq!(status, "unknown");
        assert_eq!(ident, "unqualified-unknown-source");
    }

    #[test]
    fn desktop_browser_skip_setting_accepts_only_documented_boolean_values() {
        assert!(!parse_desktop_browser_skip(None).unwrap());
        assert!(!parse_desktop_browser_skip(Some("0")).unwrap());
        assert!(!parse_desktop_browser_skip(Some(" false ")).unwrap());
        assert!(!parse_desktop_browser_skip(Some("FALSE")).unwrap());
        assert!(parse_desktop_browser_skip(Some("1")).unwrap());
        assert!(parse_desktop_browser_skip(Some(" true ")).unwrap());
        assert!(parse_desktop_browser_skip(Some("TRUE")).unwrap());
        assert!(parse_desktop_browser_skip(Some("")).is_err());
        assert!(parse_desktop_browser_skip(Some(" ")).is_err());
        assert!(parse_desktop_browser_skip(Some("yes")).is_err());
        assert!(parse_desktop_browser_skip(Some("2")).is_err());
    }

    #[test]
    fn summary_reports_execution_coverage_and_leaf_timings_independently() {
        let clean = GitObservation {
            head: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
            tree: Some("fedcba9876543210fedcba9876543210fedcba98".to_owned()),
            status: "clean".to_owned(),
        };
        let source = SummarySource::observe(&clean, &clean);
        let preflight = serde_json::json!({
            "status": "passed",
            "desktop_browser": "run",
            "duration_ms": 1
        });

        let mut passed = CheckSession::default();
        passed.start_group("group-fixture", &["leaf-pass"]);
        assert!(record_step(&mut passed, "leaf-pass", || Ok(())).is_ok());
        assert!(passed.finish_group(Ok(())).is_ok());
        let passed_summary =
            build_summary_json("fixture", "passed", 7, &source, &preflight, &passed.groups);
        assert_eq!(passed_summary["schema_version"], 1);
        assert_eq!(passed_summary["status"], "passed");
        assert_eq!(passed_summary["coverage"], "complete");
        assert_eq!(passed_summary["groups"][0]["coverage"], "complete");
        assert_eq!(passed_summary["groups"][0]["checks"][0]["status"], "passed");
        assert!(passed_summary["groups"][0]["checks"][0]["duration_ms"].is_number());

        let mut failed = CheckSession::default();
        failed.start_group("group-fixture", &["leaf-failed"]);
        let failure = record_step(&mut failed, "leaf-failed", || {
            Err("fixture failure".to_owned().into())
        });
        assert!(failure.is_err());
        assert!(failed.finish_group(failure).is_err());
        let failed_summary =
            build_summary_json("fixture", "failed", 8, &source, &preflight, &failed.groups);
        assert_eq!(failed_summary["status"], "failed");
        assert_eq!(failed_summary["coverage"], "complete");
        assert_eq!(failed_summary["groups"][0]["checks"][0]["status"], "failed");

        let mut partial = CheckSession::default();
        partial.start_group("group-fixture", &["leaf-run", "leaf-skipped"]);
        assert!(record_step(&mut partial, "leaf-run", || Ok(())).is_ok());
        record_skipped_leaf(&mut partial, "leaf-skipped", "fixture-explicit-skip");
        assert!(partial.finish_group(Ok(())).is_ok());
        let partial_summary =
            build_summary_json("fixture", "passed", 9, &source, &preflight, &partial.groups);
        assert_eq!(partial_summary["status"], "passed");
        assert_eq!(partial_summary["coverage"], "partial");
        assert_eq!(partial_summary["groups"][0]["status"], "passed");
        assert_eq!(partial_summary["groups"][0]["coverage"], "partial");
        assert!(
            partial_summary["groups"][0]["checks"][1]
                .get("duration_ms")
                .is_none()
        );
    }

    #[test]
    fn invalid_browser_preflight_stops_work_and_reports_not_run_coverage() {
        let invalid = parse_desktop_browser_skip(Some("synthetic-secret"));
        let (skip_browser, preflight, error) = build_preflight_result(invalid, 2);
        assert!(!skip_browser);
        assert!(error.is_some());

        let mut session = CheckSession::default();
        add_requested_groups_not_run("desktop", &mut session);
        let source = GitObservation {
            head: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
            tree: Some("fedcba9876543210fedcba9876543210fedcba98".to_owned()),
            status: "clean".to_owned(),
        };
        let source_summary = SummarySource::observe(&source, &source);
        let summary = build_summary_json(
            "desktop",
            "failed",
            2,
            &source_summary,
            &preflight,
            &session.groups,
        );
        let rendered = summary.to_string();
        assert_eq!(summary["status"], "failed");
        assert_eq!(summary["coverage"], "not-run");
        assert_eq!(summary["preflight"]["status"], "failed");
        assert_eq!(
            summary["preflight"]["reason"],
            "invalid-desktop-browser-skip-setting"
        );
        assert_eq!(summary["groups"][0]["status"], "not-run");
        assert_eq!(summary["groups"][0]["coverage"], "not-run");
        assert!(!rendered.contains("synthetic-secret"));
    }

    #[test]
    fn incomplete_and_unqualified_sources_never_claim_complete_coverage() {
        let mut incomplete = CheckSession::default();
        incomplete.start_group("group-fixture", &["leaf-run", "leaf-not-run"]);
        incomplete.record_leaf("leaf-run", "passed", None);
        assert!(incomplete.finish_group(Ok(())).is_err());
        assert_eq!(incomplete.groups[0].status, "failed");
        assert_eq!(incomplete.groups[0].coverage, "partial");
        assert_eq!(incomplete.groups[0].checks[1].status, "not-run");

        let clean = GitObservation {
            head: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
            tree: Some("fedcba9876543210fedcba9876543210fedcba98".to_owned()),
            status: "clean".to_owned(),
        };
        let preflight = serde_json::json!({ "status": "passed" });
        let clean_summary = SummarySource::observe(&clean, &clean);
        let missing_summary = build_summary_json(
            "fixture",
            "failed",
            1,
            &clean_summary,
            &preflight,
            &incomplete.groups,
        );
        assert_eq!(missing_summary["status"], "failed");
        assert_eq!(missing_summary["coverage"], "partial");
        assert_eq!(
            missing_summary["groups"][0]["checks"][1]["status"],
            "not-run"
        );

        let dirty = GitObservation {
            status: "dirty".to_owned(),
            ..clean.clone()
        };
        let dirty_source = SummarySource::observe(&clean, &dirty);
        let dirty_summary = build_summary_json(
            "fixture",
            "passed",
            1,
            &dirty_source,
            &preflight,
            &incomplete.groups,
        );
        assert_eq!(dirty_summary["coverage"], "unknown");

        let changed = GitObservation {
            head: Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned()),
            ..clean.clone()
        };
        let changed_source = SummarySource::observe(&clean, &changed);
        let changed_summary = build_summary_json(
            "fixture",
            "passed",
            1,
            &changed_source,
            &preflight,
            &incomplete.groups,
        );
        assert_eq!(changed_summary["coverage"], "unknown");
    }

    #[test]
    fn duplicate_attempt_remains_failed_and_partial_in_serialized_summary() {
        let mut session = CheckSession::default();
        session.start_group("group-fixture", &["leaf-a", "leaf-b"]);
        session.record_leaf("leaf-a", "passed", None);
        let duplicate = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            session.record_leaf("leaf-a", "passed", None);
        }));
        assert!(duplicate.is_err());
        assert!(
            session
                .finish_group(Err("duplicate execution rejected".to_owned().into()))
                .is_err()
        );

        let source = GitObservation {
            head: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
            tree: Some("fedcba9876543210fedcba9876543210fedcba98".to_owned()),
            status: "clean".to_owned(),
        };
        let source_summary = SummarySource::observe(&source, &source);
        let summary = build_summary_json(
            "fixture",
            "failed",
            1,
            &source_summary,
            &serde_json::json!({ "status": "passed" }),
            &session.groups,
        );
        assert_eq!(summary["status"], "failed");
        assert_eq!(summary["coverage"], "partial");
        assert_eq!(summary["groups"][0]["checks"][0]["status"], "passed");
        assert_eq!(summary["groups"][0]["checks"][1]["status"], "not-run");
    }

    #[test]
    fn unknown_leaf_status_cannot_claim_complete_coverage() {
        let mut session = CheckSession::default();
        session.start_group("group-fixture", &["leaf-a"]);
        session.record_leaf("leaf-a", "future-status", None);
        assert!(session.finish_group(Ok(())).is_ok());
        assert_eq!(session.groups[0].status, "passed");
        assert_eq!(session.groups[0].coverage, "partial");
    }

    fn temp_dir_fixture(prefix: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("sky-{prefix}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }
}
