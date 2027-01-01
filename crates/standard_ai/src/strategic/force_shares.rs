//! Size of each force class of the power against its target share.

use crate::error::StandardAiError;
use crate::planner_input::PlannerInput;
use crate::situation::planner_errors::unknown_unit_type;
use crate::situation::war_status::controls_nation;
use crate::tuning::{
    AIR_FORCE_TARGET_PERCENT, GROUND_FORCE_TARGET_PERCENT, NAVAL_FORCE_TARGET_PERCENT,
};

use super::unit_catalogue::{ForceClass, find_unit_type};

/// Number of forces per class, with the queued items.
#[derive(Debug, Default)]
pub(super) struct ForceCounts {
    /// Ground units.
    ground: i64,
    /// Air wings.
    air: i64,
    /// Ships in port and at sea.
    naval: i64,
}

impl ForceCounts {
    /// Counts the forces that the power owns in the view and the items in its production queue.
    /// Fails with `EngineFault` when a queued item has a unit type that the scenario lacks.
    pub(super) fn read(input: &PlannerInput<'_>) -> Result<Self, StandardAiError> {
        let view = input.view;
        let is_own = |owner| controls_nation(view, input.major_power_id, owner);
        let mut counts = Self::default();
        for unit in view.friendly_ground_units.values() {
            counts.ground += i64::from(is_own(&unit.owner_nation));
        }
        for wing in view.friendly_air_wings.values() {
            counts.air += i64::from(is_own(&wing.owner_nation));
        }
        let ships_at_sea = view.friendly_task_forces.values();
        let ship_owners = view
            .friendly_port_ships
            .values()
            .map(|ship| &ship.owner_nation)
            .chain(
                ships_at_sea.flat_map(|force| force.ships.iter().map(|ship| &ship.owner_nation)),
            );
        for owner in ship_owners {
            counts.naval += i64::from(is_own(owner));
        }
        let queue = view.economy.production_queue.get(input.major_power_id);
        for item in queue.into_iter().flatten() {
            let unit_type = find_unit_type(input.scenario, &item.unit_type_id)
                .ok_or_else(|| unknown_unit_type(item.unit_type_id.as_str()))?;
            counts.add(unit_type.class);
        }
        Ok(counts)
    }

    /// Counts one more force of `class`.
    pub(super) fn add(&mut self, class: ForceClass) {
        match class {
            ForceClass::Ground => self.ground += 1,
            ForceClass::Air => self.air += 1,
            ForceClass::Naval => self.naval += 1,
        }
    }

    /// Measures how far `class` is below its target share, in hundredths of a force; negative when
    /// it is above.
    pub(super) fn shortfall(&self, class: ForceClass) -> i64 {
        let (count, target_percent) = match class {
            ForceClass::Ground => (self.ground, GROUND_FORCE_TARGET_PERCENT),
            ForceClass::Air => (self.air, AIR_FORCE_TARGET_PERCENT),
            ForceClass::Naval => (self.naval, NAVAL_FORCE_TARGET_PERCENT),
        };
        let total = self.ground + self.air + self.naval;
        total * i64::from(target_percent) - count * 100
    }
}
