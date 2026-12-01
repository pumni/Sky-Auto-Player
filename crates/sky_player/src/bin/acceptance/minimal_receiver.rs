use super::{EventRecord, RunArgs};
use serde_json::Value;
use sky_dispatch_win32::event::receive_only_completion;
use sky_dispatch_win32::focus::{
    WindowIdentityAuthority, WindowIdentityContinuity, retain_window_identity,
};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const TITLE: &str = "Sky Auto Player Minimal ReceiveOnly V1";
const KIND: &str = "lean-receive-only-v1";

fn decimal(record: &Value, key: &str) -> Option<u64> {
    record[key].as_str()?.parse().ok()
}

pub(super) struct MinimalReceiver {
    ready_text: String,
    pub(super) ready: Value,
    authority: WindowIdentityAuthority,
    ready_path: PathBuf,
    capture_path: PathBuf,
}

impl MinimalReceiver {
    pub(super) fn bind(args: &RunArgs, image: &Path) -> Result<Self, String> {
        let ready_path = args.sink_ready.clone();
        let capture_path = args.sink_events.clone();
        if image.file_name().and_then(|s| s.to_str()) != Some("lean-receive-only.exe")
            || ready_path.file_name().and_then(|s| s.to_str()) != Some("ready.json")
            || capture_path != ready_path.with_file_name("capture.json")
            || capture_path.exists()
            || ready_path.with_file_name("joined.proof").exists()
            || args.run_id.len() != 32
            || !args.run_id.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("invalid minimal receiver paths or run nonce".into());
        }
        let ready_text = fs::read_to_string(&ready_path).map_err(|e| e.to_string())?;
        let ready: Value = serde_json::from_str(&ready_text).map_err(|e| e.to_string())?;
        let authority = retain_window_identity(args.target_hwnd)?;
        let live = authority.identity();
        let expected_image = fs::canonicalize(image).map_err(|e| e.to_string())?;
        let sender = std::env::current_exe()
            .and_then(fs::canonicalize)
            .map_err(|e| e.to_string())?;
        let built_receiver = sender
            .parent()
            .ok_or("sender image has no parent")?
            .join("examples")
            .join("lean-receive-only.exe");
        let actual_image =
            fs::canonicalize(authority.process_image_identity()).map_err(|e| e.to_string())?;
        if ready["schema"] != 1
            || ready["kind"] != KIND
            || ready["run_id"] != args.run_id
            || decimal(&ready, "hwnd") != u64::try_from(args.target_hwnd).ok()
            || decimal(&ready, "process_start_filetime") != Some(live.process_start_time_filetime)
            || ready["pid"] != live.owner_pid
            || ready["expected_count"]
                != usize::from(args.pilot_chord_width.unwrap_or_default()) * 300
            || live.title != TITLE
            || expected_image != built_receiver
            || actual_image != expected_image
            || !receive_only_completion::has_minimal_window_class(args.target_hwnd)
            || decimal(&ready, "qpc_frequency")
                != sky_dispatch_win32::clock::qpc_frequency_checked().ok()
            || decimal(&ready, "ready_ticks").is_none_or(|ticks| ticks == 0)
        {
            return Err("minimal receiver ready record does not match live identity".into());
        }
        Ok(Self {
            ready_text,
            ready,
            authority,
            ready_path,
            capture_path,
        })
    }

    pub(super) fn recheck(&self) -> Result<(), String> {
        if self.authority.continuity() != WindowIdentityContinuity::Continuous
            || fs::read_to_string(&self.ready_path).as_deref().ok() != Some(&self.ready_text)
            || self.capture_path.exists()
            || self.ready_path.with_file_name("joined.proof").exists()
        {
            return Err("minimal receiver authority drifted".into());
        }
        Ok(())
    }

    pub(super) fn finish(&self, joined: u64, count: usize) -> Result<Vec<EventRecord>, String> {
        self.recheck()?;
        let identity = self
            .ready_text
            .trim()
            .strip_prefix('{')
            .and_then(|s| s.strip_suffix('}'))
            .ok_or("malformed immutable receiver header")?;
        let run_id = self.ready["run_id"].as_str().ok_or("missing run nonce")?;
        let mut proof = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.ready_path.with_file_name("joined.proof"))
            .map_err(|e| e.to_string())?;
        writeln!(proof, "{identity}\n{joined}").map_err(|e| e.to_string())?;
        drop(proof);
        receive_only_completion::signal(run_id).map_err(|e| e.to_string())?;
        let deadline = Instant::now() + Duration::from_secs(3);
        let bytes = loop {
            match fs::read(&self.capture_path) {
                Ok(bytes) => break bytes,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => return Err(format!("minimal capture unavailable: {e}")),
            }
        };
        if bytes.len() > 2 * 1024 * 1024 {
            return Err("minimal capture exceeds bound".into());
        }
        let capture: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let header = self.ready.as_object().ok_or("invalid ready header")?;
        let events = capture["events"]
            .as_array()
            .ok_or("missing capture events")?;
        let end = decimal(&capture, "end_ticks").ok_or("invalid end QPC")?;
        let completion = decimal(&capture, "completion_ticks").ok_or("invalid completion QPC")?;
        let frequency = decimal(&self.ready, "qpc_frequency").ok_or("invalid frequency")?;
        if !header.iter().all(|(k, v)| capture[k] == *v)
            || capture["complete"] != true
            || capture["settled"] != true
            || capture["reason"] != "settled"
            || capture["dropped"] != 0
            || capture["invalid"] != 0
            || capture["capacity"] != 8192
            || decimal(&capture, "joined_ticks") != Some(joined)
            || completion.saturating_add(1) < joined
            || end.saturating_sub(completion) <= (frequency - 1) / 4
            || capture["count"] != count
            || events.len() != count
        {
            return Err("incomplete or unmatched minimal receiver capture".into());
        }
        let mut previous = decimal(&self.ready, "ready_ticks").ok_or("invalid ready QPC")?;
        events
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let ticks = decimal(e, "ticks").ok_or("invalid event QPC")?;
                let scan = e["scan"]
                    .as_u64()
                    .and_then(|n| u16::try_from(n).ok())
                    .ok_or("invalid scan")?;
                let vk = e["vk"]
                    .as_i64()
                    .and_then(|n| i32::try_from(n).ok())
                    .ok_or("invalid VK")?;
                let up = e["up"].as_bool().ok_or("invalid direction")?;
                let extended = e["extended"].as_bool().ok_or("invalid extended flag")?;
                let message = if up { 0x101 } else { 0x100 };
                if ticks < previous
                    || ticks > end
                    || e["sequence"] != i
                    || e["message"] != message
                    || !(1..=255).contains(&vk)
                    || vk == 0xe5
                {
                    return Err("invalid or unexpected minimal receiver observation".into());
                }
                previous = ticks;
                Ok(EventRecord {
                    schema_version: 1,
                    run_id: run_id.into(),
                    role: KIND.into(),
                    event_log_id: run_id.into(),
                    sequence: (i + 1) as u64,
                    kind: if up { "key_release" } else { "key_press" }.into(),
                    scan_code: scan,
                    extended,
                    virtual_key: vk,
                    message,
                    observed_utc: String::new(),
                })
            })
            .collect()
    }
}
