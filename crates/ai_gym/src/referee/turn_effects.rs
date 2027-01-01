//! What the applied actions of one power turn did: losses, attacks and the units that were used
//! (design §2.3.1).

use std::collections::BTreeSet;

use sim_core::{
    CommandableEntityRef, EconomyAction, GroundAction, HexCoord, MajorPowerId, NavalAirAction,
    PlayableSide, RefitEntityRef, TurnAction, UnitId, WorldState,
};

use super::air_support::is_attack_supported;
use super::allegiance::{Allegiances, side_of_power};
use crate::sides::opposing_side;

/// Whose loss a ground unit is in the current power turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Belonging {
    /// The active power controls it.
    Own,
    /// A power of the other playable side controls it.
    Enemy,
    /// It counts for nobody, such as a unit of an ally or a neutral.
    Other,
}

/// One ground unit before the next action.
struct UnitStrength {
    /// The unit.
    unit_id: UnitId,
    /// Its strength in basis points.
    strength_bps: u16,
    /// Whose loss it is.
    belonging: Belonging,
}

/// Adds up what the applied actions of one power turn do.
pub(super) struct TurnEffects {
    /// The active power.
    power: MajorPowerId,
    /// The side that the active power fights.
    enemy_side: Option<PlayableSide>,
    /// Every ground unit before the next action, in identifier order.
    units: Vec<UnitStrength>,
    /// Ground strength that the active power lost.
    pub(super) strength_lost: u64,
    /// Ground strength that the other playable side lost.
    pub(super) enemy_strength_destroyed: u64,
    /// Applied ground attacks.
    pub(super) ground_attacks: u32,
    /// Those that an air wing could support.
    pub(super) supported_ground_attacks: u32,
    /// Ground units that an applied action put to use.
    pub(super) used_units: BTreeSet<UnitId>,
}

impl TurnEffects {
    /// Starts the count for the power turn of `power` that begins in `world`.
    pub(super) fn new(world: &WorldState, power: &MajorPowerId) -> Self {
        let mut effects = Self {
            power: power.clone(),
            enemy_side: side_of_power(world, power).map(opposing_side),
            units: Vec::new(),
            strength_lost: 0,
            enemy_strength_destroyed: 0,
            ground_attacks: 0,
            supported_ground_attacks: 0,
            used_units: BTreeSet::new(),
        };
        effects.note_strengths(world);
        effects
    }

    /// Tells whether `action` is a ground attack that an air wing could support in `world`, the
    /// state before the action: the attack itself may cost the wing its strength.
    pub(super) fn is_supported_attack(&self, world: &WorldState, action: &TurnAction) -> bool {
        attacked_hex(action).is_some_and(|target| is_attack_supported(world, &self.power, target))
    }

    /// Adds the effects of `action`, which led to `world`.
    pub(super) fn add_applied(
        &mut self,
        world: &WorldState,
        action: &TurnAction,
        is_supported: bool,
    ) {
        if attacked_hex(action).is_some() {
            self.ground_attacks += 1;
            self.supported_ground_attacks += u32::from(is_supported);
        }
        self.used_units.extend(used_unit(action).cloned());
        // A campaign action can hand a minor nation with its units to another power.
        let may_change_control = matches!(action, TurnAction::Campaign { .. });
        if may_change_control || !self.has_same_strengths(world) {
            self.add_losses(world);
            self.note_strengths(world);
        }
    }

    /// Tells whether every ground unit has the strength that was noted. Most actions change none,
    /// and this look is far cheaper than noting all of them again.
    fn has_same_strengths(&self, world: &WorldState) -> bool {
        let ground_units = &world.entities().ground_units;
        ground_units.len() == self.units.len()
            && ground_units
                .iter()
                .zip(&self.units)
                .all(|((unit_id, unit), noted)| {
                    unit.strength_bps == noted.strength_bps && *unit_id == noted.unit_id
                })
    }

    /// Adds every decrease since the strengths were noted; a missing unit lost all it had.
    fn add_losses(&mut self, world: &WorldState) {
        for noted in &self.units {
            let strength_now = world
                .entities()
                .ground_units
                .get(&noted.unit_id)
                .map_or(0, |unit| unit.strength_bps);
            let loss = u64::from(noted.strength_bps.saturating_sub(strength_now));
            match noted.belonging {
                Belonging::Own => self.strength_lost += loss,
                Belonging::Enemy => self.enemy_strength_destroyed += loss,
                Belonging::Other => {}
            }
        }
    }

    /// Notes the strength of every ground unit.
    fn note_strengths(&mut self, world: &WorldState) {
        let allegiances = Allegiances::read(world);
        self.units = world
            .entities()
            .ground_units
            .iter()
            .map(|(unit_id, unit)| {
                let belonging = if allegiances.controller(&unit.owner_nation) == Some(&self.power) {
                    Belonging::Own
                } else if self.enemy_side.is_some()
                    && allegiances.side(&unit.owner_nation) == self.enemy_side
                {
                    Belonging::Enemy
                } else {
                    Belonging::Other
                };
                UnitStrength {
                    unit_id: unit_id.clone(),
                    strength_bps: unit.strength_bps,
                    belonging,
                }
            })
            .collect();
    }
}

/// Returns the target of a ground attack.
fn attacked_hex(action: &TurnAction) -> Option<HexCoord> {
    match action {
        TurnAction::Ground {
            action: GroundAction::AttackHex { target_hex, .. },
        } => Some(*target_hex),
        _ => None,
    }
}

/// Returns the ground unit that `action` names, except for digging in, which is no use of it.
fn used_unit(action: &TurnAction) -> Option<&UnitId> {
    match action {
        TurnAction::Ground { action } => match action {
            GroundAction::MoveUnit { unit_id, .. } => Some(unit_id),
            GroundAction::AttackHex { attacker_id, .. } => Some(attacker_id),
            GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit { id },
                ..
            } => Some(id),
            _ => None,
        },
        TurnAction::Economy { action } => match action {
            EconomyAction::ReinforceGroundUnit { unit_id } => Some(unit_id),
            EconomyAction::RefitEntity {
                target: RefitEntityRef::GroundUnit { id },
            } => Some(id),
            _ => None,
        },
        TurnAction::NavalAir { action } => match action {
            NavalAirAction::EmbarkGroundUnit { unit_id, .. }
            | NavalAirAction::DisembarkGroundUnit { unit_id, .. }
            | NavalAirAction::AmphibiousAssault { unit_id, .. } => Some(unit_id),
            _ => None,
        },
        TurnAction::Campaign { .. } => None,
    }
}
