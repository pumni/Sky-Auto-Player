#[cfg(windows)]
mod receiver {
    use std::cell::{Cell, RefCell};
    use std::fs::{self, File, OpenOptions};
    use std::io::{self, BufWriter, Write};
    use std::path::Path;
    use std::ptr::null_mut;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{FILETIME, HWND, WAIT_FAILED};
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
        static CLOSE: Cell<Option<(Instant, i64)>> = const { Cell::new(None) };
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
                if CLOSE.get().is_none() {
                    CLOSE.set(Some((Instant::now(), qpc())));
                }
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

    fn pump(deadline: Instant) -> io::Result<bool> {
        let mut message = MSG::default();
        loop {
            let close = CLOSE.get();
            let end = close.map_or(deadline, |(at, _)| deadline.min(at + SETTLE));
            if Instant::now() >= end {
                // SAFETY: inspect only this thread's queue and leave any late keyboard message queued.
                let pending_key = unsafe {
                    PeekMessageW(
                        &mut message,
                        null_mut(),
                        WM_KEYFIRST,
                        WM_KEYLAST,
                        PM_NOREMOVE,
                    )
                } != 0;
                return Ok(!pending_key && close.is_some_and(|(at, _)| at + SETTLE <= deadline));
            }
            // SAFETY: message is writable and the null HWND selects this thread's queue.
            if unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                if message.message == WM_QUIT {
                    return Ok(false);
                }
                // SAFETY: dispatch only a message obtained from the current thread's queue.
                unsafe { DispatchMessageW(&message) };
                continue;
            }
            let remaining = end.saturating_duration_since(Instant::now());
            let millis = remaining.as_millis() as u32 + 1;
            // SAFETY: there are zero handles, and the timeout is bounded by LIMIT.
            if unsafe {
                MsgWaitForMultipleObjectsEx(
                    0,
                    std::ptr::null(),
                    millis,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                )
            } == WAIT_FAILED
            {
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

    pub fn run(directory: &Path, run_id: &str) -> io::Result<()> {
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
            r#""schema":1,"kind":"lean-receive-only-v1","run_id":"{run_id}","pid":{pid},"hwnd":"{}","process_start_filetime":"{start}","qpc_frequency":"{frequency}","ready_ticks":"{ready_ticks}""#,
            hwnd as usize
        );
        // SAFETY: this thread owns the newly created HWND.
        unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        let mut ready = new_file(directory, "ready.tmp")?;
        writeln!(ready, "{{{identity}}}")?;
        ready.flush()?;
        drop(ready);
        fs::rename(directory.join("ready.tmp"), directory.join("ready.json"))?;

        let settled = pump(deadline)?;
        let end_ticks = qpc();
        let close_ticks = CLOSE.get().map_or(0, |(_, ticks)| ticks);
        // SAFETY: this thread created and still owns the window.
        let destroyed = unsafe { DestroyWindow(hwnd) } != 0;
        let capture = CAPTURE
            .take()
            .expect("capture installed before window creation");
        let complete = settled
            && destroyed
            && close_ticks >= ready_ticks
            && end_ticks
                .checked_sub(close_ticks)
                .is_some_and(|elapsed| elapsed > (frequency - 1) / 4)
            && capture
                .events
                .last()
                .is_none_or(|event| end_ticks >= event.ticks)
            && capture.dropped == 0
            && capture.invalid == 0;
        let mut output = new_file(directory, "capture.tmp")?;
        writeln!(
            output,
            r#"{{{identity},"complete":{complete},"settled":{settled},"capacity":{CAPACITY},"count":{},"dropped":{},"invalid":{},"close_ticks":"{close_ticks}","end_ticks":"{end_ticks}","events":["#,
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
    }
}

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [directory, run_id] = args.as_slice() else {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "usage: lean-receive-only <new-directory> <run-id>",
        ));
    };
    let run_id = run_id
        .to_str()
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "run ID must be ASCII"))?;
    receiver::run(std::path::Path::new(directory), run_id)
}

#[cfg(not(windows))]
fn main() {
    eprintln!("lean-receive-only requires Windows");
    std::process::exit(1);
}
