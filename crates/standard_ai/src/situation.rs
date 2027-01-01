//! What the planners know: facts about one power that are read once from a planner's input and then
//! shared by all theatres of a turn.
//!
//! Every search over the map runs once per question with all units as sources, so that a whole turn
//! on a large map stays cheap.

pub(crate) mod capture_targets;
pub(crate) mod convoy_status;
pub(crate) mod enemies;
mod garrisons;
mod hex_grid;
pub(crate) mod hex_map;
mod land_regions;
pub(crate) mod planner_errors;
mod posture;
pub(crate) mod random_draws;
pub(crate) mod routes;
pub(crate) mod sea_routes;
mod theater_assessment;
mod theater_roles;
mod theater_situation;
pub(crate) mod theaters;
pub(crate) mod unit_classes;
mod unit_strength;
pub(crate) mod war_status;

use std::collections::BTreeSet;

use sim_core::{CommandNodeId, HexId};
use tactical_executor::OperationalPosture;

use crate::error::StandardAiError;
use crate::planner_input::PlannerInput;

use self::enemies::EnemyPresence;
use self::garrisons::is_threatened_victory_hex;
use self::hex_map::HexMap;
use self::land_regions::LandRegions;
use self::planner_errors::{not_active_power, unknown_theater};
use self::routes::{RouteField, land_routes};
use self::sea_routes::ConvoySeaRoutes;
use self::theater_assessment::TheaterAssessment;
use self::war_status::WarStatus;

pub(crate) use self::theater_situation::{FreeUnitTask, TheaterSituation};

/// The situation of the active power at one moment of its turn.
///
/// It is valid for the view it was read from only. Read it again after an action has changed the
/// view.
#[derive(Debug)]
pub(crate) struct PowerSituation<'a> {
    /// Whom the power may attack.
    pub(crate) war: WarStatus,
    /// Control and worth of every hex.
    pub(crate) map: HexMap<'a>,
    /// Spotted enemies and the distance to them.
    pub(crate) enemies: EnemyPresence<'a>,
    /// Sea zones and the sea routes to the convoy routes.
    pub(crate) convoy_sea_routes: ConvoySeaRoutes<'a>,
    /// Theatres in command-node order.
    pub(crate) theaters: Vec<TheaterSituation<'a>>,
    /// Stretches of connected land.
    land_regions: LandRegions,
}

impl<'a> PowerSituation<'a> {
    /// Reads the situation of the power of `input`.
    ///
    /// # Errors
    ///
    /// Returns an error when the power is not the active power of the view or a strength overflows.
    pub(crate) fn read(input: &PlannerInput<'a>) -> Result<Self, StandardAiError> {
        if *input.major_power_id != input.view.active_power {
            return Err(not_active_power(
                input.major_power_id,
                &input.view.active_power,
            ));
        }
        let war = WarStatus::read(input.view, input.major_power_id);
        let map = HexMap::read(input.view, input.scenario, input.major_power_id, &war);
        let enemies = EnemyPresence::read(input.view, &war, &map);
        let land_regions = LandRegions::divide(&map);
        let theaters = TheaterAssessment {
            input,
            war: &war,
            map: &map,
            enemies: &enemies,
            land_regions: &land_regions,
        }
        .assess_all()?;
        Ok(Self {
            war,
            map,
            enemies,
            convoy_sea_routes: ConvoySeaRoutes::prepare(input.scenario),
            theaters,
            land_regions,
        })
    }

    /// Finds the theatre with the command node `command_node_id`, or returns `UnknownTheater`.
    pub(crate) fn theater(
        &self,
        command_node_id: &CommandNodeId,
    ) -> Result<&TheaterSituation<'a>, StandardAiError> {
        let mut theaters = self.theaters.iter();
        theaters
            .find(|theater| theater.forces.command_node_id == command_node_id)
            .ok_or_else(|| unknown_theater(command_node_id))
    }

    /// Tells whether the power is at war with a hostile hex in reach of at least one theatre.
    pub(crate) fn has_land_contact(&self) -> bool {
        let mut theaters = self.theaters.iter();
        self.war.is_at_war() && theaters.any(TheaterSituation::has_hostile_hex_in_reach)
    }

    /// Lists the capture targets of all theatres of the power in hex order. `planned_theater` counts
    /// with `posture`, the posture of the directive it is planned with, and every other theatre with
    /// its own.
    pub(crate) fn capture_targets_of_power(
        &self,
        planned_theater: &TheaterSituation<'_>,
        posture: OperationalPosture,
    ) -> BTreeSet<HexId> {
        let planned_node = planned_theater.forces.command_node_id;
        self.theaters
            .iter()
            .flat_map(|theater| {
                let is_planned = theater.forces.command_node_id == planned_node;
                theater.capture_targets(if is_planned { posture } else { theater.posture })
            })
            .map(|target| target.hex)
            .collect()
    }

    /// Tells whether a land route of any length leads from `start` to `goal`.
    pub(crate) fn has_land_route(&self, start: HexId, goal: HexId) -> bool {
        self.land_regions.has_land_route(start, goal)
    }

    /// Searches the land routes of at most `max_steps` hexes to the nearest of `sources`.
    pub(crate) fn land_routes(
        &self,
        sources: impl IntoIterator<Item = HexId>,
        max_steps: u32,
    ) -> RouteField {
        land_routes(&self.map, sources, max_steps)
    }

    /// Tells whether `hex` is an own hex with victory points and the enemy near it.
    pub(crate) fn is_threatened_victory_hex(&self, hex: HexId) -> bool {
        is_threatened_victory_hex(&self.map, &self.enemies, hex)
    }
}
