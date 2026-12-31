//! Builders for the combat reports of design section 2.3.4.

use std::collections::BTreeSet;

use fog_of_war::{CombatDomain, CombatParticipantRef, RawCombatParticipant, RawCombatReport};
use sim_core::{HexCoord, NationId, SideId, WorldState};

/// One side of an engagement as its report lists it.
#[derive(Debug, Clone)]
pub(crate) struct ReportSide {
    /// Side the forces fight for.
    pub side_id: SideId,
    /// Task Forces, air wings and fixed attachments that took part.
    pub participants: Vec<RawCombatParticipant>,
    /// Sum of the basis points the side lost.
    pub losses_bps: u32,
    /// Task Forces, ships, embarked ground units and air wings the side lost.
    pub destroyed: Vec<RawCombatParticipant>,
}

impl ReportSide {
    /// Starts the entry of `side_id` from the result of its forces.
    pub(crate) fn of(side_id: SideId, group: GroupResult) -> Self {
        Self {
            side_id,
            participants: group.participants,
            losses_bps: group.losses_bps,
            destroyed: group.destroyed,
        }
    }
}

/// What one group of forces contributes to its side of a report.
#[derive(Debug, Clone, Default)]
pub(crate) struct GroupResult {
    /// Forces of the group that took part.
    pub participants: Vec<RawCombatParticipant>,
    /// Sum of the basis points the group lost.
    pub losses_bps: u32,
    /// Forces of the group that were destroyed.
    pub destroyed: Vec<RawCombatParticipant>,
}

impl GroupResult {
    /// Adds the participants, losses and destroyed forces of another group of the same side.
    pub(crate) fn merge(&mut self, other: Self) {
        self.participants.extend(other.participants);
        self.losses_bps = self.losses_bps.saturating_add(other.losses_bps);
        self.destroyed.extend(other.destroyed);
    }
}

/// Lists one force at the hex it held during the exchange.
pub(crate) fn participant(
    participant: CombatParticipantRef,
    owner_nation: &NationId,
    hex: HexCoord,
) -> RawCombatParticipant {
    RawCombatParticipant {
        participant,
        owner_nation: owner_nation.clone(),
        hex,
    }
}

/// Returns the nations that own the listed forces.
fn nations_of(participants: &[RawCombatParticipant]) -> BTreeSet<NationId> {
    participants
        .iter()
        .map(|entry| entry.owner_nation.clone())
        .collect()
}

/// Builds the single report of an engagement, mission or support call.
pub(crate) fn engagement_report(
    world: &WorldState,
    domain: CombatDomain,
    hex: HexCoord,
    attacker: ReportSide,
    defender: ReportSide,
    infra_damage_delta: u16,
) -> RawCombatReport {
    RawCombatReport {
        turn: world.turn_meta().turn,
        domain,
        hex,
        attacker_side: attacker.side_id,
        defender_side: defender.side_id,
        attacker_nations: nations_of(&attacker.participants),
        defender_nations: nations_of(&defender.participants),
        attacker_participants: attacker.participants,
        defender_participants: defender.participants,
        attacker_losses_bps: attacker.losses_bps,
        defender_losses_bps: defender.losses_bps,
        attacker_destroyed: attacker.destroyed,
        defender_destroyed: defender.destroyed,
        hex_captured: false,
        cas_applied: false,
        shore_bombardment_applied: false,
        own_combat_support_summary: None,
        infra_damage_delta,
    }
}
