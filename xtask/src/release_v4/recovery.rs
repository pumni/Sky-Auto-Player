use super::{
    ATTESTATION_VERIFY_TIMEOUT, REPOSITORY, Transport, asset_api_endpoint, canonical_timestamp,
    decode_contents, required_api, sha256_hex, unique_temp, validate_stable_latest,
};
use crate::{Result, process, release_metadata, repo, version};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
mod process_smoke;

pub(super) fn linux_process_smoke(args: &[String]) -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        process_smoke::run(args)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = args;
        Err("Linux release subprocess smoke must run on Linux".into())
    }
}

const RECOVERY_WORKFLOW: &str =
    "pumni/Sky-Auto-Player/.github/workflows/v4-metadata-recovery.yml@refs/heads/main";
const SIGNER_WORKFLOW: &str = "pumni/Sky-Auto-Player/.github/workflows/release-v4.yml";
const PLAN_ARTIFACT_NAME: &str = "v4-metadata-recovery-plan";
const MAX_INSTALLER_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_SIGNATURE_BYTES: u64 = 64 * 1024;
const MAX_PLAN_BYTES: u64 = 256 * 1024;
const MAX_WORKFLOW_JOBS: usize = 64;
const MAX_WORKFLOW_JOB_PAGES: usize = 4;
struct ReleaseJobSpec {
    id: &'static str,
    workflow_name: &'static str,
    api_name: &'static str,
    prepublish: bool,
}

const RELEASE_METADATA_PROMOTE_JOB: &str = "Promote only the qualified release channel metadata";
const RELEASE_FINAL_VERIFY_JOB: &str = "Verify public release assets and updater metadata";

const COMMON_RELEASE_JOBS: [ReleaseJobSpec; 8] = [
    ReleaseJobSpec {
        id: "prepare",
        workflow_name: "Validate exact main source and release readiness",
        api_name: "Validate exact main source and release readiness",
        prepublish: true,
    },
    ReleaseJobSpec {
        id: "build_unsigned",
        workflow_name: "Build one unsigned Windows NSIS installer",
        api_name: "Build one unsigned Windows NSIS installer",
        prepublish: true,
    },
    ReleaseJobSpec {
        id: "sign_qualify",
        workflow_name: "Protected production signing and exact-byte qualification",
        api_name: "Protected production signing and exact-byte qualification",
        prepublish: true,
    },
    ReleaseJobSpec {
        id: "attest",
        workflow_name: "Verify qualified handoff and publish OIDC attestations",
        api_name: "Verify qualified handoff and publish OIDC attestations",
        prepublish: true,
    },
    ReleaseJobSpec {
        id: "metadata_probe",
        workflow_name: "Verify metadata App access before publication",
        api_name: "Verify metadata App access before publication",
        prepublish: true,
    },
    ReleaseJobSpec {
        id: "publish",
        workflow_name: "Verify attestations and publish immutable release assets",
        api_name: "Verify attestations and publish immutable release assets",
        prepublish: true,
    },
    ReleaseJobSpec {
        id: "metadata_promote",
        workflow_name: RELEASE_METADATA_PROMOTE_JOB,
        api_name: RELEASE_METADATA_PROMOTE_JOB,
        prepublish: false,
    },
    ReleaseJobSpec {
        id: "final_verify",
        workflow_name: RELEASE_FINAL_VERIFY_JOB,
        api_name: RELEASE_FINAL_VERIFY_JOB,
        prepublish: false,
    },
];

const CURRENT_SECURITY_JOBS: [ReleaseJobSpec; 2] = [
    ReleaseJobSpec {
        id: "rust_security",
        workflow_name: "Fresh Rust workspace security proof",
        api_name: "Fresh Rust workspace security proof / Rust workspace security",
        prepublish: true,
    },
    ReleaseJobSpec {
        id: "desktop_security",
        workflow_name: "Fresh Tauri desktop dependency security proof",
        api_name: "Fresh Tauri desktop dependency security proof / OSV security scan",
        prepublish: true,
    },
];

pub(crate) const CURRENT_RELEASE_JOB_IDS: [&str; 10] = [
    COMMON_RELEASE_JOBS[0].id,
    CURRENT_SECURITY_JOBS[0].id,
    CURRENT_SECURITY_JOBS[1].id,
    COMMON_RELEASE_JOBS[1].id,
    COMMON_RELEASE_JOBS[2].id,
    COMMON_RELEASE_JOBS[3].id,
    COMMON_RELEASE_JOBS[4].id,
    COMMON_RELEASE_JOBS[5].id,
    COMMON_RELEASE_JOBS[6].id,
    COMMON_RELEASE_JOBS[7].id,
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ReleaseTopology {
    HistoricalEightJob,
    CurrentTenJob,
}

impl ReleaseTopology {
    fn specs(self) -> Vec<&'static ReleaseJobSpec> {
        let mut specs = COMMON_RELEASE_JOBS.iter().collect::<Vec<_>>();
        if self == Self::CurrentTenJob {
            specs.extend(CURRENT_SECURITY_JOBS.iter());
        }
        specs
    }

    fn prepublish_jobs(self) -> Vec<&'static str> {
        self.specs()
            .into_iter()
            .filter(|spec| spec.prepublish)
            .map(|spec| spec.api_name)
            .collect()
    }
}
const RECOVERY_PLAN_JOB_CONCLUSIONS: [(&str, &str); 3] = [
    ("Validate operator dispatch", "success"),
    (
        "Verify immutable release and publish read-only plan",
        "success",
    ),
    ("Protected metadata-only apply", "skipped"),
];
static NEXT_DOWNLOAD_DIRECTORY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    UpdateStable,
    Noop,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct AssetRecord {
    name: String,
    size: u64,
    sha256: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    schema_version: u32,
    action: Action,
    plan_run: PlanRun,
    repository: String,
    release_id: u64,
    tag: String,
    version: String,
    source_sha: String,
    workflow_run_id: String,
    workflow_run_attempt: u32,
    published_at: String,
    latest_release_id: u64,
    latest_tag: String,
    latest_source_sha: String,
    assets: Vec<AssetRecord>,
    stable_before_version: Option<String>,
    stable_before_blob_sha: Option<String>,
    stable_before_sha256: Option<String>,
    stable_raw_sha256: Option<String>,
    beta_before_sha256: Option<String>,
    candidate_metadata_sha256: String,
    candidate_metadata: release_metadata::TauriMetadata,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct PlanRun {
    artifact_name: String,
    repository: String,
    run_id: String,
    run_attempt: u32,
    source_sha: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TransactionMarker {
    repository: String,
    run_id: String,
    run_attempt: u32,
    source_sha: String,
    version: String,
    tag: String,
}

struct DownloadedAssets {
    directory: PathBuf,
    installer: PathBuf,
    signature: PathBuf,
}

impl Drop for DownloadedAssets {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

trait ArtifactVerifier {
    fn verify_signature(&mut self, installer: &Path, signature: &Path, version: &str)
    -> Result<()>;
    fn verify_attestation(
        &mut self,
        subject: &Path,
        source_sha: &str,
        predicate_type: Option<&str>,
    ) -> Result<()>;
}

struct GitHubArtifactVerifier {
    read_only_token: String,
}

impl GitHubArtifactVerifier {
    fn new(read_only_token: String) -> Result<Self> {
        if read_only_token.is_empty()
            || read_only_token
                .bytes()
                .any(|byte| byte.is_ascii_whitespace())
        {
            return Err("metadata recovery read-only GitHub token is malformed".into());
        }
        Ok(Self { read_only_token })
    }
}

impl ArtifactVerifier for GitHubArtifactVerifier {
    fn verify_signature(
        &mut self,
        installer: &Path,
        signature: &Path,
        version: &str,
    ) -> Result<()> {
        crate::updater_trust::verify_updater_signature_for_version(installer, signature, version)
    }

    fn verify_attestation(
        &mut self,
        subject: &Path,
        source_sha: &str,
        predicate_type: Option<&str>,
    ) -> Result<()> {
        let mut args = vec![
            "attestation".to_owned(),
            "verify".to_owned(),
            subject
                .to_str()
                .ok_or("invalid release attestation subject path")?
                .to_owned(),
            "-R".to_owned(),
            REPOSITORY.to_owned(),
            "--source-digest".to_owned(),
            source_sha.to_owned(),
            "--signer-workflow".to_owned(),
            SIGNER_WORKFLOW.to_owned(),
        ];
        if let Some(predicate_type) = predicate_type {
            args.push("--predicate-type".to_owned());
            args.push(predicate_type.to_owned());
        }
        let output = process::capture_owned_timeout_runtime_only(
            std::ffi::OsStr::new("gh"),
            &args,
            &repo::root(),
            &[
                ("GH_TOKEN".to_owned(), self.read_only_token.clone()),
                ("GH_PAGER".to_owned(), "cat".to_owned()),
                ("PAGER".to_owned(), "cat".to_owned()),
            ],
            ATTESTATION_VERIFY_TIMEOUT,
        )?;
        if !output.status.success() {
            return Err(format!(
                "immutable release attestation verification failed: {}",
                super::safe_cli_error(&String::from_utf8_lossy(&output.stderr))
            )
            .into());
        }
        Ok(())
    }
}

pub(super) fn run(root: &Path, command: &str, args: &[String]) -> Result<()> {
    validate_runtime(root)?;
    let read_only_token =
        env::var("GH_TOKEN").map_err(|_| "GH_TOKEN read credential is required")?;
    let metadata_write_token = match command {
        "metadata-recovery-plan" => {
            if env::var_os(super::METADATA_WRITE_TOKEN_ENV).is_some() {
                return Err(
                    "read-only recovery plan must not receive a metadata write token".into(),
                );
            }
            None
        }
        "metadata-recovery-apply" => Some(
            env::var(super::METADATA_WRITE_TOKEN_ENV)
                .map_err(|_| "metadata recovery apply requires its separate stable-write token")?,
        ),
        _ => return Err("unknown metadata recovery operation".into()),
    };
    let mut transport =
        super::GhTransport::for_metadata_recovery(read_only_token.clone(), metadata_write_token)?;
    let mut verifier = GitHubArtifactVerifier::new(read_only_token)?;
    let mut tag = None;
    let mut output = None;
    let mut plan_path = None;
    let mut plan_run_id = None;
    let mut plan_sha256 = None;
    let mut confirmed = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--tag" => tag = Some(super::next_value(args, &mut index, "--tag")?),
            "--output" => {
                output = Some(PathBuf::from(super::next_value(
                    args, &mut index, "--output",
                )?))
            }
            "--plan" => {
                plan_path = Some(PathBuf::from(super::next_value(
                    args, &mut index, "--plan",
                )?))
            }
            "--plan-run-id" => {
                plan_run_id = Some(super::next_value(args, &mut index, "--plan-run-id")?)
            }
            "--plan-sha256" => {
                plan_sha256 = Some(super::next_value(args, &mut index, "--plan-sha256")?)
            }
            "--confirm-metadata-only-recovery" => confirmed = true,
            option => return Err(format!("unknown metadata recovery option: {option}").into()),
        }
        index += 1;
    }
    let tag = tag.ok_or("metadata recovery requires --tag <v4.x.y>")?;
    match command {
        "metadata-recovery-plan" => {
            let output = output.ok_or("metadata recovery plan requires --output <path>")?;
            if plan_path.is_some() || plan_run_id.is_some() || plan_sha256.is_some() || confirmed {
                return Err("metadata recovery plan accepts only --tag and --output".into());
            }
            let plan_run = current_plan_run()?;
            let plan = build_plan(&tag, plan_run, &mut transport, &mut verifier)?;
            write_plan(&output, &plan)?;
            println!(
                "V4 metadata recovery plan: PASS (action={:?}; tag={}; plan_sha256={})",
                plan.action,
                plan.tag,
                sha256_hex(&encode_plan(&plan)?)
            );
            Ok(())
        }
        "metadata-recovery-apply" => {
            if output.is_some() || !confirmed {
                return Err(
                    "metadata recovery apply requires --confirm-metadata-only-recovery and no --output".into(),
                );
            }
            let plan_path = plan_path.ok_or("metadata recovery apply requires --plan <path>")?;
            let plan_run_id = plan_run_id
                .as_deref()
                .ok_or("metadata recovery apply requires --plan-run-id <id>")?;
            let plan_sha256 = plan_sha256
                .as_deref()
                .ok_or("metadata recovery apply requires --plan-sha256 <sha256>")?;
            let plan_bytes = read_plan_file(&plan_path)?;
            apply(
                &tag,
                &plan_bytes,
                plan_run_id,
                plan_sha256,
                &mut transport,
                &mut verifier,
            )
        }
        _ => Err("unknown metadata recovery operation".into()),
    }
}

fn current_plan_run() -> Result<PlanRun> {
    let repository = env::var("GITHUB_REPOSITORY").map_err(|_| "GITHUB_REPOSITORY is required")?;
    let run_id = env::var("GITHUB_RUN_ID").map_err(|_| "GITHUB_RUN_ID is required")?;
    let run_attempt = env::var("GITHUB_RUN_ATTEMPT")
        .map_err(|_| "GITHUB_RUN_ATTEMPT is required")?
        .parse::<u32>()?;
    let source_sha = env::var("GITHUB_SHA").map_err(|_| "GITHUB_SHA is required")?;
    if !repository.eq_ignore_ascii_case(REPOSITORY)
        || run_id.is_empty()
        || run_id.len() > 20
        || !run_id.bytes().all(|byte| byte.is_ascii_digit())
        || run_attempt == 0
        || run_attempt > 100
        || source_sha.len() != 40
        || !source_sha.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err("metadata recovery plan workflow identity is invalid".into());
    }
    Ok(PlanRun {
        artifact_name: PLAN_ARTIFACT_NAME.to_owned(),
        repository: REPOSITORY.to_owned(),
        run_id,
        run_attempt,
        source_sha: source_sha.to_ascii_lowercase(),
    })
}

fn validate_runtime(root: &Path) -> Result<()> {
    let repository = env::var("GITHUB_REPOSITORY").map_err(|_| "GITHUB_REPOSITORY is required")?;
    let event = env::var("GITHUB_EVENT_NAME").map_err(|_| "GITHUB_EVENT_NAME is required")?;
    let reference = env::var("GITHUB_REF").map_err(|_| "GITHUB_REF is required")?;
    let workflow =
        env::var("GITHUB_WORKFLOW_REF").map_err(|_| "GITHUB_WORKFLOW_REF is required")?;
    let sha = env::var("GITHUB_SHA").map_err(|_| "GITHUB_SHA is required")?;
    if !repository.eq_ignore_ascii_case(REPOSITORY)
        || event != "workflow_dispatch"
        || reference != "refs/heads/main"
        || workflow != RECOVERY_WORKFLOW
        || sha.len() != 40
        || !sha.bytes().all(|byte| byte.is_ascii_hexdigit())
        || !repo::git_head(root, true)?.eq_ignore_ascii_case(&sha)
    {
        return Err(
            "metadata recovery requires the exact canonical main-only manual workflow context"
                .into(),
        );
    }
    Ok(())
}

fn parse_marker(release: &Value, tag: &str, version: &str) -> Result<TransactionMarker> {
    let body = release["body"]
        .as_str()
        .ok_or("immutable release body is missing the transaction marker")?;
    const MARKER: &str = "<!-- v4-release-tx:";
    let mut matches = body.match_indices(MARKER);
    let (start, _) = matches
        .next()
        .ok_or("immutable release body has no release transaction marker")?;
    if matches.next().is_some() {
        return Err("immutable release body has duplicate transaction markers".into());
    }
    let end = body[start..]
        .find("-->")
        .ok_or("immutable release transaction marker is unterminated")?
        + start;
    if !body[end + 3..].trim().is_empty() {
        return Err("immutable release transaction marker is not the final body content".into());
    }
    let raw = body[start + MARKER.len()..end].trim();
    let marker: TransactionMarker = serde_json::from_str(raw)?;
    if marker.repository != REPOSITORY
        || marker.tag != tag
        || marker.version != version
        || marker.tag != format!("v{}", marker.version)
        || marker.source_sha.len() != 40
        || !marker
            .source_sha
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
        || marker.run_id.is_empty()
        || marker.run_id.len() > 20
        || !marker.run_id.bytes().all(|byte| byte.is_ascii_digit())
        || marker.run_attempt == 0
        || marker.run_attempt > 100
    {
        return Err("immutable release transaction marker conflicts with the selected tag".into());
    }
    let required_fields = [
        "repository",
        "run_id",
        "run_attempt",
        "source_sha",
        "version",
        "tag",
    ];
    if required_fields
        .iter()
        .any(|field| raw.matches(&format!("\"{field}\"")).count() != 1)
    {
        return Err(
            "immutable release transaction marker contains duplicate identity fields".into(),
        );
    }
    Ok(marker)
}

fn validate_release(release: &Value, id: u64, tag: &str, version: &str) -> Result<()> {
    let parsed = version::parse(version)?;
    version::validate_channel("stable", version, &parsed)?;
    if release["id"].as_u64() != Some(id)
        || id == 0
        || release["tag_name"] != tag
        || tag != format!("v{version}")
        || release["draft"] != false
        || release["prerelease"] != false
        || release["immutable"] != true
    {
        return Err(
            "metadata recovery requires the exact immutable published stable release".into(),
        );
    }
    canonical_timestamp(
        release["published_at"]
            .as_str()
            .ok_or("immutable release timestamp is missing")?,
    )?;
    Ok(())
}

fn workflow_job_field<'a>(block: &'a str, key: &str) -> Result<Option<&'a str>> {
    let prefix = format!("{key}:");
    let mut found = None;
    for line in block.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if indent == 4
            && let Some(value) = trimmed.strip_prefix(&prefix)
        {
            if found.is_some() {
                return Err(format!("workflow job contains duplicate `{key}` field").into());
            }
            found = Some(value.trim());
        }
    }
    Ok(found)
}

fn workflow_job_with_inputs(block: &str) -> Result<std::collections::BTreeMap<String, String>> {
    let mut inputs = std::collections::BTreeMap::new();
    let mut in_with = false;
    let mut seen_with = false;
    for line in block.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if indent == 4 {
            if trimmed == "with:" {
                if seen_with {
                    return Err("workflow job contains duplicate `with:` mapping".into());
                }
                in_with = true;
                seen_with = true;
            } else {
                in_with = false;
            }
            continue;
        }
        if !in_with {
            continue;
        }
        if indent != 6 {
            return Err("workflow job `with:` mapping has unsupported indentation".into());
        }
        let Some((key, value)) = trimmed.split_once(':') else {
            return Err("workflow job `with:` mapping contains an unsupported entry".into());
        };
        let key = key.trim();
        if key.is_empty()
            || !key
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
        {
            return Err("workflow job `with:` mapping contains an unsupported input key".into());
        }
        let value = value.trim();
        if value.is_empty() {
            return Err("workflow job `with:` input must be a single-line scalar".into());
        }
        if inputs.insert(key.to_owned(), value.to_owned()).is_some() {
            return Err(format!("workflow job `with:` contains duplicate input `{key}`").into());
        }
    }
    Ok(inputs)
}

fn parse_release_topology(workflow_yaml: &str) -> Result<ReleaseTopology> {
    let normalized = workflow_yaml.replace("\r\n", "\n").replace('\r', "\n");
    let blocks = crate::checks::workflow::workflow_job_blocks_strict(&normalized)?;
    let job_map = blocks
        .iter()
        .map(|(id, block)| (id.as_str(), block.as_str()))
        .collect::<std::collections::BTreeMap<_, _>>();
    let observed_ids = job_map
        .keys()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    let historical_ids = COMMON_RELEASE_JOBS
        .iter()
        .map(|spec| spec.id)
        .collect::<std::collections::BTreeSet<_>>();
    let current_ids = historical_ids
        .iter()
        .copied()
        .chain(CURRENT_SECURITY_JOBS.iter().map(|spec| spec.id))
        .collect::<std::collections::BTreeSet<_>>();
    let topology = if observed_ids == historical_ids {
        ReleaseTopology::HistoricalEightJob
    } else if observed_ids == current_ids {
        ReleaseTopology::CurrentTenJob
    } else {
        return Err(
            "release workflow at source SHA has an unsupported or unknown job topology".into(),
        );
    };
    for spec in topology.specs() {
        let block = job_map
            .get(spec.id)
            .ok_or("release workflow at source SHA is missing an expected job")?;
        if workflow_job_field(block, "name")? != Some(spec.workflow_name) {
            return Err("release workflow at source SHA has an unexpected job display name".into());
        }
    }
    if topology == ReleaseTopology::CurrentTenJob {
        let rust_block = job_map["rust_security"];
        if workflow_job_field(rust_block, "uses")? != Some("./.github/workflows/rust-security.yml")
        {
            return Err(
                "rust_security job does not use the canonical rust-security workflow".into(),
            );
        }
        let rust_with = workflow_job_with_inputs(rust_block)?;
        if rust_with.get("source_sha").map(String::as_str) != Some("${{ github.sha }}")
            || rust_with.len() != 1
        {
            return Err(
                "rust_security job must bind only exact source_sha=${{ github.sha }}".into(),
            );
        }

        let desktop_block = job_map["desktop_security"];
        if workflow_job_field(desktop_block, "uses")?
            != Some("./.github/workflows/javascript-security.yml")
        {
            return Err(
                "desktop_security job does not use the canonical javascript-security workflow"
                    .into(),
            );
        }
        let desktop_with = workflow_job_with_inputs(desktop_block)?;
        if desktop_with.get("ecosystem").map(String::as_str) != Some("desktop")
            || desktop_with.get("source_sha").map(String::as_str) != Some("${{ github.sha }}")
            || desktop_with.get("require_main").map(String::as_str) != Some("true")
            || desktop_with.len() != 3
        {
            return Err(
                "desktop_security job must bind ecosystem=desktop, source_sha=${{ github.sha }}, and require_main=true".into(),
            );
        }
    }
    Ok(topology)
}

fn resolve_release_topology(
    transport: &mut dyn Transport,
    source_sha: &str,
) -> Result<ReleaseTopology> {
    let endpoint = format!(
        "repos/{REPOSITORY}/contents/.github/workflows/release-v4.yml?ref={}",
        source_sha.to_ascii_lowercase()
    );
    let content = required_api(transport, "GET", &endpoint, None)?;
    let bytes = decode_contents(&content)?;
    let workflow_yaml = String::from_utf8(bytes)
        .map_err(|_| "release workflow at source SHA is not valid UTF-8")?;
    parse_release_topology(&workflow_yaml)
}

fn validate_release_run(transport: &mut dyn Transport, marker: &TransactionMarker) -> Result<()> {
    validate_release_run_with_page_size(transport, marker, 100)
}

fn validate_release_run_with_page_size(
    transport: &mut dyn Transport,
    marker: &TransactionMarker,
    page_size: usize,
) -> Result<()> {
    let run = required_api(
        transport,
        "GET",
        &format!("repos/{REPOSITORY}/actions/runs/{}", marker.run_id),
        None,
    )?;
    if !super::valid_workflow_run(&run, Some(&marker.source_sha), REPOSITORY)
        || run["head_branch"] != "main"
        || run["run_attempt"].as_u64() != Some(u64::from(marker.run_attempt))
        || run["status"] != "completed"
        || !matches!(run["conclusion"].as_str(), Some("success" | "failure"))
    {
        return Err(
            "release workflow run does not match the immutable release transaction marker".into(),
        );
    }

    let topology = resolve_release_topology(transport, &marker.source_sha)?;
    let prepublish_jobs = topology.prepublish_jobs();
    let jobs = list_run_attempt_jobs(transport, &marker.run_id, marker.run_attempt, page_size)?;
    let jobs = exact_job_map(
        &jobs,
        &prepublish_jobs,
        Some(&[RELEASE_METADATA_PROMOTE_JOB, RELEASE_FINAL_VERIFY_JOB]),
    )?;
    let run_id = marker.run_id.parse::<u64>()?;
    for &name in &prepublish_jobs {
        let job = jobs
            .get(name)
            .ok_or("release publication prerequisite job is missing")?;
        validate_job_identity(job, run_id, &marker.source_sha, name)?;
        if job["status"] != "completed" || job["conclusion"] != "success" {
            return Err(format!("release publication prerequisite did not succeed: {name}").into());
        }
    }

    let metadata_promote = jobs
        .get(RELEASE_METADATA_PROMOTE_JOB)
        .ok_or("release metadata promotion job is missing")?;
    let final_verify = jobs
        .get(RELEASE_FINAL_VERIFY_JOB)
        .ok_or("release final verification job is missing")?;
    validate_job_identity(
        metadata_promote,
        run_id,
        &marker.source_sha,
        RELEASE_METADATA_PROMOTE_JOB,
    )?;
    validate_job_identity(
        final_verify,
        run_id,
        &marker.source_sha,
        RELEASE_FINAL_VERIFY_JOB,
    )?;
    if metadata_promote["status"] != "completed" || final_verify["status"] != "completed" {
        return Err("post-publication release jobs are incomplete or ambiguous".into());
    }
    match run["conclusion"].as_str() {
        Some("success")
            if metadata_promote["conclusion"] == "success"
                && final_verify["conclusion"] == "success" => {}
        Some("failure")
            if matches!(
                metadata_promote["conclusion"].as_str(),
                Some("failure" | "timed_out")
            ) && final_verify["conclusion"] == "skipped" => {}
        _ => {
            return Err(
                "failed release run is recoverable only when publish succeeded and metadata promotion failed".into(),
            );
        }
    }
    Ok(())
}

fn validate_recovery_plan_run(transport: &mut dyn Transport, plan_run: &PlanRun) -> Result<()> {
    if plan_run.artifact_name != PLAN_ARTIFACT_NAME
        || plan_run.repository != REPOSITORY
        || plan_run.run_id.is_empty()
        || plan_run.run_id.len() > 20
        || !plan_run.run_id.bytes().all(|byte| byte.is_ascii_digit())
        || plan_run.run_attempt == 0
        || plan_run.run_attempt > 100
        || plan_run.source_sha.len() != 40
        || !plan_run
            .source_sha
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
    {
        return Err("reviewed plan artifact origin is malformed".into());
    }
    let run = required_api(
        transport,
        "GET",
        &format!("repos/{REPOSITORY}/actions/runs/{}", plan_run.run_id),
        None,
    )?;
    if !valid_recovery_run(&run, &plan_run.source_sha)
        || run["run_attempt"].as_u64() != Some(u64::from(plan_run.run_attempt))
        || run["status"] != "completed"
        || run["conclusion"] != "success"
    {
        return Err(
            "reviewed plan artifact is not from the exact successful main recovery run".into(),
        );
    }
    let jobs = list_run_attempt_jobs(transport, &plan_run.run_id, plan_run.run_attempt, 100)?;
    let expected_names = RECOVERY_PLAN_JOB_CONCLUSIONS.map(|(name, _)| name);
    let jobs = exact_job_map(&jobs, &expected_names, None)?;
    let run_id = plan_run.run_id.parse::<u64>()?;
    for (name, expected_conclusion) in RECOVERY_PLAN_JOB_CONCLUSIONS {
        let job = jobs
            .get(name)
            .ok_or("recovery plan workflow job is missing")?;
        validate_job_identity(job, run_id, &plan_run.source_sha, name)?;
        if job["status"] != "completed" || job["conclusion"] != expected_conclusion {
            return Err(format!(
                "recovery plan workflow job has an unexpected status or conclusion: {name}"
            )
            .into());
        }
    }
    Ok(())
}

fn valid_recovery_run(run: &Value, source_sha: &str) -> bool {
    let path = run["path"].as_str().unwrap_or_default().replace('\\', "/");
    path == ".github/workflows/v4-metadata-recovery.yml"
        && run["event"] == "workflow_dispatch"
        && run["repository"]["full_name"] == REPOSITORY
        && run["head_branch"] == "main"
        && run["head_sha"]
            .as_str()
            .is_some_and(|sha| sha.eq_ignore_ascii_case(source_sha))
}

fn list_run_attempt_jobs(
    transport: &mut dyn Transport,
    run_id: &str,
    run_attempt: u32,
    per_page: usize,
) -> Result<Vec<Value>> {
    if per_page == 0 || per_page > 100 {
        return Err("workflow job page size is outside the GitHub API bound".into());
    }
    let mut total_count = None;
    let mut jobs = Vec::new();
    let mut job_ids = std::collections::BTreeSet::new();
    for page in 1..=MAX_WORKFLOW_JOB_PAGES {
        let endpoint = format!(
            "repos/{REPOSITORY}/actions/runs/{run_id}/attempts/{run_attempt}/jobs?per_page={per_page}&page={page}"
        );
        let response = required_api(transport, "GET", &endpoint, None)?;
        let observed_total = response["total_count"]
            .as_u64()
            .and_then(|count| usize::try_from(count).ok())
            .filter(|count| *count > 0 && *count <= MAX_WORKFLOW_JOBS)
            .ok_or("workflow attempt job inventory is empty or exceeds its bound")?;
        if total_count.is_some_and(|expected| expected != observed_total) {
            return Err("workflow attempt job inventory changed across pages".into());
        }
        total_count = Some(observed_total);
        let page_jobs = response["jobs"]
            .as_array()
            .ok_or("workflow attempt jobs response omitted its job array")?;
        let expected_page_len = per_page.min(observed_total.saturating_sub(jobs.len()));
        if page_jobs.len() != expected_page_len {
            return Err("workflow attempt job page is incomplete or duplicated".into());
        }
        for job in page_jobs {
            let id = job["id"]
                .as_u64()
                .filter(|id| *id > 0)
                .ok_or("workflow attempt job omitted its numeric ID")?;
            if !job_ids.insert(id) {
                return Err("workflow attempt job pagination returned a duplicate job".into());
            }
            jobs.push(job.clone());
        }
        if jobs.len() == observed_total {
            return Ok(jobs);
        }
    }
    Err("workflow attempt job inventory exceeded the pagination bound".into())
}

fn exact_job_map<'a>(
    jobs: &'a [Value],
    required: &[&str],
    optional: Option<&[&str]>,
) -> Result<std::collections::BTreeMap<&'a str, &'a Value>> {
    let mut expected = required
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    if let Some(optional) = optional {
        expected.extend(optional.iter().copied());
    }
    let mut observed = std::collections::BTreeMap::new();
    for job in jobs {
        let name = job["name"]
            .as_str()
            .ok_or("workflow job omitted its name")?;
        if !expected.contains(name) || observed.insert(name, job).is_some() {
            return Err(format!(
                "workflow job set contains an unexpected or duplicate job: {name}"
            )
            .into());
        }
    }
    if observed.len() != expected.len() {
        return Err("workflow attempt did not report the exact required job set".into());
    }
    Ok(observed)
}

fn validate_job_identity(
    job: &Value,
    run_id: u64,
    source_sha: &str,
    expected_name: &str,
) -> Result<()> {
    if job["run_id"].as_u64() != Some(run_id)
        || job["name"] != expected_name
        || !job["head_sha"]
            .as_str()
            .is_some_and(|sha| sha.eq_ignore_ascii_case(source_sha))
    {
        return Err(format!(
            "workflow job identity does not match its run attempt: {expected_name}"
        )
        .into());
    }
    Ok(())
}

fn exact_release(value: &Value, expected_id: u64, tag: &str, source_sha: &str) -> Result<()> {
    validate_stable_latest(value)?;
    if value["id"].as_u64() != Some(expected_id)
        || value["tag_name"] != tag
        || !value["target_commitish"]
            .as_str()
            .unwrap_or_default()
            .eq_ignore_ascii_case(source_sha)
    {
        return Err("GitHub Latest conflicts with the selected immutable release".into());
    }
    Ok(())
}

fn read_metadata(
    transport: &mut dyn Transport,
    channel: &str,
) -> Result<(Option<Vec<u8>>, Option<String>)> {
    let endpoint =
        format!("repos/{REPOSITORY}/contents/channels/{channel}/latest.json?ref=release-metadata");
    let Some(value) = transport.request("GET", &endpoint, None)? else {
        return Ok((None, None));
    };
    let bytes = decode_contents(&value)?;
    super::doctor_validate_metadata(&bytes, channel)?;
    let blob_sha = value["sha"]
        .as_str()
        .filter(|sha| sha.len() == 40 && sha.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or("release-metadata Contents API response omitted a valid blob SHA")?
        .to_owned();
    Ok((Some(bytes), Some(blob_sha)))
}

fn raw_endpoint(channel: &str) -> String {
    format!(
        "https://raw.githubusercontent.com/{REPOSITORY}/release-metadata/channels/{channel}/latest.json"
    )
}

fn build_plan(
    tag: &str,
    plan_run: PlanRun,
    transport: &mut dyn Transport,
    verifier: &mut dyn ArtifactVerifier,
) -> Result<Plan> {
    let version_value = tag
        .strip_prefix('v')
        .ok_or("recovery tag must start with v")?;
    let parsed_version = version::parse(version_value)?;
    version::validate_channel("stable", version_value, &parsed_version)?;
    if tag != format!("v{version_value}") {
        return Err("recovery tag is not the canonical stable SemVer tag".into());
    }
    let release = required_api(
        transport,
        "GET",
        &format!("repos/{REPOSITORY}/releases/tags/{tag}"),
        None,
    )?;
    let release_id = release["id"]
        .as_u64()
        .filter(|id| *id > 0)
        .ok_or("immutable release has no valid numeric id")?;
    validate_release(&release, release_id, tag, version_value)?;
    let source_sha = release["target_commitish"]
        .as_str()
        .filter(|sha| sha.len() == 40 && sha.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or("immutable release has no exact source SHA")?
        .to_ascii_lowercase();
    let marker = parse_marker(&release, tag, version_value)?;
    if !marker.source_sha.eq_ignore_ascii_case(&source_sha) {
        return Err("release source SHA conflicts with its transaction marker".into());
    }
    validate_release_run(transport, &marker)?;

    let latest = required_api(
        transport,
        "GET",
        &format!("repos/{REPOSITORY}/releases/latest"),
        None,
    )?;
    exact_release(&latest, release_id, tag, &source_sha)?;

    let installer_name = release_metadata::canonical_release_installer_name(version_value);
    let signature_name = format!("{installer_name}.sig");
    let assets = release["assets"]
        .as_array()
        .ok_or("immutable release omitted its asset inventory")?;
    let mut names = assets
        .iter()
        .map(|asset| asset["name"].as_str().unwrap_or_default())
        .collect::<Vec<_>>();
    names.sort_unstable();
    let mut expected_names = vec![installer_name.as_str(), signature_name.as_str()];
    expected_names.sort_unstable();
    if names != expected_names {
        return Err("immutable release assets are not the exact installer/signature pair".into());
    }
    let mut asset_records = Vec::new();
    let directory = loop {
        let sequence = NEXT_DOWNLOAD_DIRECTORY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = unique_temp(&env::temp_dir(), "sky-v4-metadata-recovery");
        let file_name = format!(
            "{}-{sequence}",
            path.file_name()
                .and_then(|name| name.to_str())
                .ok_or("temporary recovery directory name is invalid")?
        );
        let path = path.with_file_name(file_name);
        match fs::create_dir(&path) {
            Ok(()) => break path,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    };
    let downloaded = DownloadedAssets {
        installer: directory.join(release_metadata::canonical_installer_name(version_value)),
        signature: directory.join(format!(
            "{}.sig",
            release_metadata::canonical_installer_name(version_value)
        )),
        directory,
    };
    for (name, destination, max_size) in [
        (&installer_name, &downloaded.installer, MAX_INSTALLER_BYTES),
        (&signature_name, &downloaded.signature, MAX_SIGNATURE_BYTES),
    ] {
        let asset = assets
            .iter()
            .find(|asset| asset["name"] == *name)
            .ok_or("immutable release asset disappeared during inventory validation")?;
        let size = asset["size"]
            .as_u64()
            .filter(|size| *size > 0 && *size <= max_size)
            .ok_or_else(|| format!("immutable release asset size is invalid: {name}"))?;
        if asset["state"] != "uploaded" {
            return Err(format!("immutable release asset is not uploaded: {name}").into());
        }
        let api_digest = asset["digest"]
            .as_str()
            .and_then(|digest| digest.strip_prefix("sha256:"))
            .filter(|digest| {
                digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
            .ok_or_else(|| format!("immutable release asset has no valid SHA-256: {name}"))?
            .to_ascii_lowercase();
        let url = asset["url"]
            .as_str()
            .ok_or("release asset API URL is missing")?;
        transport.download(asset_api_endpoint(url)?, destination)?;
        let actual_size = fs::metadata(destination)?.len();
        let actual_digest = sha256_hex(&fs::read(destination)?);
        if actual_size != size || actual_digest != api_digest {
            return Err(format!(
                "immutable release downloaded bytes differ from API digest: {name}"
            )
            .into());
        }
        asset_records.push(AssetRecord {
            name: name.clone(),
            size,
            sha256: api_digest,
        });
    }
    asset_records.sort_by(|left, right| left.name.cmp(&right.name));
    verifier.verify_signature(&downloaded.installer, &downloaded.signature, version_value)?;
    verifier.verify_attestation(&downloaded.installer, &source_sha, None)?;
    verifier.verify_attestation(&downloaded.signature, &source_sha, None)?;
    verifier.verify_attestation(
        &downloaded.installer,
        &source_sha,
        Some("https://spdx.dev/Document/v2.3"),
    )?;

    let notes = release["body"]
        .as_str()
        .and_then(|body| {
            body.split_once("<!-- v4-release-tx:")
                .map(|(notes, _)| notes)
        })
        .ok_or("immutable release notes are missing")?;
    let notes = notes.trim_end_matches(['\r', '\n']);
    let published_at = canonical_timestamp(
        release["published_at"]
            .as_str()
            .ok_or("immutable release timestamp is missing")?,
    )?;
    let signature_text = fs::read_to_string(&downloaded.signature)?;
    let candidate_bytes = release_metadata::generate_bytes(
        release_metadata::Channel::Stable,
        version_value,
        notes,
        &published_at,
        release_metadata::WINDOWS_PLATFORM,
        &release_metadata::canonical_asset_url(version_value),
        &signature_text,
    )?;
    let candidate_metadata: release_metadata::TauriMetadata =
        serde_json::from_slice(&candidate_bytes)?;
    let (stable, stable_blob_sha) = read_metadata(transport, "stable")?;
    let (beta, _) = read_metadata(transport, "beta")?;
    let raw_stable = transport.raw_get(&raw_endpoint("stable"))?;
    if raw_stable != stable {
        return Err(
            "public stable endpoint does not match the release-metadata branch snapshot".into(),
        );
    }
    let stable_before_version = if let Some(bytes) = stable.as_deref() {
        let metadata: release_metadata::TauriMetadata = serde_json::from_slice(bytes)?;
        let current = version::parse(&metadata.version)?;
        let candidate = version::parse(version_value)?;
        if bytes != candidate_bytes && current >= candidate {
            return Err(
                "metadata recovery cannot replace same-version or newer stable metadata".into(),
            );
        }
        Some(metadata.version)
    } else {
        None
    };
    let action = if stable.as_deref() == Some(candidate_bytes.as_slice()) {
        Action::Noop
    } else {
        Action::UpdateStable
    };
    let beta_sha256 = beta.as_deref().map(sha256_hex);
    Ok(Plan {
        schema_version: 1,
        action,
        plan_run,
        repository: REPOSITORY.to_owned(),
        release_id,
        tag: tag.to_owned(),
        version: version_value.to_owned(),
        source_sha,
        workflow_run_id: marker.run_id,
        workflow_run_attempt: marker.run_attempt,
        published_at,
        latest_release_id: latest["id"].as_u64().ok_or("GitHub Latest id is missing")?,
        latest_tag: latest["tag_name"]
            .as_str()
            .ok_or("GitHub Latest tag is missing")?
            .to_owned(),
        latest_source_sha: latest["target_commitish"]
            .as_str()
            .ok_or("GitHub Latest source SHA is missing")?
            .to_ascii_lowercase(),
        assets: asset_records,
        stable_before_version,
        stable_before_blob_sha: stable_blob_sha,
        stable_before_sha256: stable.as_deref().map(sha256_hex),
        stable_raw_sha256: raw_stable.as_deref().map(sha256_hex),
        beta_before_sha256: beta_sha256,
        candidate_metadata_sha256: sha256_hex(&candidate_bytes),
        candidate_metadata,
    })
}

fn encode_plan(plan: &Plan) -> Result<Vec<u8>> {
    Ok((serde_json::to_string_pretty(plan)? + "\n").into_bytes())
}

fn write_plan(destination: &Path, plan: &Plan) -> Result<()> {
    let runner_temp = env::var_os("RUNNER_TEMP").ok_or("RUNNER_TEMP is required")?;
    let runner_temp = fs::canonicalize(PathBuf::from(runner_temp))?;
    let parent = destination
        .parent()
        .ok_or("metadata recovery plan path has no parent")?;
    let parent = fs::canonicalize(parent)?;
    if !parent.starts_with(&runner_temp) {
        return Err("metadata recovery plan must be written under RUNNER_TEMP".into());
    }
    let destination = parent.join(
        destination
            .file_name()
            .ok_or("metadata recovery plan path has no file name")?,
    );
    let bytes = encode_plan(plan)?;
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&destination)?;
    file.write_all(&bytes)?;
    Ok(())
}

fn read_plan_file(path: &Path) -> Result<Vec<u8>> {
    let runner_temp = env::var_os("RUNNER_TEMP").ok_or("RUNNER_TEMP is required")?;
    let runner_temp = fs::canonicalize(PathBuf::from(runner_temp))?;
    let path = fs::canonicalize(path)?;
    if !path.starts_with(&runner_temp) || !path.is_file() {
        return Err("reviewed recovery plan must be a file under RUNNER_TEMP".into());
    }
    let size = fs::metadata(&path)?.len();
    if size == 0 || size > MAX_PLAN_BYTES {
        return Err("reviewed recovery plan has an invalid size".into());
    }
    Ok(fs::read(path)?)
}

fn parse_reviewed_plan(
    bytes: &[u8],
    tag: &str,
    expected_run_id: &str,
    expected_sha256: &str,
) -> Result<Plan> {
    if expected_sha256.len() != 64
        || !expected_sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
        || bytes.is_empty()
        || bytes.len() as u64 > MAX_PLAN_BYTES
        || !sha256_hex(bytes).eq_ignore_ascii_case(expected_sha256)
    {
        return Err(
            "reviewed recovery plan bytes do not match the operator-approved SHA-256".into(),
        );
    }
    let plan: Plan = serde_json::from_slice(bytes)?;
    if encode_plan(&plan)? != bytes
        || plan.schema_version != 1
        || plan.action != Action::UpdateStable && plan.action != Action::Noop
        || plan.repository != REPOSITORY
        || plan.tag != tag
        || plan.plan_run.artifact_name != PLAN_ARTIFACT_NAME
        || plan.plan_run.repository != REPOSITORY
        || plan.plan_run.run_id != expected_run_id
    {
        return Err("reviewed recovery plan identity or canonical encoding is invalid".into());
    }
    Ok(plan)
}

fn apply(
    tag: &str,
    reviewed_plan_bytes: &[u8],
    expected_plan_run_id: &str,
    expected_plan_sha256: &str,
    transport: &mut dyn Transport,
    verifier: &mut dyn ArtifactVerifier,
) -> Result<()> {
    let reviewed_plan = parse_reviewed_plan(
        reviewed_plan_bytes,
        tag,
        expected_plan_run_id,
        expected_plan_sha256,
    )?;
    validate_recovery_plan_run(transport, &reviewed_plan.plan_run)?;
    let plan = build_plan(tag, reviewed_plan.plan_run.clone(), transport, verifier)?;
    if encode_plan(&plan)? != reviewed_plan_bytes {
        let plan_hash = sha256_hex(&encode_plan(&plan)?);
        return Err(format!(
            "metadata recovery plan is stale or differs from operator-reviewed bytes: observed_sha256={plan_hash}"
        )
        .into());
    }
    if plan.action == Action::Noop {
        println!(
            "V4 metadata recovery apply: NOOP (stable pointer already matches exact release bytes)"
        );
        return Ok(());
    }

    let (stable_before, stable_blob_sha) = read_metadata(transport, "stable")?;
    let (beta_before, _) = read_metadata(transport, "beta")?;
    let raw_before = transport.raw_get(&raw_endpoint("stable"))?;
    let latest = required_api(
        transport,
        "GET",
        &format!("repos/{REPOSITORY}/releases/latest"),
        None,
    )?;
    exact_release(&latest, plan.release_id, &plan.tag, &plan.source_sha)?;
    if stable_before.as_deref().map(sha256_hex) != plan.stable_before_sha256
        || stable_blob_sha != plan.stable_before_blob_sha
        || raw_before.as_deref().map(sha256_hex) != plan.stable_raw_sha256
        || beta_before.as_deref().map(sha256_hex) != plan.beta_before_sha256
    {
        return Err(
            "metadata branch, public endpoint, or beta pointer changed after the reviewed plan"
                .into(),
        );
    }
    if raw_before != stable_before {
        return Err(
            "stable raw endpoint diverged immediately before metadata recovery write".into(),
        );
    }

    let metadata_bytes = release_metadata::generate_bytes(
        release_metadata::Channel::Stable,
        &plan.version,
        &plan.candidate_metadata.notes,
        &plan.published_at,
        release_metadata::WINDOWS_PLATFORM,
        &release_metadata::canonical_asset_url(&plan.version),
        &plan.candidate_metadata.platforms[release_metadata::WINDOWS_PLATFORM].signature,
    )?;
    if sha256_hex(&metadata_bytes) != plan.candidate_metadata_sha256 {
        return Err(
            "reviewed recovery metadata digest does not match its serialized contract".into(),
        );
    }
    let endpoint =
        format!("repos/{REPOSITORY}/contents/channels/stable/latest.json?ref=release-metadata");
    let current = transport.request("GET", &endpoint, None)?;
    if match (stable_before.as_deref(), current.as_ref()) {
        (Some(expected_bytes), Some(current)) => {
            decode_contents(current)? != expected_bytes
                || current["sha"].as_str() != plan.stable_before_blob_sha.as_deref()
        }
        (None, None) => false,
        _ => true,
    } {
        return Err("stable metadata changed at the final Contents API write boundary".into());
    }
    let content = base64::engine::general_purpose::STANDARD.encode(&metadata_bytes);
    let mut payload = json!({
        "message": format!("recover stable metadata for {} (metadata only)", plan.tag),
        "content": content,
        "branch": "release-metadata"
    });
    if let Some(sha) = plan.stable_before_blob_sha.as_deref() {
        payload["sha"] = json!(sha);
    }
    let put_endpoint = format!("repos/{REPOSITORY}/contents/channels/stable/latest.json");
    let put = transport.request("PUT", &put_endpoint, Some(&payload));
    let stored = match put {
        Ok(Some(_)) => required_api(transport, "GET", &endpoint, None)?,
        Ok(None) => super::reconcile_metadata_put(
            transport,
            &endpoint,
            &metadata_bytes,
            "successful recovery PUT response omitted JSON",
        )?,
        Err(error) => super::reconcile_metadata_put(
            transport,
            &endpoint,
            &metadata_bytes,
            &error.to_string(),
        )?,
    };
    if decode_contents(&stored)? != metadata_bytes {
        return Err(
            "recovery Contents API readback differs from the reviewed metadata bytes".into(),
        );
    }
    let beta_after = read_metadata(transport, "beta")?.0;
    if beta_after.as_deref().map(sha256_hex) != plan.beta_before_sha256 {
        return Err("stable metadata recovery changed or conflicted with beta metadata".into());
    }
    let latest_after = required_api(
        transport,
        "GET",
        &format!("repos/{REPOSITORY}/releases/latest"),
        None,
    )?;
    exact_release(&latest_after, plan.release_id, &plan.tag, &plan.source_sha)?;
    let convergence_started = Instant::now();
    super::await_raw_metadata_convergence(
        &metadata_bytes,
        Duration::from_secs(60),
        Duration::from_secs(5),
        || transport.raw_get(&raw_endpoint("stable")),
        std::thread::sleep,
        || convergence_started.elapsed(),
    )?;
    println!(
        "V4 metadata recovery apply: PASS (stable metadata only; tag={}, sha256={})",
        plan.tag, plan.candidate_metadata_sha256
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release_v4::{FakeTransport, fake_release};
    #[derive(Default)]
    struct FakeVerifier {
        signature_calls: usize,
        attestations: Vec<(String, Option<String>)>,
    }

    impl ArtifactVerifier for FakeVerifier {
        fn verify_signature(
            &mut self,
            installer: &Path,
            signature: &Path,
            version: &str,
        ) -> Result<()> {
            if !installer
                .file_name()
                .unwrap()
                .to_string_lossy()
                .contains(version)
                || !signature.is_file()
            {
                return Err("fake signature check received mismatched assets".into());
            }
            self.signature_calls += 1;
            Ok(())
        }

        fn verify_attestation(
            &mut self,
            subject: &Path,
            source_sha: &str,
            predicate_type: Option<&str>,
        ) -> Result<()> {
            if source_sha != "a".repeat(40) || !subject.is_file() {
                return Err(
                    "fake attestation check received a mismatched source or subject".into(),
                );
            }
            self.attestations.push((
                subject.file_name().unwrap().to_string_lossy().to_string(),
                predicate_type.map(str::to_owned),
            ));
            Ok(())
        }
    }

    fn fake_job(id: u64, run_id: u64, source_sha: &str, name: &str, conclusion: &str) -> Value {
        json!({
            "id": id,
            "run_id": run_id,
            "head_sha": source_sha,
            "name": name,
            "status": "completed",
            "conclusion": conclusion,
        })
    }

    fn test_plan_run() -> PlanRun {
        PlanRun {
            artifact_name: PLAN_ARTIFACT_NAME.to_owned(),
            repository: REPOSITORY.to_owned(),
            run_id: "8002".to_owned(),
            run_attempt: 1,
            source_sha: "b".repeat(40),
        }
    }

    const HISTORICAL_WORKFLOW_YAML: &str = r#"name: V4 Release Pipeline
on:
  workflow_dispatch:
jobs:
  prepare:
    name: Validate exact main source and release readiness
  build_unsigned:
    name: Build one unsigned Windows NSIS installer
  sign_qualify:
    name: Protected production signing and exact-byte qualification
  attest:
    name: Verify qualified handoff and publish OIDC attestations
  metadata_probe:
    name: Verify metadata App access before publication
  publish:
    name: Verify attestations and publish immutable release assets
  metadata_promote:
    name: Promote only the qualified release channel metadata
  final_verify:
    name: Verify public release assets and updater metadata
"#;

    const INDEPENDENT_HISTORICAL_PREPUBLISH_JOBS: [&str; 6] = [
        "Validate exact main source and release readiness",
        "Build one unsigned Windows NSIS installer",
        "Protected production signing and exact-byte qualification",
        "Verify qualified handoff and publish OIDC attestations",
        "Verify metadata App access before publication",
        "Verify attestations and publish immutable release assets",
    ];

    const INDEPENDENT_CURRENT_PREPUBLISH_JOBS: [&str; 8] = [
        "Validate exact main source and release readiness",
        "Fresh Rust workspace security proof / Rust workspace security",
        "Fresh Tauri desktop dependency security proof / OSV security scan",
        "Build one unsigned Windows NSIS installer",
        "Protected production signing and exact-byte qualification",
        "Verify qualified handoff and publish OIDC attestations",
        "Verify metadata App access before publication",
        "Verify attestations and publish immutable release assets",
    ];

    fn recovery_fixture() -> Result<(FakeTransport, FakeVerifier)> {
        recovery_fixture_with_topology(ReleaseTopology::HistoricalEightJob)
    }

    fn recovery_fixture_with_topology(
        topology: ReleaseTopology,
    ) -> Result<(FakeTransport, FakeVerifier)> {
        let tag = "v4.2.0";
        let version = "4.2.0";
        let source_sha = "a".repeat(40);
        let installer_name = release_metadata::canonical_release_installer_name(version);
        let signature_name = format!("{installer_name}.sig");
        let installer = b"synthetic immutable installer".to_vec();
        let signature = b"dGVzdC1zaWduYXR1cmU=\n".to_vec();
        let installer_url =
            format!("https://api.github.com/repos/{REPOSITORY}/releases/assets/42001");
        let signature_url =
            format!("https://api.github.com/repos/{REPOSITORY}/releases/assets/42002");
        let marker = json!({
            "repository": REPOSITORY,
            "run_id": "7001",
            "run_attempt": 1,
            "source_sha": source_sha,
            "version": version,
            "tag": tag,
        });
        let body = format!(
            "Qualified v4.2.0 notes\n\n<!-- v4-release-tx: {} -->",
            serde_json::to_string(&marker)?
        );
        let mut release = fake_release(42, tag, &source_sha, false, false, true);
        release["published_at"] = json!("2026-10-21T10:39:42Z");
        release["body"] = json!(body);
        release["assets"] = json!([
            {
                "name": installer_name,
                "size": installer.len(),
                "state": "uploaded",
                "digest": format!("sha256:{}", sha256_hex(&installer)),
                "url": installer_url,
            },
            {
                "name": signature_name,
                "size": signature.len(),
                "state": "uploaded",
                "digest": format!("sha256:{}", sha256_hex(&signature)),
                "url": signature_url,
            }
        ]);
        let mut github = FakeTransport::new();
        let workflow_yaml = match topology {
            ReleaseTopology::HistoricalEightJob => HISTORICAL_WORKFLOW_YAML.to_owned(),
            ReleaseTopology::CurrentTenJob => {
                fs::read_to_string(repo::root().join(".github/workflows/release-v4.yml"))?
            }
        };
        github
            .release_workflows
            .insert(source_sha.clone(), workflow_yaml);
        github.latest = release.clone();
        github.releases.insert(42, release);
        github.assets.insert(installer_url, installer);
        github.assets.insert(signature_url, signature);
        github.workflow_runs.insert(
            "7001".to_owned(),
            json!({
                "path": ".github/workflows/release-v4.yml",
                "event": "workflow_dispatch",
                "repository": {"full_name": REPOSITORY},
                "head_sha": source_sha,
                "head_branch": "main",
                "run_attempt": 1,
                "status": "completed",
                "conclusion": "failure",
            }),
        );
        let prepublish_names: &[&str] = match topology {
            ReleaseTopology::HistoricalEightJob => &INDEPENDENT_HISTORICAL_PREPUBLISH_JOBS,
            ReleaseTopology::CurrentTenJob => &INDEPENDENT_CURRENT_PREPUBLISH_JOBS,
        };
        let mut release_jobs = prepublish_names
            .iter()
            .enumerate()
            .map(|(index, name)| fake_job(index as u64 + 1, 7001, &source_sha, name, "success"))
            .collect::<Vec<_>>();
        let next_id = prepublish_names.len() as u64 + 1;
        release_jobs.push(fake_job(
            next_id,
            7001,
            &source_sha,
            RELEASE_METADATA_PROMOTE_JOB,
            "failure",
        ));
        release_jobs.push(fake_job(
            next_id + 1,
            7001,
            &source_sha,
            RELEASE_FINAL_VERIFY_JOB,
            "skipped",
        ));
        github
            .workflow_jobs
            .insert(("7001".to_owned(), 1), release_jobs);
        let plan_run = test_plan_run();
        github.workflow_runs.insert(
            plan_run.run_id.clone(),
            json!({
                "path": ".github/workflows/v4-metadata-recovery.yml",
                "event": "workflow_dispatch",
                "repository": {"full_name": REPOSITORY},
                "head_sha": plan_run.source_sha.clone(),
                "head_branch": "main",
                "run_attempt": plan_run.run_attempt,
                "status": "completed",
                "conclusion": "success",
            }),
        );
        let plan_jobs = RECOVERY_PLAN_JOB_CONCLUSIONS
            .iter()
            .enumerate()
            .map(|(index, (name, conclusion))| {
                fake_job(
                    index as u64 + 101,
                    8002,
                    &plan_run.source_sha,
                    name,
                    conclusion,
                )
            })
            .collect::<Vec<_>>();
        github
            .workflow_jobs
            .insert((plan_run.run_id, plan_run.run_attempt), plan_jobs);
        let current = release_metadata::generate_bytes(
            release_metadata::Channel::Stable,
            "4.1.4",
            "previous stable release",
            "2026-01-01T00:00:00Z",
            release_metadata::WINDOWS_PLATFORM,
            &release_metadata::canonical_asset_url("4.1.4"),
            "cHJldmlvdXM=",
        )?;
        github
            .metadata_files
            .insert("stable".to_owned(), current.clone());
        github
            .raw_metadata_files
            .insert("stable".to_owned(), current);
        let beta = release_metadata::generate_bytes(
            release_metadata::Channel::Beta,
            "4.2.0-beta.1",
            "qualified beta candidate",
            "2026-10-20T10:00:00Z",
            release_metadata::WINDOWS_PLATFORM,
            &release_metadata::canonical_asset_url("4.2.0-beta.1"),
            "YmV0YS1zaWduYXR1cmU=",
        )?;
        github
            .metadata_files
            .insert("beta".to_owned(), beta.clone());
        github.raw_metadata_files.insert("beta".to_owned(), beta);
        Ok((github, FakeVerifier::default()))
    }

    fn build_test_plan(
        tag: &str,
        transport: &mut FakeTransport,
        verifier: &mut FakeVerifier,
    ) -> Result<Plan> {
        build_plan(tag, test_plan_run(), transport, verifier)
    }

    fn apply_test_plan(
        plan: &Plan,
        transport: &mut FakeTransport,
        verifier: &mut FakeVerifier,
    ) -> Result<()> {
        let bytes = encode_plan(plan)?;
        apply(
            &plan.tag,
            &bytes,
            &plan.plan_run.run_id,
            &sha256_hex(&bytes),
            transport,
            verifier,
        )
    }

    #[test]
    fn reviewed_plan_artifact_binds_exact_run_name_tag_and_digest() {
        let (mut github, mut verifier) = recovery_fixture().unwrap();
        let plan = build_test_plan("v4.2.0", &mut github, &mut verifier).unwrap();
        let bytes = encode_plan(&plan).unwrap();
        let digest = sha256_hex(&bytes);
        assert_eq!(
            parse_reviewed_plan(&bytes, &plan.tag, "8002", &digest).unwrap(),
            plan
        );
        assert!(parse_reviewed_plan(&bytes, &plan.tag, "8003", &digest).is_err());
        assert!(parse_reviewed_plan(&bytes, "v4.2.1", "8002", &digest).is_err());
        assert!(parse_reviewed_plan(&bytes, &plan.tag, "8002", &"0".repeat(64)).is_err());

        let mut wrong_artifact: Value = serde_json::from_slice(&bytes).unwrap();
        wrong_artifact["plan_run"]["artifact_name"] = json!("unrelated-artifact");
        let wrong_artifact =
            (serde_json::to_string_pretty(&wrong_artifact).unwrap() + "\n").into_bytes();
        let wrong_artifact_hash = sha256_hex(&wrong_artifact);
        assert!(
            parse_reviewed_plan(&wrong_artifact, &plan.tag, "8002", &wrong_artifact_hash).is_err()
        );
    }

    #[test]
    fn recovery_plan_run_requires_the_exact_three_job_attempt_inventory() {
        let (mut github, _) = recovery_fixture().unwrap();
        let plan_run = test_plan_run();
        validate_recovery_plan_run(&mut github, &plan_run).unwrap();
        assert!(github.events.iter().any(|event| {
            event
                == &format!(
                    "GET repos/{REPOSITORY}/actions/runs/8002/attempts/1/jobs?per_page=100&page=1"
                )
        }));

        for mutation in 0..8 {
            let (mut github, _) = recovery_fixture().unwrap();
            let jobs = github
                .workflow_jobs
                .get_mut(&("8002".to_owned(), 1))
                .unwrap();
            match mutation {
                0 => {
                    let duplicate = jobs[0].clone();
                    jobs.push(duplicate);
                }
                1 => {
                    let mut duplicate_name = jobs[0].clone();
                    duplicate_name["id"] = json!(999);
                    jobs.push(duplicate_name);
                }
                2 => jobs.push(fake_job(
                    999,
                    8002,
                    &plan_run.source_sha,
                    "unexpected success",
                    "success",
                )),
                3 => jobs[0]["head_sha"] = json!("c".repeat(40)),
                4 => github.workflow_runs.get_mut("8002").unwrap()["run_attempt"] = json!(2),
                5 => {
                    jobs.iter_mut()
                        .find(|job| job["name"] == "Protected metadata-only apply")
                        .unwrap()["conclusion"] = json!("success");
                }
                6 => {
                    jobs.iter_mut()
                        .find(|job| job["name"] == "Protected metadata-only apply")
                        .unwrap()["conclusion"] = json!("failure");
                }
                _ => {
                    jobs.iter_mut()
                        .find(|job| job["name"] == "Protected metadata-only apply")
                        .unwrap()["status"] = json!("in_progress");
                }
            }
            assert!(
                validate_recovery_plan_run(&mut github, &plan_run).is_err(),
                "recovery plan job mutation {mutation} must fail closed"
            );
        }
    }

    #[test]
    fn release_attempt_job_discovery_paginates_and_binds_each_job_identity() {
        let (mut github, _) = recovery_fixture().unwrap();
        let marker = TransactionMarker {
            repository: REPOSITORY.to_owned(),
            run_id: "7001".to_owned(),
            run_attempt: 1,
            source_sha: "a".repeat(40),
            version: "4.2.0".to_owned(),
            tag: "v4.2.0".to_owned(),
        };
        validate_release_run_with_page_size(&mut github, &marker, 2).unwrap();
        for page in 1..=4 {
            assert!(github.events.iter().any(|event| {
                event == &format!(
                    "GET repos/{REPOSITORY}/actions/runs/7001/attempts/1/jobs?per_page=2&page={page}"
                )
            }));
        }

        let (mut github, _) = recovery_fixture().unwrap();
        github
            .workflow_jobs
            .get_mut(&("7001".to_owned(), 1))
            .unwrap()[0]["id"] = json!(7);
        let error = validate_release_run_with_page_size(&mut github, &marker, 2).unwrap_err();
        assert!(error.to_string().contains("duplicate job"));
    }

    #[test]
    fn recovery_rejects_failed_cancelled_or_unverifiable_publish_attempts() {
        for mutation in 0..9 {
            let (mut github, mut verifier) = recovery_fixture().unwrap();
            let jobs = github
                .workflow_jobs
                .get_mut(&("7001".to_owned(), 1))
                .unwrap();
            match mutation {
                0 => {
                    jobs.iter_mut()
                        .find(|job| job["name"] == INDEPENDENT_HISTORICAL_PREPUBLISH_JOBS[5])
                        .unwrap()["conclusion"] = json!("failure")
                }
                1 => {
                    jobs.iter_mut()
                        .find(|job| job["name"] == INDEPENDENT_HISTORICAL_PREPUBLISH_JOBS[5])
                        .unwrap()["status"] = json!("in_progress")
                }
                2 => {
                    jobs.iter_mut()
                        .find(|job| job["name"] == INDEPENDENT_HISTORICAL_PREPUBLISH_JOBS[5])
                        .unwrap()["head_sha"] = json!("c".repeat(40))
                }
                3 => jobs.retain(|job| job["name"] != INDEPENDENT_HISTORICAL_PREPUBLISH_JOBS[5]),
                4 => {
                    github.workflow_runs.get_mut("7001").unwrap()["conclusion"] = json!("cancelled")
                }
                5 => github.workflow_runs.get_mut("7001").unwrap()["run_attempt"] = json!(2),
                6 => {
                    jobs.iter_mut()
                        .find(|job| job["name"] == RELEASE_METADATA_PROMOTE_JOB)
                        .unwrap()["conclusion"] = json!("skipped");
                }
                7 => {
                    jobs.iter_mut()
                        .find(|job| job["name"] == INDEPENDENT_HISTORICAL_PREPUBLISH_JOBS[0])
                        .unwrap()["conclusion"] = json!("failure")
                }
                _ => {
                    jobs.iter_mut()
                        .find(|job| job["name"] == INDEPENDENT_HISTORICAL_PREPUBLISH_JOBS[5])
                        .unwrap()["conclusion"] = json!("cancelled")
                }
            }
            assert!(
                build_test_plan("v4.2.0", &mut github, &mut verifier).is_err(),
                "mutation {mutation} must fail closed"
            );
            assert!(!github.events.iter().any(|event| event.starts_with("PUT ")));
        }

        let (mut github, mut verifier) = recovery_fixture().unwrap();
        github.workflow_jobs.remove(&("7001".to_owned(), 1));
        assert!(build_test_plan("v4.2.0", &mut github, &mut verifier).is_err());
    }

    #[test]
    fn recovery_revalidates_the_successful_cross_run_plan_artifact_before_writing() {
        let (mut github, mut verifier) = recovery_fixture().unwrap();
        let plan = build_test_plan("v4.2.0", &mut github, &mut verifier).unwrap();
        apply_test_plan(&plan, &mut github, &mut verifier).unwrap();
        assert!(
            github
                .events
                .iter()
                .any(|event| { event == &format!("GET repos/{REPOSITORY}/actions/runs/8002") })
        );
        assert!(github.events.iter().any(|event| {
            event
                == &format!(
                    "GET repos/{REPOSITORY}/actions/runs/8002/attempts/1/jobs?per_page=100&page=1"
                )
        }));

        let (mut github, mut verifier) = recovery_fixture().unwrap();
        github.workflow_runs.get_mut("8002").unwrap()["head_sha"] = json!("c".repeat(40));
        let plan = build_test_plan("v4.2.0", &mut github, &mut verifier).unwrap();
        assert!(apply_test_plan(&plan, &mut github, &mut verifier).is_err());
        assert!(!github.events.iter().any(|event| event.starts_with("PUT ")));

        let (mut github, mut verifier) = recovery_fixture().unwrap();
        github.workflow_runs.get_mut("8002").unwrap()["run_attempt"] = json!(2);
        let plan = build_test_plan("v4.2.0", &mut github, &mut verifier).unwrap();
        assert!(apply_test_plan(&plan, &mut github, &mut verifier).is_err());
        assert!(!github.events.iter().any(|event| event.starts_with("PUT ")));

        let (mut github, mut verifier) = recovery_fixture().unwrap();
        github
            .workflow_jobs
            .get_mut(&("8002".to_owned(), 1))
            .unwrap()
            .pop();
        let plan = build_test_plan("v4.2.0", &mut github, &mut verifier).unwrap();
        assert!(apply_test_plan(&plan, &mut github, &mut verifier).is_err());
        assert!(!github.events.iter().any(|event| event.starts_with("PUT ")));
    }

    #[test]
    fn read_only_plan_binds_release_source_assets_latest_and_channel_snapshot() {
        let (mut github, mut verifier) = recovery_fixture().unwrap();
        let plan = build_test_plan("v4.2.0", &mut github, &mut verifier).unwrap();
        assert_eq!(plan.action, Action::UpdateStable);
        assert_eq!(plan.release_id, 42);
        assert_eq!(plan.source_sha, "a".repeat(40));
        assert_eq!(plan.assets.len(), 2);
        assert_eq!(plan.stable_before_version.as_deref(), Some("4.1.4"));
        assert!(github.events.iter().all(|event| {
            event.starts_with("GET ")
                || event.starts_with("RAW_GET ")
                || event.starts_with("DOWNLOAD ")
        }));
        assert!(!github.events.iter().any(|event| event.starts_with("PUT ")
            || event.starts_with("POST ")
            || event.starts_with("DELETE ")));
        assert_eq!(verifier.signature_calls, 1);
        assert_eq!(verifier.attestations.len(), 3);
        assert_eq!(
            verifier.attestations[2].1.as_deref(),
            Some("https://spdx.dev/Document/v2.3")
        );
    }

    #[test]
    fn postpublication_workflow_failure_after_publish_allows_metadata_only_recovery() {
        let (mut github, mut verifier) = recovery_fixture().unwrap();
        assert_eq!(github.workflow_runs["7001"]["conclusion"], "failure");
        let release_jobs = &github.workflow_jobs[&(String::from("7001"), 1)];
        assert_eq!(
            release_jobs
                .iter()
                .find(|job| job["name"] == INDEPENDENT_HISTORICAL_PREPUBLISH_JOBS[5])
                .unwrap()["conclusion"],
            "success",
            "the immutable publish job must have succeeded"
        );
        assert_eq!(
            release_jobs
                .iter()
                .find(|job| job["name"] == RELEASE_METADATA_PROMOTE_JOB)
                .unwrap()["conclusion"],
            "failure",
            "the original failure must occur in metadata promotion"
        );
        github.fail_metadata_put_after_write = true;
        let beta_before = github.metadata_files.get("beta").cloned().unwrap();
        let plan = build_test_plan("v4.2.0", &mut github, &mut verifier).unwrap();
        let before = github
            .events
            .iter()
            .filter(|event| event.starts_with("PUT "))
            .count();
        apply_test_plan(&plan, &mut github, &mut verifier).unwrap();
        let puts = github
            .events
            .iter()
            .filter(|event| event.starts_with("PUT "))
            .count()
            - before;
        assert_eq!(
            puts, 1,
            "a Contents PUT is never retried after an unknown outcome"
        );
        assert_eq!(
            mutation_events(&github.events),
            vec![format!(
                "PUT repos/{REPOSITORY}/contents/channels/stable/latest.json"
            )]
        );
        assert!(github.metadata_files.contains_key("stable"));
        assert_eq!(github.metadata_files.get("beta"), Some(&beta_before));
        assert_eq!(
            github.raw_metadata_files.get("stable"),
            github.metadata_files.get("stable")
        );
        assert!(
            github
                .events
                .iter()
                .all(|event| !event.contains("releases/42") || event.starts_with("GET "))
        );
    }

    #[test]
    fn metadata_recovery_unknown_put_outcome_is_not_retried() {
        let (mut github, mut verifier) = recovery_fixture().unwrap();
        let stable_before = github.metadata_files.get("stable").cloned().unwrap();
        let plan = build_test_plan("v4.2.0", &mut github, &mut verifier).unwrap();
        github.fail_metadata_put_without_write = true;
        let error = apply_test_plan(&plan, &mut github, &mut verifier)
            .expect_err("an uncommitted timed-out write must fail closed");
        assert!(error.to_string().contains("does not match candidate bytes"));
        assert_eq!(
            github
                .events
                .iter()
                .filter(|event| event.starts_with("PUT "))
                .count(),
            1
        );
        assert_eq!(github.metadata_files.get("stable"), Some(&stable_before));
    }

    #[test]
    fn metadata_recovery_noop_is_idempotent_and_stale_plan_fails_before_write() {
        let (mut github, mut verifier) = recovery_fixture().unwrap();
        let plan = build_test_plan("v4.2.0", &mut github, &mut verifier).unwrap();
        let bytes = encode_plan(&plan).unwrap();
        assert!(
            apply(
                &plan.tag,
                &bytes,
                &plan.plan_run.run_id,
                &"0".repeat(64),
                &mut github,
                &mut verifier
            )
            .is_err()
        );
        assert!(!github.events.iter().any(|event| event.starts_with("PUT ")));
        apply_test_plan(&plan, &mut github, &mut verifier).unwrap();
        let plan = build_test_plan("v4.2.0", &mut github, &mut verifier).unwrap();
        assert_eq!(plan.action, Action::Noop);
        let before = github
            .events
            .iter()
            .filter(|event| event.starts_with("PUT "))
            .count();
        apply_test_plan(&plan, &mut github, &mut verifier).unwrap();
        assert_eq!(
            github
                .events
                .iter()
                .filter(|event| event.starts_with("PUT "))
                .count(),
            before
        );
    }

    #[test]
    fn latest_conflict_duplicate_assets_wrong_tag_and_tampered_bytes_fail_closed() {
        for mutation in 0..5 {
            let (mut github, mut verifier) = recovery_fixture().unwrap();
            match mutation {
                0 => github.latest["id"] = json!(99),
                1 => {
                    github.releases.get_mut(&42).unwrap()["assets"] = json!([
                        github.releases[&42]["assets"][0].clone(),
                        github.releases[&42]["assets"][0].clone()
                    ])
                }
                2 => github.releases.get_mut(&42).unwrap()["tag_name"] = json!("v4.2.1"),
                3 => {
                    github.assets.insert(
                        "https://api.github.com/repos/pumni/Sky-Auto-Player/releases/assets/42001"
                            .to_owned(),
                        b"tampered installer".to_vec(),
                    );
                }
                _ => {
                    github.releases.get_mut(&42).unwrap()["target_commitish"] =
                        json!("b".repeat(40))
                }
            }
            assert!(build_test_plan("v4.2.0", &mut github, &mut verifier).is_err());
            assert!(!github.events.iter().any(|event| event.starts_with("PUT ")));
        }
        let (mut github, mut verifier) = recovery_fixture().unwrap();
        assert!(build_test_plan("v4.2.1", &mut github, &mut verifier).is_err());
        assert!(!github.events.iter().any(|event| event.starts_with("PUT ")));
    }

    #[test]
    fn metadata_recovery_refuses_same_or_newer_channel_and_changed_reviewed_snapshot() {
        let (mut github, mut verifier) = recovery_fixture().unwrap();
        let same_version = release_metadata::generate_bytes(
            release_metadata::Channel::Stable,
            "4.2.0",
            "different metadata for the already released version",
            "2026-10-21T10:39:42Z",
            release_metadata::WINDOWS_PLATFORM,
            &release_metadata::canonical_asset_url("4.2.0"),
            "dGVzdC1zaWduYXR1cmU=",
        )
        .expect("valid same-version metadata fixture");
        github
            .metadata_files
            .insert("stable".to_owned(), same_version.clone());
        github
            .raw_metadata_files
            .insert("stable".to_owned(), same_version);
        assert!(build_test_plan("v4.2.0", &mut github, &mut verifier).is_err());
        assert!(!github.events.iter().any(|event| event.starts_with("PUT ")));

        let (mut github, mut verifier) = recovery_fixture().unwrap();
        let newer_version = release_metadata::generate_bytes(
            release_metadata::Channel::Stable,
            "4.2.1",
            "metadata already points to a newer stable release",
            "2026-10-22T10:39:42Z",
            release_metadata::WINDOWS_PLATFORM,
            &release_metadata::canonical_asset_url("4.2.1"),
            "dGVzdC1zaWduYXR1cmU=",
        )
        .expect("valid newer-version metadata fixture");
        github
            .metadata_files
            .insert("stable".to_owned(), newer_version.clone());
        github
            .raw_metadata_files
            .insert("stable".to_owned(), newer_version);
        assert!(build_test_plan("v4.2.0", &mut github, &mut verifier).is_err());
        assert!(!github.events.iter().any(|event| event.starts_with("PUT ")));

        let (mut github, mut verifier) = recovery_fixture().unwrap();
        let plan = build_test_plan("v4.2.0", &mut github, &mut verifier).unwrap();
        github.latest["id"] = json!(77);
        assert!(apply_test_plan(&plan, &mut github, &mut verifier).is_err());
        assert!(!github.events.iter().any(|event| event.starts_with("PUT ")));
    }

    fn mutation_events(events: &[String]) -> Vec<&str> {
        events
            .iter()
            .map(String::as_str)
            .filter(|event| {
                event.starts_with("PUT ")
                    || event.starts_with("POST ")
                    || event.starts_with("PATCH ")
                    || event.starts_with("DELETE ")
                    || event.starts_with("UPLOAD ")
            })
            .collect()
    }

    #[test]
    fn current_ten_job_release_allows_postpublication_recovery_and_noop() {
        let (mut github, mut verifier) =
            recovery_fixture_with_topology(ReleaseTopology::CurrentTenJob).unwrap();
        let plan = build_test_plan("v4.2.0", &mut github, &mut verifier).unwrap();
        assert_eq!(plan.action, Action::UpdateStable);
        assert!(github.events.iter().any(|event| {
            event
                == &format!(
                    "GET repos/{REPOSITORY}/contents/.github/workflows/release-v4.yml?ref={}",
                    "a".repeat(40)
                )
        }));
        apply_test_plan(&plan, &mut github, &mut verifier).unwrap();
        assert_eq!(
            mutation_events(&github.events),
            vec![format!(
                "PUT repos/{REPOSITORY}/contents/channels/stable/latest.json"
            )]
        );

        let (mut github, mut verifier) =
            recovery_fixture_with_topology(ReleaseTopology::CurrentTenJob).unwrap();
        let jobs = github
            .workflow_jobs
            .get_mut(&("7001".to_owned(), 1))
            .unwrap();
        jobs.iter_mut()
            .find(|job| job["name"] == RELEASE_METADATA_PROMOTE_JOB)
            .unwrap()["conclusion"] = json!("timed_out");
        let timed_out_plan = build_test_plan("v4.2.0", &mut github, &mut verifier).unwrap();
        assert_eq!(timed_out_plan.action, Action::UpdateStable);
        apply_test_plan(&timed_out_plan, &mut github, &mut verifier).unwrap();
        assert_eq!(
            mutation_events(&github.events),
            vec![format!(
                "PUT repos/{REPOSITORY}/contents/channels/stable/latest.json"
            )]
        );

        let (mut github, mut verifier) =
            recovery_fixture_with_topology(ReleaseTopology::CurrentTenJob).unwrap();
        github.workflow_runs.get_mut("7001").unwrap()["conclusion"] = json!("success");
        let jobs = github
            .workflow_jobs
            .get_mut(&("7001".to_owned(), 1))
            .unwrap();
        jobs.iter_mut()
            .find(|job| job["name"] == RELEASE_METADATA_PROMOTE_JOB)
            .unwrap()["conclusion"] = json!("success");
        jobs.iter_mut()
            .find(|job| job["name"] == RELEASE_FINAL_VERIFY_JOB)
            .unwrap()["conclusion"] = json!("success");
        let plan = build_test_plan("v4.2.0", &mut github, &mut verifier).unwrap();
        assert_eq!(plan.action, Action::UpdateStable);
        apply_test_plan(&plan, &mut github, &mut verifier).unwrap();
        let noop_plan = build_test_plan("v4.2.0", &mut github, &mut verifier).unwrap();
        assert_eq!(noop_plan.action, Action::Noop);
        let mutations_before_noop = mutation_events(&github.events).len();
        apply_test_plan(&noop_plan, &mut github, &mut verifier).unwrap();
        assert_eq!(mutation_events(&github.events).len(), mutations_before_noop);
    }

    #[test]
    fn current_ten_job_release_enforces_pagination_identity_and_caller_contract() {
        let (mut github, _) =
            recovery_fixture_with_topology(ReleaseTopology::CurrentTenJob).unwrap();
        let marker = TransactionMarker {
            repository: REPOSITORY.to_owned(),
            run_id: "7001".to_owned(),
            run_attempt: 1,
            source_sha: "a".repeat(40),
            version: "4.2.0".to_owned(),
            tag: "v4.2.0".to_owned(),
        };
        validate_release_run_with_page_size(&mut github, &marker, 3).unwrap();
        for page in 1..=4 {
            assert!(github.events.iter().any(|event| {
                event
                    == &format!(
                        "GET repos/{REPOSITORY}/actions/runs/7001/attempts/1/jobs?per_page=3&page={page}"
                    )
            }));
        }

        for mutation in 0..4 {
            let (mut github, mut verifier) =
                recovery_fixture_with_topology(ReleaseTopology::CurrentTenJob).unwrap();
            let jobs = github
                .workflow_jobs
                .get_mut(&("7001".to_owned(), 1))
                .unwrap();
            match mutation {
                0 => jobs[1]["run_id"] = json!(9999),
                1 => jobs[1]["head_sha"] = json!("c".repeat(40)),
                2 => {
                    let duplicate = jobs[1].clone();
                    jobs.push(duplicate);
                }
                _ => {
                    let mut duplicate_name = jobs[2].clone();
                    duplicate_name["id"] = json!(999);
                    jobs.push(duplicate_name);
                }
            }
            assert!(
                build_test_plan("v4.2.0", &mut github, &mut verifier).is_err(),
                "10-job identity mutation {mutation} must fail closed"
            );
            assert!(mutation_events(&github.events).is_empty());
        }

        let current_yaml =
            fs::read_to_string(repo::root().join(".github/workflows/release-v4.yml"))
                .unwrap()
                .replace("\r\n", "\n");
        for (target, replacement, label) in [
            (
                "    uses: ./.github/workflows/rust-security.yml\n    with:\n      source_sha: ${{ github.sha }}",
                "    uses: ./.github/workflows/rust-security.yml\n    with:\n      source_sha: main",
                "rust_security wrong source_sha",
            ),
            (
                "      ecosystem: desktop\n      source_sha: ${{ github.sha }}\n      require_main: true",
                "      ecosystem: desktop\n      source_sha: main\n      require_main: true",
                "desktop_security wrong source_sha",
            ),
            (
                "      ecosystem: desktop\n      source_sha: ${{ github.sha }}\n      require_main: true",
                "      ecosystem: site\n      source_sha: ${{ github.sha }}\n      require_main: true",
                "desktop_security wrong ecosystem",
            ),
            (
                "      ecosystem: desktop\n      source_sha: ${{ github.sha }}\n      require_main: true",
                "      ecosystem: desktop\n      source_sha: ${{ github.sha }}\n      require_main: false",
                "desktop_security require_main=false",
            ),
            (
                "      ecosystem: desktop\n      source_sha: ${{ github.sha }}\n      require_main: true",
                "      ecosystem: desktop\n      source_sha: ${{ github.sha }}\n      require_main: true\n    with: {}",
                "desktop_security duplicate inline with",
            ),
        ] {
            let mutated = current_yaml.replacen(target, replacement, 1);
            assert_ne!(mutated, current_yaml, "mutation target missing for {label}");
            assert!(
                parse_release_topology(&mutated).is_err(),
                "caller contract mutation `{label}` must fail closed"
            );
            let (mut github, mut verifier) =
                recovery_fixture_with_topology(ReleaseTopology::CurrentTenJob).unwrap();
            github.release_workflows.insert("a".repeat(40), mutated);
            assert!(build_test_plan("v4.2.0", &mut github, &mut verifier).is_err());
        }
    }

    #[test]
    fn ten_job_release_rejects_missing_or_unsuccessful_security_proofs() {
        let rust_security = INDEPENDENT_CURRENT_PREPUBLISH_JOBS[1];
        let desktop_security = INDEPENDENT_CURRENT_PREPUBLISH_JOBS[2];
        for missing in [
            vec![rust_security],
            vec![desktop_security],
            vec![rust_security, desktop_security],
        ] {
            let (mut github, mut verifier) =
                recovery_fixture_with_topology(ReleaseTopology::CurrentTenJob).unwrap();
            github
                .workflow_jobs
                .get_mut(&("7001".to_owned(), 1))
                .unwrap()
                .retain(|job| !missing.contains(&job["name"].as_str().unwrap_or_default()));
            assert!(
                build_test_plan("v4.2.0", &mut github, &mut verifier).is_err(),
                "10-job release missing {missing:?} must never downgrade to 8-job topology"
            );
            assert!(!github.events.iter().any(|event| event.starts_with("PUT ")));
        }
        for security_job in [rust_security, desktop_security] {
            for bad_conclusion in ["failure", "cancelled", "timed_out", "skipped"] {
                let (mut github, mut verifier) =
                    recovery_fixture_with_topology(ReleaseTopology::CurrentTenJob).unwrap();
                github
                    .workflow_jobs
                    .get_mut(&("7001".to_owned(), 1))
                    .unwrap()
                    .iter_mut()
                    .find(|job| job["name"] == security_job)
                    .unwrap()["conclusion"] = json!(bad_conclusion);
                assert!(
                    build_test_plan("v4.2.0", &mut github, &mut verifier).is_err(),
                    "{security_job} with conclusion={bad_conclusion} must fail closed"
                );
            }
            let (mut github, mut verifier) =
                recovery_fixture_with_topology(ReleaseTopology::CurrentTenJob).unwrap();
            github
                .workflow_jobs
                .get_mut(&("7001".to_owned(), 1))
                .unwrap()
                .iter_mut()
                .find(|job| job["name"] == security_job)
                .unwrap()["status"] = json!("in_progress");
            assert!(build_test_plan("v4.2.0", &mut github, &mut verifier).is_err());
        }
    }

    #[test]
    fn unknown_partial_or_missing_release_workflow_topology_fails_closed() {
        let column_zero_comment_reordered = r#"name: V4 Release Pipeline
on:
  workflow_dispatch:
jobs:
  prepare:
    name: Validate exact main source and release readiness
  build_unsigned:
    name: Build one unsigned Windows NSIS installer
  sign_qualify:
    name: Protected production signing and exact-byte qualification
  attest:
    name: Verify qualified handoff and publish OIDC attestations
  metadata_probe:
    name: Verify metadata App access before publication
  publish:
    name: Verify attestations and publish immutable release assets
  metadata_promote:
    name: Promote only the qualified release channel metadata
  final_verify:
    name: Verify public release assets and updater metadata
# column-zero YAML comment inside jobs mapping
  rust_security:
    name: Fresh Rust workspace security proof
    uses: ./.github/workflows/rust-security.yml
    with:
      source_sha: ${{ github.sha }}
  desktop_security:
    name: Fresh Tauri desktop dependency security proof
    uses: ./.github/workflows/javascript-security.yml
    with:
      ecosystem: desktop
      source_sha: ${{ github.sha }}
      require_main: true
"#;
        assert_eq!(
            parse_release_topology(column_zero_comment_reordered).unwrap(),
            ReleaseTopology::CurrentTenJob
        );
        let (mut github, mut verifier) =
            recovery_fixture_with_topology(ReleaseTopology::HistoricalEightJob).unwrap();
        github
            .release_workflows
            .insert("a".repeat(40), column_zero_comment_reordered.to_owned());
        assert!(
            build_test_plan("v4.2.0", &mut github, &mut verifier).is_err(),
            "8-job Actions records with commented/reordered 10-job source must not pass as historical"
        );

        let partial_nine_job = HISTORICAL_WORKFLOW_YAML.replace(
            "  build_unsigned:",
            "  rust_security:\n    name: Fresh Rust workspace security proof\n    uses: ./.github/workflows/rust-security.yml\n    with:\n      source_sha: ${{ github.sha }}\n  build_unsigned:",
        );
        assert!(parse_release_topology(&partial_nine_job).is_err());

        for unsupported_yaml in [
            format!("{HISTORICAL_WORKFLOW_YAML}  rust_security: {{ name: inline }}\n"),
            format!("{HISTORICAL_WORKFLOW_YAML}  \"rust_security\":\n    name: quoted\n"),
            format!(
                "{HISTORICAL_WORKFLOW_YAML}  rust_security: # trailing comment\n    name: Fresh Rust workspace security proof\n"
            ),
            format!("{HISTORICAL_WORKFLOW_YAML}  prepare:\n    name: duplicate\n"),
            format!(
                "{HISTORICAL_WORKFLOW_YAML}jobs:\n  extra:\n    name: duplicate jobs section\n"
            ),
            format!("{HISTORICAL_WORKFLOW_YAML}jobs: {{}}\n"),
            format!("{HISTORICAL_WORKFLOW_YAML}\"jobs\":\n  extra:\n    name: duplicate jobs section\n"),
            format!("{HISTORICAL_WORKFLOW_YAML} bad_indent: true\n"),
            HISTORICAL_WORKFLOW_YAML.replace(
                "    name: Validate exact main source and release readiness",
                "    name: Validate exact main source and release readiness\n    \"name\": duplicate",
            ),
        ] {
            assert!(
                parse_release_topology(&unsupported_yaml).is_err(),
                "unsupported workflow shape must fail closed:\n{unsupported_yaml}"
            );
            let (mut github, mut verifier) =
                recovery_fixture_with_topology(ReleaseTopology::HistoricalEightJob).unwrap();
            github
                .release_workflows
                .insert("a".repeat(40), unsupported_yaml);
            assert!(build_test_plan("v4.2.0", &mut github, &mut verifier).is_err());
        }

        let (mut github, mut verifier) =
            recovery_fixture_with_topology(ReleaseTopology::CurrentTenJob).unwrap();
        github
            .release_workflows
            .insert("a".repeat(40), partial_nine_job);
        assert!(build_test_plan("v4.2.0", &mut github, &mut verifier).is_err());

        let (mut github, mut verifier) =
            recovery_fixture_with_topology(ReleaseTopology::CurrentTenJob).unwrap();
        github.release_workflows.clear();
        assert!(build_test_plan("v4.2.0", &mut github, &mut verifier).is_err());

        let (mut github, mut verifier) =
            recovery_fixture_with_topology(ReleaseTopology::CurrentTenJob).unwrap();
        let current = github.release_workflows[&"a".repeat(40)].clone();
        let tampered_uses = current.replace(
            "./.github/workflows/rust-security.yml",
            "./.github/workflows/untrusted.yml",
        );
        assert_ne!(tampered_uses, current);
        github
            .release_workflows
            .insert("a".repeat(40), tampered_uses);
        assert!(build_test_plan("v4.2.0", &mut github, &mut verifier).is_err());

        let (mut github, mut verifier) =
            recovery_fixture_with_topology(ReleaseTopology::CurrentTenJob).unwrap();
        github
            .workflow_jobs
            .get_mut(&("7001".to_owned(), 1))
            .unwrap()
            .push(fake_job(
                99,
                7001,
                &"a".repeat(40),
                "unexpected extra job",
                "success",
            ));
        assert!(build_test_plan("v4.2.0", &mut github, &mut verifier).is_err());

        let (mut github, mut verifier) =
            recovery_fixture_with_topology(ReleaseTopology::HistoricalEightJob).unwrap();
        github
            .workflow_jobs
            .get_mut(&("7001".to_owned(), 1))
            .unwrap()
            .push(fake_job(
                99,
                7001,
                &"a".repeat(40),
                INDEPENDENT_CURRENT_PREPUBLISH_JOBS[1],
                "success",
            ));
        assert!(build_test_plan("v4.2.0", &mut github, &mut verifier).is_err());
    }

    #[test]
    fn parse_marker_and_apply_boundary_guards_fail_closed() {
        let valid_marker = json!({
            "repository": REPOSITORY,
            "run_id": "7001",
            "run_attempt": 1,
            "source_sha": "a".repeat(40),
            "version": "4.2.0",
            "tag": "v4.2.0",
        });
        let valid_body = format!(
            "Notes\n<!-- v4-release-tx: {} -->",
            serde_json::to_string(&valid_marker).unwrap()
        );
        let release = json!({"body": valid_body});
        assert!(parse_marker(&release, "v4.2.0", "4.2.0").is_ok());

        let duplicate_marker = json!({"body": format!("{valid_body}\n{valid_body}")});
        assert!(parse_marker(&duplicate_marker, "v4.2.0", "4.2.0").is_err());

        let trailing_text = json!({"body": format!("{valid_body}\nextra")});
        assert!(parse_marker(&trailing_text, "v4.2.0", "4.2.0").is_err());

        let duplicate_field = json!({
            "body": format!(
                "<!-- v4-release-tx: {{\"repository\":\"{REPOSITORY}\",\"repository\":\"{REPOSITORY}\",\"run_id\":\"7001\",\"run_attempt\":1,\"source_sha\":\"{}\",\"version\":\"4.2.0\",\"tag\":\"v4.2.0\"}} -->",
                "a".repeat(40)
            )
        });
        assert!(parse_marker(&duplicate_field, "v4.2.0", "4.2.0").is_err());

        let (mut github, mut verifier) = recovery_fixture().unwrap();
        let plan = build_test_plan("v4.2.0", &mut github, &mut verifier).unwrap();
        let drifted_beta = release_metadata::generate_bytes(
            release_metadata::Channel::Beta,
            "4.2.1-beta.1",
            "beta drifted after plan",
            "2026-10-22T10:00:00Z",
            release_metadata::WINDOWS_PLATFORM,
            &release_metadata::canonical_asset_url("4.2.1-beta.1"),
            "YmV0YS1zaWduYXR1cmU=",
        )
        .unwrap();
        github.beta_override_on_third_get = Some(drifted_beta);
        let error = apply_test_plan(&plan, &mut github, &mut verifier)
            .expect_err("beta drift after plan recomputation must fail closed");
        assert!(error.to_string().contains(
            "metadata branch, public endpoint, or beta pointer changed after the reviewed plan"
        ));
        assert!(mutation_events(&github.events).is_empty());

        let (mut github, mut verifier) = recovery_fixture().unwrap();
        let plan = build_test_plan("v4.2.0", &mut github, &mut verifier).unwrap();
        github.raw_stable_override_on_third_get = Some(b"diverged".to_vec());
        let error = apply_test_plan(&plan, &mut github, &mut verifier)
            .expect_err("raw divergence after plan recomputation must fail closed");
        assert!(error.to_string().contains(
            "metadata branch, public endpoint, or beta pointer changed after the reviewed plan"
        ));
        assert!(mutation_events(&github.events).is_empty());

        for (bytes_override, sha_override, label) in [
            (
                b"{\"tampered\":true}".to_vec(),
                "c".repeat(40),
                "changed stable bytes on final pre-PUT GET",
            ),
            (
                github.metadata_files.get("stable").cloned().unwrap(),
                "f".repeat(40),
                "changed stable blob SHA on final pre-PUT GET",
            ),
        ] {
            let (mut github, mut verifier) = recovery_fixture().unwrap();
            let plan = build_test_plan("v4.2.0", &mut github, &mut verifier).unwrap();
            github.stable_override_on_fourth_get = Some((bytes_override, sha_override));
            let error = apply_test_plan(&plan, &mut github, &mut verifier).expect_err(label);
            assert!(
                error
                    .to_string()
                    .contains("stable metadata changed at the final Contents API write boundary")
            );
            assert!(mutation_events(&github.events).is_empty());
        }
    }
}
