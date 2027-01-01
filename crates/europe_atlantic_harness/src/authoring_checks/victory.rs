//! The Victory check: the Axis can win on points by taking its objectives, and nobody has won at
//! the start.

use campaign_and_events::{CampaignError, evaluate_capitulations, evaluate_victory};
use scenario_schema::{FactionsSpec, HexDef, PlayableSide};
use sim_core::WorldState;

use super::Fault;
use super::map_grid::MapGrid;
use super::nations::side_of_nation;
use crate::loaded_pack::LoadedPack;
use crate::release_lists::HarnessLists;
use crate::world_setup::build_start_world;

/// Item of a fault that concerns the points as a whole.
const POINTS_ITEM: &str = "victory points";

/// Victory points of both sides once the Axis has taken its objectives.
#[derive(Default)]
struct PointTotals {
    /// Points of the Axis.
    axis: u64,
    /// Points that the Allies have left.
    allies: u64,
}

/// Finds wrong objectives, objectives worth too little, and a side that has already won.
pub(super) fn find_faults(pack: &LoadedPack, lists: &HarnessLists) -> Vec<Fault> {
    let grid = MapGrid::new(&pack.bundle.map);
    let factions = &pack.bundle.factions;
    let objectives = lists.axis_objectives.iter();
    let mut faults: Vec<Fault> = objectives
        .filter_map(|place| {
            let reason = describe_objective_fault(&grid, factions, place)?;
            Some(Fault::new(place.as_str(), reason))
        })
        .collect();
    faults.extend(find_point_shortfall(&grid, factions, lists));
    faults.extend(find_early_victory(pack));
    faults
}

/// Returns the side that owns a hex at the start.
fn side_of_hex(factions: &FactionsSpec, hex: &HexDef) -> Option<PlayableSide> {
    side_of_nation(factions, hex.initial_owner.as_ref()?)
}

/// Says why a place cannot be an objective of the Axis.
fn describe_objective_fault(
    grid: &MapGrid,
    factions: &FactionsSpec,
    place: &str,
) -> Option<String> {
    let Some((_, hex)) = grid.city(place) else {
        return Some(
            "the Axis objective is no city of the map; correct the name in the harness's list"
                .to_owned(),
        );
    };
    (side_of_hex(factions, hex) == Some(PlayableSide::Axis)).then(|| {
        "the Axis owns this objective at the start; remove it from the harness's list".to_owned()
    })
}

/// Reports objectives that do not give the Axis more points than the Allies have left.
fn find_point_shortfall(
    grid: &MapGrid,
    factions: &FactionsSpec,
    lists: &HarnessLists,
) -> Option<Fault> {
    let totals = count_points_after_conquest(grid, factions, lists);
    (totals.axis <= totals.allies).then(|| {
        Fault::new(
            POINTS_ITEM,
            format!(
                "with every objective taken the Axis has {} points and the Allies have {} left, \
                 so the Axis cannot win on points; raise the points of its objectives or add one",
                totals.axis, totals.allies
            ),
        )
    })
}

/// Counts the points of both sides after the Axis has taken every objective and nothing else.
fn count_points_after_conquest(
    grid: &MapGrid,
    factions: &FactionsSpec,
    lists: &HarnessLists,
) -> PointTotals {
    let mut totals = PointTotals::default();
    for (_, hex) in grid.hexes().filter(|(_, hex)| hex.victory_points > 0) {
        let city_name = hex.city_name.as_ref();
        let is_objective = city_name.is_some_and(|name| lists.axis_objectives.contains(name));
        let points = u64::from(hex.victory_points);
        match side_of_hex(factions, hex) {
            _ if is_objective => totals.axis += points,
            Some(PlayableSide::Axis) => totals.axis += points,
            Some(PlayableSide::Allies) => totals.allies += points,
            None => {}
        }
    }
    totals
}

/// Reports a side that has won in round 1, before any order is given.
fn find_early_victory(pack: &LoadedPack) -> Option<Fault> {
    let winner = match build_start_world(pack) {
        Ok(world) => find_winner_of_round_one(world).map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    };
    match winner {
        Ok(winner) => winner.map(|side| {
            Fault::new(
                side_name(side),
                "this side has won in round 1, because every opposing major power has \
                 capitulated; check their morale and capitulation thresholds",
            )
        }),
        Err(error) => Some(Fault::new(
            POINTS_ITEM,
            format!("the rules cannot judge the start position: {error}; correct that first"),
        )),
    }
}

/// Applies the capitulations of round 1 and returns the side that has then won.
fn find_winner_of_round_one(mut world: WorldState) -> Result<Option<PlayableSide>, CampaignError> {
    evaluate_capitulations(&mut world)?;
    Ok(evaluate_victory(&mut world, false)?.winner)
}

/// Returns the name of a side as the check reports it.
fn side_name(side: PlayableSide) -> &'static str {
    match side {
        PlayableSide::Allies => "allies",
        PlayableSide::Axis => "axis",
    }
}
