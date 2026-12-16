use super::source::{strip_rust_comments, walk_source};
use crate::Result;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::path::Path;

const FORBIDDEN_SECURITY_APIS: &[&str] = &[
    "SetWindowsHookEx",
    "SetWindowsHookExA",
    "SetWindowsHookExW",
    "SetWinEventHook",
    "ReadProcessMemory",
    "WriteProcessMemory",
    "NtReadVirtualMemory",
    "NtWriteVirtualMemory",
    "VirtualAllocEx",
    "VirtualFreeEx",
    "VirtualProtectEx",
    "VirtualQueryEx",
    "CreateRemoteThread",
    "CreateRemoteThreadEx",
    "NtCreateThreadEx",
    "RtlCreateUserThread",
    "QueueUserAPC",
    "GetThreadContext",
    "SetThreadContext",
    "SuspendThread",
    "DebugActiveProcess",
    "DebugActiveProcessStop",
    "ContinueDebugEvent",
    "WaitForDebugEvent",
    "NtQueryInformationProcess",
    "keybd_event",
    "mouse_event",
];
const ALLOWED_WINDOWS_SYS_MODULES: &[&str] = &[
    "Win32::Foundation",
    "Win32::Media",
    "Win32::UI::Input",
    "Win32::System::Performance",
    // Playback lifecycle requests and explicit suspend/resume notification boundaries.
    "Win32::System::Power",
    "Win32::System::LibraryLoader",
    "Win32::System::SystemInformation",
    "Win32::System::Threading",
    "Win32::System::JobObjects",
    "Win32::System::Registry",
    "Win32::Security",
    "Win32::UI::Input::KeyboardAndMouse",
    "Win32::UI::Controls",
    "Win32::UI::Shell",
    "Win32::UI::HiDpi",
    "Win32::UI::WindowsAndMessaging",
    "Win32::Networking::WinHttp",
    "Win32::Storage::FileSystem",
];
const FORBIDDEN_DLLS: &[&str] = &["ntdll.dll"];
const APPROVED_FOREGROUND_WINEVENT_ADAPTER: &str =
    "crates/sky_dispatch_win32/src/focus/foreground_watcher.rs";
const APPROVED_FOREGROUND_WINDOWS_SYMBOLS: &[&str] = &[
    "Win32::Foundation::HWND",
    "Win32::System::Threading::GetCurrentThreadId",
    "Win32::UI::Accessibility::HWINEVENTHOOK",
    "Win32::UI::Accessibility::SetWinEventHook",
    "Win32::UI::Accessibility::UnhookWinEvent",
    "Win32::UI::WindowsAndMessaging::DispatchMessageW",
    "Win32::UI::WindowsAndMessaging::EVENT_SYSTEM_FOREGROUND",
    "Win32::UI::WindowsAndMessaging::GetMessageW",
    "Win32::UI::WindowsAndMessaging::MSG",
    "Win32::UI::WindowsAndMessaging::PM_NOREMOVE",
    "Win32::UI::WindowsAndMessaging::PeekMessageW",
    "Win32::UI::WindowsAndMessaging::PostThreadMessageW",
    "Win32::UI::WindowsAndMessaging::TranslateMessage",
    "Win32::UI::WindowsAndMessaging::WINEVENT_OUTOFCONTEXT",
    "Win32::UI::WindowsAndMessaging::WM_QUIT",
];
const APPROVED_NETWORK_ADAPTER: &str = "crates/sky_native_adapters/src/network/windows.rs";
const APPROVED_NETWORK_ROUTE_ADAPTER: &str =
    "crates/sky_native_adapters/src/network/windows/routes.rs";
const APPROVED_NETWORK_ICMP_ADAPTER: &str =
    "crates/sky_native_adapters/src/network/windows/icmp.rs";
const APPROVED_NETWORK_ETW_TEST_ADAPTER: &str =
    "crates/sky_native_adapters/tests/etw_qualification.rs";
const APPROVED_NETWORK_WINDOWS_SYMBOLS: &[&str] = &[
    "Win32::Foundation::CloseHandle",
    "Win32::Foundation::ERROR_ACCESS_DENIED",
    "Win32::Foundation::ERROR_BUFFER_OVERFLOW",
    "Win32::Foundation::ERROR_INSUFFICIENT_BUFFER",
    "Win32::Foundation::ERROR_SUCCESS",
    "Win32::Foundation::FILETIME",
    "Win32::Foundation::GetLastError",
    "Win32::Foundation::HANDLE",
    "Win32::Foundation::HWND",
    "Win32::Foundation::INVALID_HANDLE_VALUE",
    "Win32::Foundation::STILL_ACTIVE",
    "Win32::NetworkManagement::IpHelper::GAA_FLAG_INCLUDE_GATEWAYS",
    "Win32::NetworkManagement::IpHelper::GAA_FLAG_SKIP_ANYCAST",
    "Win32::NetworkManagement::IpHelper::GAA_FLAG_SKIP_DNS_SERVER",
    "Win32::NetworkManagement::IpHelper::GAA_FLAG_SKIP_MULTICAST",
    "Win32::NetworkManagement::IpHelper::GetAdaptersAddresses",
    "Win32::NetworkManagement::IpHelper::GetExtendedTcpTable",
    "Win32::NetworkManagement::IpHelper::GetExtendedUdpTable",
    "Win32::NetworkManagement::IpHelper::GetIfEntry2",
    "Win32::NetworkManagement::IpHelper::IP_ADAPTER_ADDRESSES_LH",
    "Win32::NetworkManagement::IpHelper::IP_ADAPTER_GATEWAY_ADDRESS_LH",
    "Win32::NetworkManagement::IpHelper::IP_ADAPTER_UNICAST_ADDRESS_LH",
    "Win32::NetworkManagement::IpHelper::MIB_IF_ROW2",
    "Win32::NetworkManagement::IpHelper::MIB_TCP6ROW_OWNER_PID",
    "Win32::NetworkManagement::IpHelper::MIB_TCP_STATE_ESTAB",
    "Win32::NetworkManagement::IpHelper::MIB_TCPROW_OWNER_PID",
    "Win32::NetworkManagement::IpHelper::MIB_UDP6ROW_OWNER_PID",
    "Win32::NetworkManagement::IpHelper::MIB_UDPROW_OWNER_PID",
    "Win32::NetworkManagement::IpHelper::TCP_TABLE_OWNER_PID_ALL",
    "Win32::NetworkManagement::IpHelper::UDP_TABLE_OWNER_PID",
    "Win32::NetworkManagement::Ndis::NET_IF_OPER_STATUS_UP",
    "Win32::NetworkManagement::Ndis::NET_LUID_LH",
    "Win32::Networking::WinSock::AF_INET",
    "Win32::Networking::WinSock::AF_INET6",
    "Win32::Networking::WinSock::AF_UNSPEC",
    "Win32::Networking::WinSock::IN6_ADDR",
    "Win32::Networking::WinSock::IN6_ADDR_0",
    "Win32::Networking::WinSock::IN_ADDR",
    "Win32::Networking::WinSock::IN_ADDR_0",
    "Win32::Networking::WinSock::SOCKADDR_IN",
    "Win32::Networking::WinSock::SOCKADDR_IN6",
    "Win32::Networking::WinSock::SOCKADDR_IN6_0",
    "Win32::Networking::WinSock::SOCKET_ADDRESS",
    "Win32::System::Threading::GetExitCodeProcess",
    "Win32::System::Threading::GetProcessTimes",
    "Win32::System::Threading::OpenProcess",
    "Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION",
    "Win32::System::Threading::QueryFullProcessImageNameW",
    "Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime",
    "Win32::UI::WindowsAndMessaging::EnumWindows",
    "Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId",
];
const APPROVED_NETWORK_ROUTE_WINDOWS_SYMBOLS: &[&str] = &[
    "Win32::Foundation::ERROR_ACCESS_DENIED",
    "Win32::Foundation::ERROR_FILE_NOT_FOUND",
    "Win32::Foundation::ERROR_NOT_FOUND",
    "Win32::Foundation::ERROR_SUCCESS",
    "Win32::NetworkManagement::IpHelper::FreeMibTable",
    "Win32::NetworkManagement::IpHelper::GetBestRoute2",
    "Win32::NetworkManagement::IpHelper::GetIpForwardTable2",
    "Win32::NetworkManagement::IpHelper::MIB_IPFORWARD_ROW2",
    "Win32::NetworkManagement::IpHelper::MIB_IPFORWARD_TABLE2",
    "Win32::NetworkManagement::Ndis::NET_LUID_LH",
    "Win32::Networking::WinSock::AF_INET",
    "Win32::Networking::WinSock::AF_INET6",
    "Win32::Networking::WinSock::AF_UNSPEC",
    "Win32::Networking::WinSock::IN6_ADDR",
    "Win32::Networking::WinSock::IN6_ADDR_0",
    "Win32::Networking::WinSock::IN_ADDR",
    "Win32::Networking::WinSock::IN_ADDR_0",
    "Win32::Networking::WinSock::SOCKADDR_IN",
    "Win32::Networking::WinSock::SOCKADDR_IN6",
    "Win32::Networking::WinSock::SOCKADDR_IN6_0",
    "Win32::Networking::WinSock::SOCKADDR_INET",
];
const APPROVED_NETWORK_ICMP_WINDOWS_SYMBOLS: &[&str] = &[
    "Win32::Foundation::ERROR_TIMEOUT",
    "Win32::Foundation::GetLastError",
    "Win32::Foundation::HANDLE",
    "Win32::Foundation::INVALID_HANDLE_VALUE",
    "Win32::NetworkManagement::IpHelper::GetBestRoute2",
    "Win32::NetworkManagement::IpHelper::ICMP_ECHO_REPLY",
    "Win32::NetworkManagement::IpHelper::ICMPV6_ECHO_REPLY_LH",
    "Win32::NetworkManagement::IpHelper::Icmp6CreateFile",
    "Win32::NetworkManagement::IpHelper::Icmp6SendEcho2",
    "Win32::NetworkManagement::IpHelper::IcmpCloseHandle",
    "Win32::NetworkManagement::IpHelper::IcmpCreateFile",
    "Win32::NetworkManagement::IpHelper::IcmpSendEcho2Ex",
    "Win32::NetworkManagement::IpHelper::IP_DEST_HOST_UNREACHABLE",
    "Win32::NetworkManagement::IpHelper::IP_DEST_NET_UNREACHABLE",
    "Win32::NetworkManagement::IpHelper::IP_DEST_PORT_UNREACHABLE",
    "Win32::NetworkManagement::IpHelper::IP_DEST_PROT_UNREACHABLE",
    "Win32::NetworkManagement::IpHelper::IP_REQ_TIMED_OUT",
    "Win32::NetworkManagement::IpHelper::IP_SUCCESS",
    "Win32::NetworkManagement::IpHelper::IP_TTL_EXPIRED_TRANSIT",
    "Win32::NetworkManagement::IpHelper::MIB_IPFORWARD_ROW2",
    "Win32::Networking::WinSock::AF_INET6",
    "Win32::Networking::WinSock::IN6_ADDR",
    "Win32::Networking::WinSock::IN6_ADDR_0",
    "Win32::Networking::WinSock::SOCKADDR_IN6",
    "Win32::Networking::WinSock::SOCKADDR_IN6_0",
    "Win32::Networking::WinSock::SOCKADDR_INET",
];
const APPROVED_NETWORK_ETW_TEST_WINDOWS_SYMBOLS: &[&str] = &[
    "core::GUID",
    "Win32::Foundation::CloseHandle",
    "Win32::Foundation::ERROR_ACCESS_DENIED",
    "Win32::Foundation::ERROR_CTX_CLOSE_PENDING",
    "Win32::Foundation::ERROR_SUCCESS",
    "Win32::Foundation::FILETIME",
    "Win32::Foundation::GetLastError",
    "Win32::System::Diagnostics::Etw::CloseTrace",
    "Win32::System::Diagnostics::Etw::ControlTraceW",
    "Win32::System::Diagnostics::Etw::CONTROLTRACE_HANDLE",
    "Win32::System::Diagnostics::Etw::EnableTraceEx2",
    "Win32::System::Diagnostics::Etw::EVENT_CONTROL_CODE_DISABLE_PROVIDER",
    "Win32::System::Diagnostics::Etw::EVENT_CONTROL_CODE_ENABLE_PROVIDER",
    "Win32::System::Diagnostics::Etw::EVENT_HEADER_FLAG_CLASSIC_HEADER",
    "Win32::System::Diagnostics::Etw::EVENT_RECORD",
    "Win32::System::Diagnostics::Etw::EVENT_TRACE_CONTROL_STOP",
    "Win32::System::Diagnostics::Etw::EVENT_TRACE_LOGFILEW",
    "Win32::System::Diagnostics::Etw::EVENT_TRACE_LOGFILEW_0",
    "Win32::System::Diagnostics::Etw::EVENT_TRACE_LOGFILEW_1",
    "Win32::System::Diagnostics::Etw::EVENT_TRACE_NO_PER_PROCESSOR_BUFFERING",
    "Win32::System::Diagnostics::Etw::EVENT_TRACE_PROPERTIES",
    "Win32::System::Diagnostics::Etw::EVENT_TRACE_REAL_TIME_MODE",
    "Win32::System::Diagnostics::Etw::EVENT_TRACE_SYSTEM_LOGGER_MODE",
    "Win32::System::Diagnostics::Etw::OpenTraceW",
    "Win32::System::Diagnostics::Etw::PROCESS_TRACE_MODE_EVENT_RECORD",
    "Win32::System::Diagnostics::Etw::PROCESS_TRACE_MODE_REAL_TIME",
    "Win32::System::Diagnostics::Etw::PROCESSTRACE_HANDLE",
    "Win32::System::Diagnostics::Etw::PROPERTY_DATA_DESCRIPTOR",
    "Win32::System::Diagnostics::Etw::ProcessTrace",
    "Win32::System::Diagnostics::Etw::SYSTEM_IO_KW_NETWORK",
    "Win32::System::Diagnostics::Etw::StartTraceW",
    "Win32::System::Diagnostics::Etw::SystemIoProviderGuid",
    "Win32::System::Diagnostics::Etw::TdhGetProperty",
    "Win32::System::Diagnostics::Etw::TdhGetPropertySize",
    "Win32::System::Diagnostics::Etw::TRACE_LEVEL_VERBOSE",
    "Win32::System::Diagnostics::Etw::UdpIpGuid",
    "Win32::System::Diagnostics::Etw::WNODE_FLAG_TRACED_GUID",
    "Win32::Security::GetTokenInformation",
    "Win32::Security::TOKEN_ELEVATION",
    "Win32::Security::TOKEN_QUERY",
    "Win32::Security::TokenElevation",
    "Win32::System::Threading::GetCurrentProcess",
    "Win32::System::Threading::GetProcessHandleCount",
    "Win32::System::Threading::GetProcessTimes",
    "Win32::System::Threading::OpenProcessToken",
];
#[derive(Clone, Debug, Eq, PartialEq)]
struct Finding {
    path: String,
    line: usize,
    rule: String,
    detail: String,
}

impl fmt::Display for Finding {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            output,
            "{}:{} {}: {}",
            self.path, self.line, self.rule, self.detail
        )
    }
}

fn windows_sys_paths(source: &str) -> Vec<(String, usize)> {
    let marker = "windows_sys::";
    let mut paths = Vec::new();
    let mut start = 0;
    while let Some(relative) = source[start..].find(marker) {
        let use_start = start + relative;
        let begin = use_start + marker.len();
        let end = source[begin..]
            .find(|character: char| {
                !(character.is_ascii_alphanumeric() || character == '_' || character == ':')
            })
            .map_or(source.len(), |offset| begin + offset);
        let prefix = source[begin..end].trim_end_matches(':');
        let mut next = end;
        while source
            .as_bytes()
            .get(next)
            .is_some_and(u8::is_ascii_whitespace)
        {
            next += 1;
        }
        let line_number = source[..use_start]
            .bytes()
            .filter(|byte| *byte == b'\n')
            .count()
            + 1;
        if source.as_bytes().get(next) == Some(&b'{')
            && let Some(relative_close) = source[next + 1..].find('}')
        {
            let close = next + 1 + relative_close;
            for name in source[next + 1..close].split(',') {
                let name = name.trim();
                if !name.is_empty() {
                    paths.push((format!("{prefix}::{name}"), line_number));
                }
            }
            start = close + 1;
            continue;
        }
        paths.push((prefix.to_owned(), line_number));
        start = end.max(begin + 1);
    }
    paths
}

fn approved_windows_sys(source_path: &str, path: &str) -> bool {
    let network_symbols = if source_path == APPROVED_NETWORK_ADAPTER {
        Some(APPROVED_NETWORK_WINDOWS_SYMBOLS)
    } else if source_path == APPROVED_NETWORK_ROUTE_ADAPTER {
        Some(APPROVED_NETWORK_ROUTE_WINDOWS_SYMBOLS)
    } else if source_path == APPROVED_NETWORK_ICMP_ADAPTER {
        Some(APPROVED_NETWORK_ICMP_WINDOWS_SYMBOLS)
    } else if source_path == APPROVED_NETWORK_ETW_TEST_ADAPTER {
        Some(APPROVED_NETWORK_ETW_TEST_WINDOWS_SYMBOLS)
    } else {
        None
    };
    if let Some(symbols) = network_symbols {
        return symbols.contains(&path);
    }
    if source_path == APPROVED_FOREGROUND_WINEVENT_ADAPTER {
        return APPROVED_FOREGROUND_WINDOWS_SYMBOLS.contains(&path);
    }
    ALLOWED_WINDOWS_SYS_MODULES
        .iter()
        .any(|allowed| path == *allowed || path.starts_with(&format!("{allowed}::")))
}

fn call_arguments<'a>(source: &'a str, function: &str) -> Option<&'a str> {
    let call = source.find(&format!("{function}("))?;
    let arguments_start = call + function.len() + 1;
    let mut depth = 1usize;
    for (offset, character) in source[arguments_start..].char_indices() {
        match character {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&source[arguments_start..arguments_start + offset]);
                }
            }
            _ => {}
        }
    }
    None
}

fn scan_rust_text(path: &Path, source: &str) -> Vec<Finding> {
    let clean = strip_rust_comments(source);
    let relative = path.to_string_lossy().replace('\\', "/");
    let approved_foreground_adapter = relative == APPROVED_FOREGROUND_WINEVENT_ADAPTER;
    let mut findings = Vec::new();
    for (line_number, line) in clean.lines().enumerate() {
        for token in FORBIDDEN_SECURITY_APIS {
            if line
                .split(|character: char| !character.is_ascii_alphanumeric() && character != '_')
                .any(|word| word == *token)
            {
                if *token == "SetWinEventHook" && approved_foreground_adapter {
                    continue;
                }
                findings.push(Finding {
                    path: relative.clone(),
                    line: line_number + 1,
                    rule: format!("forbidden-call:{token}"),
                    detail: format!("`{token}` violates SECURITY.md"),
                });
            }
        }
        if approved_foreground_adapter && line.contains("WINEVENT_INCONTEXT") {
            findings.push(Finding {
                path: relative.clone(),
                line: line_number + 1,
                rule: "forbidden-foreground-hook-flag".into(),
                detail: "foreground watcher must use WINEVENT_OUTOFCONTEXT only".into(),
            });
        }
        let lower = line.to_ascii_lowercase();
        for dll in FORBIDDEN_DLLS {
            if lower.contains(dll) {
                findings.push(Finding {
                    path: relative.clone(),
                    line: line_number + 1,
                    rule: "forbidden-dll-load".into(),
                    detail: format!("Rust reference to `{dll}` is forbidden"),
                });
            }
        }
    }
    for (module, line_number) in windows_sys_paths(&clean) {
        if !approved_windows_sys(&relative, &module) {
            findings.push(Finding {
                path: relative.clone(),
                line: line_number,
                rule: "disallowed-windows-sys-module".into(),
                detail: format!("`windows_sys::{module}` is outside the approved allowlist"),
            });
        }
    }
    if approved_foreground_adapter {
        let valid_call = call_arguments(&clean, "SetWinEventHook").is_some_and(|arguments| {
            let actual_arguments = arguments
                .split(',')
                .filter(|argument| !argument.trim().is_empty())
                .map(|argument| argument.split_whitespace().collect::<String>())
                .collect::<Vec<_>>();
            actual_arguments.iter().map(String::as_str).eq([
                "EVENT_SYSTEM_FOREGROUND",
                "EVENT_SYSTEM_FOREGROUND",
                "std::ptr::null_mut()",
                "Some(foreground_event_callback)",
                "0",
                "0",
                "WINEVENT_OUTOFCONTEXT",
            ])
        });
        let valid_adapter = valid_call
            && clean.matches("SetWinEventHook(").count() == 1
            && clean.matches("UnhookWinEvent(").count() == 1
            && clean.contains("EVENT_SYSTEM_FOREGROUND")
            && clean.contains("WINEVENT_OUTOFCONTEXT")
            && !clean.contains("SetWindowsHookEx")
            && !clean.contains("WH_KEYBOARD")
            && !clean.contains("WINEVENT_INCONTEXT");
        if !valid_adapter {
            findings.push(Finding {
                path: relative,
                line: 1,
                rule: "invalid-approved-foreground-hook-adapter".into(),
                detail: "approved adapter must register and unhook exactly one foreground out-of-context event source".into(),
            });
        }
    }
    findings
}

fn security_findings(root: &Path) -> Result<Vec<Finding>> {
    let mut findings = Vec::new();
    for prefix in ["crates", "apps/desktop/src-tauri"] {
        for path in walk_source(root, prefix)? {
            if path.extension().and_then(|extension| extension.to_str()) != Some("rs") {
                continue;
            }
            let relative = path.strip_prefix(root).unwrap_or(&path);
            findings.extend(scan_rust_text(relative, &fs::read_to_string(&path)?));
        }
    }
    Ok(findings)
}

fn security_baseline(root: &Path) -> Result<BTreeSet<(String, usize, String)>> {
    let path = root.join(".config/security_audit_baseline.json");
    if !path.is_file() {
        return Ok(BTreeSet::new());
    }
    let payload: Value = serde_json::from_slice(&fs::read(path)?)?;
    let mut entries = BTreeSet::new();
    for entry in payload
        .get("exceptions")
        .and_then(Value::as_array)
        .ok_or("security baseline exceptions must be an array")?
    {
        let object = entry
            .as_object()
            .ok_or("security baseline entry must be an object")?;
        let path = object
            .get("path")
            .and_then(Value::as_str)
            .ok_or("security baseline path missing")?;
        let line = object
            .get("line")
            .and_then(Value::as_u64)
            .ok_or("security baseline line missing")? as usize;
        let rule = object
            .get("rule")
            .and_then(Value::as_str)
            .ok_or("security baseline rule missing")?;
        entries.insert((path.replace('\\', "/"), line, rule.to_owned()));
    }
    Ok(entries)
}

pub(crate) fn security(root: &Path) -> Result<()> {
    let baseline = security_baseline(root)?;
    let findings = security_findings(root)?;
    let mut fresh = Vec::new();
    for finding in findings {
        let key = (finding.path.clone(), finding.line, finding.rule.clone());
        if !baseline.contains(&key) {
            fresh.push(finding);
        }
    }
    if let Some(finding) = fresh.first() {
        return Err(format!("security audit failed: {finding}").into());
    }
    println!(
        "[xtask] security checks: PASS ({} baseline-covered finding(s))",
        baseline.len()
    );
    Ok(())
}

pub(crate) fn run(root: &Path) -> Result<()> {
    security(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::io;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEMP_REPO_ID: AtomicU64 = AtomicU64::new(0);

    struct TempRepo(PathBuf);

    impl TempRepo {
        fn new() -> Self {
            for _ in 0..100 {
                let id = TEMP_REPO_ID.fetch_add(1, Ordering::Relaxed);
                let path = std::env::temp_dir().join(format!(
                    "sky-xtask-security-audit-{}-{id}",
                    std::process::id()
                ));
                match fs::create_dir(&path) {
                    Ok(()) => {
                        fs::create_dir_all(path.join("crates"))
                            .expect("create Rust workspace source root");
                        fs::create_dir_all(path.join("apps/desktop/src-tauri"))
                            .expect("create native desktop source root");
                        return Self(path);
                    }
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("create isolated audit fixture: {error}"),
                }
            }
            panic!("could not allocate isolated audit fixture directory");
        }

        fn path(&self) -> &Path {
            &self.0
        }

        fn write(&self, relative: &str, source: &str) {
            let path = self.0.join(relative);
            fs::create_dir_all(path.parent().expect("fixture file has a parent"))
                .expect("create fixture parent");
            fs::write(path, source).expect("write isolated audit fixture");
        }
    }

    impl Drop for TempRepo {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn security_ignores_comments_but_flags_the_complete_forbidden_set() {
        let source = "// NtReadVirtualMemory and ntdll.dll are documentation only\n/* SetWindowsHookExW */\nunsafe { NtReadVirtualMemory(); DebugActiveProcessStop(); ContinueDebugEvent(); WaitForDebugEvent(); NtQueryInformationProcess(); keybd_event(); mouse_event(); }\n";
        let findings = scan_rust_text(Path::new("fixture.rs"), source);
        let rules = findings
            .iter()
            .map(|finding| finding.rule.as_str())
            .collect::<BTreeSet<_>>();
        assert!(rules.contains("forbidden-call:NtReadVirtualMemory"));
        assert!(rules.contains("forbidden-call:DebugActiveProcessStop"));
        assert!(rules.contains("forbidden-call:ContinueDebugEvent"));
        assert!(rules.contains("forbidden-call:WaitForDebugEvent"));
        assert!(rules.contains("forbidden-call:NtQueryInformationProcess"));
        assert!(rules.contains("forbidden-call:keybd_event"));
        assert!(rules.contains("forbidden-call:mouse_event"));
        assert!(
            !findings
                .iter()
                .any(|finding| finding.rule == "forbidden-call:SetWindowsHookExW")
        );
        assert!(
            !findings
                .iter()
                .any(|finding| finding.rule == "forbidden-dll-load")
        );
    }

    #[test]
    fn security_allows_sendinput_and_approved_windows_modules() {
        let source = "unsafe { SendInput(1, inputs, size); }\nuse windows_sys::Win32::Foundation::HANDLE;\nuse windows_sys::Win32::UI::Input::KeyboardAndMouse::SendInput;\nuse windows_sys::Win32::System::Threading::CloseHandle;\nuse windows_sys::Win32::System::Registry::RegOpenKeyExW;\n";
        assert!(scan_rust_text(Path::new("fixture.rs"), source).is_empty());
    }

    fn approved_foreground_watcher_source(flag: &str) -> String {
        format!(
            "use windows_sys::Win32::UI::Accessibility::{{SetWinEventHook, UnhookWinEvent}};\nunsafe {{ SetWinEventHook(\n EVENT_SYSTEM_FOREGROUND,\n EVENT_SYSTEM_FOREGROUND,\n std::ptr::null_mut(),\n Some(foreground_event_callback),\n 0,\n 0,\n {flag},\n); }}\nunsafe {{ UnhookWinEvent(hook); }}\n"
        )
    }

    #[test]
    fn security_allows_only_the_exact_foreground_winevent_adapter() {
        let approved = approved_foreground_watcher_source("WINEVENT_OUTOFCONTEXT");
        assert!(
            scan_rust_text(Path::new(APPROVED_FOREGROUND_WINEVENT_ADAPTER), &approved).is_empty(),
            "approved fixture findings: {:?}",
            scan_rust_text(Path::new(APPROVED_FOREGROUND_WINEVENT_ADAPTER), &approved)
        );

        let unapproved_path = Path::new("crates/sky_player/src/worker.rs");
        assert!(
            scan_rust_text(unapproved_path, &approved)
                .iter()
                .any(|finding| finding.rule == "forbidden-call:SetWinEventHook")
        );
    }

    #[test]
    fn security_allows_only_the_exact_foreground_message_loop_lifecycle_symbols() {
        let source = format!(
            "{}\nuse windows_sys::Win32::UI::WindowsAndMessaging::{{DispatchMessageW, EVENT_SYSTEM_FOREGROUND, GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, TranslateMessage, WINEVENT_OUTOFCONTEXT, WM_QUIT}};\nunsafe {{ windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW(thread_id, WM_QUIT, 0, 0); }}\n",
            approved_foreground_watcher_source("WINEVENT_OUTOFCONTEXT")
        );
        assert!(
            scan_rust_text(Path::new(APPROVED_FOREGROUND_WINEVENT_ADAPTER), &source).is_empty(),
            "approved lifecycle fixture findings: {:?}",
            scan_rust_text(Path::new(APPROVED_FOREGROUND_WINEVENT_ADAPTER), &source)
        );

        let unapproved = source.replace("PostThreadMessageW", "SetWindowLongPtrW");
        assert!(
            scan_rust_text(Path::new(APPROVED_FOREGROUND_WINEVENT_ADAPTER), &unapproved)
                .iter()
                .any(|finding| finding.rule == "disallowed-windows-sys-module"),
            "the watcher must reject symbols outside its exact message-loop lifecycle"
        );
    }

    #[test]
    fn security_allows_network_observation_only_inside_the_network_adapter() {
        let source = "use windows_sys::Win32::NetworkManagement::IpHelper::{GetAdaptersAddresses, GetExtendedTcpTable, GetExtendedUdpTable, GetIfEntry2};\nuse windows_sys::Win32::NetworkManagement::Ndis::NET_IF_OPER_STATUS_UP;\nuse windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN6};\nuse windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};\nuse windows_sys::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;\n";
        assert!(scan_rust_text(Path::new(APPROVED_NETWORK_ADAPTER), source).is_empty());
        let route_source = "use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;\nuse windows_sys::Win32::NetworkManagement::IpHelper::{GetBestRoute2, MIB_IPFORWARD_ROW2};\nuse windows_sys::Win32::NetworkManagement::Ndis::NET_LUID_LH;\nuse windows_sys::Win32::Networking::WinSock::{SOCKADDR_INET, SOCKADDR_IN6};\n";
        assert!(scan_rust_text(Path::new(APPROVED_NETWORK_ROUTE_ADAPTER), route_source).is_empty());
        let route_table_source = "use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIpForwardTable2, MIB_IPFORWARD_TABLE2};\nuse windows_sys::Win32::Networking::WinSock::AF_UNSPEC;\n";
        assert!(
            scan_rust_text(
                Path::new(APPROVED_NETWORK_ROUTE_ADAPTER),
                route_table_source
            )
            .is_empty()
        );
        let icmp_source = "use windows_sys::Win32::NetworkManagement::IpHelper::{IcmpCreateFile, IcmpSendEcho2Ex, IcmpCloseHandle, IP_REQ_TIMED_OUT};\nuse windows_sys::Win32::Networking::WinSock::SOCKADDR_IN6;\n";
        assert!(scan_rust_text(Path::new(APPROVED_NETWORK_ICMP_ADAPTER), icmp_source).is_empty());
        for path in [
            "crates/sky_player/src/lib.rs",
            "crates/sky_native_adapters/src/catalog/windows.rs",
        ] {
            assert!(
                scan_rust_text(Path::new(path), source)
                    .iter()
                    .any(|finding| finding.rule == "disallowed-windows-sys-module"),
                "network effects must remain source-scoped, rejected at {path}"
            );
        }
    }

    #[test]
    fn security_rejects_etw_imports_from_network_sources() {
        for path in [
            APPROVED_NETWORK_ADAPTER,
            APPROVED_NETWORK_ROUTE_ADAPTER,
            APPROVED_NETWORK_ICMP_ADAPTER,
        ] {
            assert!(
                scan_rust_text(
                    Path::new(path),
                    "use windows_sys::Win32::System::Diagnostics::Etw::StartTraceW;"
                )
                .iter()
                .any(|finding| finding.rule == "disallowed-windows-sys-module"),
                "ETW imports must remain forbidden in network source: {path}"
            );
        }
    }

    #[test]
    fn security_scopes_system_network_etw_to_the_exact_ignored_test() {
        let source = "use windows_sys::core::GUID;\nuse windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, ERROR_CTX_CLOSE_PENDING, ERROR_SUCCESS, FILETIME, GetLastError};\nuse windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};\nuse windows_sys::Win32::System::Diagnostics::Etw::{CloseTrace, ControlTraceW, CONTROLTRACE_HANDLE, EnableTraceEx2, EVENT_CONTROL_CODE_DISABLE_PROVIDER, EVENT_CONTROL_CODE_ENABLE_PROVIDER, EVENT_HEADER_FLAG_CLASSIC_HEADER, EVENT_RECORD, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW, EVENT_TRACE_LOGFILEW_0, EVENT_TRACE_LOGFILEW_1, EVENT_TRACE_NO_PER_PROCESSOR_BUFFERING, EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE, EVENT_TRACE_SYSTEM_LOGGER_MODE, OpenTraceW, PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_REAL_TIME, PROCESSTRACE_HANDLE, PROPERTY_DATA_DESCRIPTOR, ProcessTrace, SYSTEM_IO_KW_NETWORK, StartTraceW, SystemIoProviderGuid, TdhGetProperty, TdhGetPropertySize, TRACE_LEVEL_VERBOSE, UdpIpGuid, WNODE_FLAG_TRACED_GUID};\nuse windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount, GetProcessTimes, OpenProcessToken};\n";
        assert!(
            scan_rust_text(Path::new(APPROVED_NETWORK_ETW_TEST_ADAPTER), source).is_empty(),
            "narrow ETW test fixture findings: {:?}",
            scan_rust_text(Path::new(APPROVED_NETWORK_ETW_TEST_ADAPTER), source)
        );
        for path in [
            APPROVED_NETWORK_ADAPTER,
            APPROVED_NETWORK_ROUTE_ADAPTER,
            APPROVED_NETWORK_ICMP_ADAPTER,
            "crates/sky_player/src/lib.rs",
        ] {
            assert!(
                scan_rust_text(
                    Path::new(path),
                    "use windows_sys::Win32::System::Diagnostics::Etw::StartTraceW;"
                )
                .iter()
                .any(|finding| finding.rule == "disallowed-windows-sys-module"),
                "ETW must remain outside product and non-test source: {path}"
            );
        }
        assert!(
            scan_rust_text(
                Path::new(APPROVED_NETWORK_ETW_TEST_ADAPTER),
                "use windows_sys::Win32::System::Diagnostics::Etw::{EventWrite, EventRegister, EventUnregister};"
            )
            .iter()
            .any(|finding| finding.rule == "disallowed-windows-sys-module"),
            "ETW test allowlist must reject provider event production APIs"
        );
    }

    #[test]
    fn security_rejects_route_mutation_and_arbitrary_socket_io_in_network_adapter() {
        for source in [
            "use windows_sys::Win32::NetworkManagement::IpHelper::SetIpForwardEntry2;",
            "use windows_sys::Win32::NetworkManagement::IpHelper::{GetBestRoute2, CreateIpForwardEntry2};",
            "use windows_sys::Win32::NetworkManagement::IpHelper::SetPerTcpConnectionEStats;",
            "use windows_sys::Win32::NetworkManagement::IpHelper::SetPerTcp6ConnectionEStats;",
            "use windows_sys::Win32::Networking::WinSock::{SOCKADDR_INET, sendto};",
            "use windows_sys::Win32::Networking::WinSock::connect;",
        ] {
            assert!(
                scan_rust_text(Path::new(APPROVED_NETWORK_ADAPTER), source)
                    .iter()
                    .any(|finding| finding.rule == "disallowed-windows-sys-module"),
                "network adapter accepted a non-observation API: {source}"
            );
        }
    }

    #[test]
    fn security_keeps_windows_discovery_routes_and_icmp_in_separate_exact_api_sets() {
        for (path, source) in [
            (
                APPROVED_NETWORK_ADAPTER,
                "use windows_sys::Win32::NetworkManagement::IpHelper::IcmpSendEcho2Ex;",
            ),
            (
                APPROVED_NETWORK_ROUTE_ADAPTER,
                "use windows_sys::Win32::NetworkManagement::IpHelper::IcmpCreateFile;",
            ),
            (
                APPROVED_NETWORK_ICMP_ADAPTER,
                "use windows_sys::Win32::NetworkManagement::IpHelper::GetExtendedTcpTable;",
            ),
            (
                APPROVED_NETWORK_ROUTE_ADAPTER,
                "use windows_sys::Win32::Networking::WinSock::sendto;",
            ),
            (
                APPROVED_NETWORK_ICMP_ADAPTER,
                "use windows_sys::Win32::NetworkManagement::IpHelper::SetIpForwardEntry2;",
            ),
        ] {
            assert!(
                scan_rust_text(Path::new(path), source)
                    .iter()
                    .any(|finding| finding.rule == "disallowed-windows-sys-module"),
                "network module accepted an API outside its exact surface: {path}: {source}"
            );
        }
    }

    #[test]
    fn security_rejects_in_context_and_keyboard_hooks_in_the_approved_adapter() {
        let in_context = approved_foreground_watcher_source("WINEVENT_INCONTEXT");
        let findings = scan_rust_text(Path::new(APPROVED_FOREGROUND_WINEVENT_ADAPTER), &in_context);
        assert!(
            findings
                .iter()
                .any(|finding| finding.rule == "forbidden-foreground-hook-flag")
        );
        assert!(
            findings
                .iter()
                .any(|finding| finding.rule == "invalid-approved-foreground-hook-adapter")
        );

        let keyboard = approved_foreground_watcher_source("WINEVENT_OUTOFCONTEXT").replace(
            "UnhookWinEvent(hook)",
            "SetWindowsHookExW(WH_KEYBOARD_LL, callback, module, 0)",
        );
        let findings = scan_rust_text(Path::new(APPROVED_FOREGROUND_WINEVENT_ADAPTER), &keyboard);
        assert!(
            findings
                .iter()
                .any(|finding| finding.rule == "forbidden-call:SetWindowsHookExW")
        );
        assert!(
            findings
                .iter()
                .any(|finding| finding.rule == "invalid-approved-foreground-hook-adapter")
        );
    }

    #[test]
    fn security_rejects_process_status_for_all_sources() {
        let usage = "use windows_sys::Win32::System::ProcessStatus::GetProcessMemoryInfo;";
        for path in [
            "crates/sky_player/examples/rt_prepared_process_probe.rs",
            "crates/sky_player/src/lib.rs",
            "crates/sky_dispatch_win32/src/input.rs",
        ] {
            assert!(
                scan_rust_text(Path::new(path), usage)
                    .iter()
                    .any(|finding| finding.rule == "disallowed-windows-sys-module"),
                "{path} must not bypass the security module allowlist"
            );
        }
    }

    #[test]
    fn security_rejects_unapproved_windows_diagnostics_module_and_ntdll() {
        let source = "use windows_sys::Win32::System::Diagnostics::Debug::OutputDebugStringW;\nlet name = \"ntdll.dll\";\n";
        let findings = scan_rust_text(Path::new("fixture.rs"), source);
        assert!(
            findings
                .iter()
                .any(|finding| finding.rule == "disallowed-windows-sys-module")
        );
        assert!(
            findings
                .iter()
                .any(|finding| finding.rule == "forbidden-dll-load")
        );
    }

    #[test]
    fn security_finding_scan_covers_rust_workspace_and_native_desktop_sources() {
        let repo = TempRepo::new();
        for path in [
            "crates/fixture/src/lib.rs",
            "apps/desktop/src-tauri/src/native.rs",
        ] {
            repo.write(path, "unsafe { NtReadVirtualMemory(); }\n");
        }

        let findings = security_findings(repo.path()).expect("active Rust roots are traversable");
        for path in [
            "crates/fixture/src/lib.rs",
            "apps/desktop/src-tauri/src/native.rs",
        ] {
            assert!(
                findings.iter().any(|finding| finding.path == path),
                "security scanner omitted {path}: {findings:?}"
            );
        }
    }

    #[test]
    fn security_finding_scan_fails_closed_on_unreadable_rust_sources() {
        let repo = TempRepo::new();
        let source = repo.path().join("crates/fixture/src/lib.rs");
        fs::create_dir_all(source.parent().expect("fixture source has a parent"))
            .expect("create fixture source directory");
        fs::write(source, [0xff]).expect("write invalid UTF-8 source");

        let error = security_findings(repo.path())
            .expect_err("unreadable required Rust source must fail closed")
            .to_string()
            .to_ascii_lowercase();
        assert!(error.contains("utf-8"), "unexpected read error: {error}");
    }

    #[test]
    fn security_finding_scan_ignores_comments_and_keeps_sendinput_available() {
        let repo = TempRepo::new();
        repo.write(
            "crates/fixture/src/lib.rs",
            "// NtReadVirtualMemory is documentation only\nunsafe { SendInput(1, inputs, size); }\n",
        );
        repo.write(
            "apps/desktop/src-tauri/src/native.rs",
            "use windows_sys::Win32::UI::Input::KeyboardAndMouse::SendInput;\n",
        );

        assert!(
            security_findings(repo.path())
                .expect("active Rust roots are traversable")
                .is_empty()
        );
    }
}
