use super::*;

use super::physical::{
    InstrumentPhysicalState, ReconciledRelease, classify_async_key_states,
    instrument_physical_state_for_mask, keyboard_context_for_target, map_instrument_virtual_keys,
    mask_for_scan_codes, reconcile_release_observation,
};
use super::scan_code::{
    FULL_INSTRUMENT_MASK, PHYSICAL_INSTRUMENT_SCAN_CODES, key_mask, scan_codes_from_mask,
    valid_instrument_scan_code,
};
use crate::clock::{QpcError, QpcTicks};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

mod cleanup;
mod cleanup_backoff;
mod cleanup_reconciliation;
mod recovery;
mod tracked;

fn scripted_result(requested: usize, inserted: u8, _completed_us: u64) -> PlatformSendResult {
    PlatformSendResult {
        requested: requested as u8,
        inserted,
        started_ticks: QpcTicks::ZERO,
        completed_ticks: Some(QpcTicks::ZERO),
        win32_error: 0,
        timing_error: None,
    }
}

#[test]
fn zero_progress_note_on_keeps_release_obligation_without_counting_a_split() {
    let mut state = TrackedKeyState::with_packet_emitter(|packet| SendTransactionOutcome {
        status: SendTransactionStatus::ZeroProgress,
        evidence: SendEvidence {
            requested_mask: packet.up_mask | packet.down_mask,
            confirmed_mask: 0,
            skipped_mask: 0,
            first_inserted: 0,
            attempts: 1,
            zero_progress_retries: 0,
            retry_reason: PacketRetryReason::ZeroProgress,
            first_win32_error: Some(5),
            last_win32_error: Some(5),
            started_ticks: Some(QpcTicks::ZERO),
            completed_ticks: Some(QpcTicks::from_raw(1)),
            timing_error: None,
        },
    });

    let result = state.send_physical_packet(PhysicalPacket::new(0, 0b11));
    assert_eq!(result.status, SendTransactionStatus::ZeroProgress);
    assert_eq!(state.chords_rejected, 1);
    assert_eq!(state.authored_keys_rejected, 2);
    assert_eq!(state.sendinput_partial_events, 0);
    assert_eq!(state.sendinput_zero_progress_failures, 1);
    assert_eq!(state.chord_split_events, 0);
    assert_eq!(state.active_mask, 0);
    // The low-level test facade does not consume the scheduler's authored
    // Down identity, so it cannot prove this is the newly created obligation
    // eligible for the dispatcher's raw-zero exception. Keep it journaled.
    assert_eq!(state.release_obligation_mask(), 0b11);
}

#[test]
fn post_send_clock_failure_keeps_down_keys_uncertain_for_cleanup() {
    let mut state = TrackedKeyState::with_packet_emitter(|packet| SendTransactionOutcome {
        status: SendTransactionStatus::ClockFailureAfterSend,
        evidence: SendEvidence {
            requested_mask: packet.up_mask | packet.down_mask,
            confirmed_mask: 0,
            skipped_mask: 0,
            first_inserted: packet.event_count(),
            attempts: 1,
            zero_progress_retries: 0,
            retry_reason: PacketRetryReason::None,
            first_win32_error: None,
            last_win32_error: None,
            started_ticks: Some(QpcTicks::ZERO),
            completed_ticks: None,
            timing_error: Some(QpcError::CounterUnavailable),
        },
    });

    let outcome = state.send_physical_packet(PhysicalPacket::new(0, 0b11));

    assert_eq!(outcome.status, SendTransactionStatus::ClockFailureAfterSend);
    assert_eq!(state.active_mask & 0b11, 0);
    assert_eq!(state.possibly_active_mask & 0b11, 0b11);
    let obligation = state.release_obligation_mask();
    assert_eq!(obligation, 0b11);
    state.set_emitter(|codes, key_up| {
        assert!(key_up);
        test_send_result(codes.len() as u8, codes.len() as u8, 0)
    });
    state.set_probe(|_, _| InstrumentPhysicalState::AllUp);

    let cleanup = state.release_all(0);
    assert_eq!(cleanup.attempted_mask & obligation, obligation);
    assert!(cleanup.released_successfully);
    assert_eq!(state.release_obligation_mask(), 0);
}

#[test]
fn single_send_note_off_reports_partial_progress_without_retry_reason_ambiguity() {
    let emitted = super::up_transaction::emit_up_once_with(&[0x15, 0x16, 0x17], |codes, key_up| {
        assert!(key_up);
        scripted_result(codes.len(), 1, 0)
    });

    assert_eq!(emitted.status, SendTransactionStatus::IntegrityLost);
    assert_eq!(emitted.evidence.attempts, 1);
    assert_eq!(emitted.evidence.zero_progress_retries, 0);
    assert_eq!(
        emitted.evidence.retry_reason,
        PacketRetryReason::PartialProgress { inserted_count: 1 }
    );
}

#[test]
fn instrument_scan_codes_are_the_physical_allowlist() {
    assert_eq!(
        PHYSICAL_INSTRUMENT_SCAN_CODES,
        [
            0x15, 0x16, 0x17, 0x18, 0x19, 0x23, 0x24, 0x25, 0x26, 0x27, 0x31, 0x32, 0x33, 0x34,
            0x35,
        ]
    );
    assert_eq!(FULL_INSTRUMENT_MASK, 0x7fff);
    assert_eq!(
        mask_for_scan_codes(&PHYSICAL_INSTRUMENT_SCAN_CODES),
        Some(FULL_INSTRUMENT_MASK)
    );
    assert_eq!(
        PHYSICAL_INSTRUMENT_SCAN_CODES
            .iter()
            .filter_map(|&scan_code| key_mask(scan_code))
            .fold(0, |mask, bit| mask | bit),
        FULL_INSTRUMENT_MASK
    );
    assert!(
        PHYSICAL_INSTRUMENT_SCAN_CODES
            .iter()
            .all(|&scan_code| valid_instrument_scan_code(scan_code))
    );
    assert!(!valid_instrument_scan_code(0x14));
    assert!(!valid_instrument_scan_code(0x36));
    assert!(!valid_instrument_scan_code(0xffff));
}

#[test]
fn physical_verification_masks_are_bounded_and_subset_specific() {
    assert_eq!(mask_for_scan_codes(&[]), Some(0));
    assert_eq!(mask_for_scan_codes(&[0x15]), Some(1));
    assert_eq!(
        mask_for_scan_codes(&[0x15, 0x35]),
        Some((1 << 0) | (1 << 14))
    );
    assert_eq!(mask_for_scan_codes(&[0xffff]), None);
    assert_eq!(mask_for_scan_codes(&[0x15, 0xffff]), None);
    assert_eq!(
        instrument_physical_state_for_mask(0, 0),
        InstrumentPhysicalState::Inconclusive
    );
    assert_eq!(
        instrument_physical_state_for_mask(0, FULL_INSTRUMENT_MASK | (1 << 15)),
        InstrumentPhysicalState::Inconclusive
    );
}

#[cfg(windows)]
#[test]
fn current_layout_maps_all_instrument_scan_codes() {
    let context = keyboard_context_for_target(0).expect("current keyboard layout");
    let virtual_keys =
        map_instrument_virtual_keys(&context, FULL_INSTRUMENT_MASK).expect("instrument mappings");
    assert!(virtual_keys.iter().all(|&virtual_key| virtual_key != 0));
}

#[test]
fn zero_target_is_inconclusive_for_physical_preflight() {
    assert_eq!(
        TrackedKeyState::new().ensure_instrument_keys_physically_up(0),
        Err(PhysicalKeyPreflightError::VerificationInconclusive)
    );
}

#[test]
fn non_foreground_target_is_inconclusive_for_physical_probe() {
    assert_eq!(
        instrument_physical_state_for_mask(isize::MAX, 1),
        InstrumentPhysicalState::Inconclusive
    );
}

#[test]
fn foreground_without_held_msb_is_all_up_evidence() {
    assert_eq!(
        classify_async_key_states(1, &[0; 15]),
        InstrumentPhysicalState::AllUp
    );
}

#[test]
fn foreground_with_held_msb_reports_held_key() {
    let mut key_states = [0i16; 15];
    key_states[0] = i16::MIN;
    assert_eq!(
        classify_async_key_states(1, &key_states),
        InstrumentPhysicalState::Held(smallvec::smallvec![0x15])
    );
}

#[test]
fn physical_held_reports_only_held_subset() {
    let reconciled = reconcile_release_observation(
        0x0007,
        0x0001,
        InstrumentPhysicalState::Held(smallvec::smallvec![0x16]),
    );
    // The probe says key 1 is held. Key 2 is absent from that held subset,
    // but its Up was not transport-confirmed, so it remains an obligation.
    assert_eq!(reconciled, ReconciledRelease::Held(0x0006));
}

#[test]
fn physical_inconclusive_preserves_entire_requested_obligation() {
    let reconciled =
        reconcile_release_observation(0x0007, 0x0001, InstrumentPhysicalState::Inconclusive);
    assert_eq!(reconciled, ReconciledRelease::Inconclusive(0x0007));
}

#[test]
fn verified_all_up_clears_all_tracking_masks() {
    let mut state = TrackedKeyState::with_emitter(|codes, _| PlatformSendResult {
        requested: codes.len() as u8,
        inserted: codes.len() as u8,
        started_ticks: QpcTicks::ZERO,
        completed_ticks: Some(QpcTicks::ZERO),
        win32_error: 0,
        timing_error: None,
    });
    state.custom_probe = Some(Box::new(|_, _| InstrumentPhysicalState::AllUp));
    state.active_mask = 0x0001;
    state.possibly_active_mask = 0x0002;
    state.failed_release_mask = 0x0004;

    let outcome = state.release_all(0);
    assert!(outcome.released_successfully);
    assert!(outcome.stuck_keys().is_empty());
    assert!(!outcome.verification_inconclusive);
    assert_eq!(state.active_mask, 0);
    assert_eq!(state.possibly_active_mask, 0);
    assert_eq!(state.failed_release_mask, 0);
    assert_eq!(state.release_obligation_mask(), 0);
    assert!(state.last_error.is_none());
}

#[test]
fn custom_emitter_still_uses_transport_evidence() {
    let mut state = TrackedKeyState::with_emitter(|codes, _| PlatformSendResult {
        requested: codes.len() as u8,
        inserted: 0,
        started_ticks: QpcTicks::ZERO,
        completed_ticks: Some(QpcTicks::ZERO),
        win32_error: 5,
        timing_error: None,
    });
    state.active_mask = 0x0001;

    let outcome = state.release_all(0);
    assert!(!outcome.released_successfully);
    assert!(!outcome.verification_inconclusive);
    assert_eq!(outcome.stuck_keys(), vec![0x15]);
    assert_eq!(state.failed_release_mask, 0x0001);
}

#[test]
fn tracked_cleanup_does_not_call_full_cleanup() {
    let emitted_batches = Arc::new(Mutex::new(Vec::new()));
    let batches_clone = emitted_batches.clone();
    let mut state = TrackedKeyState::with_emitter(move |codes, _| {
        batches_clone.lock().unwrap().push(codes.to_vec());
        PlatformSendResult {
            requested: codes.len() as u8,
            inserted: codes.len() as u8,
            started_ticks: QpcTicks::ZERO,
            completed_ticks: Some(QpcTicks::ZERO),
            win32_error: 0,
            timing_error: None,
        }
    });
    state.custom_probe = Some(Box::new(|_, _| InstrumentPhysicalState::AllUp));
    state.active_mask = 0x0001;

    let outcome = state.release_all(0);
    assert!(outcome.released_successfully);
    let batches = emitted_batches.lock().unwrap();
    assert_eq!(batches.len(), 1);
    assert_eq!(batches[0], vec![0x15]);
}

#[test]
fn clean_first_attempt_has_no_backoff_wait() {
    let backoff = cleanup_backoff::DeterministicBackoff::new();
    let mut state = TrackedKeyState::with_emitter(|codes, _| PlatformSendResult {
        requested: codes.len() as u8,
        inserted: codes.len() as u8,
        started_ticks: QpcTicks::ZERO,
        completed_ticks: Some(QpcTicks::ZERO),
        win32_error: 0,
        timing_error: None,
    });
    state.set_cleanup_backoff_seam(backoff.clone());
    state.custom_probe = Some(Box::new(|_, _| InstrumentPhysicalState::AllUp));
    state.active_mask = 0x0001;

    let outcome = state.release_all(0);
    assert!(outcome.released_successfully);
    assert!(backoff.wait_calls_ms().is_empty());
    assert!(backoff.fallback_sleeps_ms().is_empty());
    assert_eq!(backoff.now_ms(), 0);
}

#[test]
fn retry_sends_only_unresolved_mask() {
    let emitted_batches = Arc::new(Mutex::new(Vec::new()));
    let batches_clone = emitted_batches.clone();
    let mut state = TrackedKeyState::with_emitter(move |codes, _| {
        let mut guard = batches_clone.lock().unwrap();
        guard.push(codes.to_vec());
        let inserted = if guard.len() == 1 {
            0
        } else {
            codes.len() as u8
        };
        PlatformSendResult {
            requested: codes.len() as u8,
            inserted,
            started_ticks: QpcTicks::ZERO,
            completed_ticks: Some(QpcTicks::ZERO),
            win32_error: 0,
            timing_error: None,
        }
    });
    // The probe mirrors transport progress: held until fully confirmed. First
    // attempt confirms nothing, so the FSM retries the full set.
    state.custom_probe = Some(Box::new(|mask, confirmed| {
        if confirmed == mask {
            InstrumentPhysicalState::AllUp
        } else {
            InstrumentPhysicalState::Held(scan_codes_from_mask(mask & !confirmed))
        }
    }));
    state.active_mask = 0x0003;

    let outcome = state.release_all(0);
    assert!(outcome.released_successfully);
    let batches = emitted_batches.lock().unwrap();
    assert!(batches.len() >= 2);
    assert_eq!(batches[0], vec![0x15, 0x16]);
}

#[test]
fn verified_keys_are_not_retried() {
    let emitted_batches = Arc::new(Mutex::new(Vec::new()));
    let batches_clone = emitted_batches.clone();
    let mut state = TrackedKeyState::with_emitter(move |codes, _| {
        let mut guard = batches_clone.lock().unwrap();
        guard.push(codes.to_vec());
        PlatformSendResult {
            requested: codes.len() as u8,
            inserted: codes.len() as u8,
            started_ticks: QpcTicks::ZERO,
            completed_ticks: Some(QpcTicks::ZERO),
            win32_error: 0,
            timing_error: None,
        }
    });
    state.custom_probe = Some(Box::new(|_, _| InstrumentPhysicalState::AllUp));
    state.active_mask = 0x0003;

    let outcome = state.release_all(0);
    assert!(outcome.released_successfully);
    let batches = emitted_batches.lock().unwrap();
    assert_eq!(batches.len(), 1);
    assert_eq!(batches[0], vec![0x15, 0x16]);
}

#[test]
fn cleanup_send_count_is_bounded() {
    let call_count = Arc::new(AtomicUsize::new(0));
    let count_clone = call_count.clone();
    let mut state = TrackedKeyState::with_emitter(move |codes, _| {
        count_clone.fetch_add(1, Ordering::Relaxed);
        PlatformSendResult {
            requested: codes.len() as u8,
            inserted: 0,
            started_ticks: QpcTicks::ZERO,
            completed_ticks: Some(QpcTicks::ZERO),
            win32_error: 5,
            timing_error: None,
        }
    });
    state.active_mask = 0x0001;

    let _outcome = state.release_all(0);
    assert_eq!(call_count.load(Ordering::Relaxed), 4);
}

#[test]
fn cleanup_probe_count_is_bounded() {
    let call_count = Arc::new(AtomicUsize::new(0));
    let count_clone = call_count.clone();
    let mut state = TrackedKeyState::with_emitter(move |codes, _| {
        count_clone.fetch_add(1, Ordering::Relaxed);
        PlatformSendResult {
            requested: codes.len() as u8,
            inserted: 0,
            started_ticks: QpcTicks::ZERO,
            completed_ticks: Some(QpcTicks::ZERO),
            win32_error: 5,
            timing_error: None,
        }
    });
    state.active_mask = 0x0001;

    let _outcome = state.release_all(0);
    assert!(call_count.load(Ordering::Relaxed) <= 4);
}

#[test]
fn cleanup_backoff_schedule_and_attempt_deadlines_are_bounded() {
    let backoff = cleanup_backoff::DeterministicBackoff::new();
    let attempt_times = Arc::new(Mutex::new(Vec::new()));
    let attempt_times_clone = Arc::clone(&attempt_times);
    let backoff_for_emitter = Arc::clone(&backoff);

    let mut state = TrackedKeyState::with_emitter(move |codes, _| {
        attempt_times_clone
            .lock()
            .unwrap()
            .push(backoff_for_emitter.now_ms());
        PlatformSendResult {
            requested: codes.len() as u8,
            inserted: 0,
            started_ticks: QpcTicks::ZERO,
            completed_ticks: Some(QpcTicks::ZERO),
            win32_error: 5,
            timing_error: None,
        }
    });
    state.set_cleanup_backoff_seam(backoff.clone());
    state.active_mask = 0x0001;

    let outcome = state.release_all(0);
    assert!(!outcome.released_successfully);
    assert_eq!(backoff.wait_calls_ms(), vec![15, 50, 100]);
    assert!(backoff.fallback_sleeps_ms().is_empty());
    assert_eq!(*attempt_times.lock().unwrap(), vec![0, 15, 65, 165]);
}

#[test]
fn final_inconclusive_result_fails_closed() {
    let mut state = TrackedKeyState::with_emitter(|codes, _| PlatformSendResult {
        requested: codes.len() as u8,
        inserted: 0,
        started_ticks: QpcTicks::ZERO,
        completed_ticks: Some(QpcTicks::ZERO),
        win32_error: 5,
        timing_error: None,
    });
    state.active_mask = 0x0003;

    let outcome = state.release_all(0);
    assert!(!outcome.released_successfully);
    assert!(!outcome.verification_inconclusive);
    assert_eq!(outcome.stuck_keys(), vec![0x15, 0x16]);
    assert_eq!(state.failed_release_mask, 0x0003);
}

#[test]
fn final_held_result_reports_exact_subset() {
    let reconciled = reconcile_release_observation(
        0x0007,
        0x0001,
        InstrumentPhysicalState::Held(smallvec::smallvec![0x16]),
    );
    assert_eq!(reconciled, ReconciledRelease::Held(0x0006));
}

#[test]
fn cleanup_transport_anomaly_never_forces_verification_inconclusive() {
    // Even when the transport path saw an anomaly, a conclusive Held verdict
    // from the probe must NOT be reported as inconclusive: the two dimensions
    // are independent and must never be OR-ed together.
    let mut state = TrackedKeyState::with_emitter(|codes, _| PlatformSendResult {
        requested: codes.len() as u8,
        inserted: 0,
        started_ticks: QpcTicks::ZERO,
        completed_ticks: Some(QpcTicks::ZERO),
        win32_error: 5,
        timing_error: None,
    });
    state.custom_probe = Some(Box::new(|_, _| {
        InstrumentPhysicalState::Held(smallvec::smallvec![0x15])
    }));
    state.active_mask = 0x0001;

    let outcome = state.release_all(0);
    assert!(outcome.transport_anomaly);
    assert!(!outcome.released_successfully);
    assert!(
        !outcome.verification_inconclusive,
        "Held is conclusive, not inconclusive"
    );
    assert_eq!(outcome.stuck_keys(), vec![0x15]);
}

fn test_send_result(requested: u8, inserted: u8, err: u32) -> PlatformSendResult {
    PlatformSendResult {
        requested,
        inserted,
        started_ticks: QpcTicks::ZERO,
        completed_ticks: Some(QpcTicks::ZERO),
        win32_error: err,
        timing_error: None,
    }
}
