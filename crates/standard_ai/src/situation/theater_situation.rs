//! One theatre with everything that its orders are chosen from.

use std::collections::BTreeSet;

use sim_core::{HexId, UnitId};
use tactical_executor::OperationalPosture;

use crate::standing_orders::BindingOrder;
use crate::tuning::MAX_OFFENSIVE_CAPTURE_TARGETS;

use super::capture_targets::CaptureTarget;
use super::theaters::{LandUnit, TheaterForces};

/// Capture targets of a theatre with the `Balanced` posture.
const BALANCED_CAPTURE_TARGETS: usize = 1;

/// A theatre, its forces and what the map offers them.
#[derive(Debug)]
pub(crate) struct TheaterSituation<'a> {
    /// Command node, commander role and forces.
    pub(crate) forces: TheaterForces<'a>,
    /// Posture of the theatre: that of a binding High Command order, else that of the situation. A
    /// power not at war always holds.
    pub(crate) posture: OperationalPosture,
    /// High Command order that binds the theatre this turn.
    pub(crate) binding_order: Option<BindingOrder>,
    /// Hostile hex with victory points that is nearest to the units by a land route of any length.
    pub(crate) advance_target: Option<HexId>,
    /// Whether a land route leads a free unit to `advance_target`.
    pub(crate) can_advance: bool,
    /// All hostile hexes in reach, best first.
    pub(super) hostile_hexes_in_reach: Vec<CaptureTarget>,
    /// Units of the theatre that garrison a victory hex.
    pub(super) garrison_ids: BTreeSet<&'a UnitId>,
}

/// What the free ground units of a theatre do under a posture. The ground orders and the text of
/// the standing orders both follow it.
#[derive(Debug, Clone, Copy)]
pub(crate) enum FreeUnitTask<'t> {
    /// Stay where they stand.
    Hold,
    /// Hold the own hexes nearest the enemy.
    Defend,
    /// March toward the advance target, because nothing hostile is in reach.
    Advance,
    /// Take these hexes, best first; there is at least one.
    Capture(&'t [CaptureTarget]),
}

impl<'a> TheaterSituation<'a> {
    /// Chooses the task of the free ground units under `posture`.
    pub(crate) fn free_unit_task(&self, posture: OperationalPosture) -> FreeUnitTask<'_> {
        match posture {
            OperationalPosture::Hold => FreeUnitTask::Hold,
            OperationalPosture::Defensive => FreeUnitTask::Defend,
            OperationalPosture::Offensive | OperationalPosture::Balanced => {
                match self.capture_targets(posture) {
                    [] => FreeUnitTask::Advance,
                    targets => FreeUnitTask::Capture(targets),
                }
            }
        }
    }

    /// Tells whether a hostile hex is in reach of the theatre by land.
    pub(crate) fn has_hostile_hex_in_reach(&self) -> bool {
        !self.hostile_hexes_in_reach.is_empty()
    }

    /// Capture targets of the theatre under `posture`, best first. `Defensive` and `Hold` have none.
    pub(crate) fn capture_targets(&self, posture: OperationalPosture) -> &[CaptureTarget] {
        let most_targets = match posture {
            OperationalPosture::Offensive => MAX_OFFENSIVE_CAPTURE_TARGETS,
            OperationalPosture::Balanced => BALANCED_CAPTURE_TARGETS,
            OperationalPosture::Defensive | OperationalPosture::Hold => 0,
        };
        let count = most_targets.min(self.hostile_hexes_in_reach.len());
        self.hostile_hexes_in_reach.get(..count).unwrap_or(&[])
    }

    /// Tells whether the theatre advances under `posture`: it may attack, has nothing in reach and a
    /// free unit has a way to the advance target.
    pub(crate) fn advances(&self, posture: OperationalPosture) -> bool {
        let may_attack = matches!(
            posture,
            OperationalPosture::Offensive | OperationalPosture::Balanced
        );
        may_attack && !self.has_hostile_hex_in_reach() && self.can_advance
    }

    /// Units that garrison a victory hex, in identifier order.
    pub(crate) fn garrisons(&self) -> impl Iterator<Item = &LandUnit<'a>> {
        let units = self.forces.ground_units.iter();
        units.filter(|unit| self.garrison_ids.contains(&unit.unit.unit_id))
    }

    /// Ready units that do not garrison, in identifier order.
    pub(crate) fn free_units(&self) -> impl Iterator<Item = &LandUnit<'a>> {
        free_units(&self.forces, &self.garrison_ids)
    }
}

/// Lists the ready units of `forces` that are not among `garrison_ids`, in identifier order.
pub(super) fn free_units<'list, 'a>(
    forces: &'list TheaterForces<'a>,
    garrison_ids: &'list BTreeSet<&'a UnitId>,
) -> impl Iterator<Item = &'list LandUnit<'a>> {
    let units = forces.ground_units.iter();
    units.filter(|unit| unit.is_ready() && !garrison_ids.contains(&unit.unit.unit_id))
}
