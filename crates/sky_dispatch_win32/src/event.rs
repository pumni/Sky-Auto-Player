//! Owned auto-reset event used to interrupt the dispatch worker.

#[cfg(test)]
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
#[cfg(not(windows))]
use std::time::Instant;

#[cfg(not(windows))]
use std::sync::atomic::AtomicBool;

pub struct OwnedEvent {
    signal_generation: AtomicU64,
    #[cfg(windows)]
    handle: std::os::windows::io::OwnedHandle,
    #[cfg(not(windows))]
    signalled: AtomicBool,
    #[cfg(test)]
    take_count: AtomicU64,
    // This field follows `handle` so its test-only drop observation runs only
    // after the owned Win32 handle has been closed by `OwnedHandle`.
    #[cfg(test)]
    close_counter: EventCloseCounter,
}

#[cfg(test)]
struct EventCloseCounter(Option<Arc<AtomicU64>>);

#[cfg(test)]
impl Drop for EventCloseCounter {
    fn drop(&mut self) {
        if let Some(counter) = self.0.as_ref() {
            counter.fetch_add(1, Ordering::AcqRel);
        }
    }
}

impl OwnedEvent {
    pub fn new_auto_reset() -> Option<Self> {
        #[cfg(windows)]
        {
            use std::os::windows::io::FromRawHandle;
            use windows_sys::Win32::System::Threading::CreateEventW;

            // SAFETY: null security attributes and name create an unnamed
            // auto-reset event whose sole owning handle is stored below.
            let handle = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
            if handle.is_null() {
                None
            } else {
                Some(Self {
                    signal_generation: AtomicU64::new(0),
                    // SAFETY: CreateEventW returned a non-null, uniquely owned
                    // handle. `OwnedEvent` stores that ownership immediately.
                    handle: unsafe { std::os::windows::io::OwnedHandle::from_raw_handle(handle) },
                    #[cfg(test)]
                    take_count: AtomicU64::new(0),
                    #[cfg(test)]
                    close_counter: EventCloseCounter(None),
                })
            }
        }
        #[cfg(not(windows))]
        {
            Some(Self {
                signal_generation: AtomicU64::new(0),
                signalled: AtomicBool::new(false),
                #[cfg(test)]
                take_count: AtomicU64::new(0),
                #[cfg(test)]
                close_counter: EventCloseCounter(None),
            })
        }
    }

    #[cfg(test)]
    fn new_auto_reset_with_close_counter(counter: Arc<AtomicU64>) -> Option<Self> {
        let mut event = Self::new_auto_reset()?;
        event.close_counter.0 = Some(counter);
        Some(event)
    }

    pub fn signal(&self) -> bool {
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Threading::SetEvent;

            // SAFETY: raw_handle reconstructs the live event handle without
            // transferring ownership. The generation is published only
            // after SetEvent succeeds, so a generation observer can never
            // outrun the event signal and miss it during the spin handoff.
            let signalled = unsafe { SetEvent(self.raw_handle()) != 0 };
            if signalled {
                self.signal_generation.fetch_add(1, Ordering::Release);
            }
            signalled
        }
        #[cfg(not(windows))]
        {
            self.signalled.store(true, Ordering::Release);
            self.signal_generation.fetch_add(1, Ordering::Release);
            true
        }
    }

    /// Monotonic hint used to observe a signal without polling the Win32
    /// event object during the final spin. The event remains the authoritative
    /// interrupt source for long waits and is still consumed by `try_take`.
    pub fn signal_generation(&self) -> u64 {
        self.signal_generation.load(Ordering::Acquire)
    }

    /// Cheap polling hint for the bounded spin phase. The final deadline
    /// admission still uses [`Self::signal_generation`] with Acquire.
    pub fn signal_generation_relaxed(&self) -> u64 {
        self.signal_generation.load(Ordering::Relaxed)
    }

    pub fn try_take(&self) -> bool {
        #[cfg(test)]
        self.take_count.fetch_add(1, Ordering::Relaxed);
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
            use windows_sys::Win32::System::Threading::WaitForSingleObject;

            // SAFETY: waiting borrows the live event handle.
            unsafe { WaitForSingleObject(self.raw_handle(), 0) == WAIT_OBJECT_0 }
        }
        #[cfg(not(windows))]
        {
            self.signalled.swap(false, Ordering::AcqRel)
        }
    }

    /// Wait for the auto-reset event with a finite ceiling. Event-driven
    /// supervisors use this to combine prompt notifications with independent
    /// maintenance deadlines.
    pub fn wait_timeout(&self, timeout: Duration) -> Result<bool, u32> {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::{GetLastError, WAIT_OBJECT_0, WAIT_TIMEOUT};
            use windows_sys::Win32::System::Threading::WaitForSingleObject;

            let millis = timeout
                .as_millis()
                .saturating_add(u128::from(
                    !timeout.subsec_nanos().is_multiple_of(1_000_000),
                ))
                .min(u128::from(u32::MAX)) as u32;
            // SAFETY: the live auto-reset handle remains owned by self for the
            // duration of this bounded wait.
            match unsafe { WaitForSingleObject(self.raw_handle(), millis) } {
                WAIT_OBJECT_0 => Ok(true),
                WAIT_TIMEOUT => Ok(false),
                _ => {
                    // SAFETY: reads the calling thread's last error without pointer arguments.
                    Err(unsafe { GetLastError() })
                }
            }
        }
        #[cfg(not(windows))]
        {
            let started = Instant::now();
            loop {
                if self.try_take() {
                    return Ok(true);
                }
                let remaining = timeout.saturating_sub(started.elapsed());
                if remaining.is_zero() {
                    return Ok(false);
                }
                std::thread::sleep(remaining.min(Duration::from_millis(1)));
            }
        }
    }

    /// Block until this auto-reset event is signalled. Native playback uses
    /// this only while paused with no active deadline; all state publishers
    /// pair a state update with this event.
    pub fn wait_indefinitely(&self) -> Result<(), u32> {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::{GetLastError, WAIT_OBJECT_0};
            use windows_sys::Win32::System::Threading::WaitForSingleObject;

            // SAFETY: the event handle remains owned by self for the duration
            // of the blocking wait and auto-reset consumes the delivered wake.
            let result = unsafe { WaitForSingleObject(self.raw_handle(), u32::MAX) };
            if result == WAIT_OBJECT_0 {
                Ok(())
            } else {
                // SAFETY: reads the calling thread's last error without pointer arguments.
                Err(unsafe { GetLastError() })
            }
        }
        #[cfg(not(windows))]
        {
            // The desktop worker is Windows-only. Keep portable unit tests
            // functional with a bounded fallback where no native event wait
            // primitive is available.
            while !self.try_take() {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            Ok(())
        }
    }

    #[cfg(test)]
    pub(crate) fn take_count(&self) -> u64 {
        self.take_count.load(Ordering::Relaxed)
    }

    #[cfg(windows)]
    pub(crate) fn raw_handle(&self) -> windows_sys::Win32::Foundation::HANDLE {
        use std::os::windows::io::AsRawHandle;

        self.handle.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE
    }
}

/// Separate rendezvous for the test-only minimal receiver and acceptance harness.
#[cfg(all(feature = "test-support", windows))]
pub mod receive_only_completion {
    use std::io;
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use std::ptr::null;
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::{
        CreateEventW, EVENT_MODIFY_STATE, OpenEventW, SetEvent,
    };

    fn name(run_id: &str) -> io::Result<Vec<u16>> {
        if run_id.len() != 32 || !run_id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid receiver run nonce",
            ));
        }
        Ok(format!("Local\\SkyAutoPlayer.LeanReceiveOnlyV1.{run_id}")
            .encode_utf16()
            .chain([0])
            .collect())
    }

    pub fn create(run_id: &str) -> io::Result<OwnedHandle> {
        let name = name(run_id)?;
        // SAFETY: the name is terminated, and null selects the process default security descriptor.
        let handle = unsafe { CreateEventW(null(), 0, 0, name.as_ptr()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the preceding API reports name collisions via this thread's last error.
        let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        // SAFETY: CreateEventW transferred ownership of a non-null handle.
        let owned = unsafe { OwnedHandle::from_raw_handle(handle) };
        if exists {
            return Err(io::Error::from_raw_os_error(ERROR_ALREADY_EXISTS as i32));
        }
        Ok(owned)
    }

    pub fn signal(run_id: &str) -> io::Result<()> {
        use std::os::windows::io::AsRawHandle;
        let name = name(run_id)?;
        // SAFETY: the name is terminated, and the handle requests only signal access.
        let handle = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: OpenEventW transferred ownership of a non-null handle.
        let owned = unsafe { OwnedHandle::from_raw_handle(handle) };
        // SAFETY: owned retains a live signal-capable handle until this call returns.
        if unsafe { SetEvent(owned.as_raw_handle()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn has_minimal_window_class(hwnd: isize) -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW;
        let mut buffer = [0; 128];
        // SAFETY: GetClassNameW only reads the borrowed HWND and writes into buffer.
        let count = unsafe { GetClassNameW(hwnd as _, buffer.as_mut_ptr(), buffer.len() as i32) };
        count > 0
            && buffer[..count as usize]
                .iter()
                .copied()
                .eq("Sky Auto Player Minimal ReceiveOnly V1".encode_utf16())
    }
}

#[cfg(test)]
mod tests {
    use super::OwnedEvent;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, Instant};

    #[test]
    fn auto_reset_event_consumes_one_signal() {
        let event = OwnedEvent::new_auto_reset().expect("event");
        assert_eq!(event.signal_generation(), 0);
        assert!(!event.try_take());
        assert!(event.signal());
        assert_eq!(event.signal_generation(), 1);
        assert!(event.try_take());
        assert!(!event.try_take());
    }

    #[test]
    fn repeated_signals_advance_generation_even_when_event_is_auto_reset() {
        let event = OwnedEvent::new_auto_reset().expect("event");
        assert!(event.signal());
        assert!(event.signal());
        assert_eq!(event.signal_generation(), 2);
        assert!(event.try_take());
        assert!(!event.try_take());
    }

    #[test]
    fn indefinite_wait_observes_signal_before_and_during_block() {
        let event = Arc::new(OwnedEvent::new_auto_reset().expect("event"));
        assert!(event.signal());
        event
            .wait_indefinitely()
            .expect("signal before wait is retained");
        assert!(!event.try_take());

        let signaler_event = Arc::clone(&event);
        let signaler = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(10));
            assert!(signaler_event.signal());
        });
        let started = Instant::now();
        event
            .wait_indefinitely()
            .expect("signal during wait interrupts the block");
        assert!(started.elapsed() < Duration::from_secs(1));
        signaler.join().expect("signaler thread");
        assert!(!event.try_take());
    }

    #[test]
    fn bounded_wait_observes_presignals_during_wait_and_timeout() {
        let before = OwnedEvent::new_auto_reset().expect("event");
        assert!(before.signal());
        assert_eq!(before.wait_timeout(Duration::ZERO), Ok(true));
        assert_eq!(before.wait_timeout(Duration::from_millis(1)), Ok(false));

        let during = std::sync::Arc::new(OwnedEvent::new_auto_reset().expect("event"));
        let signaler = std::sync::Arc::clone(&during);
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(10));
            assert!(signaler.signal());
        });
        assert_eq!(during.wait_timeout(Duration::from_secs(1)), Ok(true));
        thread.join().expect("event signaler");
    }

    #[test]
    fn owned_handle_lives_through_shared_release_and_closes_once() {
        let close_count = Arc::new(AtomicU64::new(0));
        let event = Arc::new(
            OwnedEvent::new_auto_reset_with_close_counter(Arc::clone(&close_count))
                .expect("owned event"),
        );
        let last_owner = Arc::clone(&event);

        drop(event);
        assert_eq!(close_count.load(Ordering::Acquire), 0);
        assert!(last_owner.signal());
        assert!(last_owner.try_take());

        drop(last_owner);
        assert_eq!(close_count.load(Ordering::Acquire), 1);
    }

    #[test]
    fn owned_handle_closes_once_during_unwind() {
        let close_count = Arc::new(AtomicU64::new(0));
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe({
            let close_count = Arc::clone(&close_count);
            move || {
                let _event = OwnedEvent::new_auto_reset_with_close_counter(close_count)
                    .expect("owned event");
                panic!("exercise owned event unwind cleanup");
            }
        }));

        assert!(result.is_err());
        assert_eq!(close_count.load(Ordering::Acquire), 1);
    }
}
