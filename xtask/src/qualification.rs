use crate::{Result, process, repo};
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

mod report;
#[cfg(test)]
mod tests;
use report::{ValidationSummary, validate_report_bytes};

const MAX_REPORT_BYTES: usize = 64 * 1024;
const LIFECYCLE_TIMEOUT: Duration = Duration::from_secs(30 * 60);
#[cfg(windows)]
const REPARSE_POINT_ATTRIBUTE: u32 = 0x400;

#[derive(Clone, Debug, PartialEq, Eq)]
struct SourceIdentity {
    sha: String,
    tree: String,
}

#[derive(Clone, Debug)]
struct OutputTarget {
    path: PathBuf,
    parent: PathBuf,
}

pub fn usage() -> &'static str {
    "Usage:\n  cargo xtask qualification lifecycle --output <absolute-external-new-json-path>\n  cargo xtask qualification validate --report <absolute-json-path>"
}

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("lifecycle") => {
            if args.len() != 3 || args[1] != "--output" {
                return Err(format!(
                    "qualification lifecycle requires exactly --output <absolute-external-new-json-path>\n{}",
                    usage()
                )
                .into());
            }
            run_lifecycle(root, Path::new(&args[2]))
        }
        Some("validate") => {
            if args.len() != 3 || args[1] != "--report" {
                return Err(format!(
                    "qualification validate requires exactly --report <absolute-json-path>\n{}",
                    usage()
                )
                .into());
            }
            run_validate(root, Path::new(&args[2]))
        }
        Some("--help" | "-h" | "help") if args.len() == 1 => {
            println!("{}", usage());
            Ok(())
        }
        Some(other) => Err(format!(
            "unsupported qualification operation {other:?};\n{}",
            usage()
        )
        .into()),
        None => Err(format!("qualification requires an operation;\n{}", usage()).into()),
    }
}

fn run_lifecycle(root: &Path, output: &Path) -> Result<()> {
    let identity = current_source_identity(root)?;
    let target = validate_output_target(root, output)?;

    let args = vec![
        "run".to_owned(),
        "--quiet".to_owned(),
        "--locked".to_owned(),
        "--offline".to_owned(),
        "--manifest-path".to_owned(),
        root.join("Cargo.toml").to_string_lossy().into_owned(),
        "-p".to_owned(),
        "sky_player".to_owned(),
        "--features".to_owned(),
        "test-support".to_owned(),
        "--example".to_owned(),
        "dispatch_lifecycle_evidence".to_owned(),
        "--".to_owned(),
        "--source-sha".to_owned(),
        identity.sha.clone(),
        "--source-tree".to_owned(),
        identity.tree.clone(),
    ];
    let child = process::capture_owned_timeout_runtime_only(
        OsStr::new("cargo"),
        &args,
        root,
        &[],
        LIFECYCLE_TIMEOUT,
    )?;
    if !child.status.success() {
        let code = child
            .status
            .code()
            .map_or_else(|| "signal".to_owned(), |value| value.to_string());
        return Err(format!(
            "offline lifecycle producer failed (exit={code}, status={}): {}",
            child.status,
            String::from_utf8_lossy(&child.stderr)
        )
        .into());
    }
    if child.stdout.is_empty() || child.stdout.len() >= MAX_REPORT_BYTES {
        return Err(format!(
            "offline lifecycle producer output must be a nonempty JSON report smaller than {MAX_REPORT_BYTES} bytes"
        )
        .into());
    }

    let summary = validate_report_bytes(&child.stdout, &identity).map_err(|error| {
        format!("offline lifecycle producer emitted invalid schema-v4 evidence: {error}")
    })?;
    ensure_same_identity(
        &identity,
        &current_source_identity(root)?,
        "after lifecycle production and validation",
    )?;

    let branch = current_branch(root)?;
    let artifact = write_report_atomically(root, &target, &child.stdout, &identity)?;
    print_summary(
        &summary,
        &artifact.path,
        &artifact.sha256,
        branch.as_deref(),
    );
    Ok(())
}

fn run_validate(root: &Path, report_path: &Path) -> Result<()> {
    let identity = current_source_identity(root)?;
    let report = validate_input_path(report_path)?;
    let bytes = read_bounded_file(&report.path)?;
    let summary = validate_report_bytes(&bytes, &identity).map_err(|error| {
        format!(
            "lifecycle report {} is invalid: {error}",
            report.path.display()
        )
    })?;
    ensure_same_identity(
        &identity,
        &current_source_identity(root)?,
        "after lifecycle report validation",
    )?;
    let digest = digest_bytes(&bytes);
    let branch = current_branch(root)?;
    print_summary(&summary, &report.path, &digest, branch.as_deref());
    Ok(())
}

fn current_source_identity(root: &Path) -> Result<SourceIdentity> {
    let status = process::capture_text_runtime_only(
        "git",
        &["status", "--porcelain=v1", "--untracked-files=all"],
        root,
    )?;
    if !status.is_empty() {
        return Err(format!(
            "qualification requires a clean tracked and untracked worktree; found {status}"
        )
        .into());
    }
    let sha = process::capture_text_runtime_only("git", &["rev-parse", "--verify", "HEAD"], root)?;
    let tree =
        process::capture_text_runtime_only("git", &["rev-parse", "--verify", "HEAD^{tree}"], root)?;
    if !is_git_object_id(&sha) || !is_git_object_id(&tree) {
        return Err("Git source identity must contain full lowercase SHA-1 object IDs".into());
    }
    Ok(SourceIdentity { sha, tree })
}

fn current_branch(root: &Path) -> Result<Option<String>> {
    let branch = process::capture_text_runtime_only("git", &["branch", "--show-current"], root)?;
    Ok((!branch.is_empty()).then_some(branch))
}

fn is_git_object_id(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn ensure_same_identity(
    expected: &SourceIdentity,
    actual: &SourceIdentity,
    when: &str,
) -> Result<()> {
    if expected != actual {
        return Err(format!(
            "Git source identity changed {when}: expected {} tree {}, found {} tree {}",
            expected.sha, expected.tree, actual.sha, actual.tree
        )
        .into());
    }
    Ok(())
}

fn validate_output_target(root: &Path, path: &Path) -> Result<OutputTarget> {
    validate_json_absolute_path(path, "--output")?;
    let parent = path.parent().ok_or("--output has no parent directory")?;
    let file_name = path.file_name().ok_or("--output has no filename")?;
    validate_existing_directory_chain(parent, "--output parent")?;
    let canonical_parent = fs::canonicalize(parent)?;
    let canonical_root = fs::canonicalize(root)?;
    if path_is_within(&canonical_parent, &canonical_root) {
        return Err("--output must be outside the repository checkout".into());
    }
    let resolved = canonical_parent.join(file_name);
    match fs::symlink_metadata(&resolved) {
        Ok(_) => return Err("--output destination already exists".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("cannot inspect --output destination: {error}").into()),
    }
    Ok(OutputTarget {
        path: resolved,
        parent: canonical_parent,
    })
}

fn validate_input_path(path: &Path) -> Result<OutputTarget> {
    validate_json_absolute_path(path, "--report")?;
    let parent = path.parent().ok_or("--report has no parent directory")?;
    let file_name = path.file_name().ok_or("--report has no filename")?;
    validate_existing_directory_chain(parent, "--report parent")?;
    let canonical_parent = fs::canonicalize(parent)?;
    let candidate = canonical_parent.join(file_name);
    let metadata = fs::symlink_metadata(&candidate)
        .map_err(|error| format!("cannot inspect --report: {error}"))?;
    if is_reparse_point(&metadata) || !metadata.is_file() {
        return Err("--report must be a regular file without symlink/reparse indirection".into());
    }
    let canonical_report = fs::canonicalize(&candidate)?;
    if !same_path(&canonical_report, &candidate) {
        return Err("--report resolves through a path alias".into());
    }
    Ok(OutputTarget {
        path: candidate,
        parent: canonical_parent,
    })
}

fn validate_json_absolute_path(path: &Path, option: &str) -> Result<()> {
    if !path.is_absolute() {
        return Err(format!("{option} requires an absolute path").into());
    }
    if path
        .components()
        .any(|part| matches!(part, Component::CurDir | Component::ParentDir))
    {
        return Err(format!("{option} does not allow dot or parent traversal components").into());
    }
    let extension = path
        .extension()
        .and_then(OsStr::to_str)
        .ok_or_else(|| format!("{option} requires a .json filename"))?;
    if !extension.eq_ignore_ascii_case("json") {
        return Err(format!("{option} requires a .json filename").into());
    }
    if !matches!(path.file_name(), Some(name) if !name.is_empty()) {
        return Err(format!("{option} requires a normal filename").into());
    }
    Ok(())
}

fn validate_existing_directory_chain(path: &Path, label: &str) -> Result<()> {
    if !path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, Component::CurDir | Component::ParentDir))
    {
        return Err(format!("{label} must be absolute and contain no traversal components").into());
    }
    let mut current = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) => current.push(component.as_os_str()),
            Component::RootDir => current.push(component.as_os_str()),
            Component::Normal(_) => {
                current.push(component.as_os_str());
                let metadata = fs::symlink_metadata(&current).map_err(|error| {
                    format!(
                        "{label} component {} is unavailable: {error}",
                        current.display()
                    )
                })?;
                if is_reparse_point(&metadata) || !metadata.is_dir() {
                    return Err(format!(
                        "{label} component {} is not a real directory",
                        current.display()
                    )
                    .into());
                }
            }
            Component::CurDir | Component::ParentDir => {
                unreachable!("path traversal checked above")
            }
        }
    }
    let metadata = fs::symlink_metadata(path)?;
    if is_reparse_point(&metadata) || !metadata.is_dir() {
        return Err(format!("{label} is not a real directory").into());
    }
    Ok(())
}

fn is_reparse_point(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & REPARSE_POINT_ATTRIBUTE != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn path_is_within(path: &Path, root: &Path) -> bool {
    #[cfg(windows)]
    {
        let path = path.to_string_lossy().replace('/', "\\").to_lowercase();
        let root = root
            .to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase();
        path == root || path.starts_with(&(root + "\\"))
    }
    #[cfg(not(windows))]
    {
        path == root || path.starts_with(root)
    }
}

fn same_path(left: &Path, right: &Path) -> bool {
    #[cfg(windows)]
    {
        left.to_string_lossy()
            .replace('/', "\\")
            .eq_ignore_ascii_case(&right.to_string_lossy().replace('/', "\\"))
    }
    #[cfg(not(windows))]
    {
        left == right
    }
}

fn read_bounded_file(path: &Path) -> Result<Vec<u8>> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let mut file = options.open(path)?;
    let before = file.metadata()?;
    if !before.is_file() || is_reparse_point(&before) || before.len() >= MAX_REPORT_BYTES as u64 {
        return Err(
            format!("report must be a regular file smaller than {MAX_REPORT_BYTES} bytes").into(),
        );
    }
    let mut bytes = Vec::with_capacity(before.len() as usize);
    (&mut file)
        .take((MAX_REPORT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.is_empty() || bytes.len() >= MAX_REPORT_BYTES {
        return Err(
            format!("report must be nonempty and smaller than {MAX_REPORT_BYTES} bytes").into(),
        );
    }
    let after = file.metadata()?;
    if before.len() != after.len()
        || before.modified().ok() != after.modified().ok()
        || after.len() != bytes.len() as u64
    {
        return Err("report changed while it was being read".into());
    }
    Ok(bytes)
}

fn write_report_atomically(
    root: &Path,
    target: &OutputTarget,
    bytes: &[u8],
    identity: &SourceIdentity,
) -> Result<WrittenReport> {
    // Ownership is tracked only after create_new or hard_link succeeds. The
    // output parent must be a trusted directory; path cleanup is not an
    // adversarial filesystem race defense.
    let mut random = [0u8; 16];
    getrandom::fill(&mut random)?;
    let temp_name = format!(".dispatch-lifecycle-{}.tmp", repo::hex_digest(random));
    let temp = target.parent.join(temp_name);
    let mut staged = stage_report_with_writer(&temp, |file| {
        file.write_all(bytes)?;
        file.sync_all()
    })?;
    let mut output_created = false;

    let commit_result = (|| -> Result<WrittenReport> {
        let staged_bytes = read_staged_report(&mut staged)?;
        if staged_bytes != bytes {
            return Err("staged lifecycle report differs from producer bytes".into());
        }
        let staged_summary = validate_report_bytes(&staged_bytes, identity)
            .map_err(|error| format!("staged lifecycle report failed revalidation: {error}"))?;
        ensure_same_identity(
            identity,
            &current_source_identity(root)?,
            "before output commit",
        )?;
        let target_after_check = validate_output_target(root, &target.path)?;
        if !same_path(&target_after_check.path, &target.path)
            || !same_path(&target_after_check.parent, &target.parent)
        {
            return Err("--output parent identity changed before output commit".into());
        }
        create_output_link(&staged, bytes, &target.path, &mut output_created)?;
        let final_metadata = fs::symlink_metadata(&target.path)?;
        if is_reparse_point(&final_metadata) || !final_metadata.is_file() {
            return Err("new lifecycle output is no longer the regular staged report".into());
        }
        let final_bytes = read_bounded_file(&target.path)?;
        let final_summary = validate_report_bytes(&final_bytes, identity)
            .map_err(|error| format!("written lifecycle output failed revalidation: {error}"))?;
        if final_summary != staged_summary || final_bytes != staged_bytes {
            return Err(
                "written lifecycle output bytes differ from the validated producer bytes".into(),
            );
        }
        ensure_same_identity(
            identity,
            &current_source_identity(root)?,
            "after output write and validation",
        )?;
        let digest = digest_bytes(&final_bytes);
        Ok(WrittenReport {
            path: target.path.clone(),
            sha256: digest,
        })
    })();

    match commit_result {
        Ok(report) => {
            drop(staged.file);
            if let Err(error) = remove_owned_file(&temp, true) {
                let rollback = cleanup_output_link(&report.path, output_created);
                return Err(format_cleanup_error(
                    "lifecycle report staging cleanup failed before output commit",
                    rollback
                        .err()
                        .map(|cleanup| format!("created output cleanup failed: {cleanup}"))
                        .into_iter()
                        .chain(std::iter::once(format!("staging cleanup failed: {error}")))
                        .collect(),
                ));
            }
            Ok(report)
        }
        Err(error) => {
            drop(staged.file);
            let output_cleanup = cleanup_output_link(&target.path, output_created).err();
            let staging_cleanup = remove_owned_file(&temp, true).err();
            Err(format_cleanup_error(
                &error.to_string(),
                staging_cleanup
                    .map(|cleanup| format!("staging cleanup failed: {cleanup}"))
                    .into_iter()
                    .chain(
                        output_cleanup
                            .map(|cleanup| format!("created output cleanup failed: {cleanup}")),
                    )
                    .collect(),
            ))
        }
    }
}

#[derive(Debug)]
struct StagedReport {
    path: PathBuf,
    file: File,
}

fn stage_report_with_writer(
    path: &Path,
    write: impl FnOnce(&mut File) -> std::io::Result<()>,
) -> Result<StagedReport> {
    let mut file = OpenOptions::new()
        .write(true)
        .read(true)
        .create_new(true)
        .open(path)
        .map_err(|error| {
            format!("cannot create lifecycle staging file without clobbering: {error}")
        })?;
    let write_result = write(&mut file).map_err(|error| {
        format!(
            "could not write lifecycle staging file {}: {error}",
            path.display()
        )
    });
    if let Err(error) = write_result {
        drop(file);
        return match remove_owned_file(path, true) {
            Ok(()) => Err(error.into()),
            Err(cleanup) => Err(format_cleanup_error(
                &error,
                vec![format!("staging cleanup failed: {cleanup}")],
            )),
        };
    }
    Ok(StagedReport {
        path: path.to_path_buf(),
        file,
    })
}

fn read_staged_report(staged: &mut StagedReport) -> Result<Vec<u8>> {
    let metadata = staged.file.metadata()?;
    if !metadata.is_file()
        || is_reparse_point(&metadata)
        || metadata.len() >= MAX_REPORT_BYTES as u64
    {
        return Err(format!(
            "staged report must be a regular file smaller than {MAX_REPORT_BYTES} bytes"
        )
        .into());
    }
    staged.file.seek(SeekFrom::Start(0))?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    (&mut staged.file)
        .take((MAX_REPORT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.is_empty() || bytes.len() >= MAX_REPORT_BYTES {
        return Err(format!(
            "staged report must be nonempty and smaller than {MAX_REPORT_BYTES} bytes"
        )
        .into());
    }
    let after = staged.file.metadata()?;
    if metadata.len() != after.len() || after.len() != bytes.len() as u64 {
        return Err("staged report changed while it was being read".into());
    }
    Ok(bytes)
}

fn create_output_link(
    staged: &StagedReport,
    expected_bytes: &[u8],
    destination: &Path,
    output_created: &mut bool,
) -> Result<()> {
    if read_bounded_file(&staged.path)? != expected_bytes {
        return Err("lifecycle staging path changed from the validated producer bytes".into());
    }
    fs::hard_link(&staged.path, destination).map_err(|error| {
        format!("cannot atomically create new lifecycle output without clobbering: {error}")
    })?;
    *output_created = true;
    Ok(())
}

fn cleanup_output_link(destination: &Path, output_created: bool) -> Result<()> {
    if output_created {
        remove_owned_file(destination, true)
    } else {
        Ok(())
    }
}
fn remove_owned_file(path: &Path, owned: bool) -> Result<()> {
    if !owned {
        return Ok(());
    }
    match fs::symlink_metadata(path) {
        Ok(metadata) if !is_reparse_point(&metadata) && metadata.is_file() => {
            fs::remove_file(path).map_err(Into::into)
        }
        Ok(_) => Err(format!(
            "refusing to remove replaced or aliased file {}",
            path.display()
        )
        .into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn format_cleanup_error(
    operation_error: &str,
    cleanup: Vec<String>,
) -> Box<dyn std::error::Error + Send + Sync> {
    if cleanup.is_empty() {
        operation_error.to_owned().into()
    } else {
        format!("{operation_error}; {}", cleanup.join("; ")).into()
    }
}

#[derive(Clone, Debug)]
struct WrittenReport {
    path: PathBuf,
    sha256: String,
}

fn digest_bytes(bytes: &[u8]) -> String {
    repo::hex_digest(Sha256::digest(bytes))
}

fn print_summary(summary: &ValidationSummary, path: &Path, digest: &str, branch: Option<&str>) {
    if let Some(branch) = branch {
        println!("source_branch={branch}");
    }
    println!("source_sha={}", summary.source_sha);
    println!("source_tree_sha={}", summary.source_tree_sha);
    println!(
        "schema_version={} evidence_class={}",
        summary.schema_version, summary.evidence_class
    );
    println!("report_path={}", path.display());
    println!("report_sha256={digest}");
    println!("native_sendinput_calls=0");
}
