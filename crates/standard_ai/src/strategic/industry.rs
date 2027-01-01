//! Rule 5: one conversion of a civilian factory or one new mine per turn at war.

use std::cmp::Reverse;

use sim_core::{BPS_SCALE, EconomyAction, HexCoord};

use crate::planner_input::PlannerInput;
use crate::situation::PowerSituation;

use super::cost::Cost;
use super::spending::Spending;

/// Converts a factory while raw materials cover the industry in full, and opens a mine otherwise.
/// Returns `None` at peace, without a suitable hex or when the capacity share cannot pay for it.
pub(super) fn expand(
    input: &PlannerInput<'_>,
    situation: &PowerSituation<'_>,
    spending: &mut Spending,
) -> Option<EconomyAction> {
    if !spending.is_at_war() {
        return None;
    }
    let stockpile = input.view.economy.stockpiles.get(input.major_power_id)?;
    let rules = input.scenario.economy_rules();
    let (action, capacity_cost) = if stockpile.last_ic_headroom_bps >= BPS_SCALE {
        let hex = conversion_site(input, situation)?;
        let conversion = EconomyAction::ConvertCivilianFactory { hex, count: 1 };
        (conversion, rules.conversion_ic_cost)
    } else {
        let hex = mine_site(input, situation)?;
        (EconomyAction::DevelopMine { hex }, rules.mine_build_ic_cost)
    };
    spending
        .try_pay(&Cost::of_capacity(capacity_cost))
        .then_some(action)
}

/// Finds the own hex with the most civilian factories, ties by hex, once the mobilization of the
/// power allows conversions.
fn conversion_site(input: &PlannerInput<'_>, situation: &PowerSituation<'_>) -> Option<HexCoord> {
    let power = input
        .view
        .diplomacy
        .major_powers
        .get(input.major_power_id)?;
    let required_mobilization = input.scenario.economy_rules();
    if power.mobilization_bps? < required_mobilization.min_mobilization_bps_for_conversion {
        return None;
    }
    let own_hexes = input.view.hexes.iter();
    own_hexes
        .filter(|seen| situation.map.is_own(seen.hex_id))
        .filter(|seen| seen.civilian_factories.unwrap_or(0) > 0)
        .filter(|seen| {
            seen.military_factories
                .is_some_and(|count| count < u16::MAX)
        })
        .max_by_key(|seen| (seen.civilian_factories, Reverse(seen.hex_id)))
        .map(|seen| seen.coord)
}

/// Finds the first own supplied hex with an undeveloped deposit.
fn mine_site(input: &PlannerInput<'_>, situation: &PowerSituation<'_>) -> Option<HexCoord> {
    let map = &situation.map;
    let mut deposit_hexes = input.scenario.deposit_hexes().keys().copied();
    deposit_hexes
        .find(|&hex| {
            let developed = input
                .view
                .hex_view(hex)
                .and_then(|seen| seen.mine_developed);
            map.is_own(hex) && map.is_supplied(hex) && developed == Some(false)
        })
        .map(|hex| map.coord(hex))
}
