use crate::NativeBoundaryError;
#[cfg(windows)]
use crate::win32;
#[cfg(not(windows))]
use std::process::Child;
#[cfg(windows)]
use std::process::{Child, Command};

#[cfg(windows)]
const STARTUP_CLEANUP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

/// Owns a Windows Job Object assigned to a spawned child. Closing the owner
/// terminates every process still in the job, including descendants.
pub struct ProcessTree {
    #[cfg(windows)]
    job: win32::JobHandle,
}

impl ProcessTree {
    /// Refuses Windows process-tree ownership outside Windows.
    #[cfg(not(windows))]
    pub fn attach(_child: &Child) -> Result<Self, NativeBoundaryError> {
        Err(NativeBoundaryError::new(
            "Windows process-tree ownership is unavailable on this platform",
        ))
    }

    /// Spawns a child with its primary thread suspended, assigns it to a
    /// kill-on-close Job Object, confirms that it is the job's only member,
    /// then resumes it. No child code can create descendants before ownership
    /// has been established.
    #[cfg(windows)]
    pub fn spawn(command: &mut Command) -> Result<(Child, Self), NativeBoundaryError> {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::CREATE_SUSPENDED;

        command.creation_flags(CREATE_SUSPENDED);
        let mut child = command.spawn().map_err(|error| {
            NativeBoundaryError::new(format!("suspended process creation failed: {error}"))
        })?;

        let job = match win32::JobHandle::for_suspended_child(&child) {
            Ok(job) => job,
            Err(error) => return Err(terminate_unowned_suspended_child(&mut child, error)),
        };
        let owner = Self { job };

        match owner.active_processes() {
            Ok(1) => {}
            Ok(active) => {
                let error = NativeBoundaryError::new(format!(
                    "new Windows process job must contain exactly its suspended root; actual={active}"
                ));
                return Err(terminate_owned_child(&mut child, &owner, error));
            }
            Err(error) => return Err(terminate_owned_child(&mut child, &owner, error)),
        }

        if let Err(error) = win32::JobHandle::resume_primary_thread(&child) {
            return Err(terminate_owned_child(&mut child, &owner, error));
        }
        Ok((child, owner))
    }

    /// Requests immediate termination for every process currently owned by
    /// the job. Drop remains a kill-on-close fallback if this call fails.
    #[cfg(windows)]
    pub fn terminate(&self) -> Result<(), NativeBoundaryError> {
        self.job.terminate()
    }

    /// Returns the number of processes that are still members of this job.
    #[cfg(windows)]
    pub fn active_processes(&self) -> Result<u32, NativeBoundaryError> {
        self.job.active_processes()
    }

    /// Keeps cross-platform callers explicit while refusing to claim that a
    /// Windows process-tree count occurred on other operating systems.
    #[cfg(not(windows))]
    pub fn active_processes(&self) -> Result<u32, NativeBoundaryError> {
        Err(NativeBoundaryError::new(
            "Windows process-tree counts are unavailable on this platform",
        ))
    }

    /// Keeps cross-platform callers explicit while refusing to claim that a
    /// Windows process-tree termination occurred on other operating systems.
    #[cfg(not(windows))]
    pub fn terminate(&self) -> Result<(), NativeBoundaryError> {
        Err(NativeBoundaryError::new(
            "Windows process-tree termination is unavailable on this platform",
        ))
    }
}

#[cfg(windows)]
fn terminate_unowned_suspended_child(
    child: &mut Child,
    cause: NativeBoundaryError,
) -> NativeBoundaryError {
    let kill_error = child.kill().err();
    let deadline = std::time::Instant::now() + STARTUP_CLEANUP_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let detail = kill_error
                    .map(|error| format!("; kill request returned: {error}"))
                    .unwrap_or_default();
                return NativeBoundaryError::new(format!(
                    "{cause}; suspended child exit confirmed{detail}"
                ));
            }
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Ok(None) => {
                return NativeBoundaryError::new(format!(
                    "{cause}; suspended child exit unconfirmed after {} ms{}",
                    STARTUP_CLEANUP_TIMEOUT.as_millis(),
                    kill_error
                        .map(|error| format!("; kill request failed: {error}"))
                        .unwrap_or_default()
                ));
            }
            Err(error) => {
                return NativeBoundaryError::new(format!(
                    "{cause}; suspended child exit status could not be confirmed: {error}{}",
                    kill_error
                        .map(|error| format!("; kill request failed: {error}"))
                        .unwrap_or_default()
                ));
            }
        }
    }
}

#[cfg(windows)]
fn terminate_owned_child(
    child: &mut Child,
    owner: &ProcessTree,
    cause: NativeBoundaryError,
) -> NativeBoundaryError {
    let terminate_error = owner.terminate().err();
    let deadline = std::time::Instant::now() + STARTUP_CLEANUP_TIMEOUT;
    let mut root_exit = None;
    let mut active = None;
    let mut wait_error = None;
    let mut query_error = None;
    loop {
        if root_exit.is_none() {
            match child.try_wait() {
                Ok(status) => root_exit = status,
                Err(error) => wait_error = Some(error.to_string()),
            }
        }
        match owner.active_processes() {
            Ok(count) => active = Some(count),
            Err(error) => query_error = Some(error.to_string()),
        }
        if root_exit.is_some() && active == Some(0) {
            return NativeBoundaryError::new(format!(
                "{cause}; startup cleanup confirmed (root exited, job empty){}",
                terminate_error
                    .map(|error| format!("; termination request returned: {error}"))
                    .unwrap_or_default()
            ));
        }
        if std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    NativeBoundaryError::new(format!(
        "{cause}; startup cleanup unconfirmed after {} ms (root_exited={}, active_job_members={}){}{}",
        STARTUP_CLEANUP_TIMEOUT.as_millis(),
        root_exit.is_some(),
        active.map_or_else(|| "unavailable".to_owned(), |count| count.to_string()),
        terminate_error
            .map(|error| format!("; termination request failed: {error}"))
            .unwrap_or_default(),
        wait_error
            .map(|error| format!("; process wait failed: {error}"))
            .or_else(|| query_error.map(|error| format!("; job query failed: {error}")))
            .unwrap_or_default()
    ))
}
