//! Canonical onset-only chord plan and key registry for fixed-pulse dispatch.

use smallvec::SmallVec;

pub const MAX_KEYS: usize = 15;
/// Bitmask covering all 15 valid instrument key slots.
pub const ALL_KEYS_MASK: u16 = (1u16 << MAX_KEYS) - 1;
/// Combined capacity budget for retained schedule, plan and executor storage.
/// This is a calculated allocation bound, not a process RSS limit.
pub const MAX_RETAINED_DISPATCH_BYTES: usize = 512 * 1024 * 1024;

pub type GenerationId = u64;
pub type KeySlot = u8;

/// Derive a stable, collision-free generation identifier from `(chord_index, slot)`.
/// Returns `None` if `slot >= MAX_KEYS` or `chord_index` exceeds the packed range.
#[inline]
pub fn generation_id_for(chord_index: usize, slot: KeySlot) -> Option<GenerationId> {
    if usize::from(slot) >= MAX_KEYS {
        return None;
    }
    let packed_chord_index = u64::try_from(chord_index).ok()?.checked_mul(16)?;
    Some(packed_chord_index | u64::from(slot))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyRegistry {
    scan_codes: SmallVec<[u16; MAX_KEYS]>,
}

impl KeyRegistry {
    /// Store an allowlist whose nonempty, unique, at-most-15 scan codes were
    /// validated by the planner. Their input order defines the stable slots.
    pub(crate) fn from_validated_scan_codes(scan_codes: &[u16]) -> Self {
        debug_assert!(!scan_codes.is_empty() && scan_codes.len() <= MAX_KEYS);
        debug_assert!(
            scan_codes
                .iter()
                .enumerate()
                .all(|(index, code)| !scan_codes[..index].contains(code))
        );
        Self {
            scan_codes: SmallVec::from_slice(scan_codes),
        }
    }

    pub fn slot_for(&self, scan_code: u16) -> Option<KeySlot> {
        self.scan_codes
            .iter()
            .position(|&code| code == scan_code)
            .map(|position| position as KeySlot)
    }

    pub fn scan_code_for(&self, slot: KeySlot) -> Option<u16> {
        self.scan_codes.get(slot as usize).copied()
    }

    pub fn scan_codes(&self) -> &[u16] {
        &self.scan_codes
    }

    pub fn len(&self) -> usize {
        self.scan_codes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.scan_codes.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_ids_preserve_valid_packing_and_reject_invalid_slots() {
        assert_eq!(generation_id_for(0, 0), Some(0));
        assert_eq!(generation_id_for(0, 14), Some(14));
        assert_eq!(generation_id_for(1, 0), Some(16));
        assert_eq!(generation_id_for(1, 14), Some(30));
        assert_eq!(generation_id_for(17, 3), Some(275));
        assert_eq!(generation_id_for(0, 15), None);
        assert_eq!(generation_id_for(0, u8::MAX), None);

        let adjacent_chord_ids = [
            generation_id_for(9, 14).expect("valid final slot"),
            generation_id_for(10, 0).expect("valid first slot of next chord"),
        ];
        assert_ne!(adjacent_chord_ids[0], adjacent_chord_ids[1]);
    }

    #[test]
    fn generation_ids_reject_the_first_unrepresentable_packed_index() {
        let production_last_index = crate::plan::MAX_CHORDS - 1;
        assert!(generation_id_for(production_last_index, 0).is_some());
        assert!(generation_id_for(production_last_index, 14).is_some());

        if let Ok(max_packable_index) = usize::try_from(u64::MAX >> 4) {
            assert_eq!(
                generation_id_for(max_packable_index, 14),
                Some(u64::MAX - 1)
            );

            let first_unrepresentable_u64 = (u64::MAX >> 4) + 1;
            if let Ok(first_unrepresentable_index) = usize::try_from(first_unrepresentable_u64) {
                assert_eq!(generation_id_for(first_unrepresentable_index, 0), None);
            }
        } else {
            let largest_usize_index = usize::MAX;
            let packed = u64::try_from(largest_usize_index)
                .expect("32-bit usize fits in u64")
                .checked_mul(16)
                .expect("32-bit usize fits packed range");
            assert_eq!(
                generation_id_for(largest_usize_index, 14),
                Some(packed | 14)
            );
        }

        #[cfg(target_pointer_width = "64")]
        {
            assert_eq!(generation_id_for(1usize << 60, 0), None);
            assert_eq!(generation_id_for(0, 0), Some(0));
        }
    }

    #[test]
    fn validated_registry_preserves_all_fifteen_slots_without_spilling() {
        let allowed = [
            0x30, 0x15, 0x2a, 0x16, 0x24, 0x19, 0x2c, 0x18, 0x28, 0x1d, 0x22, 0x17, 0x2e, 0x1a,
            0x26,
        ];
        let registry = KeyRegistry::from_validated_scan_codes(&allowed);

        assert_eq!(registry.scan_codes.as_slice(), &allowed);
        assert!(!registry.scan_codes.spilled());
        for (index, &scan_code) in allowed.iter().enumerate() {
            let slot = index as KeySlot;
            assert_eq!(registry.slot_for(scan_code), Some(slot));
            assert_eq!(registry.scan_code_for(slot), Some(scan_code));
        }
        assert_eq!(registry.slot_for(allowed[MAX_KEYS - 1]), Some(14));
    }
}

/// One authored musical onset group supplied to the onset-plan builder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnsetChordInput {
    pub source_action_index: u32,
    pub scheduled_us: u64,
    pub scan_codes: SmallVec<[u16; 4]>,
}

/// One validated immutable onset chord in the microsecond timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnsetChord {
    pub chord_index: usize,
    pub scheduled_us: u64,
    pub key_mask: u16,
    pub source_action_index: u32,
}

impl OnsetChord {
    #[inline]
    pub const fn key_count(self) -> usize {
        self.key_mask.count_ones() as usize
    }
}

/// Calculated capacity for overlapping plan-build allocations. This is not
/// a complete application/process peak and excludes allocator metadata and
/// unrelated caller allocations not supplied to the builder.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompileMemoryMetrics {
    pub caller_retained_capacity_bytes: usize,
    pub input_capacity_bytes: usize,
    pub temporary_capacity_bytes: usize,
    pub schedule_capacity_bytes: usize,
    pub phase_peak_capacity_bytes: usize,
}

/// Capacity-based storage report for the canonical onset plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnsetPlanMemoryMetrics {
    pub chords_capacity: usize,
    pub heap_payload_bytes: usize,
    pub struct_bytes: usize,
    pub compile_memory: CompileMemoryMetrics,
}

/// Validated, immutable onset-only chord plan in the microsecond domain.
///
/// Fields are crate-private so external callers cannot forge or mutate a plan
/// after validation; construct via `sky_dispatch_core::plan::build_onset_plan*`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnsetPlan {
    pub(crate) chords: Vec<OnsetChord>,
    pub(crate) generation_count: u64,
    pub(crate) key_registry: KeyRegistry,
    pub(crate) hold_us: u64,
    pub(crate) schedule_end_offset_us: u64,
    /// Build-phase capacity accounting carried into QPC preparation and startup admission.
    pub(crate) compile_memory: CompileMemoryMetrics,
}

impl OnsetPlan {
    /// Calculate retained vector capacities.
    pub fn memory_metrics(&self) -> Result<OnsetPlanMemoryMetrics, String> {
        let heap_payload_bytes = self
            .chords
            .capacity()
            .checked_mul(std::mem::size_of::<OnsetChord>())
            .ok_or_else(|| "onset plan chord capacity size overflow".to_string())?;
        Ok(OnsetPlanMemoryMetrics {
            chords_capacity: self.chords.capacity(),
            heap_payload_bytes,
            struct_bytes: std::mem::size_of::<Self>(),
            compile_memory: self.compile_memory,
        })
    }

    #[inline]
    pub fn chords(&self) -> &[OnsetChord] {
        &self.chords
    }

    #[inline]
    pub const fn generation_count(&self) -> u64 {
        self.generation_count
    }

    #[inline]
    pub fn key_registry(&self) -> &KeyRegistry {
        &self.key_registry
    }

    #[inline]
    pub const fn schedule_end_offset_us(&self) -> u64 {
        self.schedule_end_offset_us
    }

    #[inline]
    pub const fn hold_us(&self) -> u64 {
        self.hold_us
    }

    #[inline]
    pub const fn compile_memory(&self) -> CompileMemoryMetrics {
        self.compile_memory
    }

    /// Bitmask of valid key slots registered in `key_registry`.
    #[inline]
    pub fn allowed_key_mask(&self) -> u16 {
        let count = self.key_registry.len().min(MAX_KEYS);
        if count == 0 { 0 } else { (1u16 << count) - 1 }
    }

    /// Extend the plan's schedule end offset for explicit trailing-idle tests.
    /// Rejects any offset shorter than the plan's existing end offset.
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_trailing_end_offset_us(mut self, end_offset_us: u64) -> Result<Self, String> {
        if end_offset_us < self.schedule_end_offset_us {
            return Err(format!(
                "trailing end offset {end_offset_us}us precedes final pulse end {}us",
                self.schedule_end_offset_us
            ));
        }
        self.schedule_end_offset_us = end_offset_us;
        Ok(self)
    }
}
