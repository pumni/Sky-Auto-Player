#![forbid(unsafe_code)]

use sky_dispatch_core::executor::{DispatchDecision, DispatchExecutor, PreparedDispatchSchedule};
use sky_dispatch_core::model::OnsetChordInput;
use sky_dispatch_core::plan::build_onset_plan;
use sky_dispatch_win32::clock::{QpcClock, qpc_frequency_checked};
use sky_dispatch_win32::cpu::current_thread_cpu_time_us;
use sky_dispatch_win32::{focus, input};
use smallvec::SmallVec;
use std::hint::black_box;
use std::num::NonZeroU64;

const HOLD_US: u64 = 17_167;
const SCAN_CODES: [u16; 15] = [
    0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E,
];
const GENERATION_COUNTS: [usize; 3] = [100, 1_000, 10_000];
const WIDTHS: [usize; 3] = [1, 5, 15];
const MIN_MEASURED_OPERATIONS: usize = 1_000;

#[derive(Clone, Copy)]
enum Geometry {
    Repeat { interval_us: u64, late_by_us: u64 },
    Mixed,
    LongIdle { first_onset_us: u64 },
}

impl Geometry {
    fn name(self) -> &'static str {
        match self {
            Self::Repeat {
                interval_us: HOLD_US,
                late_by_us: 0,
            } => "repeat_i_eq_h",
            Self::Repeat {
                interval_us: 18_167,
                late_by_us: 0,
            } => "repeat_i_eq_h_plus_1ms",
            Self::Repeat {
                interval_us: 100_000,
                late_by_us: 0,
            } => "sparse_100ms",
            Self::Repeat {
                interval_us: HOLD_US,
                late_by_us: 2_000,
            } => "late_wake_2ms",
            Self::Mixed => "disjoint_mixed",
            Self::LongIdle { .. } => "long_idle_5s",
            _ => "custom",
        }
    }

    fn late_by_us(self) -> u64 {
        match self {
            Self::Repeat { late_by_us, .. } => late_by_us,
            _ => 0,
        }
    }
}

impl Distribution {
    fn json(&self) -> String {
        format!(
            "{{\"samples\":{},\"p50\":{},\"p95\":{},\"p99\":{},\"max\":{},\"raw_qpc_ticks\":{}}}",
            self.samples,
            json_option(self.p50),
            json_option(self.p95),
            json_option(self.p99),
            json_option(self.max),
            json_numbers(&self.raw_qpc_ticks),
        )
    }
}

impl CaseReport {
    fn json(&self) -> String {
        format!(
            concat!(
                "{{\"geometry\":\"{}\",\"generations\":{},\"chord_width\":{},",
                "\"repetitions\":{},\"plan_builds\":{},\"operations_per_case\":{},",
                "\"evaluations\":{},\"commits\":{},\"wait_decisions\":{},",
                "\"scheduler_builds\":{},\"qpc_timing_probe_reads\":{},",
                "\"thread_cpu_us\":{},\"elapsed_qpc_ticks\":{},",
                "\"plan_capacity_bytes\":{},\"prepared_peak_capacity_bytes\":{},",
                "\"executor_capacity_bytes\":{},\"eval_wait\":{},\"eval_down\":{},",
                "\"eval_up\":{},\"eval_mixed\":{},\"commit_down\":{},",
                "\"commit_up\":{},\"commit_mixed\":{}}}"
            ),
            self.geometry,
            self.generations,
            self.chord_width,
            self.repetitions,
            self.plan_builds,
            self.operations_per_case,
            self.evaluations,
            self.commits,
            self.wait_decisions,
            self.scheduler_builds,
            self.qpc_timing_probe_reads,
            self.thread_cpu_us,
            self.elapsed_qpc_ticks,
            self.plan_capacity_bytes,
            self.prepared_peak_capacity_bytes,
            self.executor_capacity_bytes,
            self.eval_wait.json(),
            self.eval_down.json(),
            self.eval_up.json(),
            self.eval_mixed.json(),
            self.commit_down.json(),
            self.commit_up.json(),
            self.commit_mixed.json(),
        )
    }
}

impl ApiReport {
    fn json(&self) -> String {
        format!(
            concat!(
                "{{\"api_group\":\"{}\",\"samples\":{},",
                "\"qpc_timing_probe_reads\":{},\"thread_cpu_us\":{},",
                "\"elapsed_qpc_ticks\":{},\"p50_qpc_ticks\":{},",
                "\"p95_qpc_ticks\":{},\"p99_qpc_ticks\":{},",
                "\"max_qpc_ticks\":{},\"raw_qpc_ticks\":{}}}"
            ),
            self.api_group,
            self.samples,
            self.qpc_timing_probe_reads,
            self.thread_cpu_us,
            self.elapsed_qpc_ticks,
            json_option(self.p50_qpc_ticks),
            json_option(self.p95_qpc_ticks),
            json_option(self.p99_qpc_ticks),
            json_option(self.max_qpc_ticks),
            json_numbers(&self.raw_qpc_ticks),
        )
    }
}

fn json_option(value: Option<u64>) -> String {
    value.map_or_else(|| "null".to_string(), |value| value.to_string())
}

fn json_numbers(values: &[u64]) -> String {
    let mut result = String::with_capacity(values.len().saturating_mul(8).saturating_add(2));
    result.push('[');
    for (index, value) in values.iter().enumerate() {
        if index != 0 {
            result.push(',');
        }
        result.push_str(&value.to_string());
    }
    result.push(']');
    result
}

#[derive(Default)]
struct Samples {
    eval_wait_ticks: Vec<u64>,
    eval_down_ticks: Vec<u64>,
    eval_up_ticks: Vec<u64>,
    eval_mixed_ticks: Vec<u64>,
    commit_down_ticks: Vec<u64>,
    commit_up_ticks: Vec<u64>,
    commit_mixed_ticks: Vec<u64>,
    evaluations: u64,
    commits: u64,
    wait_decisions: u64,
    scheduler_builds: u64,
    executor_capacity_bytes: usize,
}

struct Distribution {
    samples: usize,
    p50: Option<u64>,
    p95: Option<u64>,
    p99: Option<u64>,
    max: Option<u64>,
    raw_qpc_ticks: Vec<u64>,
}

struct CaseReport {
    geometry: &'static str,
    generations: usize,
    chord_width: usize,
    repetitions: usize,
    plan_builds: u64,
    operations_per_case: u64,
    evaluations: u64,
    commits: u64,
    wait_decisions: u64,
    scheduler_builds: u64,
    qpc_timing_probe_reads: u64,
    thread_cpu_us: u64,
    elapsed_qpc_ticks: u64,
    plan_capacity_bytes: usize,
    prepared_peak_capacity_bytes: usize,
    executor_capacity_bytes: usize,
    eval_wait: Distribution,
    eval_down: Distribution,
    eval_up: Distribution,
    eval_mixed: Distribution,
    commit_down: Distribution,
    commit_up: Distribution,
    commit_mixed: Distribution,
}

struct ApiReport {
    api_group: &'static str,
    samples: usize,
    qpc_timing_probe_reads: u64,
    thread_cpu_us: u64,
    elapsed_qpc_ticks: u64,
    p50_qpc_ticks: Option<u64>,
    p95_qpc_ticks: Option<u64>,
    p99_qpc_ticks: Option<u64>,
    max_qpc_ticks: Option<u64>,
    raw_qpc_ticks: Vec<u64>,
}

fn duration_ticks(clock: QpcClock, micros: u64) -> Result<u64, String> {
    clock
        .duration_from_us(micros)
        .map(|duration| duration.as_u64())
        .map_err(|error| format!("duration conversion failed: {error:?}"))
}

fn chords(generations: usize, width: usize, geometry: Geometry) -> Vec<OnsetChordInput> {
    let mut result = Vec::with_capacity(generations);
    for index in 0..generations {
        let (scheduled_us, scan_codes): (u64, &[u16]) = match geometry {
            Geometry::Repeat { interval_us, .. } => (
                (index as u64).saturating_mul(interval_us),
                &SCAN_CODES[..width],
            ),
            Geometry::Mixed if index == 0 => (0, &SCAN_CODES[..1]),
            Geometry::Mixed => (
                (index as u64).saturating_mul(HOLD_US),
                if index.is_multiple_of(2) {
                    &SCAN_CODES[..1]
                } else {
                    &SCAN_CODES[1..]
                },
            ),
            Geometry::LongIdle { first_onset_us } => (
                first_onset_us.saturating_add((index as u64).saturating_mul(100_000)),
                &SCAN_CODES[..width],
            ),
        };
        result.push(OnsetChordInput {
            source_action_index: index as u32,
            scheduled_us,
            scan_codes: SmallVec::from_slice(scan_codes),
        });
    }
    result
}

fn nearest_rank(values: &[u64], numerator: usize, denominator: usize) -> Option<u64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let rank = (sorted.len() * numerator).div_ceil(denominator).max(1);
    sorted.get(rank - 1).copied()
}

fn distribution(values: Vec<u64>) -> Distribution {
    Distribution {
        samples: values.len(),
        p50: nearest_rank(&values, 50, 100),
        p95: nearest_rank(&values, 95, 100),
        p99: nearest_rank(&values, 99, 100),
        max: values.iter().copied().max(),
        raw_qpc_ticks: values,
    }
}

fn measure_operation<T>(
    clock: QpcClock,
    operation: impl FnOnce() -> T,
) -> Result<(T, u64), String> {
    let started = clock
        .now()
        .map_err(|error| format!("QPC start sample failed: {error:?}"))?;
    let value = operation();
    let completed = clock
        .now()
        .map_err(|error| format!("QPC completion sample failed: {error:?}"))?;
    let duration = completed
        .checked_duration_since(started)
        .map_err(|error| format!("QPC sample ordering failed: {error}"))?;
    Ok((value, duration.as_u64()))
}

fn run_one(
    clock: QpcClock,
    plan: &sky_dispatch_core::model::OnsetPlan,
    geometry: Geometry,
    samples: &mut Samples,
) -> Result<(), String> {
    let qpc_frequency = NonZeroU64::new(clock.frequency_hz().get())
        .ok_or_else(|| "QPC frequency is zero".to_string())?;
    let prepared = PreparedDispatchSchedule::prepare(
        plan,
        qpc_frequency,
        plan.compile_memory().caller_retained_capacity_bytes,
    )?;
    let mut executor = DispatchExecutor::from_prepared_schedule(prepared);
    let executor_memory = executor.memory_metrics();
    samples.executor_capacity_bytes = executor_memory.total_bytes;
    samples.scheduler_builds = samples.scheduler_builds.saturating_add(1);
    let epoch = clock
        .now()
        .map_err(|error| format!("QPC epoch sample failed: {error:?}"))?;
    let mut now = epoch;

    if matches!(geometry, Geometry::LongIdle { .. }) {
        for _ in 0..MIN_MEASURED_OPERATIONS {
            let (decision, elapsed) =
                measure_operation(clock, || executor.evaluate_at(now, epoch))?;
            let decision =
                decision.map_err(|error| format!("scheduler evaluation failed: {error}"))?;
            if !matches!(decision, DispatchDecision::Wait { .. }) {
                return Err(format!("long-idle evaluation did not wait: {decision:?}"));
            }
            samples.eval_wait_ticks.push(elapsed);
            samples.evaluations = samples.evaluations.saturating_add(1);
            samples.wait_decisions = samples.wait_decisions.saturating_add(1);
        }
        return Ok(());
    }

    let late_ticks = duration_ticks(clock, geometry.late_by_us())?;
    let mut step_limit = plan.chords().len().saturating_mul(8).saturating_add(32);
    while step_limit > 0 {
        step_limit -= 1;
        let (decision, elapsed) = measure_operation(clock, || executor.evaluate_at(now, epoch))?;
        let decision = decision.map_err(|error| format!("scheduler evaluation failed: {error}"))?;
        samples.evaluations = samples.evaluations.saturating_add(1);
        match decision {
            DispatchDecision::Finished => return Ok(()),
            DispatchDecision::Wait { deadline_qpc } => {
                samples.eval_wait_ticks.push(elapsed);
                samples.wait_decisions = samples.wait_decisions.saturating_add(1);
                now = deadline_qpc
                    .checked_add_duration(sky_dispatch_core::time::DurationTicks::from_raw(
                        late_ticks,
                    ))
                    .map_err(|error| format!("wake time overflow: {error}"))?;
            }
            DispatchDecision::Send {
                up_mask,
                down_chord,
                ..
            } => {
                let down_mask = down_chord.map_or(0, |chord| chord.key_mask);
                let mixed = up_mask != 0 && down_mask != 0;
                let eval_bucket = if mixed {
                    &mut samples.eval_mixed_ticks
                } else if up_mask != 0 {
                    &mut samples.eval_up_ticks
                } else {
                    &mut samples.eval_down_ticks
                };
                eval_bucket.push(elapsed);

                let (_, commit_elapsed) = measure_operation(clock, || {
                    executor.on_send_completed_at(up_mask, down_mask, now)
                })?;
                samples.commits = samples.commits.saturating_add(1);
                let commit_bucket = if mixed {
                    &mut samples.commit_mixed_ticks
                } else if up_mask != 0 {
                    &mut samples.commit_up_ticks
                } else {
                    &mut samples.commit_down_ticks
                };
                commit_bucket.push(commit_elapsed);
            }
        }
    }
    Err("scheduler iteration limit reached before Finished".into())
}

fn run_case(
    clock: QpcClock,
    generations: usize,
    width: usize,
    geometry: Geometry,
) -> Result<CaseReport, String> {
    let input = chords(generations, width, geometry);
    let plan = build_onset_plan(&input, &SCAN_CODES, HOLD_US)
        .map_err(|error| format!("plan construction failed: {error}"))?;
    let plan_memory = plan
        .memory_metrics()
        .map_err(|error| format!("plan memory calculation failed: {error}"))?;
    let prepared = PreparedDispatchSchedule::prepare(
        &plan,
        NonZeroU64::new(clock.frequency_hz().get()).expect("nonzero QPC frequency"),
        plan.compile_memory().caller_retained_capacity_bytes,
    )?;
    let prepared_memory = prepared.memory_metrics();
    drop(prepared);

    let repetitions = if matches!(geometry, Geometry::LongIdle { .. }) {
        1
    } else if matches!(geometry, Geometry::Mixed) {
        MIN_MEASURED_OPERATIONS
            .div_ceil(generations.saturating_sub(1).max(1))
            .max(1)
    } else {
        MIN_MEASURED_OPERATIONS
            .div_ceil(generations.saturating_mul(2))
            .max(1)
    };
    let mut data = Samples::default();
    let qpc_start = clock
        .now()
        .map_err(|error| format!("QPC wall start failed: {error:?}"))?;
    let cpu_start = current_thread_cpu_time_us();
    for _ in 0..repetitions {
        run_one(clock, &plan, geometry, &mut data)?;
    }
    let cpu_end = current_thread_cpu_time_us();
    let qpc_end = clock
        .now()
        .map_err(|error| format!("QPC wall end failed: {error:?}"))?;
    let elapsed_qpc_ticks = qpc_end
        .checked_duration_since(qpc_start)
        .map_err(|error| format!("QPC wall ordering failed: {error}"))?
        .as_u64();
    let qpc_timing_probe_reads = data.evaluations.saturating_mul(2)
        + data.commits.saturating_mul(2)
        + data.scheduler_builds
        + 2;
    let operations_per_case = data.evaluations.saturating_add(data.commits);

    Ok(CaseReport {
        geometry: geometry.name(),
        generations,
        chord_width: if matches!(geometry, Geometry::Mixed) {
            15
        } else {
            width
        },
        repetitions,
        plan_builds: 1,
        operations_per_case,
        evaluations: data.evaluations,
        commits: data.commits,
        wait_decisions: data.wait_decisions,
        scheduler_builds: data.scheduler_builds,
        qpc_timing_probe_reads,
        thread_cpu_us: cpu_end.saturating_sub(cpu_start),
        elapsed_qpc_ticks,
        plan_capacity_bytes: plan_memory
            .heap_payload_bytes
            .saturating_add(plan_memory.struct_bytes),
        prepared_peak_capacity_bytes: prepared_memory.overlapping_peak_capacity_bytes,
        executor_capacity_bytes: data.executor_capacity_bytes,
        eval_wait: distribution(data.eval_wait_ticks),
        eval_down: distribution(data.eval_down_ticks),
        eval_up: distribution(data.eval_up_ticks),
        eval_mixed: distribution(data.eval_mixed_ticks),
        commit_down: distribution(data.commit_down_ticks),
        commit_up: distribution(data.commit_up_ticks),
        commit_mixed: distribution(data.commit_mixed_ticks),
    })
}

fn run_long_idle_case(
    clock: QpcClock,
    generations: usize,
    width: usize,
) -> Result<CaseReport, String> {
    run_case(
        clock,
        generations,
        width,
        Geometry::LongIdle {
            first_onset_us: 5_000_000,
        },
    )
}

fn run_api_group(
    clock: QpcClock,
    api_group: &'static str,
    mut operation: impl FnMut(),
) -> Result<ApiReport, String> {
    let mut raw = Vec::with_capacity(MIN_MEASURED_OPERATIONS);
    operation();
    let qpc_start = clock
        .now()
        .map_err(|error| format!("API group QPC wall start failed: {error:?}"))?;
    let cpu_start = current_thread_cpu_time_us();
    for _ in 0..MIN_MEASURED_OPERATIONS {
        let (_, elapsed) = measure_operation(clock, &mut operation)?;
        raw.push(elapsed);
    }
    let cpu_end = current_thread_cpu_time_us();
    let qpc_end = clock
        .now()
        .map_err(|error| format!("API group QPC wall end failed: {error:?}"))?;
    let mut sorted = raw.clone();
    sorted.sort_unstable();
    let quantile = |numerator: usize| {
        let rank = (sorted.len() * numerator).div_ceil(100).max(1);
        sorted.get(rank - 1).copied()
    };
    Ok(ApiReport {
        api_group,
        samples: raw.len(),
        qpc_timing_probe_reads: (raw.len() as u64).saturating_mul(2),
        thread_cpu_us: cpu_end.saturating_sub(cpu_start),
        elapsed_qpc_ticks: qpc_end
            .checked_duration_since(qpc_start)
            .map_err(|error| format!("API group QPC ordering failed: {error}"))?
            .as_u64(),
        p50_qpc_ticks: quantile(50),
        p95_qpc_ticks: quantile(95),
        p99_qpc_ticks: quantile(99),
        max_qpc_ticks: sorted.last().copied(),
        raw_qpc_ticks: raw,
    })
}

fn main() -> Result<(), String> {
    let frequency = qpc_frequency_checked().map_err(|error| format!("QPC frequency: {error:?}"))?;
    let clock = QpcClock::initialize().map_err(|error| format!("QPC clock: {error:?}"))?;
    let mut cases = Vec::new();
    let geometries = [
        Geometry::Repeat {
            interval_us: HOLD_US,
            late_by_us: 0,
        },
        Geometry::Repeat {
            interval_us: HOLD_US + 1_000,
            late_by_us: 0,
        },
        Geometry::Repeat {
            interval_us: 100_000,
            late_by_us: 0,
        },
        Geometry::Repeat {
            interval_us: HOLD_US,
            late_by_us: 2_000,
        },
        Geometry::Mixed,
    ];
    for generations in GENERATION_COUNTS {
        for width in WIDTHS {
            for geometry in geometries {
                if matches!(geometry, Geometry::Mixed) && width != 1 {
                    continue;
                }
                let report = run_case(clock, generations, width, geometry)?;
                black_box(report.evaluations);
                cases.push(report);
            }
            cases.push(run_long_idle_case(clock, generations, width)?);
        }
    }
    let modifier_probe = input::TrackedKeyState::new();
    let api_groups = [
        run_api_group(clock, "qpc_clock_now", || {
            black_box(clock.now().expect("QPC read"));
        })?,
        run_api_group(clock, "get_foreground_window_only", || {
            black_box(focus::current_foreground_window_for_benchmark());
        })?,
        run_api_group(clock, "five_modifier_state_queries_discarded", || {
            black_box(modifier_probe.observe_modifiers_before_down());
        })?,
    ];
    let case_json = cases
        .iter()
        .map(CaseReport::json)
        .collect::<Vec<_>>()
        .join(",");
    let api_json = api_groups
        .iter()
        .map(ApiReport::json)
        .collect::<Vec<_>>()
        .join(",");
    let report = format!(
        concat!(
            "{{\"schema_version\":1,\"benchmark\":\"wp1_nonphysical_matrix\",",
            "\"source_scope\":\"existing DispatchExecutor + test-support Win32 read-only API probes\",",
            "\"qpc_frequency_hz\":{},",
            "\"thread_cpu_units\":\"microseconds via GetThreadTimes; benchmark thread only\",",
            "\"timing_probe\":\"QPC around each operation; two added QPC reads per sample, reported per row\",",
            "\"allocations\":\"not counted here; use unchanged rt_dispatch_no_alloc oracle\",",
            "\"sendinput_calls\":0,",
            "\"foreground_target_identity\":\"not recorded; actual host foreground HWND is sampled only by the F1 helper\",",
            "\"api_probe_limits\":\"No project-owned foreground window was made active. F2-F6 actual-owner groups are not measured; do not infer them from these partial probes.\",",
            "\"cases\":[{}],\"api_groups\":[{}]}}"
        ),
        frequency, case_json, api_json,
    );
    println!("{report}");
    Ok(())
}
