use crate::{Result, process, repo};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

const GENERATED_BINDING_COUNT: usize = 89;
const CHECKED_IN_BINDING_COUNT: usize = 93;
const NATIVE_TAURI_CONFIG: &str = r#"{"build":{"frontendDist":null}}"#;
const SUPPORT_FILES: &[&str] = &[
    "command_names.ts",
    "commands.ts",
    "index.ts",
    "serde_json/JsonValue.ts",
];
#[cfg(test)]
const PRESERVED_SUPPORT_FILES: &[&str] = &["commands.ts", "index.ts", "serde_json/JsonValue.ts"];
const EXPORT_SELECTOR: &str = "export_bindings_";
static NEXT_EXPORT_DIRECTORY: AtomicU64 = AtomicU64::new(0);

pub(crate) fn bindings() -> Result<()> {
    bindings_with_env(&[])
}

pub(super) fn bindings_with_env(extra_env: &[(&str, &str)]) -> Result<()> {
    let root = repo::root();
    let mut test_env = extra_env.to_vec();
    if !test_env
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("TAURI_CONFIG"))
    {
        test_env.push(("TAURI_CONFIG", NATIVE_TAURI_CONFIG));
    }
    for features in [
        BindingFeatures::NoDefault,
        BindingFeatures::Default,
        BindingFeatures::All,
    ] {
        with_owned_export_dir(&root, |export_dir| {
            generate_bindings_with_env(&root, export_dir, &test_env, features)?;
            write_command_names(&root, export_dir)?;
            compare_generated_bindings(&root, export_dir)?;
            compare_command_names(&root, export_dir)?;
            println!(
                "[xtask] binding drift ({}) PASS; {GENERATED_BINDING_COUNT} DTO files, command metadata, {CHECKED_IN_BINDING_COUNT}-file inventory",
                features.label()
            );
            Ok(())
        })?;
    }
    Ok(())
}

pub(crate) fn bindings_generate() -> Result<()> {
    let root = repo::root();
    with_owned_export_dir(&root, |export_dir| {
        generate_bindings_with_env(&root, export_dir, &[], BindingFeatures::NoDefault)?;
        write_command_names(&root, export_dir)?;
        let mut generated = collect_binding_files(export_dir)?;
        generated.remove("command_names.ts");
        if generated.len() != GENERATED_BINDING_COUNT {
            return Err(format!(
                "ts-rs generated {} files; expected {GENERATED_BINDING_COUNT}",
                generated.len()
            )
            .into());
        }
        replace_generated_bindings(&root, export_dir, &generated)?;
        println!(
            "[xtask] generated {} Tauri bindings in {}",
            generated.len(),
            root.join("apps/desktop/src/bridge/generated").display()
        );
        Ok(())
    })
}

#[derive(Clone, Copy)]
enum BindingFeatures {
    NoDefault,
    Default,
    All,
}

impl BindingFeatures {
    fn label(self) -> &'static str {
        match self {
            Self::NoDefault => "no-default-features,tauri-test",
            Self::Default => "default-features,tauri-test",
            Self::All => "all-features",
        }
    }
}

struct OwnedExportDirectory {
    path: PathBuf,
    parent: PathBuf,
    active: bool,
}

impl OwnedExportDirectory {
    fn create(root: &Path) -> Result<Self> {
        let canonical_root = root.canonicalize()?;
        let target = canonical_root.join("target");
        match fs::symlink_metadata(&target) {
            Ok(metadata)
                if metadata.is_dir()
                    && !crate::ci_artifacts::is_reparse_point(&target, &metadata) => {}
            Ok(_) => {
                return Err(format!(
                    "binding export target must be a regular directory: {}",
                    target.display()
                )
                .into());
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                match fs::create_dir(&target) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(error.into()),
                }
            }
            Err(error) => return Err(error.into()),
        }
        let canonical_target = target.canonicalize()?;
        if !canonical_target.starts_with(&canonical_root) {
            return Err("binding export target resolves outside the repository".into());
        }

        let parent = canonical_target.join("xtask-binding-exports");
        match fs::symlink_metadata(&parent) {
            Ok(metadata)
                if metadata.is_dir()
                    && !crate::ci_artifacts::is_reparse_point(&parent, &metadata) => {}
            Ok(_) => {
                return Err(format!(
                    "binding export parent must be a regular directory: {}",
                    parent.display()
                )
                .into());
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                match fs::create_dir(&parent) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(error.into()),
                }
            }
            Err(error) => return Err(error.into()),
        }
        let canonical_parent = parent.canonicalize()?;
        if !canonical_parent.starts_with(&canonical_target) {
            return Err("binding export parent resolves outside target".into());
        }

        for _ in 0..8 {
            let sequence = NEXT_EXPORT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
            let timestamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|error| format!("system clock is before Unix epoch: {error}"))?
                .as_nanos();
            let path =
                canonical_parent.join(format!("run-{}-{timestamp}-{sequence}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => {
                    return Ok(Self {
                        path,
                        parent: canonical_parent,
                        active: true,
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.into()),
            }
        }
        Err("could not allocate an invocation-owned binding export directory".into())
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn cleanup(&mut self) -> Result<()> {
        if !self.active {
            return Ok(());
        }
        match fs::symlink_metadata(&self.path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                self.active = false;
                return Ok(());
            }
            Err(error) => return Err(error.into()),
            Ok(metadata)
                if !metadata.is_dir()
                    || crate::ci_artifacts::is_reparse_point(&self.path, &metadata) =>
            {
                return Err(format!(
                    "refusing to remove replaced binding export path: {}",
                    self.path.display()
                )
                .into());
            }
            Ok(_) => {}
        }
        if self.path.parent() != Some(self.parent.as_path())
            || !self.path.canonicalize()?.starts_with(&self.parent)
        {
            return Err("refusing to remove a binding export path outside its owned parent".into());
        }
        fs::remove_dir_all(&self.path)?;
        self.active = false;
        Ok(())
    }
}

impl Drop for OwnedExportDirectory {
    fn drop(&mut self) {
        if let Err(error) = self.cleanup() {
            eprintln!(
                "[xtask] failed to clean owned binding export {}: {error}",
                self.path.display()
            );
        }
    }
}

fn with_owned_export_dir<T>(root: &Path, operation: impl FnOnce(&Path) -> Result<T>) -> Result<T> {
    let mut export = OwnedExportDirectory::create(root)?;
    let result = operation(export.path());
    let cleanup = export.cleanup();
    match (result, cleanup) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(error), Ok(())) => Err(error),
        (Ok(_), Err(error)) => Err(error),
        (Err(operation_error), Err(cleanup_error)) => Err(format!(
            "binding operation failed ({operation_error}) and output cleanup failed ({cleanup_error})"
        )
        .into()),
    }
}

fn ipc_contract_command_name(source: &str, constant: &str) -> Result<String> {
    let marker = format!("const {constant}: &str = \"");
    let value = source
        .lines()
        .find_map(|line| line.split_once(&marker).map(|(_, value)| value))
        .and_then(|value| value.split_once('"').map(|(name, _)| name))
        .ok_or_else(|| format!("IPC registry is missing {constant}"))?;
    if value.is_empty()
        || !value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
    {
        return Err(format!("IPC registry {constant} is not a command identifier").into());
    }
    Ok(value.to_owned())
}

fn command_names_source(root: &Path) -> Result<String> {
    let source = fs::read_to_string(root.join("apps/desktop/src-tauri/src/ipc_contract.rs"))?;
    let source = source.split("#[cfg(test)]").next().unwrap_or(&source);
    let mut commands = Vec::new();
    for line in source.lines() {
        let marker = "invoke_name: \"";
        let Some(start) = line.find(marker) else {
            continue;
        };
        let rest = &line[start + marker.len()..];
        let Some(end) = rest.find('"') else {
            return Err("IPC registry contains an unterminated invoke name".into());
        };
        commands.push(rest[..end].to_owned());
    }
    if commands.len() != 30 {
        return Err(format!(
            "IPC registry contains {} commands; expected 30",
            commands.len()
        )
        .into());
    }
    let ui_events_command = ipc_contract_command_name(source, "UI_EVENTS_COMMAND")?;
    let startup_window_revealed_command =
        ipc_contract_command_name(source, "STARTUP_WINDOW_REVEALED_COMMAND")?;
    let mut output = String::from(
        "// AUTO-GENERATED by `cargo xtask bindings generate` from ipc_contract.rs.\n// Do not edit command identifiers by hand.\n\nexport const COMMANDS = {\n",
    );
    for command in commands {
        let mut key = String::new();
        let mut uppercase = false;
        for character in command.chars() {
            if character == '_' {
                uppercase = true;
            } else if uppercase {
                key.push(character.to_ascii_uppercase());
                uppercase = false;
            } else {
                key.push(character);
            }
        }
        output.push_str(&format!("  {key}: '{command}',\n"));
    }
    output.push_str("} as const;\n\n");
    output.push_str(&format!(
        "export const UI_EVENTS_COMMAND = '{ui_events_command}' as const;\n"
    ));
    output.push_str(&format!(
        "export const STARTUP_WINDOW_REVEALED_COMMAND = '{startup_window_revealed_command}' as const;\n"
    ));
    Ok(output)
}

fn write_command_names(root: &Path, directory: &Path) -> Result<()> {
    fs::write(
        directory.join("command_names.ts"),
        command_names_source(root)?,
    )?;
    Ok(())
}

fn compare_command_names(root: &Path, export_dir: &Path) -> Result<()> {
    let expected =
        fs::read_to_string(root.join("apps/desktop/src/bridge/generated/command_names.ts"))?;
    let actual = fs::read_to_string(export_dir.join("command_names.ts"))?;
    if normalized_text_bytes(expected.into_bytes()) != normalized_text_bytes(actual.into_bytes()) {
        return Err("generated IPC command metadata differs from ipc_contract.rs".into());
    }
    Ok(())
}

fn generate_bindings_with_env(
    root: &Path,
    export_path: &Path,
    extra_env: &[(&str, &str)],
    features: BindingFeatures,
) -> Result<()> {
    if extra_env
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("TS_RS_EXPORT_DIR"))
    {
        return Err("binding export path is owned by xtask and cannot be overridden".into());
    }
    let export_dir = export_path
        .to_str()
        .ok_or("binding export directory is not valid UTF-8")?
        .to_owned();
    let mut export_env = vec![("TS_RS_EXPORT_DIR", export_dir.as_str())];
    export_env.extend_from_slice(extra_env);
    let mut args = vec![
        "test",
        "--manifest-path",
        "Cargo.toml",
        "-p",
        "sky_desktop_shell",
        "--lib",
    ];
    match features {
        BindingFeatures::NoDefault => {
            args.extend(["--no-default-features", "--features", "tauri-test"]);
        }
        BindingFeatures::Default => args.extend(["--features", "tauri-test"]),
        BindingFeatures::All => args.push("--all-features"),
    }
    args.extend(["--locked", EXPORT_SELECTOR, "--", "--test-threads=1"]);
    println!("[xtask] export ts-rs selectors ({})", features.label());
    process::run_development_streaming("cargo", &args, root, &export_env)?;
    normalize_generated_type_script_whitespace(export_path)?;
    Ok(())
}

fn normalize_generated_type_script_whitespace(export_dir: &Path) -> Result<()> {
    for entry in WalkDir::new(export_dir).follow_links(false) {
        let entry = entry?;
        if !entry.file_type().is_file()
            || entry
                .path()
                .extension()
                .and_then(|extension| extension.to_str())
                != Some("ts")
        {
            continue;
        }
        let source = fs::read_to_string(entry.path())?;
        let ends_with_newline = source.ends_with('\n');
        let mut normalized = source
            .lines()
            .map(str::trim_end)
            .collect::<Vec<_>>()
            .join("\n");
        if ends_with_newline {
            normalized.push('\n');
        }
        if source != normalized {
            fs::write(entry.path(), normalized)?;
        }
    }
    Ok(())
}

fn collect_binding_files(root: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    crate::ci_artifacts::require_directory(root, "binding export directory is missing")?;
    let mut files = BTreeMap::new();
    for entry in WalkDir::new(root).follow_links(false) {
        let entry = entry?;
        let metadata = fs::symlink_metadata(entry.path())?;
        if crate::ci_artifacts::is_reparse_point(entry.path(), &metadata) {
            return Err(format!(
                "binding export contains a symlink or reparse point: {}",
                entry.path().display()
            )
            .into());
        }
        if entry.path() != root && !metadata.is_dir() && !metadata.is_file() {
            return Err(format!(
                "binding export contains a non-file entry: {}",
                entry.path().display()
            )
            .into());
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let relative_path = entry.path().strip_prefix(root)?;
        if relative_path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
        {
            return Err(format!(
                "binding export path escapes its output directory: {}",
                entry.path().display()
            )
            .into());
        }
        let relative = relative_path
            .to_str()
            .ok_or("binding export contains a non-Unicode path")?
            .replace('\\', "/");
        if files.contains_key(&relative) {
            return Err(format!("binding export contains duplicate path {relative}").into());
        }
        files.insert(relative, normalized_text_bytes(fs::read(entry.path())?));
    }
    Ok(files)
}

fn normalized_text_bytes(bytes: Vec<u8>) -> Vec<u8> {
    String::from_utf8(bytes.clone())
        .map(|text| text.replace("\r\n", "\n").into_bytes())
        .unwrap_or(bytes)
}

fn compare_generated_bindings(root: &Path, export_dir: &Path) -> Result<()> {
    let checked_in_dir = root.join("apps/desktop/src/bridge/generated");
    let checked_in = collect_binding_files(&checked_in_dir)?;
    if checked_in.len() != CHECKED_IN_BINDING_COUNT {
        return Err(format!(
            "checked-in binding inventory has {} files; expected {CHECKED_IN_BINDING_COUNT}",
            checked_in.len()
        )
        .into());
    }
    let expected = generated_binding_files(checked_in)?;
    let mut actual = collect_binding_files(export_dir)?;
    actual.remove("commands.ts");
    actual.remove("command_names.ts");
    if expected.len() != GENERATED_BINDING_COUNT || actual.len() != GENERATED_BINDING_COUNT {
        return Err(format!(
            "generated binding inventory is {} checked-in and {} exported; expected {GENERATED_BINDING_COUNT} each",
            expected.len(),
            actual.len()
        )
        .into());
    }
    if expected != actual {
        let expected_paths = expected.keys().cloned().collect::<Vec<_>>();
        let actual_paths = actual.keys().cloned().collect::<Vec<_>>();
        let changed = expected_paths
            .iter()
            .chain(actual_paths.iter())
            .filter(|path| expected.get(*path) != actual.get(*path))
            .cloned()
            .collect::<std::collections::BTreeSet<_>>();
        return Err(format!(
            "generated Tauri bindings differ from committed output: {}",
            changed.into_iter().collect::<Vec<_>>().join(", ")
        )
        .into());
    }
    Ok(())
}

fn generated_binding_files(
    mut files: BTreeMap<String, Vec<u8>>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    for support in SUPPORT_FILES {
        if files.remove(*support).is_none() {
            return Err(format!("checked-in binding support file is missing: {support}").into());
        }
    }
    Ok(files)
}

fn replace_generated_bindings(
    root: &Path,
    export_dir: &Path,
    generated: &BTreeMap<String, Vec<u8>>,
) -> Result<()> {
    let destination = root.join("apps/desktop/src/bridge/generated");
    crate::ci_artifacts::require_directory(
        &destination,
        "checked-in generated binding directory is missing",
    )?;
    let mut checked_in = collect_binding_files(&destination)?;
    if checked_in.len() != CHECKED_IN_BINDING_COUNT {
        return Err(format!(
            "checked-in binding inventory has {} files; expected {CHECKED_IN_BINDING_COUNT}",
            checked_in.len()
        )
        .into());
    }
    let previous = generated_binding_files(std::mem::take(&mut checked_in))?;
    if generated.len() != GENERATED_BINDING_COUNT {
        return Err(format!(
            "refusing to replace {} generated bindings; expected {GENERATED_BINDING_COUNT}",
            generated.len()
        )
        .into());
    }

    let mut staged = collect_binding_files(export_dir)?;
    let command_names = staged
        .remove("command_names.ts")
        .ok_or("staged binding output is missing command_names.ts")?;
    if &staged != generated {
        return Err("staged binding map changed before replacement".into());
    }

    for relative in previous
        .keys()
        .filter(|path| !generated.contains_key(*path))
    {
        let path = safe_generated_destination(&destination, relative)?;
        let metadata = fs::symlink_metadata(&path)?;
        if !metadata.is_file() || crate::ci_artifacts::is_reparse_point(&path, &metadata) {
            return Err(format!(
                "refusing to remove a non-owned generated binding: {}",
                path.display()
            )
            .into());
        }
    }
    for relative in generated.keys() {
        let _ = safe_generated_destination(&destination, relative)?;
    }
    let command_names_path = safe_generated_destination(&destination, "command_names.ts")?;
    let command_names_metadata = fs::symlink_metadata(&command_names_path)?;
    if !command_names_metadata.is_file()
        || crate::ci_artifacts::is_reparse_point(&command_names_path, &command_names_metadata)
    {
        return Err("refusing to replace non-regular generated command metadata".into());
    }

    for (relative, bytes) in generated {
        replace_generated_file(&destination, relative, bytes)?;
    }
    replace_generated_file(&destination, "command_names.ts", &command_names)?;
    for relative in previous
        .keys()
        .filter(|path| !generated.contains_key(*path))
    {
        fs::remove_file(safe_generated_destination(&destination, relative)?)?;
    }
    Ok(())
}

fn safe_generated_destination(directory: &Path, relative: &str) -> Result<PathBuf> {
    let path = Path::new(relative);
    if relative.trim().is_empty()
        || path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
        || !relative.ends_with(".ts")
        || SUPPORT_FILES
            .iter()
            .any(|support| *support != "command_names.ts" && *support == relative)
    {
        return Err(format!("refusing non-owned generated binding path: {relative}").into());
    }
    Ok(directory.join(path))
}

fn replace_generated_file(directory: &Path, relative: &str, bytes: &[u8]) -> Result<()> {
    let path = safe_generated_destination(directory, relative)?;
    let parent = path
        .parent()
        .ok_or("generated binding path has no parent directory")?;
    ensure_generated_parent(directory, parent)?;
    if path.exists() && normalized_text_bytes(fs::read(&path)?) == bytes {
        return Ok(());
    }
    let staged_file = crate::ci_artifacts::unique_sibling(&path, "binding-staged");
    if let Err(error) = crate::ci_artifacts::write_new_file(&staged_file, bytes) {
        let _ = fs::remove_file(&staged_file);
        return Err(error);
    }
    if let Err(error) = crate::ci_artifacts::replace_file_with_rollback(&staged_file, &path) {
        let _ = fs::remove_file(&staged_file);
        return Err(error);
    }
    Ok(())
}

fn ensure_generated_parent(directory: &Path, parent: &Path) -> Result<()> {
    let relative = parent.strip_prefix(directory)?;
    let mut current = directory.to_owned();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            return Err("generated binding parent escapes its output directory".into());
        };
        current.push(name);
        match fs::symlink_metadata(&current) {
            Ok(metadata)
                if metadata.is_dir()
                    && !crate::ci_artifacts::is_reparse_point(&current, &metadata) => {}
            Ok(_) => {
                return Err(format!(
                    "generated binding parent is not a regular directory: {}",
                    current.display()
                )
                .into());
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&current)?;
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn generated_command_metadata_rejects_missing_or_stale_checked_in_output() {
        let root = temp_root("sky-xtask-command-bindings");
        let checked_in = root.join("apps/desktop/src/bridge/generated");
        let exported = root.join("export");
        fs::create_dir_all(&checked_in).unwrap();
        fs::create_dir_all(&exported).unwrap();
        fs::write(
            checked_in.join("command_names.ts"),
            "export const READY = 'ready';\n",
        )
        .unwrap();
        fs::write(
            exported.join("command_names.ts"),
            "export const READY = 'ready';\n",
        )
        .unwrap();
        assert!(compare_command_names(&root, &exported).is_ok());

        fs::write(
            exported.join("command_names.ts"),
            "export const READY = 'ready';\nexport const MISSING = 'missing';\n",
        )
        .unwrap();
        assert!(compare_command_names(&root, &exported).is_err());
        fs::remove_file(checked_in.join("command_names.ts")).unwrap();
        assert!(compare_command_names(&root, &exported).is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn export_directory_is_unique_and_removed_after_operation_failure() {
        let root = temp_root("sky-xtask-export-owner");
        fs::create_dir_all(root.join("target")).unwrap();
        let first_path = std::cell::RefCell::new(None);
        let result = with_owned_export_dir(&root, |directory| -> Result<()> {
            *first_path.borrow_mut() = Some(directory.to_owned());
            fs::write(directory.join("partial.ts"), "partial")?;
            Err("injected generation failure".into())
        });
        assert!(result.is_err());
        let first_path = first_path.into_inner().unwrap();
        assert!(
            !first_path.exists(),
            "owned output must be removed on error"
        );

        let first = OwnedExportDirectory::create(&root).unwrap();
        let second = OwnedExportDirectory::create(&root).unwrap();
        assert_ne!(first.path(), second.path());
        let first_path = first.path().to_owned();
        drop(first);
        assert!(!first_path.exists());
        let second_path = second.path().to_owned();
        drop(second);
        assert!(!second_path.exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn export_owner_rejects_reparse_parent_before_writing() {
        let root = temp_root("sky-xtask-export-reparse");
        fs::create_dir_all(root.join("target/outside")).unwrap();
        create_directory_link(
            &root.join("target/outside"),
            &root.join("target/xtask-binding-exports"),
        )
        .unwrap();
        assert!(OwnedExportDirectory::create(&root).is_err());
        assert_eq!(
            fs::read_dir(root.join("target/outside")).unwrap().count(),
            0,
            "rejected output parent must not be modified"
        );
        remove_directory_link(&root.join("target/xtask-binding-exports")).unwrap();
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn binding_inventory_rejects_nested_reparse_point_without_following_it() {
        let root = temp_root("sky-xtask-binding-reparse-entry");
        let exported = root.join("exported");
        let outside = root.join("outside");
        fs::create_dir_all(&exported).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("outside.ts"), "outside").unwrap();
        create_directory_link(&outside, &exported.join("linked")).unwrap();
        assert!(collect_binding_files(&exported).is_err());
        assert_eq!(fs::read(outside.join("outside.ts")).unwrap(), b"outside");
        remove_directory_link(&exported.join("linked")).unwrap();
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn binding_comparison_rejects_missing_extra_and_stale_files() {
        let root = temp_root("sky-xtask-binding-inventory");
        let checked_in = root.join("apps/desktop/src/bridge/generated");
        let exported = root.join("exported");
        write_binding_fixture(&checked_in, 0);
        write_binding_fixture(&exported, 0);
        fs::remove_file(exported.join("index.ts")).unwrap();
        fs::remove_file(exported.join("serde_json/JsonValue.ts")).unwrap();
        assert!(compare_generated_bindings(&root, &exported).is_ok());

        fs::remove_file(exported.join("Type000.ts")).unwrap();
        assert!(compare_generated_bindings(&root, &exported).is_err());
        fs::write(
            exported.join("Type000.ts"),
            "export type Type000 = number;\n",
        )
        .unwrap();

        fs::write(
            exported.join("Unexpected.ts"),
            "export type Unexpected = null;\n",
        )
        .unwrap();
        assert!(compare_generated_bindings(&root, &exported).is_err());
        fs::remove_file(exported.join("Unexpected.ts")).unwrap();

        fs::write(
            exported.join("Type000.ts"),
            "export type Type000 = string;\n",
        )
        .unwrap();
        assert!(compare_generated_bindings(&root, &exported).is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn generation_replaces_only_owned_outputs_and_preserves_support_files() {
        let root = temp_root("sky-xtask-binding-replace");
        let checked_in = root.join("apps/desktop/src/bridge/generated");
        let exported = root.join("exported");
        fs::create_dir_all(&checked_in).unwrap();
        for support in SUPPORT_FILES {
            let path = checked_in.join(support);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, format!("support {support}\n")).unwrap();
        }
        let old = generated_fixture_map(0);
        for (name, bytes) in &old {
            fs::write(checked_in.join(name), bytes).unwrap();
        }
        let mut next = generated_fixture_map(1);
        next.remove("Type000.ts");
        next.insert(
            "Replacement.ts".to_owned(),
            b"export type Replacement = string;\n".to_vec(),
        );
        fs::create_dir_all(&exported).unwrap();
        for (name, bytes) in &next {
            fs::write(exported.join(name), bytes).unwrap();
        }
        let next_command_names = b"export const NEXT = 'next';\n";
        fs::write(exported.join("command_names.ts"), next_command_names).unwrap();
        let support_before = PRESERVED_SUPPORT_FILES
            .iter()
            .map(|support| {
                (
                    (*support).to_owned(),
                    fs::read(checked_in.join(support)).unwrap(),
                )
            })
            .collect::<BTreeMap<_, _>>();

        replace_generated_bindings(&root, &exported, &next).unwrap();

        let after = collect_binding_files(&checked_in).unwrap();
        assert_eq!(after.len(), CHECKED_IN_BINDING_COUNT);
        assert!(!checked_in.join("Type000.ts").exists());
        assert_eq!(
            after.get("Replacement.ts").unwrap(),
            next.get("Replacement.ts").unwrap()
        );
        assert_eq!(
            after.get("command_names.ts").unwrap(),
            &normalized_text_bytes(next_command_names.to_vec())
        );
        for (support, bytes) in support_before {
            assert_eq!(
                after.get(&support).unwrap(),
                &bytes,
                "support file {support}"
            );
        }
        assert!(safe_generated_destination(&checked_in, "../outside.ts").is_err());
        assert!(safe_generated_destination(&checked_in, "index.ts").is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    struct TestDirectory {
        path: PathBuf,
    }

    impl TestDirectory {
        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl std::ops::Deref for TestDirectory {
        type Target = Path;

        fn deref(&self) -> &Self::Target {
            self.path()
        }
    }

    impl AsRef<Path> for TestDirectory {
        fn as_ref(&self) -> &Path {
            self.path()
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            if let Err(error) = fs::remove_dir_all(&self.path)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                eprintln!(
                    "failed to clean binding test fixture {}: {error}",
                    self.path.display()
                );
            }
        }
    }

    fn temp_root(name: &str) -> TestDirectory {
        for attempt in 0..8 {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock is after the Unix epoch")
                .as_nanos();
            let path = std::env::temp_dir()
                .join(format!("{name}-{}-{nonce}-{attempt}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return TestDirectory { path },
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!(
                    "could not create binding test fixture {}: {error}",
                    path.display()
                ),
            }
        }
        panic!("could not allocate a unique binding test fixture")
    }

    fn generated_fixture_map(seed: usize) -> BTreeMap<String, Vec<u8>> {
        (0..GENERATED_BINDING_COUNT)
            .map(|index| {
                let name = format!("Type{index:03}.ts");
                let bytes = format!("export type Type{index:03} = {seed};\n").into_bytes();
                (name, bytes)
            })
            .collect()
    }

    fn write_binding_fixture(directory: &Path, seed: usize) {
        fs::create_dir_all(directory).unwrap();
        for support in SUPPORT_FILES {
            let path = directory.join(support);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, format!("support {support}\n")).unwrap();
        }
        for (name, bytes) in generated_fixture_map(seed) {
            fs::write(directory.join(name), bytes).unwrap();
        }
    }

    #[cfg(unix)]
    fn create_directory_link(target: &Path, link: &Path) -> std::io::Result<()> {
        std::os::unix::fs::symlink(target, link)
    }

    #[cfg(unix)]
    fn remove_directory_link(link: &Path) -> std::io::Result<()> {
        fs::remove_file(link)
    }

    #[cfg(windows)]
    fn create_directory_link(target: &Path, link: &Path) -> std::io::Result<()> {
        let quote = |path: &Path| format!("'{}'", path.to_string_lossy().replace('\'', "''"));
        let command = format!(
            "New-Item -ItemType Junction -Path {} -Target {} | Out-Null",
            quote(link),
            quote(target)
        );
        let status = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg(command)
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(std::io::Error::other(
                "could not create directory junction fixture",
            ))
        }
    }

    #[cfg(windows)]
    fn remove_directory_link(link: &Path) -> std::io::Result<()> {
        fs::remove_dir(link)
    }
}
