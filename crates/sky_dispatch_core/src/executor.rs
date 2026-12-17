//! Bounded 15-slot completion-anchored pulse executor.
//!
//! Manages exact musical onset ordering, intact chord admission, independent
//! per-key completion-anchored release eligibility (`completion_qpc + H_ticks`),
//! Up-before-Down packet combining for disjoint masks, and checked generation
//! lifecycle accounting with zero heap allocation on healthy dispatch.

use smallvec::SmallVec;
use std::num::NonZeroU64;

use crate::accounting::{GenerationAccounting, GenerationCounters};
use crate::model::{
    ALL_KEYS_MASK, GenerationId, KeyRegistry, KeySlot, MAX_KEYS, MAX_RETAINED_DISPATCH_BYTES,
    OnsetPlan, generation_id_for,
};
use crate::time::{DurationTicks, QpcTicks, TimeArithmeticError, TimelineTicks};

mod memory;
pub use memory::MAX_EXECUTOR_BYTES;
pub(crate) use memory::checked_executor_storage_bytes;
use memory::reserve_executor_chords;

#[cfg(any(test, feature = "test-support"))]
std::thread_local! {
    static SCHEDULER_EVALUATION_COUNT: std::cell::Cell<u64> = const {
        std::cell::Cell::new(0)
    };
}

#[cfg(any(test, feature = "test-support"))]
pub fn reset_scheduler_evaluation_count_for_test() {
    SCHEDULER_EVALUATION_COUNT.with(|count| count.set(0));
}

#[cfg(any(test, feature = "test-support"))]
pub fn scheduler_evaluation_count_for_test() -> u64 {
    SCHEDULER_EVALUATION_COUNT.with(std::cell::Cell::get)
}

pub const EXECUTOR_BUILD_CHECKPOINT_INTERVAL: usize = 4096;

/// One immutable onset chord materialized in the QPC timeline domain.
///
/// `nominal_up_offset_ticks` is precomputed once during preparation from
/// `ceil((onset_us + hold_us) * qpc_frequency_hz / 1_000_000)` and is
/// diagnostic only (separate from `onset_ticks + hold_ticks`, which can differ
/// by 1 tick at non-integral QPC frequencies).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreparedChord {
    pub chord_index: usize,
    pub onset_ticks: TimelineTicks,
    pub nominal_up_offset_ticks: TimelineTicks,
    pub key_mask: u16,
    pub source_action_index: u32,
}

impl PreparedChord {
    #[inline]
    pub const fn key_count(self) -> usize {
        self.key_mask.count_ones() as usize
    }
}

/// Absolute-QPC decision made by the production scheduler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchDecision {
    /// Ready physical packet to prepare and send. This contains only the
    /// authoritative execution identity and eligibility floors; optional
    /// attribution is projected separately.
    Send(DispatchSendIntent),
    /// No physical work ready; wait until the specified deadline.
    Wait { deadline_qpc: QpcTicks },
    /// All onset chords sent, all slots released, and timeline end offset reached.
    Finished,
}

/// Minimal authoritative intent for one selected physical Send.
///
/// Values can only be constructed by the executor selector, which keeps the
/// direction identity and its actual eligibility floor paired. In
/// particular, nominal Up attribution is not part of send eligibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DispatchSendIntent {
    up_mask: u16,
    up_not_before_qpc: Option<QpcTicks>,
    down_chord: Option<PreparedChord>,
    down_authored_qpc: Option<QpcTicks>,
}

impl DispatchSendIntent {
    #[inline]
    pub const fn up_mask(self) -> u16 {
        self.up_mask
    }

    #[inline]
    pub const fn up_not_before_qpc(self) -> Option<QpcTicks> {
        self.up_not_before_qpc
    }

    #[inline]
    pub const fn down_chord(self) -> Option<PreparedChord> {
        self.down_chord
    }

    #[inline]
    pub const fn down_authored_qpc(self) -> Option<QpcTicks> {
        self.down_authored_qpc
    }

    /// Return the already-selected Up prefix of a Mixed intent. No chord is
    /// reselected and the existing authoritative Up floor is retained.
    #[inline]
    pub const fn up_prefix(self) -> Option<Self> {
        if self.up_mask == 0 || self.up_not_before_qpc.is_none() {
            return None;
        }
        Some(Self {
            up_mask: self.up_mask,
            up_not_before_qpc: self.up_not_before_qpc,
            down_chord: None,
            down_authored_qpc: None,
        })
    }

    #[inline]
    pub fn packet_not_before_qpc(self) -> QpcTicks {
        match (self.up_not_before_qpc, self.down_authored_qpc) {
            (Some(up), Some(down)) => up.max(down),
            (Some(up), None) => up,
            (None, Some(down)) => down,
            (None, None) => unreachable!("a Send intent has an Up or Down direction"),
        }
    }
}

/// Optional diagnostic evidence projected from an already selected Send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DispatchSendDiagnostics {
    pub timing_window: DispatchTimingWindow,
    pub up_summary: Option<UpSlotTimingSummary>,
}

/// Structural contradictions are distinct from optional nominal timing
/// arithmetic loss. Production may omit the latter after a send, but must
/// reconcile and terminate if the selected intent no longer matches the
/// executor state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DispatchSendDiagnosticsError {
    Structural(String),
    NominalTiming(TimeArithmeticError),
}

impl std::fmt::Display for DispatchSendDiagnosticsError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Structural(error) => {
                write!(formatter, "structural Send attribution error: {error}")
            }
            Self::NominalTiming(error) => {
                write!(formatter, "nominal Send timing unavailable: {error}")
            }
        }
    }
}

impl std::error::Error for DispatchSendDiagnosticsError {}

/// Scheduler-owned absolute QPC eligibility evidence for one physical packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DispatchTimingWindow {
    /// Authored onset target (for Down) or diagnostic nominal release (`epoch + onset + H`, for Up).
    pub authored_target_qpc: QpcTicks,
    /// Authoritative completion-anchored release floor for due Ups (`max(completion + H)`), if any.
    pub musical_up_not_before_qpc: Option<QpcTicks>,
    /// Authoritative Down eligibility floor (`epoch + onset`), if any.
    pub down_not_before_qpc: Option<QpcTicks>,
    /// Combined execution floor from the selected Up floor and Down target.
    pub packet_not_before_qpc: QpcTicks,
    /// Bitmask of due Up slots whose completion-anchored floor exceeds their diagnostic nominal Up.
    pub hold_floor_mask: u16,
}

/// Measured memory footprint of the `DispatchExecutor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExecutorMemoryMetrics {
    pub chord_count: usize,
    pub chord_capacity: usize,
    pub chord_heap_bytes: usize,
    pub struct_bytes: usize,
    pub total_bytes: usize,
}

/// Capacity evidence for an immutable prepared dispatch plan and its
/// overlapping construction phase. Values describe allocated capacities,
/// not process RSS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreparedDispatchMemoryMetrics {
    pub chord_count: usize,
    pub chord_capacity: usize,
    pub generation_count: u64,
    pub plan_capacity_bytes: usize,
    pub overlapping_peak_capacity_bytes: usize,
}

/// Immutable, QPC-domain onset plan produced during Prepare.
/// Contains only the fixed chord array and metadata needed to initialize a
/// fresh session; cursor, active mask, deadlines, epoch, and transport state
/// are created separately by `DispatchExecutor::from_prepared_schedule`.
#[derive(Debug)]
pub struct PreparedDispatchSchedule {
    chords: Vec<PreparedChord>,
    schedule_end_offset_ticks: TimelineTicks,
    schedule_end_offset_us: u64,
    key_registry: KeyRegistry,
    total_generations: u64,
    qpc_frequency_hz: NonZeroU64,
    hold_us: u64,
    hold_ticks: DurationTicks,
    memory_metrics: PreparedDispatchMemoryMetrics,
}

/// Checked ceiling conversion from microseconds to QPC timeline ticks.
#[inline]
pub fn us_to_timeline_ticks_ceil(
    microseconds: u64,
    qpc_frequency_hz: NonZeroU64,
) -> Option<TimelineTicks> {
    let numerator = u128::from(microseconds)
        .checked_mul(u128::from(qpc_frequency_hz.get()))
        .and_then(|value| value.checked_add(999_999))?;
    u64::try_from(numerator / 1_000_000)
        .ok()
        .map(TimelineTicks::from_raw)
}

/// Checked ceiling conversion from microseconds to QPC duration ticks.
#[inline]
pub fn us_to_duration_ticks_ceil(
    microseconds: u64,
    qpc_frequency_hz: NonZeroU64,
) -> Option<DurationTicks> {
    us_to_timeline_ticks_ceil(microseconds, qpc_frequency_hz)
        .map(|ticks| DurationTicks::from_raw(ticks.as_u64()))
}

fn validate_and_build_prepared_chords(
    plan: &OnsetPlan,
    qpc_frequency_hz: NonZeroU64,
    hold_ticks: DurationTicks,
    mut checkpoint: impl FnMut() -> Result<(), String>,
) -> Result<Vec<PreparedChord>, String> {
    let allowed_mask = plan.allowed_key_mask();
    let chord_count = plan.chords.len();
    checked_executor_storage_bytes(chord_count)?;
    checkpoint()?;

    let mut chords = Vec::new();
    reserve_executor_chords(&mut chords, chord_count)?;

    let mut prev_scheduled_us: Option<u64> = None;
    let mut generation_sum = 0u64;
    let mut last_end_us = 0u64;

    for (index, chord) in plan.chords.iter().enumerate() {
        if index.is_multiple_of(EXECUTOR_BUILD_CHECKPOINT_INTERVAL) {
            checkpoint()?;
        }
        if chord.chord_index != index {
            return Err(format!(
                "onset chord index mismatch: expected {index}, got {}",
                chord.chord_index
            ));
        }
        if chord.key_mask == 0 || (chord.key_mask & !allowed_mask) != 0 {
            return Err(format!(
                "onset chord {} has invalid key mask {:#06x} for allowed mask {allowed_mask:#06x}",
                chord.chord_index, chord.key_mask
            ));
        }
        if let Some(prev) = prev_scheduled_us
            && chord.scheduled_us <= prev
        {
            return Err(format!(
                "onset chord {} timestamp {}us is not strictly increasing after {}us",
                chord.chord_index, chord.scheduled_us, prev
            ));
        }
        prev_scheduled_us = Some(chord.scheduled_us);
        generation_sum = generation_sum
            .checked_add(u64::from(chord.key_mask.count_ones()))
            .ok_or_else(|| "onset plan generation count overflow".to_string())?;
        last_end_us = chord
            .scheduled_us
            .checked_add(plan.hold_us)
            .ok_or_else(|| format!("onset chord {} nominal end overflow", chord.chord_index))?;

        let onset_ticks = us_to_timeline_ticks_ceil(chord.scheduled_us, qpc_frequency_hz)
            .ok_or_else(|| {
                format!(
                    "scheduled timestamp conversion failed for chord at {}us",
                    chord.scheduled_us
                )
            })?;
        // Prove both physical onset+hold and diagnostic nominal release fit in TimelineTicks,
        // and materialize exact nominal_up_offset_ticks once during preparation.
        onset_ticks
            .checked_add_duration(hold_ticks)
            .map_err(|error| format!("prepared hold-floor conversion overflow: {error}"))?;
        let nominal_up_offset_ticks = us_to_timeline_ticks_ceil(last_end_us, qpc_frequency_hz)
            .ok_or_else(|| {
                format!(
                    "nominal Up timestamp conversion failed for chord at {}us",
                    chord.scheduled_us
                )
            })?;

        chords.push(PreparedChord {
            chord_index: chord.chord_index,
            onset_ticks,
            nominal_up_offset_ticks,
            key_mask: chord.key_mask,
            source_action_index: chord.source_action_index,
        });
    }
    if generation_sum != plan.generation_count {
        return Err(format!(
            "onset plan generation count mismatch: metadata {} != sum {generation_sum}",
            plan.generation_count
        ));
    }
    if plan.schedule_end_offset_us < last_end_us {
        return Err(format!(
            "onset plan schedule_end_offset_us {}us precedes final pulse end {last_end_us}us",
            plan.schedule_end_offset_us
        ));
    }
    Ok(chords)
}

impl PreparedDispatchSchedule {
    /// Materialize a validated `OnsetPlan` into the immutable QPC-relative
    /// representation used by a later session. Uses checked ceiling conversion
    /// identical to `QpcClock::timeline_from_us`.
    pub fn prepare(
        plan: &OnsetPlan,
        qpc_frequency_hz: NonZeroU64,
        caller_retained_capacity_bytes: usize,
    ) -> Result<Self, String> {
        Self::prepare_with_cancellation(
            plan,
            qpc_frequency_hz,
            caller_retained_capacity_bytes,
            || Ok(()),
        )
    }

    /// Cancellable form used by the desktop Prepare path and startup admission.
    pub fn prepare_with_cancellation(
        plan: &OnsetPlan,
        qpc_frequency_hz: NonZeroU64,
        caller_retained_capacity_bytes: usize,
        mut checkpoint: impl FnMut() -> Result<(), String>,
    ) -> Result<Self, String> {
        checkpoint()?;
        if plan.key_registry.len() > MAX_KEYS {
            return Err(format!(
                "onset plan key registry exceeds {MAX_KEYS} slots ({})",
                plan.key_registry.len()
            ));
        }
        let hold_ticks = us_to_duration_ticks_ceil(plan.hold_us, qpc_frequency_hz)
            .ok_or_else(|| "prepared hold-floor conversion overflow".to_string())?;
        let schedule_end_offset_ticks =
            us_to_timeline_ticks_ceil(plan.schedule_end_offset_us, qpc_frequency_hz)
                .ok_or_else(|| "schedule end offset timestamp conversion overflow".to_string())?;

        // Preflight combined retained capacity BEFORE reserving prepared chord storage.
        let plan_memory = plan.memory_metrics()?;
        let source_plan_bytes = plan_memory
            .heap_payload_bytes
            .checked_add(plan_memory.struct_bytes)
            .ok_or_else(|| "onset plan capacity overflow".to_string())?;
        let estimated_chord_bytes = checked_executor_storage_bytes(plan.chords.len())?;
        let estimated_plan_bytes = estimated_chord_bytes
            .checked_add(std::mem::size_of::<Self>())
            .ok_or_else(|| "prepared plan capacity overflow".to_string())?;
        let preflight_overlapping_bytes = caller_retained_capacity_bytes
            .checked_add(source_plan_bytes)
            .and_then(|bytes| bytes.checked_add(estimated_plan_bytes))
            .ok_or_else(|| "prepared startup capacity overflow".to_string())?
            .max(plan.compile_memory.phase_peak_capacity_bytes);
        if preflight_overlapping_bytes > MAX_RETAINED_DISPATCH_BYTES {
            return Err(format!(
                "prepared playback preflight capacity ({preflight_overlapping_bytes} bytes) exceeds the {} byte retained-dispatch budget",
                MAX_RETAINED_DISPATCH_BYTES
            ));
        }

        let chords = validate_and_build_prepared_chords(
            plan,
            qpc_frequency_hz,
            hold_ticks,
            &mut checkpoint,
        )?;
        checkpoint()?;

        // Postcheck actual reserved capacity after materialization.
        let chord_bytes = chords
            .capacity()
            .checked_mul(std::mem::size_of::<PreparedChord>())
            .ok_or_else(|| "prepared chord capacity overflow".to_string())?;
        let plan_capacity_bytes = chord_bytes
            .checked_add(std::mem::size_of::<Self>())
            .ok_or_else(|| "prepared plan capacity overflow".to_string())?;
        let overlapping_peak_capacity_bytes = caller_retained_capacity_bytes
            .checked_add(source_plan_bytes)
            .and_then(|bytes| bytes.checked_add(plan_capacity_bytes))
            .ok_or_else(|| "prepared startup capacity overflow".to_string())?
            .max(plan.compile_memory.phase_peak_capacity_bytes);
        if overlapping_peak_capacity_bytes > MAX_RETAINED_DISPATCH_BYTES {
            return Err(format!(
                "prepared playback capacity ({overlapping_peak_capacity_bytes} bytes) exceeds the {} byte retained-dispatch budget",
                MAX_RETAINED_DISPATCH_BYTES
            ));
        }

        let memory_metrics = PreparedDispatchMemoryMetrics {
            chord_count: chords.len(),
            chord_capacity: chords.capacity(),
            generation_count: plan.generation_count,
            plan_capacity_bytes,
            overlapping_peak_capacity_bytes,
        };
        Ok(Self {
            chords,
            schedule_end_offset_ticks,
            schedule_end_offset_us: plan.schedule_end_offset_us,
            key_registry: plan.key_registry.clone(),
            total_generations: plan.generation_count,
            qpc_frequency_hz,
            hold_us: plan.hold_us,
            hold_ticks,
            memory_metrics,
        })
    }

    pub fn is_compatible(&self, qpc_frequency_hz: NonZeroU64, min_hold_us: u64) -> bool {
        self.qpc_frequency_hz == qpc_frequency_hz && self.hold_us == min_hold_us
    }

    pub fn key_registry(&self) -> &KeyRegistry {
        &self.key_registry
    }

    pub fn qpc_frequency_hz(&self) -> NonZeroU64 {
        self.qpc_frequency_hz
    }

    pub fn min_hold_us(&self) -> u64 {
        self.hold_us
    }

    pub fn hold_ticks(&self) -> DurationTicks {
        self.hold_ticks
    }

    pub fn total_us(&self) -> u64 {
        self.schedule_end_offset_us
    }

    pub fn generation_count(&self) -> u64 {
        self.total_generations
    }

    pub fn chord_count(&self) -> usize {
        self.chords.len()
    }

    pub fn has_down(&self) -> bool {
        !self.chords.is_empty()
    }

    pub fn memory_metrics(&self) -> PreparedDispatchMemoryMetrics {
        self.memory_metrics
    }

    pub fn schedule_end_offset_us(&self) -> u64 {
        self.schedule_end_offset_us
    }
}

/// Diagnostic timing and attribution for an active key slot being released.
/// `nominal_up_offset_ticks` is precomputed once during preparation from
/// `ceil((onset_us + hold_us) * f / 1e6)` and is diagnostic only — it is
/// never an execution gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UpSlotTiming {
    pub slot: u8,
    pub scan_code: u16,
    pub source_action_index: u32,
    pub nominal_up_offset_ticks: TimelineTicks,
    pub release_not_before_qpc: QpcTicks,
}

impl UpSlotTiming {
    pub const EMPTY: Self = Self {
        slot: 0xFF,
        scan_code: 0,
        source_action_index: 0,
        nominal_up_offset_ticks: TimelineTicks::ZERO,
        release_not_before_qpc: QpcTicks::ZERO,
    };
}

/// Compact timing data needed to prepare an Up packet when per-slot observer
/// attribution is disabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpSlotTimingSummary {
    pub slot_count: u8,
    pub first_source_action_index: u32,
    pub authored_target_qpc: QpcTicks,
    pub musical_up_not_before_qpc: QpcTicks,
    pub hold_floor_mask: u16,
}

/// One checked projection of packet-level and per-slot diagnostic evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DispatchSendDiagnosticCapture {
    pub send: DispatchSendDiagnostics,
    pub up_slot_timings: SmallVec<[UpSlotTiming; MAX_KEYS]>,
}

/// Compact checked attribution for one selected Send, produced by the same
/// single Up-slot traversal that validates structure.
///
/// The outer `Result` reports structural contradictions. `timing` is `Err`
/// only when nominal Up arithmetic is unrepresentable, in which case the
/// checked `up_source_action_index` (first selected slot in slot order) stays
/// available to the caller without building per-slot detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DispatchSendAttribution {
    pub timing: Result<DispatchSendDiagnostics, TimeArithmeticError>,
    pub up_source_action_index: Option<u32>,
}

/// Aggregate evidence accumulated in one checked Up-slot traversal.
#[derive(Debug, Clone, Copy, Default)]
struct CheckedUpAttribution {
    slot_count: u8,
    first_source_action_index: Option<u32>,
    up_floor_qpc: Option<QpcTicks>,
    nominal_min_qpc: Option<QpcTicks>,
    nominal_error: Option<TimeArithmeticError>,
    hold_floor_mask: u16,
}

/// Bounded 15-slot completion-anchored pulse executor.
#[derive(Debug, Clone)]
pub struct DispatchExecutor {
    chords: Vec<PreparedChord>,
    schedule_end_offset_ticks: TimelineTicks,
    schedule_end_offset_us: u64,
    key_registry: KeyRegistry,
    cursor: usize,
    active_mask: u16,
    release_not_before_qpc: [QpcTicks; MAX_KEYS],
    /// Compact per-slot origin index into immutable `chords` while active;
    /// cleared to `0` when inactive. Validity is gated by `active_mask`.
    active_slot_chord_index: [usize; MAX_KEYS],
    hold_ticks: DurationTicks,
    verified_cleanup_seen: bool,
    counters: GenerationCounters,
    total_generations: u64,
    activated_generations: u64,
}

impl DispatchExecutor {
    /// Bound the capacity-backed storage required to create an executor for a
    /// validated onset plan without allocating it.
    pub fn estimated_memory_bytes(plan: &OnsetPlan) -> Result<usize, String> {
        checked_executor_storage_bytes(plan.chords.len())?
            .checked_add(std::mem::size_of::<Self>())
            .ok_or_else(|| "executor total memory size overflow".to_string())
    }

    /// Create fresh mutable session state from a plan prepared before Arm.
    /// The chord vector is moved without rebuilding or reallocating.
    pub fn from_prepared_schedule(plan: PreparedDispatchSchedule) -> Self {
        let PreparedDispatchSchedule {
            chords,
            schedule_end_offset_ticks,
            schedule_end_offset_us,
            key_registry,
            total_generations,
            hold_ticks,
            ..
        } = plan;
        Self {
            chords,
            schedule_end_offset_ticks,
            schedule_end_offset_us,
            key_registry,
            cursor: 0,
            active_mask: 0,
            release_not_before_qpc: [QpcTicks::ZERO; MAX_KEYS],
            active_slot_chord_index: [0; MAX_KEYS],
            hold_ticks,
            verified_cleanup_seen: false,
            counters: GenerationCounters::default(),
            total_generations,
            activated_generations: 0,
        }
    }

    /// Return measured memory metrics for this executor instance.
    pub fn memory_metrics(&self) -> ExecutorMemoryMetrics {
        self.try_memory_metrics()
            .expect("allocated executor memory must fit its checked storage budget")
    }

    pub fn try_memory_metrics(&self) -> Result<ExecutorMemoryMetrics, String> {
        let chord_heap_bytes = checked_executor_storage_bytes(self.chords.capacity())?;
        let struct_bytes = std::mem::size_of::<Self>();
        let total_bytes = chord_heap_bytes
            .checked_add(struct_bytes)
            .ok_or_else(|| "executor total memory size overflow".to_string())?;
        Ok(ExecutorMemoryMetrics {
            chord_count: self.chords.len(),
            chord_capacity: self.chords.capacity(),
            chord_heap_bytes,
            struct_bytes,
            total_bytes,
        })
    }

    /// Single checked traversal over the selected active Up slots in ascending
    /// slot order. Structural slot, registry, and source-chord ownership
    /// contradictions fail immediately; nominal Up arithmetic errors are
    /// recorded so every later structural check still runs before the caller
    /// observes a timing unavailable result.
    fn scan_checked_up_slots(
        &self,
        up_mask: u16,
        epoch_qpc: Option<QpcTicks>,
        mut on_slot: impl FnMut(UpSlotTiming),
    ) -> Result<CheckedUpAttribution, String> {
        let mut aggregate = CheckedUpAttribution::default();
        if up_mask == 0 {
            return Ok(aggregate);
        }
        if up_mask & !ALL_KEYS_MASK != 0 {
            return Err("Up attribution contains out-of-range slot bits".to_string());
        }
        let inactive = up_mask & !self.active_mask;
        if inactive != 0 {
            return Err(format!(
                "Up attribution selected inactive slot {}",
                inactive.trailing_zeros()
            ));
        }
        let mut remaining = up_mask;
        while remaining != 0 {
            let slot_idx = remaining.trailing_zeros() as usize;
            remaining &= remaining - 1;
            let scan_code = self
                .key_registry
                .scan_code_for(slot_idx as u8)
                .ok_or_else(|| format!("active Up slot {slot_idx} has no registered scan code"))?;
            let source_chord_index = self.active_slot_chord_index[slot_idx];
            let chord = self
                .chords
                .get(source_chord_index)
                .ok_or_else(|| format!("active Up slot {slot_idx} has no source chord"))?;
            if source_chord_index >= self.cursor || chord.chord_index != source_chord_index {
                return Err(format!(
                    "active Up slot {slot_idx} has an unowned source chord"
                ));
            }
            let slot_bit = 1u16 << slot_idx;
            if chord.key_mask & slot_bit == 0 {
                return Err(format!(
                    "active Up slot {slot_idx} source chord does not contain that slot"
                ));
            }
            let release_not_before_qpc = self.release_not_before_qpc[slot_idx];
            aggregate.slot_count += 1;
            aggregate
                .first_source_action_index
                .get_or_insert(chord.source_action_index);
            aggregate.up_floor_qpc = Some(
                aggregate
                    .up_floor_qpc
                    .map_or(release_not_before_qpc, |current| {
                        current.max(release_not_before_qpc)
                    }),
            );
            if let Some(epoch_qpc) = epoch_qpc
                && aggregate.nominal_error.is_none()
            {
                match epoch_qpc.checked_add_duration(DurationTicks::from_raw(
                    chord.nominal_up_offset_ticks.as_u64(),
                )) {
                    Ok(nominal_up_qpc) => {
                        aggregate.nominal_min_qpc = Some(
                            aggregate
                                .nominal_min_qpc
                                .map_or(nominal_up_qpc, |current| current.min(nominal_up_qpc)),
                        );
                        if release_not_before_qpc > nominal_up_qpc {
                            aggregate.hold_floor_mask |= slot_bit;
                        }
                    }
                    Err(error) => aggregate.nominal_error = Some(error),
                }
            }
            on_slot(UpSlotTiming {
                slot: slot_idx as u8,
                scan_code,
                source_action_index: chord.source_action_index,
                nominal_up_offset_ticks: chord.nominal_up_offset_ticks,
                release_not_before_qpc,
            });
        }
        Ok(aggregate)
    }

    /// Extract strict per-slot diagnostic Up metadata for the keys active in
    /// `up_mask`. Structural slot or registry inconsistencies are errors; the
    /// optional observer path must never turn them into fabricated samples.
    pub fn up_slot_timings(
        &self,
        up_mask: u16,
    ) -> Result<SmallVec<[UpSlotTiming; MAX_KEYS]>, String> {
        let mut timings = SmallVec::new();
        self.scan_checked_up_slots(up_mask, None, |timing| timings.push(timing))?;
        Ok(timings)
    }

    /// Return the checked first active Up slot's source action identity. Every
    /// selected slot is still structurally validated.
    pub fn first_up_source_action_index(&self, up_mask: u16) -> Result<Option<u32>, String> {
        self.scan_checked_up_slots(up_mask, None, |_| {})
            .map(|aggregate| aggregate.first_source_action_index)
    }

    /// Return the earliest completion-anchored release deadline among every
    /// active slot, including deadlines that are already due.
    pub fn earliest_active_up_due_qpc(&self) -> Option<QpcTicks> {
        let mut remaining = self.active_mask;
        let mut earliest: Option<QpcTicks> = None;
        while remaining != 0 {
            let slot_idx = remaining.trailing_zeros() as usize;
            remaining &= remaining - 1;
            let due = self.release_not_before_qpc[slot_idx];
            earliest = Some(earliest.map_or(due, |current| current.min(due)));
        }
        earliest
    }

    #[inline]
    pub fn chord_cursor(&self) -> usize {
        self.cursor
    }

    #[inline]
    pub fn down_chord_count(&self) -> usize {
        self.chords.len()
    }

    #[inline]
    pub fn total_chords(&self) -> usize {
        self.chords.len()
    }

    #[inline]
    pub fn remaining_chords(&self) -> usize {
        self.chords.len().saturating_sub(self.cursor)
    }

    #[inline]
    pub fn key_registry(&self) -> &KeyRegistry {
        &self.key_registry
    }

    #[inline]
    pub fn hold_ticks(&self) -> DurationTicks {
        self.hold_ticks
    }

    #[inline]
    pub fn active_mask(&self) -> u16 {
        self.active_mask
    }

    /// Return the completion-anchored release deadline for an active slot.
    #[inline]
    pub fn slot_release_not_before_qpc(&self, slot: KeySlot) -> Option<QpcTicks> {
        let idx = usize::from(slot);
        if idx >= MAX_KEYS || (self.active_mask & (1u16 << idx)) == 0 {
            return None;
        }
        Some(self.release_not_before_qpc[idx])
    }

    /// Return the derived stable generation identity for an active slot.
    #[inline]
    pub fn active_generation_for_slot(&self, slot: KeySlot) -> Option<GenerationId> {
        let idx = usize::from(slot);
        if idx >= MAX_KEYS || (self.active_mask & (1u16 << idx)) == 0 {
            return None;
        }
        generation_id_for(self.active_slot_chord_index[idx], slot)
    }

    /// Whether there is any pending or active physical work (chords remaining
    /// or active key slots held).
    #[inline]
    pub fn has_physical_work(&self) -> bool {
        self.remaining_chords() > 0 || self.active_mask != 0
    }

    #[inline]
    pub fn schedule_end_offset_ticks(&self) -> TimelineTicks {
        self.schedule_end_offset_ticks
    }

    #[inline]
    pub fn schedule_end_offset_us(&self) -> u64 {
        self.schedule_end_offset_us
    }

    #[inline]
    pub fn current_chord(&self) -> Option<PreparedChord> {
        self.chords.get(self.cursor).copied()
    }

    /// Read-only diagnostic projection of the authored timeline offset for a
    /// physical wait targeting `deadline_qpc`.
    ///
    /// Preserves the distinction between completion-anchored physical release
    /// eligibility (`release_not_before_qpc`) and diagnostic nominal release
    /// (`nominal_up_offset_ticks`) for observer wait-target error accounting.
    /// Does not affect scheduling eligibility, does not increment scheduler
    /// evaluation counters, and performs no heap allocation.
    pub fn wait_authored_target_ticks(
        &self,
        deadline_qpc: QpcTicks,
        epoch_qpc: QpcTicks,
    ) -> Result<TimelineTicks, TimeArithmeticError> {
        let mut authored_offset: Option<TimelineTicks> = None;

        let mut active = self.active_mask;
        while active != 0 {
            let slot_idx = active.trailing_zeros() as usize;
            let slot_bit = 1u16 << slot_idx;
            active &= !slot_bit;

            if self.release_not_before_qpc[slot_idx] <= deadline_qpc {
                let nominal =
                    self.chords[self.active_slot_chord_index[slot_idx]].nominal_up_offset_ticks;
                authored_offset = Some(authored_offset.map_or(nominal, |cur| cur.min(nominal)));
            }
        }

        if let Some(chord) = self.current_chord()
            && (chord.key_mask & self.active_mask) == 0
        {
            let authored_down_qpc = epoch_qpc
                .checked_add_duration(DurationTicks::from_raw(chord.onset_ticks.as_u64()))?;
            if authored_down_qpc <= deadline_qpc {
                authored_offset = Some(
                    authored_offset.map_or(chord.onset_ticks, |cur| cur.min(chord.onset_ticks)),
                );
            }
        }

        Ok(authored_offset.unwrap_or_else(|| {
            TimelineTicks::from_raw(deadline_qpc.as_u64().saturating_sub(epoch_qpc.as_u64()))
        }))
    }

    /// Pure eligibility selection step: evaluates active/due masks, next chord
    /// eligibility, the earliest independent wake deadline, and completion
    /// without performing diagnostic timing attribution. A blocked chord does
    /// not add a wake candidate; with no due send, the next active-slot Up is
    /// the wake that can make progress.
    fn select_at(
        &self,
        now_qpc: QpcTicks,
        epoch_qpc: QpcTicks,
    ) -> Result<DispatchDecision, TimeArithmeticError> {
        let mut up_ready_mask = 0u16;
        let mut earliest_future_up_due_qpc: Option<QpcTicks> = None;
        let mut up_not_before_qpc: Option<QpcTicks> = None;

        let mut active = self.active_mask;
        while active != 0 {
            let slot_idx = active.trailing_zeros() as usize;
            let slot_bit = 1u16 << slot_idx;
            active &= !slot_bit;

            let due = self.release_not_before_qpc[slot_idx];
            if now_qpc >= due {
                up_ready_mask |= slot_bit;
                up_not_before_qpc = Some(up_not_before_qpc.map_or(due, |value| value.max(due)));
            } else {
                earliest_future_up_due_qpc =
                    Some(earliest_future_up_due_qpc.map_or(due, |value| value.min(due)));
            }
        }

        let chord_opt = self.current_chord();
        let mut down_chord = None;
        let mut down_authored_qpc = None;
        let mut idle_down_wake_qpc = None;

        if let Some(chord) = chord_opt {
            let authored_down_qpc = epoch_qpc
                .checked_add_duration(DurationTicks::from_raw(chord.onset_ticks.as_u64()))?;
            if (chord.key_mask & self.active_mask) == 0 {
                if now_qpc >= authored_down_qpc {
                    down_chord = Some(chord);
                    down_authored_qpc = Some(authored_down_qpc);
                } else {
                    idle_down_wake_qpc = Some(authored_down_qpc);
                }
            }
        }

        if up_ready_mask != 0 || down_chord.is_some() {
            debug_assert_eq!(down_chord.is_some(), down_authored_qpc.is_some());
            debug_assert_eq!(up_ready_mask != 0, up_not_before_qpc.is_some());
            return Ok(DispatchDecision::Send(DispatchSendIntent {
                up_mask: up_ready_mask,
                up_not_before_qpc,
                down_chord,
                down_authored_qpc,
            }));
        }

        let mut earliest_wake = earliest_future_up_due_qpc;
        if let Some(down_wake) = idle_down_wake_qpc
            && earliest_wake.is_none_or(|earliest| down_wake < earliest)
        {
            earliest_wake = Some(down_wake);
        }

        if let Some(wake) = earliest_wake {
            Ok(DispatchDecision::Wait { deadline_qpc: wake })
        } else {
            let schedule_end_qpc = epoch_qpc.checked_add_duration(DurationTicks::from_raw(
                self.schedule_end_offset_ticks.as_u64(),
            ))?;
            if now_qpc < schedule_end_qpc {
                Ok(DispatchDecision::Wait {
                    deadline_qpc: schedule_end_qpc,
                })
            } else {
                Ok(DispatchDecision::Finished)
            }
        }
    }

    /// Project packet-level and optional Up-summary diagnostics from the
    /// checked aggregate produced by one Up-slot traversal.
    ///
    /// Only call with a structurally validated intent and an aggregate whose
    /// nominal Up arithmetic succeeded.
    fn project_checked_send_diagnostics(
        intent: DispatchSendIntent,
        aggregate: CheckedUpAttribution,
    ) -> DispatchSendDiagnostics {
        let up_authored_qpc = aggregate.nominal_min_qpc;
        let up_summary = up_authored_qpc.zip(intent.up_not_before_qpc).map(
            |(authored_target_qpc, musical_up_not_before_qpc)| UpSlotTimingSummary {
                slot_count: aggregate.slot_count,
                first_source_action_index: aggregate.first_source_action_index.unwrap_or_default(),
                authored_target_qpc,
                musical_up_not_before_qpc,
                hold_floor_mask: aggregate.hold_floor_mask,
            },
        );
        let authored_target_qpc = match (up_authored_qpc, intent.down_authored_qpc) {
            (Some(up), Some(down)) => up.min(down),
            (Some(up), None) => up,
            (None, Some(down)) => down,
            (None, None) => unreachable!("a send decision has an Up or Down direction"),
        };
        DispatchSendDiagnostics {
            timing_window: DispatchTimingWindow {
                authored_target_qpc,
                musical_up_not_before_qpc: intent.up_not_before_qpc,
                down_not_before_qpc: intent.down_authored_qpc,
                packet_not_before_qpc: intent.packet_not_before_qpc(),
                hold_floor_mask: aggregate.hold_floor_mask,
            },
            up_summary,
        }
    }

    /// Evaluate the current state at an absolute QPC time and decide the next action.
    ///
    /// - Musical Downs are eligible at `epoch_qpc + onset_ticks` only when ALL
    ///   slots in the next chord are currently idle (no early send, intact chord).
    /// - Active Ups are independently eligible at `release_not_before_qpc[slot]`
    ///   (`Down completion QPC + hold_ticks`), with no authored Up floor.
    /// - Disjoint due Ups and next Down combine into one packet (Up before Down).
    /// - If the current chord is blocked by active slots, its own lower bound
    ///   is `max(authored_down_qpc, latest blocking release)`, but it does not
    ///   determine the next wake. With no due send, Wait uses the earliest
    ///   future active-slot Up; only an entirely idle chord contributes its
    ///   authored deadline as a wake candidate.
    pub fn evaluate_at(
        &self,
        now_qpc: QpcTicks,
        epoch_qpc: QpcTicks,
    ) -> Result<DispatchDecision, TimeArithmeticError> {
        #[cfg(any(test, feature = "test-support"))]
        SCHEDULER_EVALUATION_COUNT.with(|count| count.set(count.get().saturating_add(1)));

        self.select_at(now_qpc, epoch_qpc)
    }

    fn validate_send_intent(
        &self,
        intent: DispatchSendIntent,
        epoch_qpc: QpcTicks,
        up_floor: Option<QpcTicks>,
    ) -> Result<(), String> {
        if up_floor != intent.up_not_before_qpc {
            return Err("selected Up floor disagrees with active-slot release floors".into());
        }

        match (intent.down_chord, intent.down_authored_qpc) {
            (Some(chord), Some(authored_qpc)) => {
                if chord.chord_index != self.cursor
                    || self.chords.get(self.cursor).copied() != Some(chord)
                {
                    return Err("selected Down intent no longer owns the scheduler cursor".into());
                }
                if chord.key_mask == 0 || chord.key_mask & !ALL_KEYS_MASK != 0 {
                    return Err("selected Down intent has an invalid slot mask".into());
                }
                if chord.key_mask & intent.up_mask != 0 {
                    return Err("selected Up and Down masks overlap".into());
                }
                let expected_authored_qpc = epoch_qpc
                    .checked_add_duration(DurationTicks::from_raw(chord.onset_ticks.as_u64()))
                    .map_err(|error| {
                        format!("selected Down floor is not representable: {error}")
                    })?;
                if authored_qpc != expected_authored_qpc {
                    return Err("selected Down floor disagrees with its authored onset".into());
                }
            }
            (None, None) => {}
            _ => return Err("selected Down identity and authored floor disagree".into()),
        }

        if intent.up_mask == 0 && intent.down_chord.is_none() {
            return Err("selected Send intent contains no direction".into());
        }
        Ok(())
    }

    /// Capture compact checked attribution for a selected Send without
    /// building per-slot detail. Production calls this after transport while
    /// the selected Up slots remain active; the Down-only case does not scan
    /// Up slots. Structural contradictions are returned on the outer `Err`,
    /// while nominal Up arithmetic loss is returned inside
    /// `DispatchSendAttribution::timing` together with the checked source
    /// identity.
    pub fn capture_send_attribution(
        &self,
        intent: DispatchSendIntent,
        epoch_qpc: QpcTicks,
    ) -> Result<DispatchSendAttribution, String> {
        let aggregate = self.scan_checked_up_slots(intent.up_mask, Some(epoch_qpc), |_| {})?;
        self.validate_send_intent(intent, epoch_qpc, aggregate.up_floor_qpc)?;
        let timing = match aggregate.nominal_error {
            Some(error) => Err(error),
            None => Ok(Self::project_checked_send_diagnostics(intent, aggregate)),
        };
        Ok(DispatchSendAttribution {
            timing,
            up_source_action_index: aggregate.first_source_action_index,
        })
    }

    /// Capture checked structural attribution and per-slot detail first, then
    /// project optional nominal QPC evidence from the same Up-slot traversal.
    /// Production uses `capture_send_attribution` after transport; the strict
    /// observer calls this before transport because it needs per-slot detail.
    pub fn capture_send_diagnostics(
        &self,
        intent: DispatchSendIntent,
        epoch_qpc: QpcTicks,
    ) -> Result<DispatchSendDiagnosticCapture, DispatchSendDiagnosticsError> {
        let mut up_slot_timings = SmallVec::new();
        let aggregate = self
            .scan_checked_up_slots(intent.up_mask, Some(epoch_qpc), |timing| {
                up_slot_timings.push(timing);
            })
            .map_err(DispatchSendDiagnosticsError::Structural)?;
        self.validate_send_intent(intent, epoch_qpc, aggregate.up_floor_qpc)
            .map_err(DispatchSendDiagnosticsError::Structural)?;
        if let Some(error) = aggregate.nominal_error {
            return Err(DispatchSendDiagnosticsError::NominalTiming(error));
        }
        Ok(DispatchSendDiagnosticCapture {
            send: Self::project_checked_send_diagnostics(intent, aggregate),
            up_slot_timings,
        })
    }

    /// Commit the result of a complete healthy `SendInput` transaction.
    /// All arithmetic and structural checks run before any state mutation.
    pub fn on_send_completed_at(
        &mut self,
        confirmed_up_mask: u16,
        confirmed_down_mask: u16,
        completion_qpc: QpcTicks,
    ) -> Result<(), String> {
        if confirmed_up_mask & confirmed_down_mask != 0 {
            return Err("confirmed packet has overlapping Up and Down masks".to_string());
        }
        if (confirmed_up_mask & !ALL_KEYS_MASK) != 0 || (confirmed_down_mask & !ALL_KEYS_MASK) != 0
        {
            return Err("confirmed packet contains out-of-range key slot".to_string());
        }
        let inactive_ups = confirmed_up_mask & !self.active_mask;
        if inactive_ups != 0 {
            let slot_idx = inactive_ups.trailing_zeros() as usize;
            return Err(format!("confirmed Up on inactive slot {slot_idx}"));
        }

        let new_up_floor = if confirmed_down_mask != 0 {
            Some(
                completion_qpc
                    .checked_add_duration(self.hold_ticks)
                    .map_err(|error| format!("Down completion H floor overflow: {error}"))?,
            )
        } else {
            None
        };

        let chord = if confirmed_down_mask != 0 {
            let chord =
                self.chords.get(self.cursor).copied().ok_or_else(|| {
                    "confirmed Down chord when chord cursor is exhausted".to_string()
                })?;
            if chord.key_mask != confirmed_down_mask {
                return Err(format!(
                    "confirmed Down mask {confirmed_down_mask:#06x} does not match chord mask {:#06x}",
                    chord.key_mask
                ));
            }
            let already_active = self.active_mask & confirmed_down_mask;
            if already_active != 0 {
                let slot_idx = already_active.trailing_zeros() as usize;
                return Err(format!(
                    "attempted to activate already active slot {slot_idx}"
                ));
            }
            Some(chord)
        } else {
            None
        };

        let next_released = self
            .counters
            .released
            .checked_add(u64::from(confirmed_up_mask.count_ones()))
            .ok_or("released counter overflow")?;
        let activated_count = chord.map_or(0, |chord| u64::from(chord.key_mask.count_ones()));
        let next_activated = self
            .activated_generations
            .checked_add(activated_count)
            .ok_or("activated counter overflow")?;
        if next_activated > self.total_generations {
            return Err("activated generation count exceeds compiled total".to_string());
        }
        let next_cursor = self
            .cursor
            .checked_add(usize::from(chord.is_some()))
            .ok_or("Down chord cursor overflow")?;

        // Commit atomically after all checks succeeded.
        let mut up_slots = confirmed_up_mask;
        while up_slots != 0 {
            let slot_idx = up_slots.trailing_zeros() as usize;
            up_slots &= up_slots - 1;
            self.release_not_before_qpc[slot_idx] = QpcTicks::ZERO;
            self.active_slot_chord_index[slot_idx] = 0;
        }
        self.active_mask &= !confirmed_up_mask;

        if let Some(chord) = chord {
            let release_deadline = new_up_floor.expect("Down commit computed release floor");
            let mut down_slots = chord.key_mask;
            while down_slots != 0 {
                let slot_idx = down_slots.trailing_zeros() as usize;
                down_slots &= down_slots - 1;
                self.release_not_before_qpc[slot_idx] = release_deadline;
                self.active_slot_chord_index[slot_idx] = chord.chord_index;
            }
            self.active_mask |= chord.key_mask;
        }

        self.counters.released = next_released;
        self.activated_generations = next_activated;
        self.cursor = next_cursor;
        Ok(())
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn on_send_completed(
        &mut self,
        confirmed_up_mask: u16,
        confirmed_down_mask: u16,
        completion_ticks: TimelineTicks,
    ) -> Result<(), String> {
        self.on_send_completed_at(
            confirmed_up_mask,
            confirmed_down_mask,
            QpcTicks::from_raw(completion_ticks.as_u64()),
        )
    }

    /// Check that cancelling all currently active generations would not overflow
    /// the cancelled counter.
    pub fn check_cleanup_overflow(&self) -> Result<(), String> {
        let active_count = u64::from(self.active_mask.count_ones());
        self.counters
            .cancelled
            .checked_add(active_count)
            .ok_or_else(|| "cancelled counter overflow during resumable cleanup".to_string())?;
        Ok(())
    }

    /// Apply verified resumable cleanup.
    ///
    /// Clears active musical owners in all 15 slots without physical replay and
    /// marks cancelled generations in accounting.
    pub fn on_verified_cleanup(&mut self) -> Result<u64, String> {
        let active_count = u64::from(self.active_mask.count_ones());
        let next_cancelled = self
            .counters
            .cancelled
            .checked_add(active_count)
            .ok_or("cancelled counter overflow")?;
        self.active_mask = 0;
        self.release_not_before_qpc.fill(QpcTicks::ZERO);
        self.active_slot_chord_index.fill(0);
        self.counters.cancelled = next_cancelled;
        self.verified_cleanup_seen = true;
        Ok(active_count)
    }

    /// Consume the current onset chord after an attempted packet was reconciled
    /// by verified safety cleanup. The attempted onset is cancelled once and
    /// never replayed.
    pub fn consume_attempted_down_after_verified_cleanup(
        &mut self,
        source_action_index: u32,
        down_mask: u16,
    ) -> Result<(), String> {
        if self.active_mask != 0 {
            return Err(
                "attempted Down cannot be consumed before active slots are cleaned up".into(),
            );
        }
        if !self.verified_cleanup_seen {
            return Err("attempted Down cannot be consumed without verified cleanup".into());
        }
        self.checked_attempted_down_cursor_transition(
            source_action_index,
            down_mask,
            "attempted Down",
        )
    }

    /// Consume a Down-only onset after one internally consistent raw-zero
    /// transport result. No completion QPC or cleanup barrier is created:
    /// unrelated active slots keep their existing H eligibility.
    pub fn consume_attempted_down_after_proven_raw_zero(
        &mut self,
        source_action_index: u32,
        down_mask: u16,
    ) -> Result<(), String> {
        if down_mask == 0 || self.active_mask & down_mask != 0 {
            return Err("proven-zero Down overlaps an active musical slot".into());
        }
        self.checked_attempted_down_cursor_transition(
            source_action_index,
            down_mask,
            "proven-zero Down",
        )
    }

    fn checked_attempted_down_cursor_transition(
        &mut self,
        source_action_index: u32,
        down_mask: u16,
        context: &'static str,
    ) -> Result<(), String> {
        let chord = self
            .current_chord()
            .ok_or_else(|| format!("{context} chord cursor is exhausted"))?;
        if chord.source_action_index != source_action_index || chord.key_mask != down_mask {
            return Err(format!(
                "{context} identity does not match current chord: source_action={} down_mask={:#06x}, current_source_action={} current_down_mask={:#06x}",
                source_action_index, down_mask, chord.source_action_index, chord.key_mask,
            ));
        }
        let next_cancelled = self
            .counters
            .cancelled
            .checked_add(u64::from(chord.key_mask.count_ones()))
            .ok_or_else(|| format!("cancelled counter overflow while consuming {context}"))?;
        let next_cursor = self
            .cursor
            .checked_add(1)
            .ok_or_else(|| format!("Down chord cursor overflow while consuming {context}"))?;
        self.counters.cancelled = next_cancelled;
        self.cursor = next_cursor;
        Ok(())
    }

    /// Cancel every remaining generation after the terminal cleanup attempt.
    /// Scheduled generations are included because terminal shutdown cannot resume.
    pub fn cancel_remaining_generations_for_terminal_shutdown(&mut self) -> Result<u64, String> {
        let accounting = self.accounting();
        let cancelled_count = accounting
            .active
            .checked_add(accounting.scheduled)
            .ok_or("terminal cancellation count overflow")?;
        let next_cancelled = self
            .counters
            .cancelled
            .checked_add(cancelled_count)
            .ok_or("terminal cancelled counter overflow")?;
        self.counters.cancelled = next_cancelled;
        self.active_mask = 0;
        self.release_not_before_qpc.fill(QpcTicks::ZERO);
        self.active_slot_chord_index.fill(0);
        Ok(cancelled_count)
    }

    /// Check the bounded scheduler state and generation lifecycle partition.
    pub fn check_invariants(&self) -> Result<(), String> {
        if self.cursor > self.chords.len() {
            return Err("scheduler chord cursor exceeds the prepared chord count".into());
        }
        if (self.active_mask & !ALL_KEYS_MASK) != 0 {
            return Err("scheduler active mask contains out-of-range key slot".into());
        }
        let mut active = self.active_mask;
        while active != 0 {
            let slot_idx = active.trailing_zeros() as usize;
            active &= active - 1;
            if self.active_slot_chord_index[slot_idx] >= self.chords.len() {
                return Err(format!(
                    "scheduler slot {slot_idx} references an out-of-range chord"
                ));
            }
        }
        let accounting = self.accounting();
        let accounted = accounting
            .scheduled
            .checked_add(accounting.active)
            .and_then(|count| count.checked_add(accounting.released))
            .and_then(|count| count.checked_add(accounting.dropped_conflict))
            .and_then(|count| count.checked_add(accounting.dropped_backend))
            .and_then(|count| count.checked_add(accounting.dropped_expired))
            .and_then(|count| count.checked_add(accounting.cancelled))
            .ok_or("scheduler lifecycle accounting overflow")?;
        if accounted != accounting.total {
            return Err(format!(
                "scheduler lifecycle accounting {accounted} does not match total {}",
                accounting.total
            ));
        }
        Ok(())
    }

    /// True when all chords have been dispatched, all slots are empty, and
    /// the musical timeline has reached `schedule_end_offset_ticks`.
    #[inline]
    pub fn is_finished(&self, now_ticks: TimelineTicks) -> bool {
        self.cursor >= self.chords.len()
            && self.active_mask == 0
            && now_ticks >= self.schedule_end_offset_ticks
    }

    pub fn is_finished_at(
        &self,
        now_qpc: QpcTicks,
        epoch_qpc: QpcTicks,
    ) -> Result<bool, TimeArithmeticError> {
        let end_qpc = epoch_qpc.checked_add_duration(DurationTicks::from_raw(
            self.schedule_end_offset_ticks.as_u64(),
        ))?;
        Ok(self.cursor >= self.chords.len() && self.active_mask == 0 && now_qpc >= end_qpc)
    }

    /// Snapshot current generation accounting.
    pub fn accounting(&self) -> GenerationAccounting {
        let active_count = u64::from(self.active_mask.count_ones());
        let terminal = self.counters.terminal_total();
        let scheduled = self
            .total_generations
            .checked_sub(active_count)
            .and_then(|count| count.checked_sub(terminal))
            .expect("scheduler lifecycle counters must remain valid");
        GenerationAccounting {
            total: self.total_generations,
            activated: self.activated_generations,
            scheduled,
            active: active_count,
            released: self.counters.released,
            dropped_conflict: self.counters.dropped_conflict,
            dropped_backend: self.counters.dropped_backend,
            dropped_expired: self.counters.dropped_expired,
            cancelled: self.counters.cancelled,
        }
    }

    /// Return compact generation status counts for terminal telemetry.
    pub fn generation_status_counts(&self) -> std::collections::HashMap<String, u64> {
        let accounting = self.accounting();
        [
            ("scheduled", accounting.scheduled),
            ("active", accounting.active),
            ("released", accounting.released),
            ("dropped_conflict", accounting.dropped_conflict),
            ("dropped_backend", accounting.dropped_backend),
            ("dropped_expired", accounting.dropped_expired),
            ("cancelled", accounting.cancelled),
        ]
        .into_iter()
        .map(|(status, count)| (status.to_string(), count))
        .collect()
    }
}

#[cfg(test)]
mod memory_tests;

#[cfg(test)]
mod absolute_tests;

#[cfg(test)]
mod scale_tests;

#[cfg(test)]
mod tests;
