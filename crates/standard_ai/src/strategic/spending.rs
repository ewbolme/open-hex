//! The account of a strategic plan: what the power can still pay after the actions already planned.

use std::collections::BTreeMap;

use sim_core::MaterialId;

use crate::error::{StandardAiError, StandardAiErrorCode};
use crate::failure::failure;
use crate::planner_input::PlannerInput;
use crate::situation::planner_errors::integer_overflow;
use crate::tuning::WARTIME_NON_PRODUCTION_CAPACITY_PERCENT;

use super::cost::Cost;

/// Resources of the power, less what the plan already spends.
#[derive(Debug)]
pub(super) struct Spending {
    /// Whether the capacity rule for war applies.
    at_war: bool,
    /// Industrial capacity that the power has before the plan.
    available_capacity: i64,
    /// Industrial capacity that the plan spends on everything but production.
    spent_capacity: i64,
    /// Most that `spent_capacity` may reach.
    capacity_limit: i64,
    /// Manpower left.
    manpower: i64,
    /// Raw materials left.
    materials: BTreeMap<MaterialId, i64>,
}

impl Spending {
    /// Opens the account with the stocks that the view shows.
    ///
    /// At war, all rules but production share a fixed part of the industrial capacity. At peace they
    /// may use all of it.
    pub(super) fn read(input: &PlannerInput<'_>, at_war: bool) -> Result<Self, StandardAiError> {
        let power = input.major_power_id;
        let stockpile = input.view.economy.stockpiles.get(power).ok_or_else(|| {
            failure(
                StandardAiErrorCode::EngineFault,
                format!("the view shows no economy of its active power {power}"),
            )
        })?;
        let available_capacity = stockpile.available_ic.get();
        let capacity_limit = if at_war {
            percent_of(available_capacity, WARTIME_NON_PRODUCTION_CAPACITY_PERCENT)?
        } else {
            available_capacity
        };
        let materials = stockpile.materials.iter();
        Ok(Self {
            at_war,
            available_capacity,
            spent_capacity: 0,
            capacity_limit,
            manpower: stockpile.manpower.get(),
            materials: materials
                .map(|(material_id, quantity)| (material_id.clone(), quantity.get()))
                .collect(),
        })
    }

    /// Tells whether the power is at war.
    pub(super) fn is_at_war(&self) -> bool {
        self.at_war
    }

    /// Calculates `percent` of the industrial capacity that the power has before the plan.
    pub(super) fn capacity_share(&self, percent: u32) -> Result<i64, StandardAiError> {
        percent_of(self.available_capacity, percent)
    }

    /// Industrial capacity that the production queue can work with: at war what the other rules
    /// leave, at peace all of it.
    pub(super) fn production_capacity(&self) -> i64 {
        if self.at_war {
            self.available_capacity - self.spent_capacity
        } else {
            self.available_capacity
        }
    }

    /// Pays `cost` and returns `true`, or changes nothing and returns `false` when something is
    /// short.
    pub(super) fn try_pay(&mut self, cost: &Cost) -> bool {
        if !self.can_pay(cost) {
            return false;
        }
        self.spent_capacity += cost.capacity;
        self.manpower -= cost.manpower;
        for (material_id, quantity) in &cost.materials {
            if let Some(stock) = self.materials.get_mut(material_id) {
                *stock -= quantity;
            }
        }
        true
    }

    /// Tells whether every part of `cost` is still there.
    fn can_pay(&self, cost: &Cost) -> bool {
        cost.capacity <= self.capacity_limit - self.spent_capacity
            && cost.manpower <= self.manpower
            && cost.materials.iter().all(|(material_id, quantity)| {
                let stock = self.materials.get(material_id).copied().unwrap_or(0);
                *quantity <= stock
            })
    }
}

/// Calculates `percent` of `capacity`, rounded down.
fn percent_of(capacity: i64, percent: u32) -> Result<i64, StandardAiError> {
    let product = capacity.checked_mul(i64::from(percent));
    product
        .map(|product| product / 100)
        .ok_or_else(|| integer_overflow("a share of the industrial capacity"))
}
