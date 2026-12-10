pub(crate) fn workflow_job_blocks(source: &str) -> Vec<(String, String)> {
    let mut jobs = Vec::new();
    let mut in_jobs = false;
    let mut current_id = None;
    let mut current_block = String::new();

    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || line.trim_start().starts_with('#') {
            if in_jobs && current_id.is_some() {
                current_block.push_str(line);
                current_block.push('\n');
            }
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if !in_jobs {
            if indent == 0 && trimmed == "jobs:" {
                in_jobs = true;
            }
            continue;
        }
        if indent == 0 {
            if let Some(job_id) = current_id.take() {
                jobs.push((job_id, std::mem::take(&mut current_block)));
            }
            break;
        }
        if indent == 2 && trimmed.ends_with(':') {
            if let Some(job_id) = current_id.take() {
                jobs.push((job_id, std::mem::take(&mut current_block)));
            }
            current_id = Some(trimmed.trim_end_matches(':').to_owned());
            continue;
        }
        if current_id.is_some() {
            current_block.push_str(line);
            current_block.push('\n');
        }
    }
    if let Some(job_id) = current_id {
        jobs.push((job_id, current_block));
    }

    jobs
}

pub(crate) fn workflow_job_blocks_strict(
    source: &str,
) -> std::result::Result<Vec<(String, String)>, String> {
    let mut jobs = Vec::new();
    let mut in_jobs = false;
    let mut seen_jobs_section = false;
    let mut current_id: Option<String> = None;
    let mut current_block = String::new();
    let mut seen_ids = std::collections::BTreeSet::new();
    let mut seen_root_keys = std::collections::BTreeSet::new();
    let mut seen_job_fields = std::collections::BTreeSet::new();

    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || line.trim_start().starts_with('#') {
            if in_jobs && current_id.is_some() {
                current_block.push_str(line);
                current_block.push('\n');
            }
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        // This is a deliberately restricted workflow reader, not a general YAML parser.
        // Reject ambiguous root keys and mapping declarations before selecting a topology.
        if indent == 0 {
            let (key, value) = trimmed
                .split_once(':')
                .ok_or("workflow contains an unsupported root declaration")?;
            if key.is_empty()
                || !key
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
                || !seen_root_keys.insert(key.to_owned())
            {
                return Err("workflow contains an unsupported or duplicate root key".into());
            }
            if let Some(job_id) = current_id.take() {
                jobs.push((job_id, std::mem::take(&mut current_block)));
            }
            in_jobs = key == "jobs";
            if in_jobs {
                if !value.is_empty() {
                    return Err("workflow jobs must use a canonical block mapping".into());
                }
                seen_jobs_section = true;
            }
            continue;
        }
        if !in_jobs {
            continue;
        }
        if indent == 2 {
            let Some(key) = trimmed.strip_suffix(':') else {
                return Err(format!(
                    "workflow jobs mapping contains unsupported declaration: {trimmed}"
                ));
            };
            if key.is_empty()
                || !key
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
            {
                return Err(format!(
                    "workflow jobs mapping contains unsupported job key: {trimmed}"
                ));
            }
            if !seen_ids.insert(key.to_owned()) {
                return Err(format!("workflow contains duplicate job key: {key}"));
            }
            if let Some(job_id) = current_id.take() {
                jobs.push((job_id, std::mem::take(&mut current_block)));
            }
            current_id = Some(key.to_owned());
            seen_job_fields.clear();
            continue;
        }
        if indent < 4 || current_id.is_none() {
            return Err("workflow jobs mapping has invalid indentation".into());
        }
        if indent == 4 {
            let (key, _) = trimmed
                .split_once(':')
                .ok_or("workflow job contains an unsupported field")?;
            if key.is_empty()
                || !key
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
                || !seen_job_fields.insert(key.to_owned())
            {
                return Err("workflow job contains an unsupported or duplicate field".into());
            }
        }
        current_block.push_str(line);
        current_block.push('\n');
    }
    if let Some(job_id) = current_id {
        jobs.push((job_id, current_block));
    }
    if !seen_jobs_section || jobs.is_empty() {
        return Err("workflow is missing a non-empty jobs mapping".into());
    }
    Ok(jobs)
}

pub(super) fn workflow_step_blocks(source: &str) -> Vec<(String, String)> {
    let mut steps = Vec::new();
    let mut current_name = None;
    let mut current_block = String::new();

    for line in source.lines() {
        let trimmed = line.trim_start();
        let indent = line.len() - line.trim_start().len();
        if indent == 6 && trimmed.starts_with("- name: ") {
            if let Some(name) = current_name.take() {
                steps.push((name, std::mem::take(&mut current_block)));
            }
            current_name = Some(trimmed["- name: ".len()..].to_owned());
            current_block.push_str(line);
            current_block.push('\n');
            continue;
        }
        if current_name.is_some() {
            current_block.push_str(line);
            current_block.push('\n');
        }
    }
    if let Some(name) = current_name {
        steps.push((name, current_block));
    }

    steps
}

pub(super) fn workflow_declares_only_dispatch(source: &str) -> bool {
    let mut in_on = false;
    let mut found_dispatch = false;
    for line in source.lines() {
        let trimmed = line.trim();
        let indent = line.len() - line.trim_start().len();
        if !in_on {
            if indent == 0 && trimmed == "on:" {
                in_on = true;
            }
            continue;
        }
        if indent == 0 && !trimmed.is_empty() {
            break;
        }
        if indent == 2 && trimmed.ends_with(':') {
            let event = trimmed.trim_end_matches(':');
            if event == "workflow_dispatch" {
                found_dispatch = true;
            } else {
                return false;
            }
        }
    }
    found_dispatch
}
