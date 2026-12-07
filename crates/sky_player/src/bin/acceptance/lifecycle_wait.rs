use sky_player::engine::NativeDispatchSession;
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OperatorForegroundResult {
    TargetObserved { hwnd: isize },
    UnexpectedForeground { hwnd: isize },
    TimedOut { last_hwnd: isize },
}

fn classify_operator_foreground(
    observed_hwnd: isize,
    target_hwnd: isize,
    allowed_hwnds: &[isize],
) -> OperatorForegroundResult {
    if observed_hwnd == target_hwnd {
        OperatorForegroundResult::TargetObserved { hwnd: observed_hwnd }
    } else if !allowed_hwnds.contains(&observed_hwnd) {
        OperatorForegroundResult::UnexpectedForeground { hwnd: observed_hwnd }
    } else {
        OperatorForegroundResult::TimedOut { last_hwnd: observed_hwnd }
    }
}

pub(super) fn current_foreground_hwnd() -> isize {
    sky_dispatch_win32::focus::current_foreground_window_for_qualification().unwrap_or_default()
}

pub(super) fn background_resume_call_evidence_is_ordered(
    request_qpc: Option<u64>,
    call_completed_qpc: Option<u64>,
) -> bool {
    matches!(
        (request_qpc, call_completed_qpc),
        (Some(request), Some(completed)) if request > 0 && request <= completed
    )
}

pub(super) fn background_resume_evidence_is_ordered(
    request_qpc: Option<u64>,
    call_completed_qpc: Option<u64>,
    worker_commit_qpc: Option<u64>,
) -> bool {
    matches!(worker_commit_qpc, Some(committed) if background_resume_call_evidence_is_ordered(request_qpc, call_completed_qpc) && call_completed_qpc.is_some_and(|completed| completed <= committed))
}

pub(super) fn publish_foreground_focus_hint(
    session: &NativeDispatchSession,
    target_hwnd: isize,
) -> bool {
    let focused = super::foreground_window_matches(target_hwnd);
    session.set_focus_hint(focused);
    focused
}

pub(super) fn wait_for_operator_foreground(
    target_hwnd: isize,
    allowed_hwnds: &[isize],
    label: &str,
    timeout: Duration,
) -> OperatorForegroundResult {
    println!(
        "WP4 operator action: focus only this run's project-owned {label} window (HWND 0x{:X}). Do not switch to another application.",
        target_hwnd
    );
    let deadline = Instant::now() + timeout;
    loop {
        let last_hwnd = current_foreground_hwnd();
        match classify_operator_foreground(last_hwnd, target_hwnd, allowed_hwnds) {
            result @ OperatorForegroundResult::TargetObserved { .. } => return result,
            result @ OperatorForegroundResult::UnexpectedForeground { .. } => return result,
            OperatorForegroundResult::TimedOut { .. } => {}
        }
        if Instant::now() >= deadline {
            return OperatorForegroundResult::TimedOut { last_hwnd };
        }
        thread::sleep(Duration::from_millis(20));
    }
}

pub(super) fn wait_for_startup_armed(session: &NativeDispatchSession) -> bool {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let snapshot = session.snapshot();
        if snapshot.startup_armed {
            return true;
        }
        if snapshot.is_finished || Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

pub(super) fn wait_for_focus_pause(session: &NativeDispatchSession) -> bool {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let state = session.poll_state();
        if state.is_paused {
            return true;
        }
        if state.is_finished || Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

pub(super) fn wait_for_resume(session: &NativeDispatchSession) -> bool {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let state = session.poll_state();
        if !state.is_paused {
            return true;
        }
        if state.is_finished || Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

pub(super) fn wait_for_terminal_outcome(
    session: &NativeDispatchSession,
    expected: &'static str,
    timeout: Duration,
) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        match session.terminal_outcome() {
            Some(outcome) => return outcome == expected,
            None if Instant::now() < deadline => thread::sleep(Duration::from_millis(1)),
            None => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        OperatorForegroundResult, background_resume_call_evidence_is_ordered,
        background_resume_evidence_is_ordered,
        classify_operator_foreground,
    };

    #[test]
    fn operator_focus_transition_accepts_only_the_exact_sink_and_probe() {
        assert_eq!(
            classify_operator_foreground(22, 22, &[11, 22]),
            OperatorForegroundResult::TargetObserved { hwnd: 22 }
        );
        assert_eq!(
            classify_operator_foreground(11, 22, &[11, 22]),
            OperatorForegroundResult::TimedOut { last_hwnd: 11 }
        );
        assert_eq!(
            classify_operator_foreground(33, 22, &[11, 22]),
            OperatorForegroundResult::UnexpectedForeground { hwnd: 33 }
        );
    }

    #[test]
    fn explicit_background_resume_evidence_requires_ordered_qpc_samples() {
        assert!(background_resume_evidence_is_ordered(Some(10), Some(12), Some(15)));
        assert!(background_resume_call_evidence_is_ordered(Some(10), Some(12)));
        assert!(!background_resume_call_evidence_is_ordered(Some(10), None));
        assert!(!background_resume_evidence_is_ordered(None, Some(12), Some(15)));
        assert!(!background_resume_evidence_is_ordered(Some(10), Some(9), Some(15)));
        assert!(!background_resume_evidence_is_ordered(Some(10), Some(12), Some(11)));
    }
}
