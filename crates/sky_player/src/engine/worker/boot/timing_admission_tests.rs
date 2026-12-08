use super::select_fixed_spin_threshold;
use super::startup_admission::validate_production_wait_backend;
use super::timing_admission::convert;
use crate::engine::WaitOptions;
use crate::engine::config::{
    DEFAULT_SPIN_THRESHOLD_US, EffectiveRuntimePolicy, SpinThresholdSource, WorkerConfig,
};
use crate::engine::telemetry::WorkerMetricsLocal;
use crate::engine::{BackendConfig, FaultInjectionScript, TestWaitPolicy};
use sky_dispatch_win32::clock::QpcClock;
use sky_dispatch_win32::wait::WaitFailure;
use std::num::NonZeroU64;

fn options(enable_waitable_timer: bool, enable_event_wait: bool) -> WaitOptions {
    WaitOptions {
        enable_waitable_timer,
        enable_event_wait,
        supervisor_lease_timeout_us: 0,
        modifier_hold_timeout_us: crate::engine::config::DEFAULT_MODIFIER_HOLD_TIMEOUT_US,
        #[cfg(any(test, feature = "test-support"))]
        test_wait_policy: crate::engine::TestWaitPolicy::LegacyTestWideSpin,
    }
}

#[test]
fn production_wait_backend_requires_both_precision_primitives() {
    assert!(validate_production_wait_backend(true, &options(true, true), None).is_ok());
    assert!(validate_production_wait_backend(true, &options(false, true), None).is_err());
    assert!(validate_production_wait_backend(true, &options(true, false), None).is_err());
}

#[test]
fn production_wait_backend_rejects_startup_failure() {
    let result = validate_production_wait_backend(
        true,
        &options(true, true),
        Some(WaitFailure::TimerCreate { win32_error: 5 }),
    );

    assert!(result.is_err());
    assert!(
        result
            .expect_err("initial wait failure must reject production")
            .contains("high-resolution waitable timer creation failed")
    );
}

#[test]
fn non_production_wait_backend_can_keep_explicit_fallback_support() {
    assert!(
        validate_production_wait_backend(
            false,
            &options(false, false),
            Some(WaitFailure::TimerCreate { win32_error: 5 }),
        )
        .is_ok()
    );
}

#[test]
fn timing_admission_converts_hold_with_ceil_in_odd_qpc_domain() {
    let mut config = WorkerConfig::default();
    config.timing.frame_us = 16_667;
    config.timing.frame_base_hold_us = 16_667;
    config.timing.timing_margin_us = 500;
    config.timing.min_hold_us = 17_167;
    let clock = QpcClock::from_frequency_hz(NonZeroU64::new(3_579_545).expect("QPC frequency"));
    let effective_policy = EffectiveRuntimePolicy::for_worker(&config);

    let converted = convert(&config, clock, &effective_policy).expect("converted policy");
    assert_eq!(
        converted.min_hold_ticks,
        clock.duration_from_us(17_167).expect("ceil H conversion")
    );
}

#[test]
fn timing_admission_rejects_zero_modifier_hold_timeout() {
    let mut config = WorkerConfig::default();
    config.wait.modifier_hold_timeout_us = 0;
    let clock = QpcClock::from_frequency_hz(NonZeroU64::new(10_000_000).expect("QPC frequency"));
    let effective_policy = EffectiveRuntimePolicy::for_worker(&config);

    match convert(&config, clock, &effective_policy) {
        Ok(_) => panic!("zero timeout must be rejected"),
        Err(err) => assert!(err.contains("modifier_hold_timeout_us must be greater than zero")),
    }
}

#[test]
fn fixed_spin_selection_follows_effective_wait_for_every_backend_policy_pair() {
    fn mock_config(test_wait_policy: TestWaitPolicy) -> WorkerConfig {
        WorkerConfig {
            backend: BackendConfig::Mock {
                latency_base_us: 0,
                latency_per_key_us: 0,
                fault_script: FaultInjectionScript::none(),
            },
            wait: WaitOptions {
                test_wait_policy,
                ..WaitOptions::default()
            },
            ..WorkerConfig::default()
        }
    }

    fn assert_selection(
        config: &WorkerConfig,
        expected_wait: bool,
        expected_threshold_us: u64,
        expected_source: SpinThresholdSource,
        expected_requested_policy: &'static str,
    ) {
        let effective_policy = EffectiveRuntimePolicy::for_worker(config);
        assert_eq!(effective_policy.production_wait, expected_wait);
        let backend_is_production = matches!(&config.backend, BackendConfig::Production);
        assert_eq!(
            config
                .wait
                .requested_wait_policy_label(backend_is_production),
            expected_requested_policy
        );

        // This exercises worker startup policy selection only. It does not
        // construct a production backend or invoke any transport.
        let qpc_clock =
            QpcClock::from_frequency_hz(NonZeroU64::new(10_000_000).expect("10 MHz QPC"));
        let mut metrics = WorkerMetricsLocal::default();
        let threshold = select_fixed_spin_threshold(effective_policy, &mut metrics, qpc_clock)
            .expect("fixed threshold converts to QPC ticks");
        assert_eq!(
            threshold,
            qpc_clock
                .duration_from_us(expected_threshold_us)
                .expect("expected threshold converts to QPC ticks")
        );
        assert_eq!(metrics.effective_spin_threshold_us, expected_threshold_us);
        assert_eq!(
            SpinThresholdSource::from_raw(metrics.spin_threshold_source),
            expected_source
        );
        assert_eq!(
            expected_source.label(),
            if expected_wait {
                "production_fixed_1000us"
            } else {
                "legacy_test_wide_spin"
            }
        );
    }

    let production_default = WorkerConfig::default();
    assert!(matches!(
        &production_default.backend,
        BackendConfig::Production
    ));
    assert_eq!(
        production_default.wait.test_wait_policy,
        TestWaitPolicy::LegacyTestWideSpin
    );
    assert_selection(
        &production_default,
        true,
        DEFAULT_SPIN_THRESHOLD_US,
        SpinThresholdSource::ProductionFixed,
        "production_fixed",
    );

    let production_fixed = WorkerConfig {
        wait: WaitOptions {
            test_wait_policy: TestWaitPolicy::ProductionFixed,
            ..WaitOptions::default()
        },
        ..WorkerConfig::default()
    };
    assert_eq!(
        production_fixed.wait.test_wait_policy,
        TestWaitPolicy::ProductionFixed
    );
    assert_selection(
        &production_fixed,
        true,
        DEFAULT_SPIN_THRESHOLD_US,
        SpinThresholdSource::ProductionFixed,
        "production_fixed",
    );

    let mock_legacy = mock_config(TestWaitPolicy::LegacyTestWideSpin);
    assert_selection(
        &mock_legacy,
        false,
        20_000,
        SpinThresholdSource::LegacyTestWideSpin,
        "legacy_test_wide_spin",
    );

    let mock_production_fixed = mock_config(TestWaitPolicy::ProductionFixed);
    assert_selection(
        &mock_production_fixed,
        true,
        DEFAULT_SPIN_THRESHOLD_US,
        SpinThresholdSource::ProductionFixed,
        "production_fixed",
    );
}
