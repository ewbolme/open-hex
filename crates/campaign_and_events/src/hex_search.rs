//! Pure-integer bounded expanding-ring `odd-q` hex search with automatic `O(W * H)` linear
//! fallback preventing quadratic blowup on arbitrary skewed `.openhex` aspect ratios (`INV-1`).

use sim_core::{HexCoord, HexId, StaticScenario, hex_distance};

use crate::error::{CampaignError, CampaignErrorCode, map_sim_error};

/// Six canonical unit step vectors in axial/cube `(q, r)` coordinates matching `sim_core::hex_distance`.
const CUBE_RING_DIRECTIONS: [(i32, i32); 6] = [(1, 0), (1, -1), (0, -1), (-1, 0), (-1, 1), (0, 1)];

/// Converts an axial `(q, r)` coordinate back into an in-bounds `odd-q` [`HexCoord`].
fn axial_to_in_bounds_coord(
    column_q: i32,
    row_r: i32,
    map_width: u16,
    map_height: u16,
) -> Option<HexCoord> {
    if column_q < 0 || column_q >= i32::from(map_width) {
        return None;
    }
    let row_y = row_r.checked_add(column_q >> 1)?;
    if row_y < 0 || row_y >= i32::from(map_height) {
        return None;
    }
    let x_coordinate = u16::try_from(column_q).ok()?;
    let y_coordinate = u16::try_from(row_y).ok()?;
    Some(HexCoord::new(x_coordinate, y_coordinate))
}

/// Computes the exact maximum hex distance from `origin` to any in-bounds corner of the map.
fn max_ring_radius(origin: HexCoord, map_width: u16, map_height: u16) -> u32 {
    if map_width == 0 || map_height == 0 {
        return 0;
    }
    let last_x = map_width - 1;
    let last_y = map_height - 1;
    let corners = [
        HexCoord::new(0, 0),
        HexCoord::new(last_x, 0),
        HexCoord::new(0, last_y),
        HexCoord::new(last_x, last_y),
    ];
    corners
        .into_iter()
        .map(|corner| hex_distance(origin, corner))
        .max()
        .unwrap_or(0)
}

/// Returns `true` when stepping `radius` via virtual cube rings stays within strict `O(W * H)`
/// worst-case bounds relative to the map's minor axis and half-map step budget.
fn ring_step_within_budget(
    radius: u32,
    minor_axis: u32,
    cumulative_steps: u64,
    total_hexes: u64,
) -> bool {
    let ring_steps = 6_u64.saturating_mul(u64::from(radius));
    radius <= minor_axis && cumulative_steps.saturating_add(ring_steps) <= total_hexes / 2
}

/// Visits every in-bounds [`HexId`] at exact `sim_core::hex_distance(origin, candidate) == radius`
/// without heap allocations.
fn visit_ring<F>(
    scenario: &StaticScenario,
    origin: HexCoord,
    radius: u32,
    visitor: &mut F,
) -> Result<(), CampaignError>
where
    F: FnMut(HexId) -> Result<(), CampaignError>,
{
    let radius_i32 = i32::try_from(radius).map_err(|_| {
        CampaignError::new(
            CampaignErrorCode::IntegerOverflow,
            "hex search radius exceeded i32 bounds",
        )
    })?;
    let origin_q = i32::from(origin.x);
    let origin_r = i32::from(origin.y) - (origin_q >> 1);
    let map_width = scenario.map_width();
    let map_height = scenario.map_height();

    let mut current_q = origin_q - radius_i32;
    let mut current_r = origin_r + radius_i32;

    for (delta_q, delta_r) in CUBE_RING_DIRECTIONS {
        for _ in 0..radius {
            if let Some(coordinate) =
                axial_to_in_bounds_coord(current_q, current_r, map_width, map_height)
            {
                let hex_id = scenario.hex_id(coordinate).map_err(map_sim_error)?;
                visitor(hex_id)?;
            }
            current_q += delta_q;
            current_r += delta_r;
        }
    }
    Ok(())
}

/// Finishes `find_nearest_ring_hex` in a single `O(W * H)` pass over all hexes with
/// `hex_distance(origin, candidate) >= minimum_distance`, preserving exact `(distance, HexId)` order.
fn scan_remaining_hexes_linear<F>(
    scenario: &StaticScenario,
    origin: HexCoord,
    minimum_distance: u32,
    predicate: &mut F,
) -> Result<Option<HexId>, CampaignError>
where
    F: FnMut(HexId) -> Result<bool, CampaignError>,
{
    let total_hexes = u32::from(scenario.map_width()) * u32::from(scenario.map_height());
    let mut best: Option<(u32, HexId)> = None;

    for index in 0..total_hexes {
        let hex_id = HexId(index);
        let coordinate = scenario.hex_coord(hex_id).map_err(map_sim_error)?;
        let distance = hex_distance(origin, coordinate);
        if distance < minimum_distance
            || best.is_some_and(|(best_distance, _)| distance >= best_distance)
        {
            continue;
        }
        if predicate(hex_id)? {
            best = Some((distance, hex_id));
        }
    }
    Ok(best.map(|(_, hex_id)| hex_id))
}

/// Finishes `find_nearest_prioritized_ring_hex` in a single `O(W * H)` pass over hexes with
/// `hex_distance(origin, candidate) >= minimum_distance`, merging with any earlier secondary match.
fn scan_remaining_prioritized_linear<F>(
    scenario: &StaticScenario,
    origin: HexCoord,
    minimum_distance: u32,
    mut best_secondary: Option<(u32, HexId)>,
    classify_candidate: &mut F,
) -> Result<Option<HexId>, CampaignError>
where
    F: FnMut(HexId) -> Result<Option<bool>, CampaignError>,
{
    let total_hexes = u32::from(scenario.map_width()) * u32::from(scenario.map_height());
    let mut best_primary: Option<(u32, HexId)> = None;

    for index in 0..total_hexes {
        let hex_id = HexId(index);
        let coordinate = scenario.hex_coord(hex_id).map_err(map_sim_error)?;
        let distance = hex_distance(origin, coordinate);
        if distance < minimum_distance
            || best_primary.is_some_and(|(best_distance, _)| distance >= best_distance)
        {
            continue;
        }
        if let Some(has_field_hq) = classify_candidate(hex_id)? {
            if !has_field_hq {
                best_primary = Some((distance, hex_id));
            } else if best_secondary
                .is_none_or(|(secondary_distance, _)| distance < secondary_distance)
            {
                best_secondary = Some((distance, hex_id));
            }
        }
    }
    Ok(best_primary.or(best_secondary).map(|(_, hex_id)| hex_id))
}

/// Finds the nearest in-bounds hex at `radius >= 1` satisfying `predicate`, minimized
/// lexicographically by `(sim_core::hex_distance(origin, candidate), candidate_hex_id)` in
/// strict `O(W * H)` worst-case time across all valid map dimensions.
pub(crate) fn find_nearest_ring_hex<F>(
    scenario: &StaticScenario,
    origin: HexCoord,
    mut predicate: F,
) -> Result<Option<HexId>, CampaignError>
where
    F: FnMut(HexId) -> Result<bool, CampaignError>,
{
    let map_width = scenario.map_width();
    let map_height = scenario.map_height();
    let limit = max_ring_radius(origin, map_width, map_height);
    let minor_axis = u32::from(map_width.min(map_height));
    let total_hexes = u64::from(map_width) * u64::from(map_height);
    let mut cumulative_steps: u64 = 0;

    for radius in 1..=limit {
        if !ring_step_within_budget(radius, minor_axis, cumulative_steps, total_hexes) {
            return scan_remaining_hexes_linear(scenario, origin, radius, &mut predicate);
        }
        cumulative_steps = cumulative_steps.saturating_add(6_u64.saturating_mul(u64::from(radius)));

        let mut best_in_ring: Option<HexId> = None;
        visit_ring(scenario, origin, radius, &mut |hex_id| {
            if predicate(hex_id)? && best_in_ring.is_none_or(|current| hex_id < current) {
                best_in_ring = Some(hex_id);
            }
            Ok(())
        })?;
        if best_in_ring.is_some() {
            return Ok(best_in_ring);
        }
    }
    Ok(None)
}

/// Finds the optimal `FieldHq` evacuation hex minimized lexicographically by
/// `(has_field_hq [false < true], sim_core::hex_distance(origin, candidate), candidate_hex_id)`
/// in strict `O(W * H)` worst-case time across all valid map dimensions.
pub(crate) fn find_nearest_prioritized_ring_hex<F>(
    scenario: &StaticScenario,
    origin: HexCoord,
    mut classify_candidate: F,
) -> Result<Option<HexId>, CampaignError>
where
    F: FnMut(HexId) -> Result<Option<bool>, CampaignError>,
{
    let map_width = scenario.map_width();
    let map_height = scenario.map_height();
    let limit = max_ring_radius(origin, map_width, map_height);
    let minor_axis = u32::from(map_width.min(map_height));
    let total_hexes = u64::from(map_width) * u64::from(map_height);
    let mut cumulative_steps: u64 = 0;
    let mut best_secondary: Option<(u32, HexId)> = None;

    for radius in 1..=limit {
        if !ring_step_within_budget(radius, minor_axis, cumulative_steps, total_hexes) {
            return scan_remaining_prioritized_linear(
                scenario,
                origin,
                radius,
                best_secondary,
                &mut classify_candidate,
            );
        }
        cumulative_steps = cumulative_steps.saturating_add(6_u64.saturating_mul(u64::from(radius)));

        let mut best_primary_in_ring: Option<HexId> = None;
        let mut best_secondary_in_ring: Option<HexId> = None;

        visit_ring(scenario, origin, radius, &mut |hex_id| {
            if let Some(has_field_hq) = classify_candidate(hex_id)? {
                if !has_field_hq {
                    if best_primary_in_ring.is_none_or(|current| hex_id < current) {
                        best_primary_in_ring = Some(hex_id);
                    }
                } else if best_secondary.is_none()
                    && best_secondary_in_ring.is_none_or(|current| hex_id < current)
                {
                    best_secondary_in_ring = Some(hex_id);
                }
            }
            Ok(())
        })?;

        if best_primary_in_ring.is_some() {
            return Ok(best_primary_in_ring);
        }
        if best_secondary.is_none()
            && let Some(secondary_hex) = best_secondary_in_ring
        {
            best_secondary = Some((radius, secondary_hex));
        }
    }

    Ok(best_secondary.map(|(_, hex_id)| hex_id))
}
