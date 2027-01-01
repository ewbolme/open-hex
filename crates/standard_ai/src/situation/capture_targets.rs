//! Hostile hexes that a theatre can reach by land, and how much each is worth taking.

use std::cmp::Reverse;

use sim_core::HexId;

use crate::tuning::{
    CAPTURE_SCORE_AIRFIELD, CAPTURE_SCORE_CAPITAL, CAPTURE_SCORE_LOSS_PER_HEX,
    CAPTURE_SCORE_PER_VICTORY_POINT, CAPTURE_SCORE_PORT, LAND_REACH_DISTANCE,
};

use super::hex_map::HexMap;
use super::routes::land_routes;
use super::theaters::TheaterForces;

/// Hostile hex in reach of a theatre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CaptureTarget {
    /// The hostile hex.
    pub(crate) hex: HexId,
    /// Worth of the hex less the length of the way to it; higher is better.
    pub(crate) score: i64,
}

/// Lists the hostile hexes in reach of `theater`, best score first and equal scores by hex.
pub(crate) fn hostile_hexes_in_reach(
    map: &HexMap<'_>,
    theater: &TheaterForces<'_>,
) -> Vec<CaptureTarget> {
    if map.hostile_hexes().is_empty() || theater.ground_units.is_empty() {
        return Vec::new();
    }
    let unit_hexes = theater.ground_units.iter().map(|unit| unit.hex);
    let reach = land_routes(map, unit_hexes, LAND_REACH_DISTANCE);
    let mut targets: Vec<CaptureTarget> = reach
        .reached()
        .filter(|(hex, _)| map.is_hostile(*hex))
        .map(|(hex, steps)| CaptureTarget {
            hex,
            score: capture_score(map, hex, steps),
        })
        .collect();
    targets.sort_by_key(|target| (Reverse(target.score), target.hex));
    targets
}

/// Weighs what `hex` is worth against the `steps` of the way to it. The sum cannot overflow: victory
/// points are 16-bit numbers and the way is at most the reach.
fn capture_score(map: &HexMap<'_>, hex: HexId, steps: u32) -> i64 {
    let bonus_if = |applies: bool, bonus: i64| if applies { bonus } else { 0 };
    i64::from(map.victory_points(hex)) * CAPTURE_SCORE_PER_VICTORY_POINT
        + bonus_if(map.is_capital(hex), CAPTURE_SCORE_CAPITAL)
        + bonus_if(map.port_level(hex) > 0, CAPTURE_SCORE_PORT)
        + bonus_if(map.airfield_level(hex) > 0, CAPTURE_SCORE_AIRFIELD)
        - i64::from(steps) * CAPTURE_SCORE_LOSS_PER_HEX
}
