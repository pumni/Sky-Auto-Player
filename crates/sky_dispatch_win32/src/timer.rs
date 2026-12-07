//! High-resolution Waitable Timer wrapper for microsecond-accurate kernel sleeps.

use std::num::NonZeroU64;

#[cfg(all(feature = "test-support", windows))]
pub mod test_support {
    use std::cell::RefCell;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    thread_local! {
        static ACTIVE_COUNTERS: RefCell<Option<Arc<TimerLifecycleCounters>>> =
            const { RefCell::new(None) };
    }

    pub struct TimerLifecycleCounters {
        created: AtomicUsize,
        dropped: AtomicUsize,
        live: AtomicUsize,
        fail_next_creation: AtomicBool,
        fail_next_arm: AtomicBool,
        fail_next_wait: AtomicBool,
    }

    pub type TimerLifecycleContext = Arc<TimerLifecycleCounters>;

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub struct TimerLifecycleCounts {
        pub created: usize,
        pub dropped: usize,
        pub live: usize,
    }

    pub fn new_counters() -> TimerLifecycleContext {
        Arc::new(TimerLifecycleCounters {
            created: AtomicUsize::new(0),
            dropped: AtomicUsize::new(0),
            live: AtomicUsize::new(0),
            fail_next_creation: AtomicBool::new(false),
            fail_next_arm: AtomicBool::new(false),
            fail_next_wait: AtomicBool::new(false),
        })
    }

    pub fn fail_next_creation(counters: &TimerLifecycleContext) {
        counters.fail_next_creation.store(true, Ordering::Release);
    }

    pub fn fail_next_arm(counters: &TimerLifecycleContext) {
        counters.fail_next_arm.store(true, Ordering::Release);
    }

    pub fn fail_next_wait(counters: &TimerLifecycleContext) {
        counters.fail_next_wait.store(true, Ordering::Release);
    }

    pub fn with_context<R>(counters: &TimerLifecycleContext, f: impl FnOnce() -> R) -> R {
        struct RestoreActiveCounters(Option<Arc<TimerLifecycleCounters>>);

        impl Drop for RestoreActiveCounters {
            fn drop(&mut self) {
                ACTIVE_COUNTERS.with(|active| {
                    active.replace(self.0.take());
                });
            }
        }

        let previous = ACTIVE_COUNTERS.with(|active| active.replace(Some(Arc::clone(counters))));
        let _restore = RestoreActiveCounters(previous);
        f()
    }

    pub fn snapshot(counters: &TimerLifecycleContext) -> TimerLifecycleCounts {
        TimerLifecycleCounts {
            created: counters.created.load(Ordering::SeqCst),
            dropped: counters.dropped.load(Ordering::SeqCst),
            live: counters.live.load(Ordering::SeqCst),
        }
    }

    pub(super) fn record_created() -> Option<TimerLifecycleContext> {
        let counters = ACTIVE_COUNTERS.with(|active| active.borrow().clone());
        if let Some(counters) = counters.as_ref() {
            counters.created.fetch_add(1, Ordering::SeqCst);
            counters.live.fetch_add(1, Ordering::SeqCst);
        }
        counters
    }

    pub(super) fn take_creation_failure() -> bool {
        ACTIVE_COUNTERS
            .with(|active| active.borrow().as_ref().cloned())
            .is_some_and(|counters| counters.fail_next_creation.swap(false, Ordering::AcqRel))
    }

    pub(super) fn take_arm_failure() -> bool {
        ACTIVE_COUNTERS
            .with(|active| active.borrow().as_ref().cloned())
            .is_some_and(|counters| counters.fail_next_arm.swap(false, Ordering::AcqRel))
    }

    pub(super) fn take_wait_failure() -> bool {
        ACTIVE_COUNTERS
            .with(|active| active.borrow().as_ref().cloned())
            .is_some_and(|counters| counters.fail_next_wait.swap(false, Ordering::AcqRel))
    }

    pub(super) fn record_dropped(counters: &TimerLifecycleContext) {
        counters.dropped.fetch_add(1, Ordering::SeqCst);
        counters.live.fetch_sub(1, Ordering::SeqCst);
    }

    /// Counts resource release after the `OwnedHandle` field has closed.
    pub(super) struct TimerHandleDropCounter(Option<TimerLifecycleContext>);

    impl TimerHandleDropCounter {
        pub(super) fn new(counters: Option<TimerLifecycleContext>) -> Self {
            Self(counters)
        }
    }

    impl Drop for TimerHandleDropCounter {
        fn drop(&mut self) {
            if let Some(counters) = self.0.as_ref() {
                record_dropped(counters);
            }
        }
    }
}

pub struct WaitableTimer {
    #[cfg(windows)]
    handle: std::os::windows::io::OwnedHandle,
    // Preserve the previous raw HANDLE's thread confinement after migrating
    // to `OwnedHandle`, which is otherwise Send + Sync on Windows.
    #[cfg(windows)]
    _thread_affinity: std::marker::PhantomData<std::rc::Rc<()>>,
    #[cfg(all(feature = "test-support", windows))]
    // Declared after `handle` so this lifecycle observation runs after close.
    _handle_drop_counter: test_support::TimerHandleDropCounter,
}

pub struct TimerResolutionGuard {
    active: bool,
}

impl TimerResolutionGuard {
    pub fn acquire_1ms() -> Option<Self> {
        #[cfg(windows)]
        {
            // SAFETY: timeBeginPeriod has no pointer parameters; a successful
            // request is paired exactly once with timeEndPeriod in Drop.
            let active = unsafe { windows_sys::Win32::Media::timeBeginPeriod(1) }
                == windows_sys::Win32::Media::TIMERR_NOERROR;
            active.then_some(Self { active })
        }
        #[cfg(not(windows))]
        {
            None
        }
    }
}

impl Drop for TimerResolutionGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.active {
            // SAFETY: this exactly balances this guard's successful 1 ms
            // timeBeginPeriod request.
            unsafe {
                windows_sys::Win32::Media::timeEndPeriod(1);
            }
        }
    }
}

impl WaitableTimer {
    pub fn new() -> Option<Self> {
        Self::new_with_error().ok()
    }

    pub fn new_with_error() -> Result<Self, u32> {
        #[cfg(windows)]
        {
            #[cfg(feature = "test-support")]
            if test_support::take_creation_failure() {
                return Err(5);
            }
            use std::os::windows::io::FromRawHandle;
            use windows_sys::Win32::System::Threading::{
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, TIMER_MODIFY_STATE,
            };
            // Win32 SYNCHRONIZE (0x0010_0000) is not exported by this
            // windows-sys version; it is the minimum right required to wait.
            const TIMER_WAIT_ACCESS: u32 = TIMER_MODIFY_STATE | 0x0010_0000;

            // SAFETY: null security attributes and name request an unnamed timer
            // owned solely by this wrapper. Drop closes the returned handle once.
            let handle = unsafe {
                CreateWaitableTimerExW(
                    std::ptr::null(),
                    std::ptr::null(),
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    TIMER_WAIT_ACCESS,
                )
            };
            if !handle.is_null() {
                // SAFETY: CreateWaitableTimerExW returned a non-null,
                // uniquely owned handle. Take ownership before recording any
                // test-only lifecycle state that could unwind.
                let handle = unsafe { std::os::windows::io::OwnedHandle::from_raw_handle(handle) };
                #[cfg(all(feature = "test-support", windows))]
                let drop_counter = {
                    let counters = test_support::record_created();
                    test_support::TimerHandleDropCounter::new(counters)
                };
                return Ok(WaitableTimer {
                    handle,
                    _thread_affinity: std::marker::PhantomData,
                    #[cfg(all(feature = "test-support", windows))]
                    _handle_drop_counter: drop_counter,
                });
            }
            // SAFETY: GetLastError reads the calling thread's error after creation failed.
            Err(unsafe { windows_sys::Win32::Foundation::GetLastError() })
        }
        #[cfg(not(windows))]
        {
            Err(120)
        }
    }

    pub fn sleep_100ns(&self, intervals_100ns: u64) -> Result<(), u32> {
        let Some(intervals) = NonZeroU64::new(intervals_100ns) else {
            return Ok(());
        };
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Threading::{INFINITE, WaitForSingleObject};

            self.arm_relative_100ns(intervals)?;
            #[cfg(feature = "test-support")]
            if test_support::take_wait_failure() {
                return Err(87);
            }
            // SAFETY: waiting borrows the live handle without transferring it.
            let wait_result = unsafe { WaitForSingleObject(self.raw_handle(), INFINITE) };
            if wait_result == windows_sys::Win32::Foundation::WAIT_OBJECT_0 {
                Ok(())
            } else {
                // SAFETY: GetLastError reads the calling thread's error after the wait.
                Err(unsafe { windows_sys::Win32::Foundation::GetLastError() })
            }
        }
        #[cfg(not(windows))]
        {
            let nanos = intervals.get().saturating_mul(100);
            std::thread::sleep(std::time::Duration::from_nanos(nanos));
            Ok(())
        }
    }

    pub fn sleep_us(&self, us: u64) -> Result<(), u32> {
        self.sleep_100ns(us.saturating_mul(10))
    }

    #[cfg(windows)]
    pub(crate) fn arm_relative_100ns(&self, intervals_100ns: NonZeroU64) -> Result<(), u32> {
        use windows_sys::Win32::System::Threading::SetWaitableTimer;

        #[cfg(feature = "test-support")]
        if test_support::take_arm_failure() {
            return Err(87);
        }

        let Ok(ticks_100ns) = i64::try_from(intervals_100ns.get()) else {
            return Err(87);
        };
        let due_time_100ns = -ticks_100ns;
        // SAFETY: the handle is a live waitable timer and the due-time
        // pointer remains valid for the duration of this call.
        if unsafe {
            SetWaitableTimer(
                self.raw_handle(),
                &due_time_100ns,
                0,
                None,
                std::ptr::null(),
                0,
            )
        } != 0
        {
            Ok(())
        } else {
            // SAFETY: GetLastError reads the calling thread's error after the failed arm.
            Err(unsafe { windows_sys::Win32::Foundation::GetLastError() })
        }
    }

    #[cfg(windows)]
    pub(crate) fn raw_handle(&self) -> windows_sys::Win32::Foundation::HANDLE {
        use std::os::windows::io::AsRawHandle;

        self.handle.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE
    }
}

#[cfg(all(test, feature = "test-support", windows))]
mod tests {
    use super::{WaitableTimer, test_support};
    use crate::clock::QpcClock;
    use crate::event::OwnedEvent;
    use crate::wait::{HybridWaiter, WaitFailure, WaitOutcome};
    use std::panic::AssertUnwindSafe;

    fn future_target(clock: QpcClock) -> crate::clock::QpcTicks {
        clock
            .now()
            .expect("QPC now")
            .checked_add_duration(clock.duration_from_us(100_000).expect("100 ms ticks"))
            .expect("future QPC target")
    }

    #[test]
    fn lifecycle_counts_follow_owned_handle_close_on_unwind_and_wait_failures() {
        let unwind_counters = test_support::new_counters();
        let unwind_result = std::panic::catch_unwind(AssertUnwindSafe({
            let counters = std::sync::Arc::clone(&unwind_counters);
            move || {
                test_support::with_context(&counters, || {
                    let _timer = WaitableTimer::new_with_error().expect("timer creation");
                    panic!("exercise timer unwind cleanup");
                });
            }
        }));
        assert!(unwind_result.is_err());
        let unwind_counts = test_support::snapshot(&unwind_counters);
        assert_eq!(unwind_counts.created, 1);
        assert_eq!(unwind_counts.dropped, 1);
        assert_eq!(unwind_counts.live, 0);

        let arm_counters = test_support::new_counters();
        let arm_result = test_support::with_context(&arm_counters, || {
            test_support::fail_next_arm(&arm_counters);
            let waiter = HybridWaiter::with_options(true, true);
            let clock = QpcClock::initialize().expect("QPC clock");
            let event = OwnedEvent::new_auto_reset().expect("interrupt event");
            let result = waiter.wait_until_ticks_with_metrics(future_target(clock), 0, &event);
            drop(waiter);
            result.outcome
        });
        assert_eq!(
            arm_result,
            WaitOutcome::Failed(WaitFailure::TimerArm { win32_error: 87 })
        );
        let arm_counts = test_support::snapshot(&arm_counters);
        assert_eq!(arm_counts.created, 1);
        assert_eq!(arm_counts.dropped, 1);
        assert_eq!(arm_counts.live, 0);

        let wait_counters = test_support::new_counters();
        let wait_result = test_support::with_context(&wait_counters, || {
            test_support::fail_next_wait(&wait_counters);
            let waiter = HybridWaiter::with_options(true, false);
            let clock = QpcClock::initialize().expect("QPC clock");
            let event = OwnedEvent::new_auto_reset().expect("interrupt event");
            let result = waiter.wait_until_ticks_with_metrics(future_target(clock), 0, &event);
            drop(waiter);
            result.outcome
        });
        assert_eq!(
            wait_result,
            WaitOutcome::Failed(WaitFailure::TimerWait { win32_error: 87 })
        );
        let wait_counts = test_support::snapshot(&wait_counters);
        assert_eq!(wait_counts.created, 1);
        assert_eq!(wait_counts.dropped, 1);
        assert_eq!(wait_counts.live, 0);

        let creation_counters = test_support::new_counters();
        test_support::fail_next_creation(&creation_counters);
        let creation_result = test_support::with_context(&creation_counters, || {
            WaitableTimer::new_with_error().err()
        });
        assert_eq!(creation_result, Some(5));
        let creation_counts = test_support::snapshot(&creation_counters);
        assert_eq!(creation_counts.created, 0);
        assert_eq!(creation_counts.dropped, 0);
        assert_eq!(creation_counts.live, 0);
    }
}
