#[cfg(windows)]
mod receiver {
    use sky_dispatch_win32::event::receive_only_completion;
    use std::cell::{Cell, RefCell};
    use std::fs::{self, File, OpenOptions};
    use std::io::{self, BufWriter, Write};
    use std::os::windows::io::{AsRawHandle, OwnedHandle};
    use std::path::Path;
    use std::ptr::null_mut;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{FILETIME, HWND, WAIT_FAILED, WAIT_OBJECT_0};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Performance::{
        QueryPerformanceCounter, QueryPerformanceFrequency,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    const CAPACITY: usize = 8192;
    const LIMIT: Duration = Duration::from_secs(45);
    const SETTLE: Duration = Duration::from_millis(250);
    const TITLE: &str = "Sky Auto Player Minimal ReceiveOnly V1";

    struct Event {
        ticks: i64,
        message: u32,
        vk: usize,
        flags: u32,
    }

    impl Event {
        fn scan(&self) -> u32 {
            (self.flags >> 16) & 0xff
        }

        fn is_up(&self) -> bool {
            matches!(self.message, WM_KEYUP | WM_SYSKEYUP)
        }

        fn valid(&self) -> bool {
            self.ticks > 0
                && (1..=255).contains(&self.vk)
                && self.scan() != 0
                && self.flags & 0xffff != 0
                && (self.flags >> 31 != 0) == self.is_up()
        }
    }

    struct Capture {
        events: Vec<Event>,
        dropped: u64,
        invalid: u64,
    }

    impl Capture {
        fn record(&mut self, event: Event) {
            if !event.valid()
                || self
                    .events
                    .last()
                    .is_some_and(|last| last.ticks > event.ticks)
            {
                self.invalid = self.invalid.saturating_add(1);
            }
            if self.events.len() == CAPACITY {
                self.dropped = self.dropped.saturating_add(1);
            } else {
                self.events.push(event);
            }
        }
    }

    thread_local! {
        static CAPTURE: RefCell<Option<Capture>> = const { RefCell::new(None) };
        static CLOSED: Cell<bool> = const { Cell::new(false) };
    }

    fn qpc() -> i64 {
        let mut value = 0;
        // SAFETY: the output pointer refers to a writable i64.
        if unsafe { QueryPerformanceCounter(&mut value) } == 0 {
            return 0;
        }
        value
    }

    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        message: u32,
        vk: usize,
        data: isize,
    ) -> isize {
        match message {
            WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP | WM_IME_KEYDOWN | WM_IME_KEYUP => {
                let ticks = qpc();
                CAPTURE.with_borrow_mut(|capture| {
                    if let Some(capture) = capture {
                        capture.record(Event {
                            ticks,
                            message,
                            vk,
                            flags: data as u32,
                        });
                    }
                });
                0
            }
            WM_CLOSE => {
                CLOSED.set(true);
                0
            }
            // SAFETY: forward the original window procedure arguments unchanged.
            _ => unsafe { DefWindowProcW(hwnd, message, vk, data) },
        }
    }

    fn process_start() -> io::Result<u64> {
        let (mut start, mut exit, mut kernel, mut user) = Default::default();
        // SAFETY: this is the current process pseudo-handle and four distinct outputs.
        if unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut start,
                &mut exit,
                &mut kernel,
                &mut user,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let FILETIME {
            dwLowDateTime,
            dwHighDateTime,
        } = start;
        Ok(u64::from(dwHighDateTime) << 32 | u64::from(dwLowDateTime))
    }

    fn handshake_ticks(proof: &str, identity: &str, ready: i64, observed: i64) -> Option<i64> {
        let ticks = proof
            .strip_prefix(identity)?
            .strip_prefix('\n')?
            .strip_suffix('\n')?;
        let joined = ticks.parse::<i64>().ok()?;
        (joined >= ready && observed > 0 && joined <= observed.saturating_add(1)).then_some(joined)
    }

    fn pump(
        deadline: Instant,
        completion: &OwnedHandle,
        directory: &Path,
        identity: &str,
        ready: i64,
    ) -> io::Result<(i64, i64, &'static str)> {
        use windows_sys::Win32::System::Threading::WaitForSingleObject;
        let mut message = MSG::default();
        let mut accepted = None;
        let mut wake = WAIT_OBJECT_0 + 1;
        loop {
            let (joined, observed) =
                accepted.map_or((0, 0), |(_, joined, observed)| (joined, observed));
            if CLOSED.get() {
                return Ok((joined, observed, "window_closed"));
            }
            let signaled = if wake == WAIT_OBJECT_0 {
                wake
            } else {
                // SAFETY: the owned auto-reset event remains live throughout the loop.
                unsafe { WaitForSingleObject(completion.as_raw_handle(), 0) }
            };
            wake = WAIT_OBJECT_0 + 1;
            if signaled == WAIT_FAILED {
                return Err(io::Error::last_os_error());
            }
            if signaled == WAIT_OBJECT_0 {
                if accepted.is_some() {
                    return Ok((joined, observed, "duplicate_completion"));
                }
                let now = Instant::now();
                let ticks = qpc();
                if now + SETTLE > deadline {
                    return Ok((0, ticks, "late_completion"));
                }
                let Ok(proof) = fs::read_to_string(directory.join("joined.proof")) else {
                    return Ok((0, ticks, "missing_completion"));
                };
                let Some(joined) = handshake_ticks(&proof, identity, ready, ticks) else {
                    return Ok((0, ticks, "invalid_completion"));
                };
                accepted = Some((now + SETTLE, joined, ticks));
                continue;
            }
            let end = accepted.map_or(deadline, |(end, _, _)| end);
            if Instant::now() >= end {
                let pending_key = [(WM_KEYFIRST, WM_KEYLAST), (WM_IME_KEYDOWN, WM_IME_KEYUP)]
                    .into_iter()
                    // SAFETY: inspect only this thread's queue without removing the pending message.
                    .any(|(first, last)| unsafe {
                        PeekMessageW(&mut message, null_mut(), first, last, PM_NOREMOVE) != 0
                    });
                return Ok((
                    joined,
                    observed,
                    if accepted.is_none() {
                        "deadline"
                    } else if pending_key || CLOSED.get() {
                        "pending_messages_or_close"
                    } else {
                        "settled"
                    },
                ));
            }
            // SAFETY: message is writable and the null HWND selects this thread's queue.
            if unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                if message.message == WM_QUIT {
                    return Ok((joined, observed, "window_quit"));
                }
                // SAFETY: dispatch only a message obtained from the current thread's queue.
                unsafe { DispatchMessageW(&message) };
                continue;
            }
            let remaining = end.saturating_duration_since(Instant::now());
            let millis = remaining.as_millis() as u32 + 1;
            let handle = completion.as_raw_handle();
            // SAFETY: handle refers to the live completion event and timeout is bounded by LIMIT.
            wake = unsafe {
                MsgWaitForMultipleObjectsEx(1, &handle, millis, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
            };
            if wake == WAIT_FAILED {
                return Err(io::Error::last_os_error());
            }
        }
    }

    fn new_file(directory: &Path, name: &str) -> io::Result<BufWriter<File>> {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(directory.join(name))
            .map(BufWriter::new)
    }

    pub fn run(
        directory: &Path,
        run_id: &str,
        sender_sha: &str,
        receiver_sha: &str,
        expected_count: usize,
    ) -> io::Result<()> {
        if !matches!(expected_count, 300 | 1500 | 4500) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid capture geometry",
            ));
        }
        if !(1..=64).contains(&run_id.len())
            || !run_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid run ID",
            ));
        }
        for hash in [sender_sha, receiver_sha] {
            if hash.len() != 64
                || !hash
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "invalid artifact SHA-256",
                ));
            }
        }
        let completion = receive_only_completion::create(run_id)?;
        fs::create_dir(directory)?;
        let mut frequency = 0;
        // SAFETY: the output pointer refers to a writable i64.
        if unsafe { QueryPerformanceFrequency(&mut frequency) } == 0 || frequency <= 0 {
            return Err(io::Error::other("QPC frequency unavailable"));
        }
        let start = process_start()?;
        let pid = std::process::id();
        let name: Vec<_> = TITLE.encode_utf16().chain([0]).collect();
        // SAFETY: null requests the module handle of the current process executable.
        let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
        if instance.is_null() {
            return Err(io::Error::last_os_error());
        }
        CAPTURE.replace(Some(Capture {
            events: Vec::with_capacity(CAPACITY),
            dropped: 0,
            invalid: 0,
        }));
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: name.as_ptr(),
            ..Default::default()
        };
        // SAFETY: the class and its terminated name live through registration and creation.
        if unsafe { RegisterClassW(&class) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: create a private top-level window from the class registered on this thread.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                name.as_ptr(),
                name.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                520,
                220,
                null_mut(),
                null_mut(),
                instance,
                std::ptr::null(),
            )
        };
        if hwnd.is_null() {
            return Err(io::Error::last_os_error());
        }
        let ready_ticks = qpc();
        if ready_ticks <= 0 {
            return Err(io::Error::other("readiness QPC unavailable"));
        }
        let deadline = Instant::now() + LIMIT;
        let identity = format!(
            r#""schema":1,"kind":"lean-receive-only-v1","run_id":"{run_id}","pid":{pid},"hwnd":"{}","process_start_filetime":"{start}","qpc_frequency":"{frequency}","ready_ticks":"{ready_ticks}","sender_sha256":"{sender_sha}","receiver_sha256":"{receiver_sha}","expected_count":{expected_count}"#,
            hwnd as usize
        );
        // SAFETY: this thread owns the newly created HWND.
        unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        let mut ready = new_file(directory, "ready.tmp")?;
        writeln!(ready, "{{{identity}}}")?;
        ready.flush()?;
        drop(ready);
        fs::rename(directory.join("ready.tmp"), directory.join("ready.json"))?;

        let (joined_ticks, completion_ticks, reason) =
            pump(deadline, &completion, directory, &identity, ready_ticks)?;
        let settled = reason == "settled";
        let end_ticks = qpc();
        // SAFETY: this thread created and still owns the window.
        let destroyed = unsafe { DestroyWindow(hwnd) } != 0;
        let capture = CAPTURE
            .take()
            .expect("capture installed before window creation");
        let complete = settled
            && destroyed
            && completion_ticks >= ready_ticks
            && end_ticks
                .checked_sub(completion_ticks)
                .is_some_and(|elapsed| elapsed > (frequency - 1) / 4)
            && capture
                .events
                .last()
                .is_none_or(|event| end_ticks >= event.ticks)
            && capture.events.len() == expected_count
            && capture.dropped == 0
            && capture.invalid == 0;
        let mut output = new_file(directory, "capture.tmp")?;
        writeln!(
            output,
            r#"{{{identity},"complete":{complete},"settled":{settled},"reason":"{reason}","capacity":{CAPACITY},"count":{},"dropped":{},"invalid":{},"joined_ticks":"{joined_ticks}","completion_ticks":"{completion_ticks}","end_ticks":"{end_ticks}","events":["#,
            capture.events.len(),
            capture.dropped,
            capture.invalid
        )?;
        for (index, event) in capture.events.iter().enumerate() {
            if index != 0 {
                writeln!(output, ",")?;
            }
            write!(
                output,
                r#"{{"sequence":{index},"ticks":"{}","message":{},"vk":{},"flags":{},"scan":{},"extended":{},"up":{}}}"#,
                event.ticks,
                event.message,
                event.vk,
                event.flags,
                event.scan(),
                event.flags & (1 << 24) != 0,
                event.is_up()
            )?;
        }
        writeln!(output, "]}}")?;
        output.flush()?;
        drop(output);
        fs::rename(
            directory.join("capture.tmp"),
            directory.join("capture.json"),
        )?;
        if !complete {
            return Err(io::Error::other("incomplete ReceiveOnly capture"));
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn event(ticks: i64, message: u32, flags: u32) -> Event {
            Event {
                ticks,
                message,
                vk: 0x59,
                flags,
            }
        }

        #[test]
        fn decodes_scan_and_direction_and_rejects_invalid_samples() {
            let up = event(3, WM_KEYUP, 0xc115_0001);
            assert!(up.valid());
            assert!(up.is_up());
            assert_eq!(up.scan(), 0x15);
            assert!(!event(3, WM_KEYDOWN, up.flags).valid());
            assert!(!event(0, WM_KEYUP, up.flags).valid());
            assert!(!event(3, WM_KEYUP, up.flags & 0xff00_ffff).valid());
        }

        #[test]
        fn buffer_preserves_order_and_counts_overflow_and_regression() {
            let mut capture = Capture {
                events: Vec::with_capacity(CAPACITY),
                dropped: 0,
                invalid: 0,
            };
            let capacity = capture.events.capacity();
            for tick in 1..=CAPACITY {
                capture.record(event(tick as i64, WM_KEYDOWN, 0x0015_0001));
            }
            capture.record(event(1, WM_KEYDOWN, 0x0015_0001));
            assert_eq!(capture.events.capacity(), capacity);
            assert_eq!(capture.events.len(), CAPACITY);
            assert_eq!(capture.events[CAPACITY - 1].ticks, CAPACITY as i64);
            assert_eq!((capture.dropped, capture.invalid), (1, 1));
        }

        #[test]
        fn join_proof_rejects_wrong_header_missing_join_and_clock_reversal() {
            assert_eq!(
                handshake_ticks("header\n101\n", "header", 100, 100),
                Some(101)
            );
            for proof in [
                "other\n100\n",
                "header\n\n",
                "header\n99\n",
                "header\n102\n",
                "header\n100\n100\n",
            ] {
                assert_eq!(handshake_ticks(proof, "header", 100, 100), None);
            }
            assert_eq!(handshake_ticks("header\n100\n", "header", 100, 0), None);
        }

        #[test]
        fn close_aborts_and_unjoined_deadline_cannot_settle() {
            let nonce = format!("{:016x}{:016x}", std::process::id(), qpc());
            let event = receive_only_completion::create(&nonce).unwrap();
            CLOSED.set(true);
            let result = pump(Instant::now() + LIMIT, &event, Path::new("."), "header", 1).unwrap();
            CLOSED.set(false);
            assert_eq!(result, (0, 0, "window_closed"));
            assert_eq!(
                pump(Instant::now(), &event, Path::new("."), "header", 1).unwrap(),
                (0, 0, "deadline")
            );
            receive_only_completion::signal(&nonce).unwrap();
            assert_eq!(
                pump(Instant::now(), &event, Path::new("."), "header", 1)
                    .unwrap()
                    .2,
                "late_completion"
            );
        }

        #[test]
        fn dedicated_event_accepts_join_and_settles_without_opening_a_window() {
            let tick = qpc();
            let nonce = format!("{:016x}{tick:016x}", std::process::id());
            let event = receive_only_completion::create(&nonce).unwrap();
            assert!(receive_only_completion::create(&nonce).is_err());
            let directory = std::env::temp_dir().join(format!("lean-receiver-test-{nonce}"));
            fs::create_dir(&directory).unwrap();
            fs::write(directory.join("joined.proof"), format!("header\n{tick}\n")).unwrap();
            receive_only_completion::signal(&nonce).unwrap();
            let result = pump(Instant::now() + LIMIT, &event, &directory, "header", tick);
            fs::remove_file(directory.join("joined.proof")).unwrap();
            fs::remove_dir(directory).unwrap();
            let (joined, observed, reason) = result.unwrap();
            assert_eq!(joined, tick);
            assert!(observed >= joined);
            assert_eq!(reason, "settled");
        }
    }
}

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [directory, run_id, sender_sha, receiver_sha, expected_count] = args.as_slice() else {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "usage: lean-receive-only <new-directory> <run-id> <sender-sha256> <receiver-sha256> <expected-count>",
        ));
    };
    let run_id = run_id
        .to_str()
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "run ID must be ASCII"))?;
    receiver::run(
        std::path::Path::new(directory),
        run_id,
        sender_sha.to_str().unwrap_or_default(),
        receiver_sha.to_str().unwrap_or_default(),
        expected_count
            .to_str()
            .and_then(|value| value.parse().ok())
            .unwrap_or_default(),
    )
}

#[cfg(not(windows))]
fn main() {
    eprintln!("lean-receive-only requires Windows");
    std::process::exit(1);
}
