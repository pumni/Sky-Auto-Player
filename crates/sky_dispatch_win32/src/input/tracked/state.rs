#[cfg(any(test, feature = "test-support"))]
use super::super::modifier_guard::observe_modifier_keys_with;
use super::super::modifier_guard::{ModifierKeyObservation, observe_current_modifier_keys};
#[cfg(any(test, feature = "test-support"))]
use super::super::outcome::{
    PacketRetryReason, PhysicalPacket, SendEvidence, SendTransactionOutcome, SendTransactionStatus,
};
#[cfg(any(test, feature = "test-support"))]
use super::super::physical::InstrumentPhysicalState;
use super::super::profile::MaterializedInstrumentKeyProfile;
use super::TrackedKeyState;
use crate::clock::QpcClock;
use crate::input::ReleaseOwnerProof;
use std::fmt;

impl fmt::Debug for TrackedKeyState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TrackedKeyState")
            .field("active_mask", &self.active_mask)
            .field("possibly_active_mask", &self.possibly_active_mask)
            .field("failed_release_mask", &self.failed_release_mask)
            .field("in_flight_mask", &self.in_flight_mask)
            .field("needs_probe_mask", &self.needs_probe_mask)
            .field("release_attempts_total", &self.release_attempts_total)
            .field("last_error", &self.last_error)
            .field("keys_dropped", &self.keys_dropped)
            .field("chord_split_events", &self.chord_split_events)
            .field("sendinput_partial_events", &self.sendinput_partial_events)
            .field(
                "sendinput_zero_progress_failures",
                &self.sendinput_zero_progress_failures,
            )
            .field("chords_rejected", &self.chords_rejected)
            .field("authored_keys_rejected", &self.authored_keys_rejected)
            .field(
                "keys_inserted_before_failure",
                &self.keys_inserted_before_failure,
            )
            .field("keys_rolled_back", &self.keys_rolled_back)
            .field("rollback_residue_keys", &self.rollback_residue_keys)
            .field("timing_error", &self.timing_error)
            .field("qpc_clock_configured", &self.qpc_clock.is_some())
            .finish()
    }
}

impl TrackedKeyState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reconstruct a terminal release journal for the one post-join recovery
    /// owner. Recovery accepts only a complete, disjoint residual and the
    /// original immutable process authority; it cannot bind a replacement
    /// target or infer a profile from the current layout.
    pub fn from_terminal_release_residual(
        profile: [super::super::profile::PhysicalKey; sky_dispatch_core::model::MAX_KEYS],
        owner: ReleaseOwnerProof,
        outstanding_mask: u16,
        needs_up_mask: u16,
        needs_probe_mask: u16,
    ) -> Result<Self, String> {
        let valid_mask = super::super::scan_code::FULL_INSTRUMENT_MASK;
        if outstanding_mask & !valid_mask != 0
            || needs_up_mask & !valid_mask != 0
            || needs_probe_mask & !valid_mask != 0
            || needs_up_mask & needs_probe_mask != 0
            || needs_up_mask | needs_probe_mask != outstanding_mask
        {
            return Err("terminal release residual masks are inconsistent".into());
        }
        let authority = owner.authority().ok_or_else(|| {
            "terminal release residual has no process identity authority".to_string()
        })?;
        let owner_pid = owner
            .owner_pid()
            .ok_or_else(|| "terminal release residual has no original owner PID".to_string())?;
        if owner.target_hwnd() == 0
            || owner.target_generation() == 0
            || owner_pid == 0
            || authority.identity().hwnd != owner.target_hwnd()
            || authority.identity().owner_pid != owner_pid
        {
            return Err(
                "terminal release residual origin proof is incomplete or inconsistent".into(),
            );
        }
        let validated = super::super::profile::InstrumentKeyProfile::try_from_spec(
            super::super::profile::InstrumentKeyProfileSpec { keys: profile },
        )
        .map_err(|error| format!("terminal release profile is invalid: {error}"))?;
        let mut state = Self::with_profile(
            super::super::profile::MaterializedInstrumentKeyProfile::from_validated(validated),
        );
        state.session_release_owner = Some(owner);
        state.failed_release_mask = needs_up_mask;
        state.needs_probe_mask = needs_probe_mask;
        Ok(state)
    }

    /// Return every key mask that still carries a release obligation.
    pub fn release_obligation_mask(&self) -> u16 {
        self.active_mask
            | self.possibly_active_mask
            | self.failed_release_mask
            | self.in_flight_mask
            | self.needs_probe_mask
    }

    pub fn needs_up_mask(&self) -> u16 {
        (self.active_mask
            | self.possibly_active_mask
            | self.failed_release_mask
            | self.in_flight_mask)
            & !self.needs_probe_mask
    }

    /// Return this worker's immutable owner proof for a tracked obligation.
    /// The proof belongs to the session, so every nonempty mask has the same
    /// provenance and no per-slot owner ledger is traversed or cloned.
    pub fn release_owner_proof_for_mask(
        &self,
        mask: u16,
    ) -> Result<Option<&ReleaseOwnerProof>, String> {
        if mask == 0 {
            return Ok(None);
        }
        if mask & !super::super::scan_code::FULL_INSTRUMENT_MASK != 0 {
            return Err("tracked release mask contains a non-instrument slot".into());
        }
        Ok(self.session_release_owner.as_ref())
    }

    pub fn session_release_owner_proof(&self) -> Option<&ReleaseOwnerProof> {
        self.session_release_owner.as_ref()
    }

    /// Clear only the conservative journal residue created by one proven
    /// raw-zero Down-only attempt. The caller must classify the sender result
    /// before using this; unrelated active or uncertain slots are preserved.
    pub fn clear_proven_raw_zero_down_attempt(&mut self, down_mask: u16) -> Result<(), String> {
        if down_mask == 0
            || self.in_flight_mask != down_mask
            || self.possibly_active_mask & down_mask != down_mask
            || self.active_mask & down_mask != 0
            || self.failed_release_mask & down_mask != 0
        {
            return Err(format!(
                "proven-zero Down journal is inconsistent: down={down_mask:#06x}, active={:#06x}, possible={:#06x}, failed={:#06x}, in_flight={:#06x}",
                self.active_mask,
                self.possibly_active_mask,
                self.failed_release_mask,
                self.in_flight_mask,
            ));
        }
        self.possibly_active_mask &= !down_mask;
        self.in_flight_mask &= !down_mask;
        Ok(())
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn forget_release_owner_proof_for_test(&mut self, mask: u16) {
        if mask != 0 {
            self.session_release_owner = None;
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_release_owner_proof_for_test(&mut self, mask: u16, proof: ReleaseOwnerProof) {
        if mask != 0 {
            self.bind_session_release_owner(proof)
                .expect("test session owner proof is immutable");
        }
    }

    pub fn bind_session_release_owner(&mut self, proof: ReleaseOwnerProof) -> Result<(), String> {
        match self.session_release_owner.as_ref() {
            Some(current) if current.same_owner(&proof) => Ok(()),
            Some(_) => Err("tracked release owner differs from the bound session owner".into()),
            None => {
                self.session_release_owner = Some(proof);
                Ok(())
            }
        }
    }

    pub fn bind_session_release_owner_ref(
        &mut self,
        proof: &ReleaseOwnerProof,
    ) -> Result<(), String> {
        match self.session_release_owner.as_ref() {
            Some(current) if current.same_owner(proof) => Ok(()),
            Some(_) => Err("tracked release owner differs from the bound session owner".into()),
            None => {
                self.session_release_owner = Some(proof.clone());
                Ok(())
            }
        }
    }

    /// Observe only fixed system modifiers at the final musical Down boundary.
    #[inline]
    pub fn observe_modifiers_before_down(&self) -> ModifierKeyObservation {
        #[cfg(any(test, feature = "test-support"))]
        if self.force_modifier_inconclusive {
            return ModifierKeyObservation::Inconclusive;
        }
        #[cfg(any(test, feature = "test-support"))]
        if let Some(query) = self.modifier_key_state_query.as_ref() {
            return observe_modifier_keys_with(query.as_ref());
        }
        observe_current_modifier_keys()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_force_modifier_inconclusive_for_test(&mut self, inconclusive: bool) {
        self.force_modifier_inconclusive = inconclusive;
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_cleanup_backoff_seam(
        &mut self,
        seam: std::sync::Arc<dyn super::CleanupBackoffSeam>,
    ) {
        self.custom_cleanup_backoff = Some(seam);
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_cleanup_backoff_observer(
        &mut self,
        observer: std::sync::Arc<dyn super::CleanupBackoffObserver>,
    ) {
        self.cleanup_backoff_observer = Some(observer);
    }

    #[cfg(any(test, feature = "test-support"))]
    pub(super) fn panic_if_prepared_send_at(&self, point: super::PreparedSendPanicPoint) {
        if self.prepared_send_panic_point == Some(point) {
            panic!("test hook: prepared sender panic at {point:?}");
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_prepared_send_panic_point_for_test(
        &mut self,
        point: Option<super::PreparedSendPanicPoint>,
    ) {
        self.prepared_send_panic_point = point;
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_prepared_packet_ambiguity_mask(&mut self, mask: u16) {
        self.prepared_packet_ambiguity_mask = Some(mask);
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn with_emitter<F>(emitter: F) -> Self
    where
        F: Fn(&[u16], bool) -> super::super::outcome::PlatformSendResult + Send + Sync + 'static,
    {
        Self {
            custom_emitter: Some(Box::new(emitter)),
            ..Default::default()
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn with_packet_emitter<F>(emitter: F) -> Self
    where
        F: Fn(PhysicalPacket) -> SendTransactionOutcome + Send + Sync + 'static,
    {
        Self {
            custom_packet_emitter: Some(Box::new(emitter)),
            ..Default::default()
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_emitter<F>(&mut self, emitter: F)
    where
        F: Fn(&[u16], bool) -> super::super::outcome::PlatformSendResult + Send + Sync + 'static,
    {
        self.custom_emitter = Some(Box::new(emitter));
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_packet_emitter<F>(&mut self, emitter: F)
    where
        F: Fn(PhysicalPacket) -> SendTransactionOutcome + Send + Sync + 'static,
    {
        self.custom_packet_emitter = Some(Box::new(emitter));
    }

    #[cfg(test)]
    pub(crate) fn set_terminal_up_emitter_for_test<F>(&mut self, emitter: F)
    where
        F: Fn(PhysicalPacket) -> super::super::outcome::TerminalUpTransportResult
            + Send
            + Sync
            + 'static,
    {
        self.custom_terminal_up_emitter = Some(Box::new(emitter));
    }

    /// Install deterministic success test emitters for both single scan code and packet paths.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_test_emitters(&mut self) {
        let clock = self.qpc_clock;
        self.custom_emitter = Some(Box::new(move |scan_codes, _key_up| {
            super::super::outcome::PlatformSendResult {
                requested: scan_codes.len() as u8,
                inserted: scan_codes.len() as u8,
                started_ticks: clock
                    .and_then(|c| c.now().ok())
                    .unwrap_or(crate::clock::QpcTicks::ZERO),
                completed_ticks: clock.and_then(|c| c.now().ok()),
                win32_error: 0,
                timing_error: None,
            }
        }));
        self.custom_packet_emitter = Some(Box::new(move |packet| SendTransactionOutcome {
            status: SendTransactionStatus::Complete,
            evidence: SendEvidence {
                requested_mask: packet.up_mask | packet.down_mask,
                confirmed_mask: packet.up_mask | packet.down_mask,
                skipped_mask: 0,
                first_inserted: packet.event_count(),
                attempts: 1,
                zero_progress_retries: 0,
                retry_reason: PacketRetryReason::None,
                first_win32_error: None,
                last_win32_error: None,
                started_ticks: clock.and_then(|c| c.now().ok()),
                completed_ticks: clock.and_then(|c| c.now().ok()),
                timing_error: None,
            },
        }));
    }

    /// Install a deterministic physical probe for the cleanup FSM.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_probe<F>(&mut self, probe: F)
    where
        F: Fn(u16, u16) -> InstrumentPhysicalState + Send + Sync + 'static,
    {
        self.custom_probe = Some(Box::new(probe));
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_physical_study_hook<F>(&mut self, hook: F)
    where
        F: Fn(u16) + Send + Sync + 'static,
    {
        self.physical_study_hook = Some(Box::new(hook));
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn use_actual_pre_call_clock_for_test(&mut self) {
        self.use_actual_pre_call_clock_for_test = true;
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn physical_study_final_policy_qpc_for_test(&self) -> Option<crate::clock::QpcTicks> {
        if self.use_actual_pre_call_clock_for_test {
            self.qpc_clock.and_then(|clock| clock.now().ok())
        } else {
            None
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_preflight_physical_mask_probe<F>(&mut self, probe: F)
    where
        F: Fn() -> u16 + Send + Sync + 'static,
    {
        self.preflight_physical_mask_probe = Some(Box::new(probe));
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_modifier_key_state_query_for_test<F>(&mut self, query: F)
    where
        F: Fn(i32) -> i16 + Send + Sync + 'static,
    {
        self.modifier_key_state_query = Some(Box::new(query));
    }

    #[cfg(feature = "test-support")]
    pub fn clear_modifier_key_state_query_for_test(&mut self) {
        self.modifier_key_state_query = None;
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_force_preflight_failure(
        &mut self,
        flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) {
        self.force_preflight_failure = Some(flag);
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_force_preflight_focus_loss(
        &mut self,
        flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) {
        self.force_preflight_focus_loss = Some(flag);
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_force_preflight_user_held_mask(&mut self, mask: u16) {
        self.force_preflight_user_held_mask = Some(mask);
    }

    pub fn with_qpc_clock(clock: QpcClock) -> Self {
        Self {
            qpc_clock: Some(clock),
            ..Default::default()
        }
    }

    pub fn with_qpc_clock_and_profile(
        clock: QpcClock,
        instrument_key_profile: MaterializedInstrumentKeyProfile,
    ) -> Self {
        Self {
            instrument_key_profile,
            qpc_clock: Some(clock),
            ..Default::default()
        }
    }

    pub fn with_profile(instrument_key_profile: MaterializedInstrumentKeyProfile) -> Self {
        Self {
            instrument_key_profile,
            ..Default::default()
        }
    }

    pub fn instrument_key_profile(&self) -> &MaterializedInstrumentKeyProfile {
        &self.instrument_key_profile
    }

    #[cfg(any(test, feature = "test-support"))]
    pub(super) fn uses_custom_emitter(&self) -> bool {
        self.custom_emitter.is_some() || self.custom_packet_emitter.is_some()
    }

    #[cfg(not(any(test, feature = "test-support")))]
    pub(super) fn uses_custom_emitter(&self) -> bool {
        false
    }
}
