#![cfg(any(test, feature = "test-support"))]

use super::fault_injection::{FaultInjectionScript, InjectedSendOutcome, MockSendInputCapture};
use sky_dispatch_core::time::DurationTicks;
use sky_dispatch_win32::clock::{QpcClock, QpcError, QpcTicks};
use sky_dispatch_win32::input::{
    InstrumentPhysicalState, MaterializedInstrumentKeyProfile, PacketRetryReason, PhysicalPacket,
    PlatformSendResult, SendEvidence, SendTransactionOutcome, SendTransactionStatus,
    TrackedKeyState, scan_codes_from_mask,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

pub(crate) fn create_mock_backend(
    qpc_clock: QpcClock,
    instrument_key_profile: MaterializedInstrumentKeyProfile,
    latency_base_us: u64,
    latency_per_key_us: u64,
    fault_script: FaultInjectionScript,
) -> TrackedKeyState {
    let script = Arc::new(fault_script);
    let call_index = Arc::new(AtomicU64::new(0));
    let send_call_count = script.send_call_count.clone();
    let send_input_capture = script.send_input_capture.clone();
    let first_release_send_entered = script.first_release_send_entered.clone();
    let release_first_release_send = script.release_first_release_send.clone();
    let release_send_barrier_used = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let cleanup_owner_results_after_release_up =
        script.cleanup_owner_results_after_release_up.clone();
    let successful_cleanup_up = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let cleanup_owner_result_after_up_used = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let script_emitter = Arc::clone(&script);
    let call_index_emitter = Arc::clone(&call_index);
    let release_send_barrier_used_emitter = Arc::clone(&release_send_barrier_used);
    let cleanup_owner_results_after_release_up_emitter =
        cleanup_owner_results_after_release_up.clone();
    let cleanup_owner_result_after_up_used_emitter =
        Arc::clone(&cleanup_owner_result_after_up_used);
    let successful_cleanup_up_emitter = Arc::clone(&successful_cleanup_up);
    let mut backend =
        TrackedKeyState::with_qpc_clock_and_profile(qpc_clock, instrument_key_profile);
    backend.set_emitter(move |codes, key_up| {
        if let Some(counter) = &send_call_count {
            counter.fetch_add(1, Ordering::SeqCst);
        }
        if let Some(capture) = &send_input_capture {
            capture.lock().expect("send input capture lock").push(
                MockSendInputCapture::SingleEmitter {
                    scan_codes: codes.to_vec(),
                    key_up,
                },
            );
        }
        let idx = call_index_emitter.fetch_add(1, Ordering::Relaxed) as usize;
        if key_up && !release_send_barrier_used_emitter.swap(true, Ordering::AcqRel) {
            if let Some(entered) = &first_release_send_entered {
                let _ = entered.send(());
            }
            if let Some(release) = &release_first_release_send {
                let _ = release.lock().expect("first release send gate lock").recv();
            }
        }

        let base_latency_us =
            latency_base_us.saturating_add(latency_per_key_us.saturating_mul(codes.len() as u64));
        let sender_started_ticks = match qpc_clock.now() {
            Ok(ticks) => ticks,
            Err(error) => {
                return mock_platform_send_result_from_started_ticks(
                    qpc_clock,
                    Err(error),
                    codes.len() as u8,
                    0,
                    0,
                    0,
                );
            }
        };
        if base_latency_us > 0 {
            std::thread::sleep(Duration::from_micros(base_latency_us));
        }

        let result = match script_emitter.resolve(idx) {
            None | Some(InjectedSendOutcome::Full { latency_ticks: 0 }) => {
                mock_platform_send_result_from_started_ticks(
                    qpc_clock,
                    Ok(sender_started_ticks),
                    codes.len() as u8,
                    codes.len() as u8,
                    0,
                    0,
                )
            }
            Some(InjectedSendOutcome::Full { latency_ticks }) => {
                mock_platform_send_result_from_started_ticks(
                    qpc_clock,
                    Ok(sender_started_ticks),
                    codes.len() as u8,
                    codes.len() as u8,
                    0,
                    *latency_ticks,
                )
            }
            Some(InjectedSendOutcome::Zero {
                latency_ticks,
                win32_error,
            }) => mock_platform_send_result_from_started_ticks(
                qpc_clock,
                Ok(sender_started_ticks),
                codes.len() as u8,
                0,
                *win32_error,
                *latency_ticks,
            ),
            Some(InjectedSendOutcome::Partial {
                inserted,
                latency_ticks,
                win32_error,
            }) => {
                let inserted = (*inserted).min(codes.len() as u8);
                mock_platform_send_result_from_started_ticks(
                    qpc_clock,
                    Ok(sender_started_ticks),
                    codes.len() as u8,
                    inserted,
                    *win32_error,
                    *latency_ticks,
                )
            }
            Some(InjectedSendOutcome::Stall { duration_ticks }) => {
                mock_platform_send_result_from_started_ticks(
                    qpc_clock,
                    Ok(sender_started_ticks),
                    codes.len() as u8,
                    0,
                    0,
                    *duration_ticks,
                )
            }
            Some(InjectedSendOutcome::PanicAfterSend) => {
                let _ = mock_platform_send_result_from_started_ticks(
                    qpc_clock,
                    Ok(sender_started_ticks),
                    codes.len() as u8,
                    codes.len() as u8,
                    0,
                    0,
                );
                panic!("fault injection: panic after send before commit");
            }
            Some(InjectedSendOutcome::QpcFailureAfterSend) => {
                let mut result = mock_platform_send_result_from_started_ticks(
                    qpc_clock,
                    Ok(sender_started_ticks),
                    codes.len() as u8,
                    codes.len() as u8,
                    0,
                    0,
                );
                result.timing_error = Some(QpcError::CounterUnavailable);
                result
            }
            Some(InjectedSendOutcome::InvalidQpcOrderAfterSend) => {
                let mut result = mock_platform_send_result_from_started_ticks(
                    qpc_clock,
                    Ok(sender_started_ticks),
                    codes.len() as u8,
                    codes.len() as u8,
                    0,
                    0,
                );
                result.completed_ticks = Some(QpcTicks::from_raw(
                    sender_started_ticks.as_u64().saturating_sub(1),
                ));
                result
            }
        };
        if key_up && result.inserted == result.requested {
            successful_cleanup_up_emitter.store(true, Ordering::Release);
        }
        if key_up
            && cleanup_owner_result_after_up_used_emitter
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            && let Some(results) = &cleanup_owner_results_after_release_up_emitter
        {
            sky_dispatch_win32::focus::set_foreground_owner_match_results_for_test(Some(
                results.as_slice(),
            ));
        }
        result
    });
    if let Some(flag) = script.force_preflight_failure.clone() {
        backend.set_force_preflight_failure(flag);
    }
    if let Some(mask) = script.preflight_user_held_mask {
        backend.set_force_preflight_user_held_mask(mask);
    }
    let script_packet = Arc::clone(&script);
    let call_index_packet = Arc::clone(&call_index);
    let send_call_count_packet = script.send_call_count.clone();
    let send_input_capture_packet = script.send_input_capture.clone();
    let first_packet_send_entered = script.first_packet_send_entered.clone();
    let release_first_packet_send = script.release_first_packet_send.clone();
    backend.set_packet_emitter(move |packet| {
        if let Some(counter) = &send_call_count_packet {
            counter.fetch_add(1, Ordering::SeqCst);
        }
        let idx = call_index_packet.fetch_add(1, Ordering::Relaxed) as usize;
        if idx == 0 {
            if let Some(entered) = &first_packet_send_entered {
                entered
                    .send(())
                    .expect("test observer must remain attached to first packet gate");
            }
            if let Some(release) = &release_first_packet_send {
                release
                    .lock()
                    .expect("first packet gate receiver lock")
                    .recv_timeout(Duration::from_secs(5))
                    .expect("test must release first packet within the bounded gate timeout");
            }
        }
        let send_started_qpc_ticks = qpc_clock.now().ok().map(|ticks| ticks.as_u64());
        let outcome = physical_packet_outcome(
            qpc_clock,
            &script_packet,
            idx,
            packet,
            latency_base_us,
            latency_per_key_us,
        );
        if let Some(capture) = &send_input_capture_packet {
            capture
                .lock()
                .expect("send input capture lock")
                .push(MockSendInputCapture::Packet {
                    packet,
                    status: outcome.status,
                    confirmed_mask: outcome.evidence.confirmed_mask,
                    attempts: outcome.evidence.attempts,
                    send_started_qpc_ticks,
                });
        }
        outcome
    });
    // The mock has no real keyboard, so a deterministic physical probe mirrors
    // transport confirmation: keys the transport confirmed as released read as
    // AllUp; anything still unconfirmed reads Held. This keeps the cleanup FSM
    // synthesized-verification semantics while retaining the V3-1 guarantee
    // that a bespoke test probe must be explicit rather than invented by the
    // emitter itself.
    let probe_control = script.force_inconclusive_probe.clone();
    let held_probe_control = script.force_held_probe.clone();
    let first_cleanup_probe_entered = script.first_cleanup_probe_entered.clone();
    let release_first_cleanup_probe = script.release_first_cleanup_probe.clone();
    let cleanup_probe_call_count = script.cleanup_probe_call_count.clone();
    let cleanup_owner_results_after_probe = script.cleanup_owner_results_after_probe.clone();
    let cleanup_probe_gate_used = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let cleanup_probe_gate_used_probe = Arc::clone(&cleanup_probe_gate_used);
    let cleanup_owner_result_after_probe_used = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let cleanup_owner_result_after_probe_used_probe =
        Arc::clone(&cleanup_owner_result_after_probe_used);
    let successful_cleanup_up_probe = Arc::clone(&successful_cleanup_up);
    backend.set_probe(move |unresolved_mask, confirmed_mask| {
        if let Some(counter) = &cleanup_probe_call_count {
            counter.fetch_add(1, Ordering::SeqCst);
        }
        if !cleanup_probe_gate_used_probe.swap(true, Ordering::AcqRel) {
            if let Some(entered) = &first_cleanup_probe_entered {
                let _ = entered.send(());
            }
            if let Some(release) = &release_first_cleanup_probe {
                release
                    .lock()
                    .expect("cleanup probe gate receiver lock")
                    .recv_timeout(Duration::from_secs(5))
                    .expect(
                        "test must release first cleanup probe within the bounded gate timeout",
                    );
            }
        }
        let result = if probe_control
            .as_ref()
            .is_some_and(|force| force.load(Ordering::Acquire))
        {
            InstrumentPhysicalState::Inconclusive
        } else if held_probe_control
            .as_ref()
            .is_some_and(|force| force.load(Ordering::Acquire))
        {
            InstrumentPhysicalState::Held(scan_codes_from_mask(unresolved_mask))
        } else if confirmed_mask == unresolved_mask {
            InstrumentPhysicalState::AllUp
        } else {
            InstrumentPhysicalState::Held(scan_codes_from_mask(unresolved_mask & !confirmed_mask))
        };
        if successful_cleanup_up_probe.load(Ordering::Acquire)
            && unresolved_mask != 0
            && unresolved_mask == confirmed_mask
            && cleanup_owner_result_after_probe_used_probe
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            && let Some(results) = &cleanup_owner_results_after_probe
        {
            sky_dispatch_win32::focus::set_foreground_owner_match_results_for_test(Some(
                results.as_slice(),
            ));
        }
        result
    });
    backend
}

fn physical_packet_outcome(
    qpc_clock: QpcClock,
    script: &FaultInjectionScript,
    call_index: usize,
    packet: PhysicalPacket,
    latency_base_us: u64,
    latency_per_key_us: u64,
) -> SendTransactionOutcome {
    let requested_mask = packet.up_mask | packet.down_mask;
    let requested = packet.event_count();
    let total_latency_us =
        latency_base_us.saturating_add(latency_per_key_us.saturating_mul(u64::from(requested)));
    let started_ticks = match qpc_clock.now() {
        Ok(ticks) => ticks,
        Err(error) => {
            return SendTransactionOutcome {
                status: SendTransactionStatus::ClockFailureBeforeSend,
                evidence: SendEvidence {
                    requested_mask,
                    confirmed_mask: 0,
                    skipped_mask: 0,
                    first_inserted: 0,
                    attempts: 0,
                    zero_progress_retries: 0,
                    retry_reason: PacketRetryReason::None,
                    first_win32_error: None,
                    last_win32_error: None,
                    started_ticks: None,
                    completed_ticks: None,
                    timing_error: Some(error),
                },
            };
        }
    };
    if total_latency_us > 0 {
        std::thread::sleep(Duration::from_micros(total_latency_us));
    }
    let scripted = script.resolve(call_index);
    let (inserted, latency_ticks, win32_error) = match scripted {
        None | Some(InjectedSendOutcome::Full { latency_ticks: 0 }) => (requested, 0, 0),
        Some(InjectedSendOutcome::Full { latency_ticks }) => (requested, *latency_ticks, 0),
        Some(InjectedSendOutcome::Zero {
            latency_ticks,
            win32_error,
        }) => (0, *latency_ticks, *win32_error),
        Some(InjectedSendOutcome::Partial {
            inserted,
            latency_ticks,
            win32_error,
        }) => ((*inserted).min(requested), *latency_ticks, *win32_error),
        Some(InjectedSendOutcome::Stall { duration_ticks }) => (0, *duration_ticks, 0),
        Some(InjectedSendOutcome::PanicAfterSend) => {
            panic!("fault injection: panic after send before commit")
        }
        Some(InjectedSendOutcome::QpcFailureAfterSend) => {
            return SendTransactionOutcome {
                status: SendTransactionStatus::ClockFailureAfterSend,
                evidence: SendEvidence {
                    requested_mask,
                    confirmed_mask: 0,
                    skipped_mask: 0,
                    first_inserted: requested,
                    attempts: 1,
                    zero_progress_retries: 0,
                    retry_reason: PacketRetryReason::None,
                    first_win32_error: None,
                    last_win32_error: None,
                    started_ticks: Some(started_ticks),
                    completed_ticks: None,
                    timing_error: Some(QpcError::CounterUnavailable),
                },
            };
        }
        Some(InjectedSendOutcome::InvalidQpcOrderAfterSend) => {
            return SendTransactionOutcome {
                status: SendTransactionStatus::Complete,
                evidence: SendEvidence {
                    requested_mask,
                    confirmed_mask: requested_mask,
                    skipped_mask: 0,
                    first_inserted: requested,
                    attempts: 1,
                    zero_progress_retries: 0,
                    retry_reason: PacketRetryReason::None,
                    first_win32_error: None,
                    last_win32_error: None,
                    started_ticks: Some(started_ticks),
                    completed_ticks: Some(QpcTicks::from_raw(
                        started_ticks.as_u64().saturating_sub(1),
                    )),
                    timing_error: None,
                },
            };
        }
    };
    let deadline = match started_ticks.checked_add_duration(DurationTicks::from_raw(latency_ticks))
    {
        Ok(deadline) => deadline,
        Err(_) => {
            return SendTransactionOutcome {
                status: SendTransactionStatus::ClockFailureAfterSend,
                evidence: SendEvidence {
                    requested_mask,
                    confirmed_mask: 0,
                    skipped_mask: 0,
                    first_inserted: inserted,
                    attempts: 1,
                    zero_progress_retries: 0,
                    retry_reason: PacketRetryReason::None,
                    first_win32_error: None,
                    last_win32_error: None,
                    started_ticks: Some(started_ticks),
                    completed_ticks: None,
                    timing_error: Some(QpcError::DeadlineOverflow),
                },
            };
        }
    };
    let completed_ticks = loop {
        match qpc_clock.now() {
            Ok(now) if now >= deadline => break now,
            Ok(_) => std::hint::spin_loop(),
            Err(error) => {
                return SendTransactionOutcome {
                    status: SendTransactionStatus::ClockFailureAfterSend,
                    evidence: SendEvidence {
                        requested_mask,
                        confirmed_mask: 0,
                        skipped_mask: 0,
                        first_inserted: inserted,
                        attempts: 1,
                        zero_progress_retries: 0,
                        retry_reason: PacketRetryReason::None,
                        first_win32_error: None,
                        last_win32_error: None,
                        started_ticks: Some(started_ticks),
                        completed_ticks: None,
                        timing_error: Some(error),
                    },
                };
            }
        }
    };

    let status = if inserted >= requested {
        SendTransactionStatus::Complete
    } else if inserted == 0 {
        SendTransactionStatus::ZeroProgress
    } else if !packet.is_up_only() {
        SendTransactionStatus::IntegrityLost
    } else {
        SendTransactionStatus::PartialProgress
    };

    let err_opt = (win32_error != 0).then_some(win32_error);

    SendTransactionOutcome {
        status,
        evidence: SendEvidence {
            requested_mask,
            confirmed_mask: if matches!(status, SendTransactionStatus::Complete) {
                requested_mask
            } else {
                0
            },
            skipped_mask: 0,
            first_inserted: inserted,
            attempts: 1,
            zero_progress_retries: 0,
            retry_reason: PacketRetryReason::None,
            first_win32_error: err_opt,
            last_win32_error: err_opt,
            started_ticks: Some(started_ticks),
            completed_ticks: Some(completed_ticks),
            timing_error: None,
        },
    }
}

fn mock_platform_send_result_from_started_ticks(
    qpc_clock: QpcClock,
    started_ticks: Result<QpcTicks, QpcError>,
    requested: u8,
    inserted: u8,
    win32_error: u32,
    latency_ticks: u64,
) -> PlatformSendResult {
    let started_ticks = match started_ticks {
        Ok(ticks) => ticks,
        Err(error) => {
            return PlatformSendResult {
                requested,
                inserted: 0,
                started_ticks: QpcTicks::ZERO,
                completed_ticks: None,
                win32_error,
                timing_error: Some(error),
            };
        }
    };
    let deadline = match started_ticks.checked_add_duration(DurationTicks::from_raw(latency_ticks))
    {
        Ok(deadline) => deadline,
        Err(_) => {
            return PlatformSendResult {
                requested,
                inserted: 0,
                started_ticks,
                completed_ticks: None,
                win32_error,
                timing_error: Some(QpcError::DeadlineOverflow),
            };
        }
    };
    loop {
        match qpc_clock.now() {
            Ok(now) if now >= deadline => {
                return PlatformSendResult {
                    requested,
                    inserted,
                    started_ticks,
                    completed_ticks: Some(now),
                    win32_error,
                    timing_error: None,
                };
            }
            Ok(_) => std::hint::spin_loop(),
            Err(error) => {
                return PlatformSendResult {
                    requested,
                    inserted: 0,
                    started_ticks,
                    completed_ticks: None,
                    win32_error,
                    timing_error: Some(error),
                };
            }
        }
    }
}
