//! What an economy action takes from the power.

use economy_and_production::{REFIT_IC_COST, ReinforceBaseCosts, compute_reinforce_cost};
use sim_core::MaterialMap;

use crate::error::{StandardAiError, StandardAiErrorCode};
use crate::failure::failure;

use super::unit_catalogue::UnitTypeFacts;

/// Price of one economy action, due when the action is applied.
#[derive(Debug, Clone, Default)]
pub(super) struct Cost {
    /// Industrial capacity.
    pub(super) capacity: i64,
    /// Manpower.
    pub(super) manpower: i64,
    /// Raw materials.
    pub(super) materials: MaterialMap,
}

impl Cost {
    /// Price that consists of industrial capacity only.
    pub(super) fn of_capacity(capacity: i64) -> Self {
        Self {
            capacity,
            ..Self::default()
        }
    }

    /// Price of queueing an item. Its industrial capacity is paid later, while it is built.
    pub(super) fn of_order(unit_type: &UnitTypeFacts<'_>) -> Self {
        Self {
            capacity: 0,
            manpower: unit_type.manpower_cost,
            materials: unit_type.material_costs.clone(),
        }
    }

    /// Price of refitting a force of `unit_type`.
    pub(super) fn of_refit(unit_type: &UnitTypeFacts<'_>) -> Self {
        Self {
            capacity: REFIT_IC_COST,
            manpower: 0,
            materials: unit_type.refit_material_costs.clone(),
        }
    }

    /// Price of one reinforcement or repair of a force of `unit_type` with the strength
    /// `strength_bps`, as the engine quotes it.
    ///
    /// # Errors
    ///
    /// Returns an error when the engine quotes no price, as for a force at full strength.
    pub(super) fn of_restoring(
        unit_type: &UnitTypeFacts<'_>,
        strength_bps: u16,
    ) -> Result<Self, StandardAiError> {
        let full_price = ReinforceBaseCosts {
            ic_cost: unit_type.capacity_cost,
            manpower_cost: unit_type.manpower_cost,
            material_costs: unit_type.refit_material_costs,
        };
        let quote = compute_reinforce_cost(full_price, strength_bps).map_err(|error| {
            failure(
                StandardAiErrorCode::EngineFault,
                format!(
                    "no price for restoring a force of type {}: {error}",
                    unit_type.unit_type_id
                ),
            )
        })?;
        Ok(Self {
            capacity: quote.ic_cost,
            manpower: quote.manpower_cost,
            materials: quote.material_costs,
        })
    }
}
