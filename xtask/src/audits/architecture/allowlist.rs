use crate::Result;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub(super) type ArchitectureAllowlist = BTreeMap<String, ArchitectureException>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct ArchitectureException {
    pub(super) reason: String,
    pub(super) review_trigger: String,
}

pub(super) fn parse_architecture_allowlist(
    root: &Path,
    payload: Value,
) -> Result<ArchitectureAllowlist> {
    let entries = payload
        .get("entries")
        .and_then(Value::as_array)
        .ok_or("architecture allowlist entries must be an array")?;
    let mut result = BTreeMap::new();
    for entry in entries {
        let object = entry
            .as_object()
            .ok_or("architecture allowlist entry must be an object")?;
        if object
            .keys()
            .any(|key| !["path", "rule", "reason", "review_trigger"].contains(&key.as_str()))
        {
            return Err("architecture allowlist entry has an unknown field".into());
        }
        let path = object
            .get("path")
            .and_then(Value::as_str)
            .ok_or("architecture allowlist path missing")?;
        let rule = object
            .get("rule")
            .and_then(Value::as_str)
            .ok_or("architecture allowlist rule missing")?;
        let reason = object
            .get("reason")
            .and_then(Value::as_str)
            .ok_or("architecture allowlist reason missing")?;
        let review_trigger = object
            .get("review_trigger")
            .and_then(Value::as_str)
            .ok_or("architecture allowlist review trigger missing")?;
        if reason.trim().is_empty() || review_trigger.trim().is_empty() {
            return Err(
                "architecture allowlist reason and review trigger must be non-empty".into(),
            );
        }
        if rule != "unsafe_boundary" {
            return Err(format!("unknown architecture allowlist rule: {rule}").into());
        }
        if path.trim() != path
            || path.contains('\\')
            || Path::new(path).is_absolute()
            || Path::new(path).components().any(|component| {
                matches!(
                    component,
                    std::path::Component::CurDir
                        | std::path::Component::ParentDir
                        | std::path::Component::RootDir
                        | std::path::Component::Prefix(_)
                )
            })
        {
            return Err(format!(
                "architecture allowlist path must be repository-relative and normalized: {path}"
            )
            .into());
        }
        if !root.join(path).is_file() {
            return Err(format!("architecture allowlist path does not exist: {path}").into());
        }
        if result
            .insert(
                path.to_owned(),
                ArchitectureException {
                    reason: reason.trim().to_owned(),
                    review_trigger: review_trigger.trim().to_owned(),
                },
            )
            .is_some()
        {
            return Err(format!("duplicate architecture allowlist entry: {path} ({rule})").into());
        }
    }
    Ok(result)
}

pub(super) fn load_architecture_allowlist(root: &Path) -> Result<ArchitectureAllowlist> {
    let path = root.join(".config/rust_architecture_allowlist.json");
    if !path.is_file() {
        return Err(format!("architecture allowlist is missing: {}", path.display()).into());
    }
    let payload: Value = serde_json::from_slice(&fs::read(path)?)?;
    parse_architecture_allowlist(root, payload)
}

pub(super) fn architecture_record(
    errors: &mut Vec<String>,
    warnings: &mut Vec<String>,
    allowlist: &ArchitectureAllowlist,
    path: &str,
    rule: &str,
    message: impl Into<String>,
) {
    let message = message.into();
    let exception = if rule == "unsafe_boundary" {
        allowlist.get(path)
    } else {
        None
    };
    if let Some(debt) = exception {
        warnings.push(format!(
            "[{rule}] {path}: {message}; temporary allowlist: {} (review: {})",
            debt.reason, debt.review_trigger
        ));
    } else {
        errors.push(format!("[{rule}] {path}: {message}"));
    }
}
