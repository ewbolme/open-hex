//! Assessment of every theatre from the facts that hold for the whole power.

use std::collections::{BTreeMap, BTreeSet};

use sim_core::{CommandNodeId, HexId, UnitId};
use tactical_executor::OperationalPosture;

use crate::error::StandardAiError;
use crate::planner_input::PlannerInput;
use crate::standing_orders::{BindingOrder, binding_orders};
use crate::tuning::LAND_REACH_DISTANCE;

use super::capture_targets::hostile_hexes_in_reach;
use super::enemies::EnemyPresence;
use super::garrisons::find_garrisons;
use super::hex_map::HexMap;
use super::land_regions::LandRegions;
use super::posture::posture_in_contact;
use super::routes::{ANY_LENGTH, RouteField, land_routes};
use super::theater_situation::{TheaterSituation, free_units};
use super::theaters::{TheaterForces, read_theaters};
use super::war_status::WarStatus;

/// Power-wide facts from which the situation of each theatre is assessed.
pub(super) struct TheaterAssessment<'facts, 'a> {
    /// Input of the planner.
    pub(super) input: &'facts PlannerInput<'a>,
    /// Whom the power may attack.
    pub(super) war: &'facts WarStatus,
    /// Control and worth of every hex.
    pub(super) map: &'facts HexMap<'a>,
    /// Spotted enemies and the distance to them.
    pub(super) enemies: &'facts EnemyPresence<'a>,
    /// Stretches of connected land.
    pub(super) land_regions: &'facts LandRegions,
}

impl<'a> TheaterAssessment<'_, 'a> {
    /// Assesses every theatre of the power, in command-node order.
    pub(super) fn assess_all(&self) -> Result<Vec<TheaterSituation<'a>>, StandardAiError> {
        let theaters = read_theaters(self.input, self.map.grid())?;
        let garrisons = find_garrisons(self.map, self.enemies, &theaters);
        let orders = binding_orders(self.input);
        let hostile_hexes = self.map.hostile_hexes().iter().copied();
        let victory_hexes = hostile_hexes
            .clone()
            .filter(|hex| self.map.victory_points(*hex) > 0);
        let routes_to_hostile_land = land_routes(self.map, hostile_hexes, LAND_REACH_DISTANCE);
        let routes_to_victory_hexes = land_routes(self.map, victory_hexes, ANY_LENGTH);
        theaters
            .into_iter()
            .map(|forces| {
                self.assess(
                    forces,
                    &garrisons,
                    &orders,
                    &routes_to_hostile_land,
                    &routes_to_victory_hexes,
                )
            })
            .collect()
    }

    /// Assesses the theatre with the given forces.
    fn assess(
        &self,
        forces: TheaterForces<'a>,
        garrisons: &BTreeSet<&'a UnitId>,
        orders: &BTreeMap<&CommandNodeId, BindingOrder>,
        routes_to_hostile_land: &RouteField,
        routes_to_victory_hexes: &RouteField,
    ) -> Result<TheaterSituation<'a>, StandardAiError> {
        let unit_ids = forces.ground_units.iter().map(|unit| &unit.unit.unit_id);
        let garrison_ids = unit_ids.filter(|id| garrisons.contains(id)).collect();
        let hostile_hexes_in_reach = hostile_hexes_in_reach(self.map, &forces);
        let binding_order = orders.get(forces.command_node_id).copied();
        let posture = if !self.war.is_at_war() {
            OperationalPosture::Hold
        } else if let Some(order) = binding_order {
            order.posture
        } else if hostile_hexes_in_reach.is_empty() {
            OperationalPosture::Balanced
        } else {
            posture_in_contact(
                self.input.scenario,
                self.map,
                self.enemies,
                routes_to_hostile_land,
                &forces,
            )?
        };
        let advance_target = nearest_victory_hex(&forces, routes_to_victory_hexes);
        let can_advance = advance_target.is_some_and(|target| {
            free_units(&forces, &garrison_ids)
                .any(|unit| self.land_regions.has_land_route(unit.hex, target))
        });
        Ok(TheaterSituation {
            forces,
            posture,
            binding_order,
            advance_target,
            can_advance,
            hostile_hexes_in_reach,
            garrison_ids,
        })
    }
}

/// Finds the hostile victory hex that is nearest by land to any unit of `forces`.
fn nearest_victory_hex(
    forces: &TheaterForces<'_>,
    routes_to_victory_hexes: &RouteField,
) -> Option<HexId> {
    let nearest_by_unit = forces.ground_units.iter().filter_map(|unit| {
        let steps = routes_to_victory_hexes.steps_from(unit.hex)?;
        Some((steps, routes_to_victory_hexes.nearest_source(unit.hex)?))
    });
    nearest_by_unit.min().map(|(_, victory_hex)| victory_hex)
}
