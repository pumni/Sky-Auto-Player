use super::dependencies::{
    adapter_dependency_boundary, app_core_dependency_boundary, resolve_manifest_dependencies,
};
use super::*;
use crate::repo;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

struct ArchitectureTempRoot(PathBuf);

impl ArchitectureTempRoot {
    fn new() -> Self {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock is after the Unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "sky-xtask-architecture-fixture-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create isolated architecture fixture");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write(&self, relative: &str, contents: &str) {
        self.write_bytes(relative, contents.as_bytes());
    }

    fn write_bytes(&self, relative: &str, contents: &[u8]) {
        let path = self.0.join(relative);
        std::fs::create_dir_all(path.parent().expect("fixture file has a parent"))
            .expect("create fixture parent");
        std::fs::write(path, contents).expect("write architecture fixture");
    }
}

impl Drop for ArchitectureTempRoot {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("remove isolated architecture fixture");
    }
}

#[test]
fn current_core_boundary_passes() {
    app_core_boundary(&crate::repo::root()).expect("sky_app_core boundary");
}

#[test]
fn current_adapter_dependency_boundary_passes() {
    adapter_boundary(&crate::repo::root()).expect("sky_native_adapters dependency boundary");
}

#[test]
fn required_architecture_scan_roots_fail_closed_when_missing_or_not_directories() {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock is after the Unix epoch")
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "sky-xtask-architecture-scan-root-{}-{nonce}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).expect("create isolated scan-root fixture");

    let missing = required_source_directory(&root, "crates/sky_player/src")
        .expect_err("missing active source roots must fail");
    assert!(missing.to_string().contains("crates/sky_player/src"));

    let source = root.join("crates/sky_player/src");
    std::fs::create_dir_all(&source).expect("create active source root");
    assert_eq!(
        required_source_directory(&root, "crates/sky_player/src").unwrap(),
        source
    );
    std::fs::remove_dir_all(&source).expect("remove active source root");
    std::fs::write(&source, "not a directory").expect("replace scan root with a file");

    let not_directory = required_source_directory(&root, "crates/sky_player/src")
        .expect_err("a non-directory active root must fail");
    assert!(not_directory.to_string().contains("expected a directory"));
    std::fs::remove_dir_all(root).expect("remove isolated scan-root fixture");
}

#[test]
fn dependency_identity_resolver_tracks_direct_renamed_inherited_and_target_edges() {
    let workspace: toml::Value = toml::from_str(
        r#"
            [workspace.dependencies]
            inherited_player = { package = "sky_player", path = "../sky_player" }
            windows_dispatch = { package = "sky_dispatch_win32", path = "../sky_dispatch_win32" }
        "#,
    )
    .expect("workspace manifest");
    let manifest: toml::Value = toml::from_str(
        r#"
            [dependencies]
            core_alias = { package = "sky_app_core", path = "../sky_app_core" }

            [build-dependencies]
            inherited_player = { workspace = true }

            [dev-dependencies]
            sky_dispatch_core = "0.1"

            [target.'cfg(windows)'.dependencies]
            windows_dispatch = { workspace = true, features = ["qpc-read-counting"] }
        "#,
    )
    .expect("member manifest");

    let dependencies =
        resolve_manifest_dependencies(&manifest, &workspace, "fixture_member").unwrap();
    assert_eq!(dependencies.len(), 4);
    assert!(dependencies.iter().any(|dependency| {
        dependency.key == "core_alias"
            && dependency.package == "sky_app_core"
            && dependency.kind == "dependencies"
            && dependency.target.is_none()
    }));
    assert!(dependencies.iter().any(|dependency| {
        dependency.key == "inherited_player"
            && dependency.package == "sky_player"
            && dependency.kind == "build-dependencies"
            && dependency.target.is_none()
    }));
    assert!(dependencies.iter().any(|dependency| {
        dependency.package == "sky_dispatch_core"
            && dependency.kind == "dev-dependencies"
            && dependency.target.is_none()
    }));
    assert!(dependencies.iter().any(|dependency| {
        dependency.key == "windows_dispatch"
            && dependency.package == "sky_dispatch_win32"
            && dependency.kind == "dependencies"
            && dependency.target.as_deref() == Some("cfg(windows)")
    }));
}

#[test]
fn app_core_rejects_forbidden_direct_renamed_kind_and_target_dependencies() {
    let workspace: toml::Value = toml::from_str("[workspace.dependencies]\n").unwrap();
    let fixtures = [
        "[dependencies]\nsky_player = \"0.1\"\n",
        "[dependencies]\nplayer_alias = { package = \"sky_player\", version = \"0.1\" }\n",
        "[build-dependencies]\nwin_api = { package = \"windows-sys\", version = \"0.61\" }\n",
        "[dev-dependencies]\nshell_alias = { package = \"sky_desktop_shell\", version = \"4.6\" }\n",
        "[target.'cfg(windows)'.dependencies]\nadapter = { package = \"sky_native_adapters\", path = \"../adapter\" }\n",
        "[target.'cfg(unix)'.dev-dependencies]\nplayer_alias = { package = \"sky_player\", version = \"0.1\" }\n",
    ];
    for fixture in fixtures {
        let manifest: toml::Value = toml::from_str(fixture).expect("member manifest");
        assert!(
            app_core_dependency_boundary(&manifest, &workspace).is_err(),
            "forbidden app-core declaration was accepted: {fixture}"
        );
    }
}

#[test]
fn app_core_rejects_workspace_inherited_and_workspace_alias_dependencies() {
    let fixtures = [
        (
            "[dependencies]\nsky_player = { workspace = true }\n",
            "[workspace.dependencies]\nsky_player = { path = \"../sky_player\" }\n",
        ),
        (
            "[build-dependencies]\nplayer_alias = { workspace = true }\n",
            "[workspace.dependencies]\nplayer_alias = { package = \"sky_player\", path = \"../sky_player\" }\n",
        ),
        (
            "[target.'cfg(windows)'.dev-dependencies]\napi = { workspace = true }\n",
            "[workspace.dependencies]\napi = { package = \"windows-sys\", version = \"0.61\" }\n",
        ),
    ];
    for (member_source, workspace_source) in fixtures {
        let manifest: toml::Value = toml::from_str(member_source).expect("member manifest");
        let workspace: toml::Value = toml::from_str(workspace_source).expect("workspace manifest");
        assert!(
            app_core_dependency_boundary(&manifest, &workspace).is_err(),
            "forbidden inherited app-core declaration was accepted: {member_source}"
        );
    }
}

#[test]
fn inherited_dependency_identity_fails_closed_when_missing_or_malformed() {
    let fixtures = [
        (
            "[dependencies]\nmissing = { workspace = true }\n",
            "[workspace]\n",
        ),
        (
            "[dependencies]\nmissing = { workspace = true }\n",
            "[workspace.dependencies]\n",
        ),
        (
            "[dependencies]\nmissing = { workspace = true }\n",
            "[workspace.dependencies]\nmissing = 7\n",
        ),
        (
            "[dependencies]\nmissing = { workspace = \"true\" }\n",
            "[workspace.dependencies]\nmissing = \"1\"\n",
        ),
        (
            "[dependencies]\nmissing = { workspace = true, features = \"not-an-array\" }\n",
            "[workspace.dependencies]\nmissing = \"1\"\n",
        ),
        (
            "[dependencies]\nrenamed = { package = 3, version = \"1\" }\n",
            "[workspace.dependencies]\n",
        ),
    ];
    for (member_source, workspace_source) in fixtures {
        let manifest: toml::Value = toml::from_str(member_source).expect("member manifest");
        let workspace: toml::Value = toml::from_str(workspace_source).expect("workspace manifest");
        assert!(
            resolve_manifest_dependencies(&manifest, &workspace, "fixture_member").is_err(),
            "malformed dependency identity was accepted: {member_source}"
        );
    }
}

#[test]
fn adapter_accepts_no_dispatch_edge_and_validates_optional_windows_dispatch_edges() {
    let direct_workspace: toml::Value = toml::from_str("[workspace.dependencies]\n").unwrap();
    let no_dispatch: toml::Value = toml::from_str("[dependencies]\nserde = \"1\"\n").unwrap();
    adapter_dependency_boundary(&no_dispatch, &direct_workspace)
        .expect("filesystem/process adapters need no unused dispatch dependency");

    let direct: toml::Value = toml::from_str(
        r#"
            [dev-dependencies]
            serde = "1"

            [target.'cfg(windows)'.dependencies]
            dispatch_alias = { package = "sky_dispatch_win32", path = "../sky_dispatch_win32" }
        "#,
    )
    .unwrap();
    adapter_dependency_boundary(&direct, &direct_workspace)
        .expect("a Windows-only normal dispatch edge and unrelated dev dependency are valid");

    let inherited_workspace: toml::Value = toml::from_str(
        "[workspace.dependencies]\nplatform_dispatch = { package = \"sky_dispatch_win32\", path = \"crates/sky_dispatch_win32\" }\n",
    )
    .unwrap();
    let inherited: toml::Value = toml::from_str(
        "[target.'cfg(windows)'.dependencies]\nplatform_dispatch = { workspace = true }\n",
    )
    .unwrap();
    adapter_dependency_boundary(&inherited, &inherited_workspace)
        .expect("inherited package alias resolves to the allowed Windows dispatch edge");
}

#[test]
fn adapter_rejects_player_in_every_kind_and_target_and_rejects_misplaced_dispatch() {
    let empty_workspace: toml::Value = toml::from_str("[workspace.dependencies]\n").unwrap();
    let player_fixtures = [
        "[dependencies]\nsky_player = \"0.1\"\n",
        "[build-dependencies]\nplayer_alias = { package = \"sky_player\", version = \"0.1\" }\n",
        "[dev-dependencies]\nplayer_alias = { package = \"sky_player\", version = \"0.1\" }\n",
        "[target.'cfg(unix)'.dependencies]\nplayer_alias = { package = \"sky_player\", version = \"0.1\" }\n",
        "[target.'cfg(windows)'.build-dependencies]\nsky_player = \"0.1\"\n",
        "[target.'cfg(windows)'.dev-dependencies]\nplayer_alias = { package = \"sky_player\", version = \"0.1\" }\n",
    ];
    for fixture in player_fixtures {
        let manifest: toml::Value = toml::from_str(fixture).expect("member manifest");
        assert!(adapter_dependency_boundary(&manifest, &empty_workspace).is_err());
    }

    let inherited_player_workspace: toml::Value = toml::from_str(
        "[workspace.dependencies]\nplayer = { package = \"sky_player\", path = \"../sky_player\" }\n",
    )
    .unwrap();
    let inherited_player: toml::Value =
        toml::from_str("[target.'cfg(windows)'.dev-dependencies]\nplayer = { workspace = true }\n")
            .unwrap();
    assert!(adapter_dependency_boundary(&inherited_player, &inherited_player_workspace).is_err());

    let misplaced_dispatch = [
        "[dependencies]\nsky_dispatch_win32 = { path = \"../sky_dispatch_win32\" }\n[target.'cfg(windows)'.dependencies]\nwin32 = { package = \"sky_dispatch_win32\", path = \"../sky_dispatch_win32\" }\n",
        "[build-dependencies]\ndispatch = { package = \"sky_dispatch_win32\", path = \"../sky_dispatch_win32\" }\n[target.'cfg(windows)'.dependencies]\nwin32 = { package = \"sky_dispatch_win32\", path = \"../sky_dispatch_win32\" }\n",
        "[target.'cfg(unix)'.dependencies]\ndispatch = { package = \"sky_dispatch_win32\", path = \"../sky_dispatch_win32\" }\n[target.'cfg(windows)'.dependencies]\nwin32 = { package = \"sky_dispatch_win32\", path = \"../sky_dispatch_win32\" }\n",
        "[target.'cfg(windows)'.dev-dependencies]\ndispatch = { package = \"sky_dispatch_win32\", path = \"../sky_dispatch_win32\" }\n[target.'cfg(windows)'.dependencies]\nwin32 = { package = \"sky_dispatch_win32\", path = \"../sky_dispatch_win32\" }\n",
        "[target.'cfg(windows)'.build-dependencies]\ndispatch = { package = \"sky_dispatch_win32\", path = \"../sky_dispatch_win32\" }\n[target.'cfg(windows)'.dependencies]\nwin32 = { package = \"sky_dispatch_win32\", path = \"../sky_dispatch_win32\" }\n",
    ];
    for fixture in misplaced_dispatch {
        let manifest: toml::Value = toml::from_str(fixture).expect("member manifest");
        assert!(adapter_dependency_boundary(&manifest, &empty_workspace).is_err());
    }
}

#[test]
fn app_core_source_token_and_unsafe_guards_remain_hard_failures() {
    let root = ArchitectureTempRoot::new();
    root.write("Cargo.toml", "[workspace]\n[workspace.dependencies]\n");
    root.write(
        "crates/sky_app_core/Cargo.toml",
        "[package]\nname = \"sky_app_core\"\n",
    );
    root.write(
        "crates/sky_app_core/src/lib.rs",
        "use sky_native_adapters::paths::AppPaths;\n",
    );
    let token_error = app_core_boundary(root.path()).expect_err("forbidden source token");
    assert!(
        token_error
            .to_string()
            .contains("forbidden boundary reference")
    );

    root.write(
        "crates/sky_app_core/src/lib.rs",
        "pub fn fixture() { unsafe {} }\n",
    );
    let unsafe_error = app_core_boundary(root.path()).expect_err("unsafe source");
    assert!(unsafe_error.to_string().contains("unsafe code"));
}

#[test]
fn architecture_allowlist_is_loaded_and_current_tree_passes() {
    let root = repo::root();
    let allowlist = load_architecture_allowlist(&root).unwrap();
    assert_eq!(allowlist.len(), 22);
    let rule_counts = allowlist.keys().fold(
        BTreeMap::<&str, usize>::new(),
        |mut counts, (_, rule, _)| {
            *counts.entry(rule).or_default() += 1;
            counts
        },
    );
    assert_eq!(rule_counts.get("dispatch_function_lines"), Some(&1));
    assert_eq!(rule_counts.get("production_glob_import"), Some(&2));
    assert_eq!(rule_counts.get("unsafe_boundary"), Some(&19));
    let session_glob_key = (
        "crates/sky_player/src/engine/session.rs".to_owned(),
        "production_glob_import".to_owned(),
        String::new(),
    );
    assert_eq!(
            allowlist.get(&session_glob_key),
            Some(&ArchitectureException {
                reason: "pre-existing engine session import surface; preserve qualified session lifecycle while explicit dependency refactor awaits a separately reviewed architecture change".into(),
                review_trigger: "review before adding session dependencies or changing session ownership; remove when explicit imports are qualified".into(),
                baseline: Some(1),
            })
        );
    run(&root).expect("current full architecture policy passes");
}

#[test]
fn session_glob_exception_fails_closed_when_missing_mismatched_grown_or_stale() {
    let path = "crates/sky_player/src/engine/session.rs";
    let rule = "production_glob_import";
    let key = (path.to_owned(), rule.to_owned(), String::new());
    let exception = ArchitectureException {
            reason: "pre-existing engine session import surface; preserve qualified session lifecycle while explicit dependency refactor awaits a separately reviewed architecture change".into(),
            review_trigger: "review before adding session dependencies or changing session ownership; remove when explicit imports are qualified".into(),
            baseline: Some(1),
        };
    let allowlist = BTreeMap::from([(key, exception)]);
    let live_session_glob = ArchitectureMetric {
        path,
        rule,
        subject: "",
        observed: 1,
        unit: "top-level `use super::*` imports",
        hard_limit: 0,
    };

    let mut missing_errors = Vec::new();
    architecture_metric_record(
        &mut missing_errors,
        &mut Vec::new(),
        &BTreeMap::new(),
        &mut BTreeSet::new(),
        live_session_glob,
    );
    assert!(missing_errors[0].contains("without an exact baseline exception"));

    let mismatched_allowlist = BTreeMap::from([(
        (
            "crates/sky_player/src/engine/worker.rs".to_owned(),
            rule.to_owned(),
            String::new(),
        ),
        ArchitectureException {
            reason: "wrong path".into(),
            review_trigger: "wrong path".into(),
            baseline: Some(1),
        },
    )]);
    let mut mismatch_errors = Vec::new();
    architecture_metric_record(
        &mut mismatch_errors,
        &mut Vec::new(),
        &mismatched_allowlist,
        &mut BTreeSet::new(),
        live_session_glob,
    );
    assert!(mismatch_errors[0].contains("without an exact baseline exception"));

    let mut growth_errors = Vec::new();
    architecture_metric_record(
        &mut growth_errors,
        &mut Vec::new(),
        &allowlist,
        &mut BTreeSet::new(),
        ArchitectureMetric {
            observed: 2,
            ..live_session_glob
        },
    );
    assert!(growth_errors[0].contains("above baseline 1"));

    let stale = stale_metric_allowlist_entries(&allowlist, &BTreeSet::new());
    assert_eq!(stale.len(), 1);
    assert!(stale[0].contains(path));
    assert!(stale[0].contains("has no live violation"));
}

#[test]
fn architecture_helpers_cover_function_glob_and_schedule_rules() {
    let function = std::iter::once("fn oversized() {\n".to_owned())
        .chain((0..181).map(|_| "    let _value = 1;\n".to_owned()))
        .chain(std::iter::once("}\n".to_owned()))
        .collect::<Vec<_>>();
    assert_eq!(function_line_violations(&function, 180).len(), 1);
    let worker_function = std::iter::once("fn oversized_worker() {\n".to_owned())
        .chain((0..351).map(|_| "    let _value = 1;\n".to_owned()))
        .chain(std::iter::once("}\n".to_owned()))
        .collect::<Vec<_>>();
    assert_eq!(
        function_line_violations(&worker_function, WORKER_FUNCTION_HARD_LIMIT).len(),
        1
    );
    assert_eq!(
        top_level_glob_import_count(&clean_lines(
            "use super::*;\nmod tests {\n    use super::*;\n}\nfn f() {\n    use super::*;\n}\n"
        )),
        1
    );
    assert!(is_test_source_path(
        "crates/sky_player/src/engine/worker/dispatch/authored_tests.rs",
        ""
    ));
    assert!(!is_test_source_path(
        "crates/sky_player/src/engine/worker/dispatch/authored.rs",
        ""
    ));
    assert!(is_test_source_path(
        "fixture.rs",
        "#![cfg(test)]\nuse super::*;"
    ));
    assert!(contains_unsafe_code("unsafe { value(); }"));
    let dependency_violation = dependency_direction_violations(
        "sky_dispatch_core",
        "use sky_dispatch_win32::input::PhysicalKey;",
    )
    .into_iter()
    .next()
    .expect("core-to-platform dependency remains forbidden");
    let mut dependency_errors = Vec::new();
    architecture_record(
        &mut dependency_errors,
        &mut Vec::new(),
        &BTreeMap::new(),
        "crates/sky_dispatch_core/src/fixture.rs",
        "dependency_direction",
        dependency_violation,
    );
    assert_eq!(dependency_errors.len(), 1);
    assert_eq!(
        dependency_direction_violations("sky_dispatch_win32", "use sky_player::engine::Worker;"),
        ["lower crate imports sky_player"]
    );
    assert_eq!(
        dependency_direction_violations("sky_dispatch_core", "use sky_app_core::timing;"),
        Vec::<&str>::new()
    );
    assert_eq!(
        dependency_direction_violations(
            "sky_dispatch_core",
            "use sky_dispatch_win32::input; use sky_player::engine;"
        ),
        [
            "core imports sky_dispatch_win32",
            "lower crate imports sky_player"
        ]
    );
    let schedule_clone = runtime_schedule_clone_violation(
        "crates/sky_player/src/engine/worker.rs",
        "let duplicate = schedule.clone();",
    );
    assert!(schedule_clone);
    let mut schedule_errors = Vec::new();
    architecture_record(
        &mut schedule_errors,
        &mut Vec::new(),
        &BTreeMap::new(),
        "crates/sky_player/src/engine/worker.rs",
        "runtime_schedule_clone",
        "worker must not clone OnsetPlan",
    );
    assert_eq!(schedule_errors.len(), 1);
    assert!(!runtime_schedule_clone_violation(
        "crates/sky_player/src/engine/session.rs",
        "let duplicate = schedule.clone();"
    ));
}

#[test]
fn metric_allowlist_is_exact_monotonic_and_stale_entries_are_rejected() {
    let key = (
        "crates/sky_player/src/engine/worker/dispatch/observer.rs".to_owned(),
        "dispatch_function_lines".to_owned(),
        "drain_down_send_outcome".to_owned(),
    );
    let allowlist = BTreeMap::from([(
        key.clone(),
        ArchitectureException {
            reason: "existing dispatch function".into(),
            review_trigger: "review before expansion".into(),
            baseline: Some(233),
        },
    )]);
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut used = BTreeSet::new();
    let baseline_metric = ArchitectureMetric {
        path: &key.0,
        rule: &key.1,
        subject: &key.2,
        observed: 233,
        unit: "lines",
        hard_limit: DISPATCH_FUNCTION_HARD_LIMIT,
    };
    architecture_metric_record(
        &mut errors,
        &mut warnings,
        &allowlist,
        &mut used,
        baseline_metric,
    );
    assert!(errors.is_empty());
    assert_eq!(warnings.len(), 1);
    assert!(stale_metric_allowlist_entries(&allowlist, &used).is_empty());

    architecture_metric_record(
        &mut errors,
        &mut warnings,
        &allowlist,
        &mut used,
        ArchitectureMetric {
            observed: 234,
            ..baseline_metric
        },
    );
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains("above baseline 233"));
    assert_eq!(
        stale_metric_allowlist_entries(&allowlist, &BTreeSet::new()).len(),
        1
    );

    let mut unlisted_errors = Vec::new();
    architecture_metric_record(
        &mut unlisted_errors,
        &mut Vec::new(),
        &allowlist,
        &mut BTreeSet::new(),
        ArchitectureMetric {
            path: "crates/sky_player/src/engine/worker/dispatch/new_module.rs",
            rule: "dispatch_function_lines",
            subject: "new_function",
            observed: 181,
            unit: "lines",
            hard_limit: DISPATCH_FUNCTION_HARD_LIMIT,
        },
    );
    assert!(unlisted_errors[0].contains("without an exact baseline exception"));
}

#[test]
fn architecture_allowlist_rejects_duplicate_and_baseline_free_metric_entries() {
    let root = repo::root();
    let entry = serde_json::json!({
        "path": "xtask/src/audits/architecture.rs",
        "rule": "dispatch_function_lines",
        "baseline": 233,
        "subject": "drain_down_send_outcome",
        "reason": "existing dispatch function",
        "review_trigger": "review before expansion"
    });
    let duplicate = serde_json::json!({"entries": [entry.clone(), entry.clone()]});
    assert!(parse_architecture_allowlist(&root, duplicate).is_err());

    let missing_baseline = serde_json::json!({
        "entries": [{
            "path": "xtask/src/audits/architecture.rs",
            "rule": "dispatch_function_lines",
            "subject": "drain_down_send_outcome",
            "reason": "existing cohesive module",
            "review_trigger": "review before expansion"
        }]
    });
    assert!(parse_architecture_allowlist(&root, missing_baseline).is_err());
}

#[test]
fn unsafe_inventory_separates_production_from_cfg_test_code() {
    let source = r#"
fn production_boundary() {
    unsafe { core::hint::unreachable_unchecked() }
}

#[cfg(test)]
mod tests {
    fn test_boundary() {
        unsafe { core::hint::unreachable_unchecked() }
    }
}
"#;
    let inventory =
        unsafe_code_inventory("apps/desktop/src-tauri/src/inventory_fixture.rs", source);
    assert_eq!(inventory.production_lines, vec![3]);
    assert_eq!(inventory.cfg_test_lines, vec![9]);

    let file_test = unsafe_code_inventory(
        "crates/sky_native_adapters/src/fixture.rs",
        "#![cfg(test)]\nfn test_boundary() { unsafe { core::hint::unreachable_unchecked() } }\n",
    );
    assert!(file_test.production_lines.is_empty());
    assert_eq!(file_test.cfg_test_lines, vec![2]);
}
#[test]
fn unauthorized_unsafe_is_rejected_in_shell_and_adapter_sources() {
    let source = "fn injected() { unsafe { core::hint::unreachable_unchecked() } }\n";
    for path in [
        "apps/desktop/src-tauri/src/injected.rs",
        "crates/sky_native_adapters/src/injected.rs",
    ] {
        let mut errors = Vec::new();
        let mut warnings = Vec::new();
        audit_unsafe_source(path, source, &BTreeMap::new(), &mut errors, &mut warnings);
        assert_eq!(warnings.len(), 0, "{path}");
        assert_eq!(errors.len(), 1, "{path}");
        assert!(
            errors[0].contains("[unsafe_boundary]"),
            "{path}: {errors:?}"
        );
    }
}
