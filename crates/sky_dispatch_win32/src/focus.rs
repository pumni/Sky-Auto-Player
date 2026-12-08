//! Minimal foreground-window query used by the worker's fresh focus check.

pub mod foreground_watcher;

#[cfg(feature = "test-support")]
use std::cell::Cell;
#[cfg(feature = "test-support")]
use std::cell::RefCell;
#[cfg(feature = "test-support")]
use std::sync::Mutex;
#[cfg(feature = "test-support")]
use std::sync::atomic::AtomicU64;
#[cfg(feature = "test-support")]
use std::sync::atomic::{AtomicIsize, Ordering};

#[cfg(feature = "test-support")]
thread_local! {
    static FOREGROUND_QUERY_COUNT: Cell<u64> = const { Cell::new(0) };
    static REAL_FOREGROUND_QUERY_COUNT: Cell<u64> = const { Cell::new(0) };
    static OWNER_QUERY_COUNT: Cell<u64> = const { Cell::new(0) };
    static FOREGROUND_OWNER_MATCH_SEQUENCE: RefCell<Option<(Vec<ForegroundOwnerMatch>, usize)>> = const {
        RefCell::new(None)
    };
}

#[cfg(feature = "test-support")]
static TEST_FOREGROUND_HWND: AtomicIsize = AtomicIsize::new(isize::MIN);
#[cfg(feature = "test-support")]
static TEST_FOREGROUND_OWNER: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "test-support")]
static TEST_FOREGROUND_LOCK: Mutex<()> = Mutex::new(());

#[cfg(feature = "test-support")]
pub fn reset_foreground_query_count() {
    FOREGROUND_QUERY_COUNT.with(|count| count.set(0));
    REAL_FOREGROUND_QUERY_COUNT.with(|count| count.set(0));
    OWNER_QUERY_COUNT.with(|count| count.set(0));
}

#[cfg(feature = "test-support")]
pub fn foreground_query_count() -> u64 {
    FOREGROUND_QUERY_COUNT.with(Cell::get)
}

#[cfg(feature = "test-support")]
pub fn real_foreground_query_count() -> u64 {
    REAL_FOREGROUND_QUERY_COUNT.with(Cell::get)
}

#[cfg(feature = "test-support")]
pub fn owner_query_count() -> u64 {
    OWNER_QUERY_COUNT.with(Cell::get)
}

/// Sample the host's actual foreground window for qualification setup. This
/// observation deliberately ignores the test override and does not grant
/// authority to send input.
#[cfg(feature = "test-support")]
pub fn current_foreground_window_for_qualification() -> Option<isize> {
    #[cfg(windows)]
    {
        // SAFETY: GetForegroundWindow takes no pointers and the returned HWND
        // is only copied as an opaque numeric observation.
        let foreground =
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
        let hwnd = foreground as isize;
        (hwnd != 0).then_some(hwnd)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Override the foreground HWND for cross-platform worker tests. Production
/// builds do not compile this seam, and the default remains the real Win32
/// foreground query.
#[cfg(feature = "test-support")]
pub fn set_foreground_window_for_test(hwnd: Option<isize>) {
    TEST_FOREGROUND_HWND.store(hwnd.unwrap_or(isize::MIN), Ordering::Release);
    if hwnd.is_some() {
        let _ = TEST_FOREGROUND_OWNER.compare_exchange(0, 2, Ordering::AcqRel, Ordering::Acquire);
    } else {
        TEST_FOREGROUND_OWNER.store(0, Ordering::Release);
    }
}

/// Override one foreground owner query. `None` clears the override,
/// `Some(None)` simulates an unavailable owner, and `Some(Some(pid))` returns
/// that PID. The seam is read without locking on the worker path.
#[cfg(feature = "test-support")]
pub fn set_foreground_owner_for_test(owner: Option<Option<u32>>) {
    let encoded = match owner {
        None => 0,
        Some(None) => u64::MAX,
        Some(Some(pid)) => u64::from(pid) + 1,
    };
    TEST_FOREGROUND_OWNER.store(encoded, Ordering::Release);
}

/// Supply exact foreground match results to this test thread. Once the finite
/// sequence is exhausted, the normal foreground override is used again.
#[cfg(feature = "test-support")]
pub fn set_foreground_owner_match_sequence_for_test(sequence: Option<&[bool]>) {
    let results = sequence.map(|values| {
        values
            .iter()
            .map(|matched| {
                if *matched {
                    ForegroundOwnerMatch::Match
                } else {
                    ForegroundOwnerMatch::NotForeground
                }
            })
            .collect::<Vec<_>>()
    });
    set_foreground_owner_match_results_for_test(results.as_deref());
}

/// Supply exact foreground-owner results, including transient query failure,
/// to the current test thread. This seam is also used from mock sender and
/// probe callbacks that run on the production worker thread.
#[cfg(feature = "test-support")]
pub fn set_foreground_owner_match_results_for_test(sequence: Option<&[ForegroundOwnerMatch]>) {
    FOREGROUND_OWNER_MATCH_SEQUENCE.with(|state| {
        *state.borrow_mut() = sequence.map(|values| (values.to_vec(), 0));
    });
}

/// Serialize tests that temporarily override the process-wide foreground
/// seam. The worker reads the atomic without taking this lock.
#[cfg(feature = "test-support")]
pub fn lock_foreground_window_for_test() -> std::sync::MutexGuard<'static, ()> {
    TEST_FOREGROUND_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(feature = "test-support")]
static TEST_WINDOW_LIVE_OVERRIDE: std::sync::atomic::AtomicIsize =
    std::sync::atomic::AtomicIsize::new(0);

#[cfg(feature = "test-support")]
pub fn set_window_live_for_test(hwnd: Option<isize>) {
    TEST_WINDOW_LIVE_OVERRIDE.store(hwnd.unwrap_or(0), Ordering::Release);
}

/// Query whether a window handle is currently a valid live Win32 window.
pub fn is_window_live(hwnd: isize) -> bool {
    if hwnd <= 0 {
        return false;
    }
    #[cfg(feature = "test-support")]
    {
        let override_hwnd = TEST_WINDOW_LIVE_OVERRIDE.load(Ordering::Acquire);
        if override_hwnd != 0 && override_hwnd == hwnd {
            return true;
        }
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::IsWindow;
        // SAFETY: HWND is an opaque value checked by Win32, not a Rust pointer dereference.
        unsafe { IsWindow(hwnd as HWND) != 0 }
    }
    #[cfg(not(windows))]
    {
        true
    }
}

pub fn foreground_window_matches(target_hwnd: isize) -> bool {
    if target_hwnd == 0 {
        return false;
    }
    #[cfg(feature = "test-support")]
    FOREGROUND_QUERY_COUNT.with(|count| count.set(count.get().saturating_add(1)));
    #[cfg(feature = "test-support")]
    {
        let overridden = TEST_FOREGROUND_HWND.load(Ordering::Acquire);
        if overridden != isize::MIN {
            return overridden == target_hwnd;
        }
    }
    #[cfg(windows)]
    {
        #[cfg(feature = "test-support")]
        REAL_FOREGROUND_QUERY_COUNT.with(|count| count.set(count.get().saturating_add(1)));
        // SAFETY: GetForegroundWindow takes no pointers and returns a borrowed
        // window handle that this function only compares numerically.
        let foreground =
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
        foreground as isize == target_hwnd
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForegroundOwnerMatch {
    Match,
    NotForeground,
    OwnerMismatch,
    OwnerQueryUnavailable,
}

/// Read the exact foreground HWND once, then resolve that same HWND's owner
/// PID. This is the final control-plane identity query used for focus-required
/// musical admission; non-focus sessions bypass it.
pub fn foreground_window_owner_matches(
    target_hwnd: isize,
    expected_owner_pid: u32,
) -> ForegroundOwnerMatch {
    #[cfg(feature = "test-support")]
    if let Some(result) = FOREGROUND_OWNER_MATCH_SEQUENCE.with(|state| {
        let mut state = state.borrow_mut();
        let (sequence, index) = state.as_mut()?;
        let result = *sequence.get(*index)?;
        *index = index.saturating_add(1);
        Some(result)
    }) {
        return result;
    }
    if target_hwnd == 0 || expected_owner_pid == 0 {
        return ForegroundOwnerMatch::OwnerQueryUnavailable;
    }
    #[cfg(feature = "test-support")]
    FOREGROUND_QUERY_COUNT.with(|count| count.set(count.get().saturating_add(1)));

    #[cfg(feature = "test-support")]
    let foreground_hwnd = {
        let overridden = TEST_FOREGROUND_HWND.load(Ordering::Acquire);
        if overridden != isize::MIN {
            overridden
        } else {
            #[cfg(windows)]
            {
                #[cfg(feature = "test-support")]
                REAL_FOREGROUND_QUERY_COUNT.with(|count| count.set(count.get().saturating_add(1)));
                // SAFETY: GetForegroundWindow has no pointer arguments and the
                // HWND is only compared and passed to its documented owner query.
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() as isize
                }
            }
            #[cfg(not(windows))]
            {
                0
            }
        }
    };
    #[cfg(not(feature = "test-support"))]
    let foreground_hwnd = {
        #[cfg(windows)]
        {
            // SAFETY: GetForegroundWindow has no pointer arguments and the
            // HWND is only compared and passed to its documented owner query.
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() as isize }
        }
        #[cfg(not(windows))]
        {
            0
        }
    };

    if foreground_hwnd != target_hwnd {
        return ForegroundOwnerMatch::NotForeground;
    }

    #[cfg(feature = "test-support")]
    {
        match TEST_FOREGROUND_OWNER.load(Ordering::Acquire) {
            0 => {}
            u64::MAX => {
                OWNER_QUERY_COUNT.with(|count| count.set(count.get().saturating_add(1)));
                return ForegroundOwnerMatch::OwnerQueryUnavailable;
            }
            encoded => {
                OWNER_QUERY_COUNT.with(|count| count.set(count.get().saturating_add(1)));
                let owner_pid = (encoded - 1) as u32;
                return if owner_pid == expected_owner_pid {
                    ForegroundOwnerMatch::Match
                } else {
                    ForegroundOwnerMatch::OwnerMismatch
                };
            }
        }
    }

    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
        let mut owner_pid = 0u32;
        #[cfg(feature = "test-support")]
        OWNER_QUERY_COUNT.with(|count| count.set(count.get().saturating_add(1)));
        // SAFETY: the exact foreground HWND was sampled above and this call
        // writes only the owner PID into caller-owned storage.
        if unsafe {
            GetWindowThreadProcessId(
                foreground_hwnd as windows_sys::Win32::Foundation::HWND,
                &mut owner_pid,
            )
        } == 0
            || owner_pid == 0
        {
            return ForegroundOwnerMatch::OwnerQueryUnavailable;
        }
        if owner_pid == expected_owner_pid {
            ForegroundOwnerMatch::Match
        } else {
            ForegroundOwnerMatch::OwnerMismatch
        }
    }

    #[cfg(not(windows))]
    ForegroundOwnerMatch::OwnerQueryUnavailable
}

mod window_identity;
#[cfg(all(windows, feature = "test-support"))]
pub use window_identity::terminate_receive_only_sink_process_for_test;
pub use window_identity::{
    WindowIdentity, WindowIdentityAuthority, WindowIdentityContinuity, retain_window_identity,
};
#[cfg(feature = "test-support")]
pub use window_identity::{
    get_process_times_call_count_for_test, process_identity_check_count_for_test,
    process_liveness_check_count_for_test, reset_process_identity_counts_for_test,
};

/// Result of the control-plane integrity comparison used to identify a
/// likely Windows UIPI block before a physical session is armed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetIntegrityCompatibility {
    Compatible,
    Mismatch,
    Unknown,
}

fn compare_integrity_rids(
    current_integrity_rid: u32,
    target_integrity_rid: u32,
) -> TargetIntegrityCompatibility {
    if target_integrity_rid > current_integrity_rid {
        TargetIntegrityCompatibility::Mismatch
    } else {
        TargetIntegrityCompatibility::Compatible
    }
}

fn classify_integrity_rids(
    current_integrity_rid: Option<u32>,
    target_integrity_rid: Option<u32>,
) -> TargetIntegrityCompatibility {
    match (current_integrity_rid, target_integrity_rid) {
        (Some(current), Some(target)) => compare_integrity_rids(current, target),
        _ => TargetIntegrityCompatibility::Unknown,
    }
}

/// Compare the current process token with the exact target window owner's
/// token. This is a read-only, control-plane preflight; it does not authorize
/// input and it never runs on the realtime dispatch thread.
#[cfg(windows)]
pub fn target_integrity_compatibility(hwnd: isize) -> TargetIntegrityCompatibility {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{HANDLE, HWND};
    use windows_sys::Win32::Security::{
        GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
        TOKEN_QUERY, TokenIntegrityLevel,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

    fn token_integrity_rid(token: windows_sys::Win32::Foundation::HANDLE) -> Option<u32> {
        let mut required = 0u32;
        // SAFETY: The first call intentionally supplies a null output buffer
        // to obtain the required TOKEN_MANDATORY_LABEL size.
        unsafe {
            GetTokenInformation(token, TokenIntegrityLevel, null_mut(), 0, &mut required);
        }
        if required < std::mem::size_of::<TOKEN_MANDATORY_LABEL>() as u32 {
            return None;
        }
        let word_count = (required as usize).div_ceil(std::mem::size_of::<u64>());
        let mut buffer = vec![0u64; word_count];
        // SAFETY: `buffer` is writable and sized by the preceding Win32 query;
        // the returned structure is read only while `buffer` remains alive.
        let success = unsafe {
            GetTokenInformation(
                token,
                TokenIntegrityLevel,
                buffer.as_mut_ptr().cast(),
                required,
                &mut required,
            )
        };
        if success == 0 {
            return None;
        }
        // SAFETY: GetTokenInformation returned a TOKEN_MANDATORY_LABEL in the
        // caller-owned buffer and the buffer is aligned by Vec<u64>'s allocator
        // for the structure's ABI alignment.
        let label = unsafe { &*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>() };
        let sid = label.Label.Sid;
        if sid.is_null() {
            return None;
        }
        // SAFETY: The SID pointer belongs to the token information buffer and
        // is valid for the duration of this read-only query.
        let count = unsafe { GetSidSubAuthorityCount(sid).as_ref().copied()? };
        if count == 0 {
            return None;
        }
        // SAFETY: The final subauthority is the integrity RID for a valid
        // mandatory-label SID.
        unsafe {
            GetSidSubAuthority(sid, u32::from(count - 1))
                .as_ref()
                .copied()
        }
    }

    if hwnd == 0 {
        return TargetIntegrityCompatibility::Unknown;
    }
    let mut target_pid = 0u32;
    // SAFETY: The HWND is supplied by the existing target discovery boundary;
    // this call only resolves its owner PID into caller-owned storage.
    if unsafe { GetWindowThreadProcessId(hwnd as HWND, &mut target_pid) } == 0 || target_pid == 0 {
        return TargetIntegrityCompatibility::Unknown;
    }
    // SAFETY: Only PROCESS_QUERY_LIMITED_INFORMATION is requested for the
    // target process; no process memory or execution rights are acquired.
    let target_process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, target_pid) };
    if target_process.is_null() {
        return TargetIntegrityCompatibility::Unknown;
    }
    // SAFETY: OpenProcess returned a non-null owned handle, now held by the
    // standard owner while the target identity is inspected.
    let target_process = unsafe { OwnedHandle::from_raw_handle(target_process) };
    let target_process_handle = target_process.as_raw_handle() as HANDLE;
    let mut current_token = null_mut();
    let mut target_token = null_mut();
    // SAFETY: Both process handles are valid for the duration of these token
    // queries and TOKEN_QUERY is the minimum required token right.
    let current_opened =
        unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut current_token) } != 0;
    if !current_opened || current_token.is_null() {
        TargetIntegrityCompatibility::Unknown
    } else {
        // SAFETY: OpenProcessToken succeeded and returned a non-null owned token handle.
        let current_token = unsafe { OwnedHandle::from_raw_handle(current_token) };
        // SAFETY: target_process is still open and target_token is a writable out slot.
        let target_opened =
            unsafe { OpenProcessToken(target_process_handle, TOKEN_QUERY, &mut target_token) } != 0;
        if !target_opened || target_token.is_null() {
            TargetIntegrityCompatibility::Unknown
        } else {
            // SAFETY: OpenProcessToken succeeded and returned a non-null owned token handle.
            let target_token = unsafe { OwnedHandle::from_raw_handle(target_token) };
            classify_integrity_rids(
                token_integrity_rid(current_token.as_raw_handle() as HANDLE),
                token_integrity_rid(target_token.as_raw_handle() as HANDLE),
            )
        }
    }
}

#[cfg(not(windows))]
pub fn target_integrity_compatibility(_hwnd: isize) -> TargetIntegrityCompatibility {
    TargetIntegrityCompatibility::Unknown
}

#[cfg(windows)]
fn filetime_ticks(value: windows_sys::Win32::Foundation::FILETIME) -> u64 {
    (u64::from(value.dwHighDateTime) << 32) | u64::from(value.dwLowDateTime)
}

/// Inspect the exact owner identity of a live window.
///
/// The Windows implementation uses only the already-approved window and
/// limited-process-information APIs. The non-Windows implementation is an
/// explicit failure so callers cannot accidentally treat a host without
/// Win32 as a qualified physical-input host.
#[cfg(windows)]
pub fn inspect_window_identity(hwnd: isize) -> Result<WindowIdentity, String> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::path::Path;
    use windows_sys::Win32::Foundation::{HANDLE, HWND};
    use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        QueryFullProcessImageNameW, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsWindow,
    };

    // SAFETY: IsWindow treats this HWND as an opaque identifier, including stale values.
    if hwnd == 0 || unsafe { IsWindow(hwnd as HWND) } == 0 {
        return Err("window HWND is not live".to_string());
    }

    let mut owner_pid = 0u32;
    // SAFETY: owner_pid is a writable DWORD for the synchronous owner query.
    if unsafe { GetWindowThreadProcessId(hwnd as HWND, &mut owner_pid) } == 0 || owner_pid == 0 {
        return Err("window owner PID could not be resolved".to_string());
    }

    // SAFETY: the title length query treats HWND as an opaque identifier.
    let title_length = unsafe { GetWindowTextLengthW(hwnd as HWND) };
    if title_length <= 0 {
        return Err("window title is empty or unavailable".to_string());
    }
    let mut title = vec![0u16; title_length as usize + 1];
    // SAFETY: title supplies writable UTF-16 storage with the specified capacity.
    let title_written =
        unsafe { GetWindowTextW(hwnd as HWND, title.as_mut_ptr(), title.len() as i32) };
    if title_written != title_length {
        return Err("window title could not be read consistently".to_string());
    }
    let title = String::from_utf16(&title[..title_written as usize])
        .map_err(|_| "window title is not valid UTF-16".to_string())?;

    // SAFETY: OpenProcess only takes scalar arguments; a non-null result is owned.
    let process = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            owner_pid,
        )
    };
    if process.is_null() {
        return Err("window owner process could not be opened".to_string());
    }
    // SAFETY: OpenProcess returned a non-null owned process handle; retain the
    // standard owner across every subsequent query and error return.
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    let process_handle = process.as_raw_handle() as HANDLE;

    (|| {
        // SAFETY: this temporary identity-query handle includes SYNCHRONIZE;
        // the zero-time wait verifies that the retained PID is still live.
        match unsafe { WaitForSingleObject(process_handle, 0) } {
            WAIT_TIMEOUT => {}
            WAIT_OBJECT_0 => return Err("window owner process is not live".to_string()),
            _ => return Err("window owner process liveness could not be queried".to_string()),
        }
        let mut creation_time = windows_sys::Win32::Foundation::FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut exit_time = windows_sys::Win32::Foundation::FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut kernel_time = windows_sys::Win32::Foundation::FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut user_time = windows_sys::Win32::Foundation::FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        // SAFETY: process remains open with query rights and all FILETIME outputs
        // are distinct writable locals for this synchronous call.
        if unsafe {
            GetProcessTimes(
                process_handle,
                &mut creation_time,
                &mut exit_time,
                &mut kernel_time,
                &mut user_time,
            )
        } == 0
        {
            return Err("process creation time could not be read".to_string());
        }

        let mut image_path = [0u16; 4096];
        let mut image_length = image_path.len() as u32;
        // SAFETY: process remains open with query rights; image_length gives the
        // capacity in UTF-16 units and is a writable in/out parameter.
        if unsafe {
            QueryFullProcessImageNameW(
                process_handle,
                0,
                image_path.as_mut_ptr(),
                &mut image_length,
            )
        } == 0
        {
            return Err("process image path could not be read".to_string());
        }
        let image_path = String::from_utf16(&image_path[..image_length as usize])
            .map_err(|_| "process image path is not valid UTF-16".to_string())?;
        let image_basename = Path::new(&image_path)
            .file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase())
            .filter(|name| !name.is_empty())
            .ok_or_else(|| "process image basename is unavailable".to_string())?;

        Ok(WindowIdentity {
            hwnd,
            owner_pid,
            title,
            process_start_time_filetime: filetime_ticks(creation_time),
            process_image_basename: image_basename,
        })
    })()
}

#[cfg(not(windows))]
pub fn inspect_window_identity(_hwnd: isize) -> Result<WindowIdentity, String> {
    Err("window identity inspection is Windows-only".to_string())
}

/// Resolve one non-extended scan code using the keyboard context of a target
/// window. This is observation-only evidence for the receive-only sink; it is
/// not an alternate input path.
#[cfg(windows)]
pub fn virtual_key_for_scan_code(hwnd: isize, scan_code: u16) -> Result<i32, String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyboardLayout, MAPVK_VSC_TO_VK_EX, MapVirtualKeyExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

    if hwnd == 0 || scan_code == 0 {
        return Err("scan-code mapping requires nonzero HWND and scan code".to_string());
    }
    // SAFETY: the optional process-ID output is null; the HWND is an opaque identifier.
    let thread_id = unsafe {
        GetWindowThreadProcessId(
            hwnd as windows_sys::Win32::Foundation::HWND,
            std::ptr::null_mut(),
        )
    };
    if thread_id == 0 {
        return Err("target keyboard thread could not be resolved".to_string());
    }
    // SAFETY: the layout query takes only the returned Windows thread ID.
    let layout = unsafe { GetKeyboardLayout(thread_id) };
    if layout.is_null() {
        return Err("target keyboard layout could not be resolved".to_string());
    }
    // SAFETY: layout is a non-null HKL from GetKeyboardLayout; the scan code and
    // mapping mode are scalar arguments.
    let virtual_key = unsafe { MapVirtualKeyExW(u32::from(scan_code), MAPVK_VSC_TO_VK_EX, layout) };
    if virtual_key == 0 {
        return Err(format!(
            "scan code {scan_code:#x} has no target virtual key"
        ));
    }
    Ok(virtual_key as i32)
}

#[cfg(not(windows))]
pub fn virtual_key_for_scan_code(_hwnd: isize, _scan_code: u16) -> Result<i32, String> {
    Err("keyboard-layout mapping is Windows-only".to_string())
}

/// Resolve the visible Sky window using the same title/process admission
/// boundary as the legacy desktop target adapter.  This is deliberately kept
/// in the Win32 crate so application code never has to own unsafe window API
/// calls. The returned HWND is a target hint. Every focus-required musical
/// packet, including Up-only packets, receives one fresh synchronous
/// foreground HWND/PID proof; only Down-bearing packets check modifiers.
#[cfg(windows)]
pub fn find_sky_window(process_names: &[String], allow_title_fallback: bool) -> Option<isize> {
    use windows_sys::Win32::Foundation::{HANDLE, HWND, LPARAM};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
        IsWindowVisible,
    };

    struct Search {
        names: Vec<String>,
        allow_title_fallback: bool,
        target: Option<isize>,
    }

    unsafe extern "system" fn visit(hwnd: HWND, context: LPARAM) -> i32 {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

        // SAFETY: EnumWindows forwards the unique stack Search pointer synchronously.
        // No other code accesses that Search during enumeration.
        let search = unsafe { &mut *(context as *mut Search) };
        // SAFETY: Win32 supplied the HWND as an opaque callback argument.
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            return 1;
        }
        // SAFETY: the length query takes the opaque HWND provided by EnumWindows.
        let length = unsafe { GetWindowTextLengthW(hwnd) };
        if length <= 0 {
            return 1;
        }
        let mut title = vec![0u16; length as usize + 1];
        // SAFETY: title is writable for its full UTF-16 capacity during the call.
        let written = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) };
        if written <= 0 {
            return 1;
        }
        let title = String::from_utf16_lossy(&title[..written as usize]);
        if title != "Sky" && !title.starts_with("Sky") {
            return 1;
        }
        let mut pid = 0u32;
        // SAFETY: pid is a writable DWORD; the callback HWND is an opaque identifier.
        if unsafe { GetWindowThreadProcessId(hwnd, &mut pid) } == 0 {
            return 1;
        }
        let mut process_name = None;
        // SAFETY: OpenProcess takes the queried PID and scalar flags only.
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if !handle.is_null() {
            // SAFETY: OpenProcess returned a non-null owned process handle.
            let process = unsafe { OwnedHandle::from_raw_handle(handle) };
            let process_handle = process.as_raw_handle() as HANDLE;
            let mut buffer = [0u16; 4096];
            let mut size = buffer.len() as u32;
            // SAFETY: process_handle borrows the live query-capable owner; size gives buffer capacity
            // in UTF-16 units and is writable for the returned length.
            if unsafe {
                QueryFullProcessImageNameW(process_handle, 0, buffer.as_mut_ptr(), &mut size)
            } != 0
            {
                process_name = String::from_utf16(&buffer[..size as usize])
                    .ok()
                    .and_then(|path| {
                        std::path::Path::new(&path)
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                    });
            }
        }
        if search.allow_title_fallback
            || search.names.is_empty()
            || process_name
                .as_deref()
                .is_some_and(|name| search.names.iter().any(|expected| expected == name))
        {
            search.target = Some(hwnd as isize);
            return 0;
        }
        1
    }

    let mut search = Search {
        names: process_names.to_vec(),
        allow_title_fallback,
        target: None,
    };
    // The callback does not outlive this synchronous EnumWindows call. The
    // search owns its process-name strings, so the callback context has no
    // fabricated reference lifetime.
    let context = &mut search as *mut Search as LPARAM;
    // SAFETY: search is live and uniquely borrowed until the synchronous enumeration
    // returns; visit has the required system ABI and does not retain the pointer.
    unsafe {
        EnumWindows(Some(visit), context);
    }
    search.target
}

#[cfg(not(windows))]
pub fn find_sky_window(_process_names: &[String], _allow_title_fallback: bool) -> Option<isize> {
    None
}

/// Perform only the documented minimal foreground request.  No input queue
/// attachment, z-order forcing, or repeated activation is performed here.
#[cfg(windows)]
pub fn focus_window(hwnd: isize) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SW_RESTORE, SetForegroundWindow, ShowWindow,
    };
    if hwnd == 0 {
        return false;
    }
    // SAFETY: both APIs use HWND as an opaque identifier and take no Rust pointers.
    unsafe {
        ShowWindow(hwnd as _, SW_RESTORE);
        SetForegroundWindow(hwnd as _) != 0
    }
}

#[cfg(not(windows))]
pub fn focus_window(_hwnd: isize) -> bool {
    false
}

/// Request the documented minimal focus change and verify the exact HWND for
/// a bounded interval before a physical worker is armed.  The polling is
/// read-only and intentionally does not attach input queues or force z-order.
pub fn focus_window_and_verify(hwnd: isize, budget: std::time::Duration) -> bool {
    if !focus_window(hwnd) {
        return false;
    }
    let deadline = std::time::Instant::now() + budget;
    loop {
        if foreground_window_matches(hwnd) {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[cfg(test)]
mod tests {
    use super::{TargetIntegrityCompatibility, classify_integrity_rids, compare_integrity_rids};

    #[cfg(all(windows, feature = "test-support"))]
    fn current_process_authority_for_test(
        observer: Option<std::sync::Arc<std::sync::atomic::AtomicU64>>,
    ) -> super::window_identity::WindowIdentityAuthority {
        use super::window_identity::{
            AuthorityDropCounter, WindowIdentity, WindowIdentityAuthority,
        };
        use std::os::windows::io::FromRawHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        };

        // SAFETY: the current process PID is live and requests only limited
        // identity and synchronization rights with inheritance disabled.
        let raw_handle = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                std::process::id(),
            )
        };
        assert!(
            !raw_handle.is_null(),
            "open current process identity handle"
        );
        // SAFETY: OpenProcess returned a non-null owned process handle.
        let process_handle =
            unsafe { std::os::windows::io::OwnedHandle::from_raw_handle(raw_handle) };

        WindowIdentityAuthority {
            identity: WindowIdentity {
                hwnd: 1,
                owner_pid: std::process::id(),
                title: "Sky resource lifecycle test".to_string(),
                process_start_time_filetime: 1,
                process_image_basename: "resource-lifecycle-test.exe".to_string(),
            },
            image_identity: "C:\\Sky\\resource-lifecycle-test.exe".to_string(),
            process_handle: Some(process_handle),
            #[cfg(all(test, feature = "test-support"))]
            _drop_counter: observer.map_or_else(AuthorityDropCounter::default, |counter| {
                AuthorityDropCounter::with_observer(counter)
            }),
            process_identity_test_override: None,
        }
    }

    #[test]
    fn higher_target_integrity_is_the_only_mismatch() {
        assert_eq!(
            compare_integrity_rids(0x2000, 0x1000),
            TargetIntegrityCompatibility::Compatible
        );
        assert_eq!(
            compare_integrity_rids(0x2000, 0x2000),
            TargetIntegrityCompatibility::Compatible
        );
        assert_eq!(
            compare_integrity_rids(0x2000, 0x3000),
            TargetIntegrityCompatibility::Mismatch
        );
    }

    #[test]
    fn integrity_query_failures_are_unknown_not_mismatch() {
        for (current, target) in [(None, None), (None, Some(0x2000)), (Some(0x2000), None)] {
            assert_eq!(
                classify_integrity_rids(current, target),
                TargetIntegrityCompatibility::Unknown
            );
        }
    }

    #[test]
    fn integrity_classification_has_only_the_target_higher_mismatch() {
        assert_eq!(
            classify_integrity_rids(Some(0x1000), Some(0x2000)),
            TargetIntegrityCompatibility::Mismatch
        );
        assert_eq!(
            classify_integrity_rids(Some(0x2000), Some(0x2000)),
            TargetIntegrityCompatibility::Compatible
        );
        assert_eq!(
            classify_integrity_rids(Some(0x3000), Some(0x2000)),
            TargetIntegrityCompatibility::Compatible
        );
    }

    #[cfg(all(windows, feature = "test-support"))]
    #[test]
    fn retained_owned_handle_releases_after_last_shared_owner_and_unwind() {
        use std::sync::Arc;

        let release_count = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let authority = Arc::new(current_process_authority_for_test(Some(Arc::clone(
            &release_count,
        ))));
        let last_owner = Arc::clone(&authority);

        drop(authority);
        assert_eq!(release_count.load(std::sync::atomic::Ordering::Acquire), 0);
        assert_eq!(
            last_owner.verify_final_process_identity(1, std::process::id()),
            super::WindowIdentityContinuity::Continuous
        );
        drop(last_owner);
        assert_eq!(release_count.load(std::sync::atomic::Ordering::Acquire), 1);

        let unwind_count = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe({
            let unwind_count = Arc::clone(&unwind_count);
            move || {
                let _authority = current_process_authority_for_test(Some(unwind_count));
                panic!("exercise retained process handle unwind cleanup");
            }
        }));
        assert!(result.is_err());
        assert_eq!(unwind_count.load(std::sync::atomic::Ordering::Acquire), 1);
    }

    #[cfg(all(windows, feature = "test-support"))]
    #[test]
    fn retain_window_identity_closes_process_handle_after_capture_error() {
        use std::process::Command;

        let executable = std::env::current_exe().expect("current test executable");
        let output = Command::new(executable)
            .args([
                "--exact",
                "focus::tests::retain_window_identity_capture_error_child",
                "--ignored",
                "--test-threads=1",
                "--nocapture",
            ])
            .env("SKY_TEST_WINDOW_IDENTITY_CAPTURE_ERROR_CHILD", "1")
            .output()
            .expect("run isolated process-handle-count test child");
        assert!(
            capture_error_child_completed(output.status.success(), &output.stdout),
            "isolated handle-count child did not report successful completion (status {}): stdout={} stderr={}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[cfg(all(windows, feature = "test-support"))]
    const CAPTURE_ERROR_CHILD_COMPLETION_MARKER: &str = "SKY_CAPTURE_ERROR_CHILD_COMPLETED_v1";

    #[cfg(all(windows, feature = "test-support"))]
    fn capture_error_child_completed(status_success: bool, stdout: &[u8]) -> bool {
        status_success
            && String::from_utf8_lossy(stdout)
                .lines()
                .filter(|line| *line == CAPTURE_ERROR_CHILD_COMPLETION_MARKER)
                .count()
                == 1
    }

    #[cfg(all(windows, feature = "test-support"))]
    #[test]
    fn capture_error_child_completion_rejects_successful_zero_test_output() {
        let marker = CAPTURE_ERROR_CHILD_COMPLETION_MARKER.as_bytes();
        let mut valid_output = b"running 1 test\n".to_vec();
        valid_output.extend_from_slice(marker);
        valid_output.extend_from_slice(
            b"\ntest focus::tests::retain_window_identity_capture_error_child ... ok\n",
        );

        assert!(capture_error_child_completed(true, &valid_output));
        assert!(!capture_error_child_completed(
            true,
            b"running 0 tests\ntest result: ok. 0 passed\n"
        ));
        assert!(!capture_error_child_completed(
            true,
            b"running 1 test\ntest result: ok. 1 passed\n"
        ));
        assert!(!capture_error_child_completed(false, &valid_output));

        let duplicated = format!(
            "{CAPTURE_ERROR_CHILD_COMPLETION_MARKER}\n{CAPTURE_ERROR_CHILD_COMPLETION_MARKER}\n"
        );
        assert!(!capture_error_child_completed(true, duplicated.as_bytes()));
    }

    #[cfg(all(windows, feature = "test-support"))]
    #[test]
    #[ignore = "spawned only by retain_window_identity_closes_process_handle_after_capture_error"]
    fn retain_window_identity_capture_error_child() {
        use std::ptr::{null, null_mut};
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};
        use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow};

        assert!(
            std::env::var_os("SKY_TEST_WINDOW_IDENTITY_CAPTURE_ERROR_CHILD").is_some(),
            "this test is run only in its isolated child process"
        );
        let class_name: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let empty_title = [0_u16];
        // SAFETY: STATIC is a system window class; this hidden, zero-style test
        // window has no title and is never shown or made foreground.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                empty_title.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        assert!(!hwnd.is_null(), "create hidden title-less lifecycle window");

        let mut before = 0_u32;
        assert_ne!(
            // SAFETY: GetCurrentProcess returns a borrowed pseudo-handle, not
            // an owned handle, and `before` is a writable output slot.
            unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut before) },
            0
        );
        let error = match super::retain_window_identity(hwnd as isize) {
            Err(error) => error,
            Ok(authority) => {
                drop(authority);
                // SAFETY: destroy the window created above on this test thread.
                unsafe { DestroyWindow(hwnd) };
                panic!("title-less window identity capture unexpectedly succeeded");
            }
        };
        assert_eq!(error, "window title is empty or unavailable");
        let mut after = 0_u32;
        assert_ne!(
            // SAFETY: the same borrowed pseudo-handle is valid, and `after` is
            // a writable output slot.
            unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut after) },
            0
        );
        // SAFETY: destroy the hidden window created above; it is not an HWND owner.
        assert_ne!(unsafe { DestroyWindow(hwnd) }, 0);
        assert_eq!(
            after, before,
            "failed capture must release its OpenProcess handle"
        );
        println!("\n{CAPTURE_ERROR_CHILD_COMPLETION_MARKER}");
    }

    #[test]
    fn integrity_preflight_is_absent_from_realtime_worker_hot_paths() {
        let sources = [
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../sky_player/src/engine/worker/dispatch_loop.rs"
            )),
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../sky_player/src/engine/worker/dispatch_loop_scheduler.rs"
            )),
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../sky_player/src/engine/worker/admission.rs"
            )),
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../sky_player/src/engine/worker/boot.rs"
            )),
        ];
        for source in sources {
            let source = source.replace("\r\n", "\n");
            for forbidden in [
                "target_integrity_compatibility",
                "GetTokenInformation",
                "OpenProcessToken",
                "TOKEN_QUERY",
                "PROCESS_QUERY_LIMITED_INFORMATION",
            ] {
                assert!(
                    !source.contains(forbidden),
                    "realtime worker hot path contains forbidden integrity query {forbidden}"
                );
            }
        }
    }

    #[cfg(all(windows, feature = "test-support"))]
    #[test]
    fn retained_process_object_reports_child_termination_without_pid_reopen() {
        use super::{
            WindowIdentity, WindowIdentityAuthority, WindowIdentityContinuity, filetime_ticks,
            window_identity::AuthorityDropCounter,
        };
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use std::process::{Command, Stdio};
        use std::sync::Arc;
        use std::time::Duration;
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::System::Threading::{
            GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
            QueryFullProcessImageNameW,
        };

        struct TestOwnedChild {
            process: std::process::Child,
            reaped: bool,
        }

        impl TestOwnedChild {
            fn id(&self) -> u32 {
                self.process.id()
            }

            fn terminate_and_wait(&mut self) -> std::io::Result<()> {
                self.process.kill()?;
                self.process.wait()?;
                self.reaped = true;
                Ok(())
            }
        }

        impl Drop for TestOwnedChild {
            fn drop(&mut self) {
                if !self.reaped {
                    let _ = self.process.kill();
                    let _ = self.process.wait();
                }
            }
        }

        let executable = std::env::current_exe().expect("current test executable");
        let mut child = TestOwnedChild {
            process: Command::new(executable)
                .args([
                    "--exact",
                    "focus::tests::retained_process_child_for_identity_test",
                    "--ignored",
                ])
                .env("SKY_TEST_RETAINED_IDENTITY_CHILD", "1")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("spawn isolated child test process"),
            reaped: false,
        };
        std::thread::sleep(Duration::from_millis(100));

        // SAFETY: only limited query and synchronization access is requested,
        // inheritance is disabled, and the PID belongs to the test-owned child.
        let process = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                child.id(),
            )
        };
        assert!(!process.is_null(), "open child with query-limited rights");
        // SAFETY: OpenProcess returned a non-null owned child-process handle.
        let process = unsafe { OwnedHandle::from_raw_handle(process) };
        let process_handle = process.as_raw_handle() as HANDLE;
        let mut creation = windows_sys::Win32::Foundation::FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut exit = windows_sys::Win32::Foundation::FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut kernel = windows_sys::Win32::Foundation::FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut user = windows_sys::Win32::Foundation::FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        assert_ne!(
            // SAFETY: process is the live query handle above and each FILETIME is writable.
            unsafe {
                GetProcessTimes(
                    process_handle,
                    &mut creation,
                    &mut exit,
                    &mut kernel,
                    &mut user,
                )
            },
            0
        );
        let mut image = [0u16; 4096];
        let mut image_length = image.len() as u32;
        assert_ne!(
            // SAFETY: process is still open; image_length gives the writable UTF-16 capacity.
            unsafe {
                QueryFullProcessImageNameW(process_handle, 0, image.as_mut_ptr(), &mut image_length)
            },
            0
        );
        let image_identity =
            String::from_utf16(&image[..image_length as usize]).expect("child executable path");
        let image_basename = std::path::Path::new(&image_identity)
            .file_name()
            .expect("child executable basename")
            .to_string_lossy()
            .to_ascii_lowercase();
        let release_count = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let authority = WindowIdentityAuthority {
            identity: WindowIdentity {
                hwnd: 1,
                owner_pid: child.id(),
                title: String::new(),
                process_start_time_filetime: filetime_ticks(creation),
                process_image_basename: image_basename,
            },
            image_identity,
            process_handle: Some(process),
            #[cfg(all(test, feature = "test-support"))]
            _drop_counter: AuthorityDropCounter::with_observer(Arc::clone(&release_count)),
            process_identity_test_override: None,
        };
        assert_eq!(
            authority.process_continuity(),
            WindowIdentityContinuity::Continuous
        );
        assert_eq!(
            authority.verify_final_process_identity(1, child.id()),
            WindowIdentityContinuity::Continuous,
            "zero-time wait should recognize the retained live process"
        );

        child
            .terminate_and_wait()
            .expect("terminate and wait for the test-owned child");
        assert_eq!(
            authority.process_continuity(),
            WindowIdentityContinuity::ProcessTerminated
        );
        assert_eq!(
            authority.verify_final_process_identity(1, child.id()),
            WindowIdentityContinuity::ProcessTerminated,
            "the retained process handle remains signaled after exit"
        );
        // Keep the limited-query handle alive through the post-exit check.
        drop(authority);
        assert_eq!(
            release_count.load(std::sync::atomic::Ordering::Acquire),
            1,
            "retained OwnedHandle drops before the authority lifecycle observer"
        );
    }

    #[cfg(all(windows, feature = "test-support"))]
    #[test]
    #[ignore = "spawned only by retained_process_object_reports_child_termination_without_pid_reopen"]
    fn retained_process_child_for_identity_test() {
        if std::env::var_os("SKY_TEST_RETAINED_IDENTITY_CHILD").is_some() {
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
    }
}
