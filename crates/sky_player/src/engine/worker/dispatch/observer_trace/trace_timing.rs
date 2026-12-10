use super::super::observation::DownObservation;
use crate::engine::TraceTiming;

pub(in crate::engine::worker::dispatch) struct DownSendTraceTiming {
    pub(in crate::engine::worker::dispatch) core_post_send_us: u64,
    pub(in crate::engine::worker::dispatch) post_send_metrics_available: bool,
    pub(in crate::engine::worker::dispatch) completion_error_ticks: i64,
    pub(in crate::engine::worker::dispatch) authored_completion_error_ticks: i64,
    pub(in crate::engine::worker::dispatch) wake_ticks:
        Option<sky_dispatch_core::time::TimelineTicks>,
    pub(in crate::engine::worker::dispatch) observer_qpc_ticks: sky_dispatch_win32::clock::QpcTicks,
}

pub(in crate::engine::worker::dispatch) fn down_send_trace_timing(
    observation: &DownObservation,
    timing: DownSendTraceTiming,
) -> TraceTiming {
    let trace = observation.trace;
    TraceTiming {
        authored_ticks: trace.authored_ticks,
        effective_deadline_ticks: trace.effective_deadline_ticks,
        wake_ticks: timing.wake_ticks,
        wake_qpc_ticks: observation.wake_qpc.map(|ticks| ticks.as_u64()),
        physical_eligibility_qpc_ticks: Some(
            observation
                .physical_timing_window
                .packet_not_before_qpc
                .as_u64(),
        ),
        #[cfg(any(test, feature = "test-support"))]
        waiter_deadline_crossing_qpc_ticks: observation.precision_handoff.and_then(|handoff| {
            handoff
                .waiter_deadline_crossing_qpc
                .map(|ticks| ticks.as_u64())
        }),
        #[cfg(not(any(test, feature = "test-support")))]
        waiter_deadline_crossing_qpc_ticks: None,
        #[cfg(any(test, feature = "test-support"))]
        timer_arm_qpc_ticks: observation
            .precision_handoff
            .and_then(|handoff| handoff.timer_arm_qpc.map(|ticks| ticks.as_u64())),
        #[cfg(not(any(test, feature = "test-support")))]
        timer_arm_qpc_ticks: None,
        #[cfg(any(test, feature = "test-support"))]
        timer_arm_target_qpc_ticks: observation
            .precision_handoff
            .and_then(|handoff| handoff.timer_arm_target_qpc.map(|ticks| ticks.as_u64())),
        #[cfg(not(any(test, feature = "test-support")))]
        timer_arm_target_qpc_ticks: None,
        #[cfg(any(test, feature = "test-support"))]
        timer_arm_generation: observation
            .precision_handoff
            .and_then(|handoff| handoff.timer_arm_generation),
        #[cfg(not(any(test, feature = "test-support")))]
        timer_arm_generation: None,
        #[cfg(any(test, feature = "test-support"))]
        timer_return_generation: observation
            .precision_handoff
            .and_then(|handoff| handoff.timer_return_generation),
        #[cfg(not(any(test, feature = "test-support")))]
        timer_return_generation: None,
        #[cfg(any(test, feature = "test-support"))]
        timer_return_qpc_ticks: observation
            .precision_handoff
            .and_then(|handoff| handoff.timer_return_qpc.map(|ticks| ticks.as_u64())),
        #[cfg(not(any(test, feature = "test-support")))]
        timer_return_qpc_ticks: None,
        #[cfg(any(test, feature = "test-support"))]
        waiter_return_qpc_ticks: observation
            .precision_handoff
            .and_then(|handoff| handoff.waiter_return_qpc.map(|ticks| ticks.as_u64())),
        #[cfg(not(any(test, feature = "test-support")))]
        waiter_return_qpc_ticks: None,
        target_crossing_qpc_ticks: observation
            .precision_handoff
            .and_then(|handoff| handoff.target_crossing_qpc.map(|ticks| ticks.as_u64())),
        physical_target_qpc_ticks: Some(observation.physical_target_qpc.as_u64()),
        physical_not_before_qpc_ticks: Some(
            observation
                .physical_timing_window
                .packet_not_before_qpc
                .as_u64(),
        ),
        hold_floor_qpc_ticks: observation
            .physical_timing_window
            .musical_up_not_before_qpc
            .map(|ticks| ticks.as_u64()),
        down_not_before_qpc_ticks: observation
            .physical_timing_window
            .down_not_before_qpc
            .map(|ticks| ticks.as_u64()),
        previous_sendinput_completion_qpc_ticks: observation
            .previous_sendinput_completion_qpc
            .map(|ticks| ticks.as_u64()),
        previous_sender_completion_known: observation.previous_sender_completion_known,
        hold_floor_mask: observation.physical_timing_window.hold_floor_mask,
        final_policy_qpc_ticks: observation.final_policy_qpc.map(|ticks| ticks.as_u64()),
        pre_call_qpc_ticks: observation.pre_call_qpc.map(|ticks| ticks.as_u64()),
        sendinput_completion_qpc_ticks: Some(observation.sendinput_completion_qpc.as_u64()),
        post_send_qpc_ticks: observation.dispatch_ready_qpc.map(|ticks| ticks.as_u64()),
        observation_qpc_ticks: Some(timing.observer_qpc_ticks.as_u64()),
        core_post_send_duration_us: timing.core_post_send_us,
        post_send_metrics_available: timing.post_send_metrics_available,
        completion_error_ticks: timing.completion_error_ticks,
        authored_completion_error_ticks: timing.authored_completion_error_ticks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sky_dispatch_core::executor::DispatchTimingWindow;
    use sky_dispatch_win32::input::PhysicalPacket;

    fn project(packet: PhysicalPacket, window: DispatchTimingWindow) -> TraceTiming {
        let mut observation = DownObservation::test_fixture(1);
        observation.requested_packet = packet;
        observation.physical_target_qpc = window.authored_target_qpc;
        observation.physical_timing_window = window;
        down_send_trace_timing(
            &observation,
            DownSendTraceTiming {
                core_post_send_us: 0,
                post_send_metrics_available: true,
                completion_error_ticks: 0,
                authored_completion_error_ticks: 0,
                wake_ticks: None,
                observer_qpc_ticks: sky_dispatch_win32::clock::QpcTicks::from_raw(7),
            },
        )
    }

    #[test]
    fn absent_direction_floors_stay_absent_in_trace_evidence() {
        let authored = sky_dispatch_win32::clock::QpcTicks::from_raw(10);
        let down = project(
            PhysicalPacket::new(0, 1),
            DispatchTimingWindow {
                authored_target_qpc: authored,
                musical_up_not_before_qpc: None,
                down_not_before_qpc: Some(authored),
                packet_not_before_qpc: authored,
                hold_floor_mask: 0,
            },
        );
        assert_eq!(down.hold_floor_qpc_ticks, None);
        assert_eq!(down.down_not_before_qpc_ticks, Some(authored.as_u64()));

        let up_floor = sky_dispatch_win32::clock::QpcTicks::from_raw(12);
        let up = project(
            PhysicalPacket::new(1, 0),
            DispatchTimingWindow {
                authored_target_qpc: authored,
                musical_up_not_before_qpc: Some(up_floor),
                down_not_before_qpc: None,
                packet_not_before_qpc: up_floor,
                hold_floor_mask: 1,
            },
        );
        assert_eq!(up.hold_floor_qpc_ticks, Some(up_floor.as_u64()));
        assert_eq!(up.down_not_before_qpc_ticks, None);
    }
}
