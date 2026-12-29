//! Deterministic sea convoy route resolution with port-damage and weather capacity scaling,
//! interdiction loss conservation, and non-chaining two-phase settlement (`G-3`, `INV-1`,
//! `INV-2`, `INV-4`).

use std::collections::{BTreeMap, BTreeSet};

use sim_core::{
    BPS_SCALE, ConvoyRouteDef, ConvoyRouteId, MajorPowerId, MaterialId, MaterialMap, NationId,
    PowerEconomyState, SeaZoneId, WeatherState, WorldState, checked_sub_materials, material_amount,
    scale_bps_i64,
};

use crate::diplomacy::{ensure_match_active, hex_owner_nation};
use crate::error::{EconomyError, EconomyErrorCode, map_sim_error};
use crate::quotes::{clamp_i128_to_safe_i64, hex_efficiency_bps};
use crate::types::{ConvoyPhaseReport, ConvoyRouteOutcome};
use crate::{
    CONVOY_WEATHER_CLEAR_BPS, CONVOY_WEATHER_MUD_RAIN_BPS, CONVOY_WEATHER_SNOW_BLIZZARD_BPS,
    CONVOY_WEATHER_STORM_BPS,
};

/// Staged non-chaining inbound deliveries accumulated across all routes before crediting receivers.
struct StagedInboundDeliveries {
    materials: BTreeMap<MajorPowerId, BTreeMap<MaterialId, i128>>,
    fuel: BTreeMap<MajorPowerId, i128>,
}

impl StagedInboundDeliveries {
    /// Creates empty inbound delivery accumulators.
    fn new() -> Self {
        Self {
            materials: BTreeMap::new(),
            fuel: BTreeMap::new(),
        }
    }

    /// Accumulates delivered material quantities for `receiver` in checked `i128` arithmetic.
    fn credit_material(
        &mut self,
        receiver: &MajorPowerId,
        material_id: &MaterialId,
        delivered: i64,
    ) -> Result<(), EconomyError> {
        if delivered <= 0 {
            return Ok(());
        }
        let receiver_materials = self.materials.entry(receiver.clone()).or_default();
        let entry = receiver_materials.entry(material_id.clone()).or_insert(0);
        *entry = entry.checked_add(i128::from(delivered)).ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::IntegerOverflow,
                "staged inbound convoy material accumulation overflowed i128",
            )
        })?;
        Ok(())
    }

    /// Accumulates delivered fuel for `receiver` in checked `i128` arithmetic.
    fn credit_fuel(
        &mut self,
        receiver: &MajorPowerId,
        delivered_fuel: i64,
    ) -> Result<(), EconomyError> {
        if delivered_fuel <= 0 {
            return Ok(());
        }
        let entry = self.fuel.entry(receiver.clone()).or_insert(0);
        *entry = entry
            .checked_add(i128::from(delivered_fuel))
            .ok_or_else(|| {
                EconomyError::new(
                    EconomyErrorCode::IntegerOverflow,
                    "staged inbound convoy fuel accumulation overflowed i128",
                )
            })?;
        Ok(())
    }
}

/// Maps a [`WeatherState`] to its ruleset convoy throughput factor in basis points.
const fn weather_state_convoy_bps(weather_state: WeatherState) -> u16 {
    match weather_state {
        WeatherState::Clear => CONVOY_WEATHER_CLEAR_BPS,
        WeatherState::MudRain => CONVOY_WEATHER_MUD_RAIN_BPS,
        WeatherState::SnowBlizzard => CONVOY_WEATHER_SNOW_BLIZZARD_BPS,
        WeatherState::RoughSeasStorm => CONVOY_WEATHER_STORM_BPS,
    }
}

/// Builds a single-pass map from `SeaZoneId` to its worst (minimum) convoy weather multiplier.
fn index_sea_zone_weather_bps(
    world: &WorldState,
) -> Result<BTreeMap<SeaZoneId, u16>, EconomyError> {
    let scenario = world.static_scenario();
    let weather_zones = &world.diplomacy_weather().weather_zones;
    let mut sea_zone_weather_bps: BTreeMap<SeaZoneId, u16> = BTreeMap::new();

    for static_hex in scenario.static_hexes() {
        if !static_hex.terrain.is_sea() {
            continue;
        }
        let Some(sea_slot) = static_hex.sea_zone else {
            continue;
        };
        let sea_zone_id = scenario
            .sea_zone_for_slot(sea_slot)
            .map_err(map_sim_error)?;
        let weather_zone_id = scenario
            .weather_zone_for_slot(static_hex.weather_zone)
            .map_err(map_sim_error)?;
        let weather_state = *weather_zones.get(weather_zone_id).ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::PreconditionFailed,
                "sea hex weather zone missing from world state",
            )
        })?;
        let hex_weather_bps = weather_state_convoy_bps(weather_state);
        sea_zone_weather_bps
            .entry(sea_zone_id.clone())
            .and_modify(|current_min| *current_min = (*current_min).min(hex_weather_bps))
            .or_insert(hex_weather_bps);
    }

    Ok(sea_zone_weather_bps)
}

/// Builds an inactive [`ConvoyRouteOutcome`] with zero throughput, interdiction, and payloads.
fn inactive_route_outcome(route_id: &ConvoyRouteId, route: &ConvoyRouteDef) -> ConvoyRouteOutcome {
    ConvoyRouteOutcome {
        route_id: route_id.clone(),
        sender: route.sender.clone(),
        receiver: route.receiver.clone(),
        active: false,
        capacity_bps: 0,
        interdiction_bps: 0,
        shipped_materials: MaterialMap::new(),
        delivered_materials: MaterialMap::new(),
        lost_materials: MaterialMap::new(),
        shipped_fuel: 0,
        delivered_fuel: 0,
        lost_fuel: 0,
    }
}

/// Evaluates whether a convoy route satisfies capitulation, diplomatic access, and port-access
/// gates, returning `Some((origin_hex, dest_hex))` when active.
fn check_convoy_route_eligibility(
    world: &WorldState,
    route: &ConvoyRouteDef,
) -> Result<Option<(sim_core::HexId, sim_core::HexId)>, EconomyError> {
    if route.sender == route.receiver {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "convoy route sender and receiver must be distinct major powers",
        ));
    }

    let major_powers = &world.diplomacy_weather().major_powers;
    let sender_state = major_powers.get(&route.sender).ok_or_else(|| {
        EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "convoy route sender major power does not exist",
        )
    })?;
    let receiver_state = major_powers.get(&route.receiver).ok_or_else(|| {
        EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "convoy route receiver major power does not exist",
        )
    })?;

    let scenario = world.static_scenario();
    let origin_hex_id = scenario.hex_id(route.origin_port).map_err(map_sim_error)?;
    let dest_hex_id = scenario.hex_id(route.dest_port).map_err(map_sim_error)?;

    if sender_state.capitulated || receiver_state.capitulated {
        return Ok(None);
    }

    let receiver_nation = NationId::Major {
        id: route.receiver.clone(),
    };
    if !world
        .can_share_friendly_access(&route.sender, &receiver_nation)
        .map_err(map_sim_error)?
    {
        return Ok(None);
    }

    let Some(origin_owner) = hex_owner_nation(world, origin_hex_id)? else {
        return Ok(None);
    };
    let Some(dest_owner) = hex_owner_nation(world, dest_hex_id)? else {
        return Ok(None);
    };

    let origin_accessible = world
        .can_share_friendly_access(&route.sender, origin_owner)
        .map_err(map_sim_error)?;
    let dest_accessible = world
        .can_share_friendly_access(&route.receiver, dest_owner)
        .map_err(map_sim_error)?;

    if origin_accessible && dest_accessible {
        Ok(Some((origin_hex_id, dest_hex_id)))
    } else {
        Ok(None)
    }
}

/// Computes effective port-and-weather convoy throughput capacity in basis points (`0..=10_000`).
fn compute_route_capacity_bps(
    world: &WorldState,
    route: &ConvoyRouteDef,
    origin_hex_id: sim_core::HexId,
    dest_hex_id: sim_core::HexId,
    sea_zone_weather_bps: &BTreeMap<SeaZoneId, u16>,
) -> Result<u16, EconomyError> {
    let scenario = world.static_scenario();
    let weather_zones = &world.diplomacy_weather().weather_zones;

    let origin_dynamic = world.hex_dynamic(origin_hex_id).map_err(map_sim_error)?;
    let dest_dynamic = world.hex_dynamic(dest_hex_id).map_err(map_sim_error)?;
    let port_factor_bps = hex_efficiency_bps(origin_dynamic.infra_damage)
        .min(hex_efficiency_bps(dest_dynamic.infra_damage));

    let origin_weather_zone = scenario
        .weather_zone_for_slot(
            scenario
                .static_hex(origin_hex_id)
                .map_err(map_sim_error)?
                .weather_zone,
        )
        .map_err(map_sim_error)?;
    let dest_weather_zone = scenario
        .weather_zone_for_slot(
            scenario
                .static_hex(dest_hex_id)
                .map_err(map_sim_error)?
                .weather_zone,
        )
        .map_err(map_sim_error)?;
    let origin_weather_state = *weather_zones.get(origin_weather_zone).ok_or_else(|| {
        EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "origin port weather zone missing from world state",
        )
    })?;
    let dest_weather_state = *weather_zones.get(dest_weather_zone).ok_or_else(|| {
        EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "destination port weather zone missing from world state",
        )
    })?;

    let mut worst_weather_bps = weather_state_convoy_bps(origin_weather_state)
        .min(weather_state_convoy_bps(dest_weather_state));
    for sea_zone_id in &route.sea_zone_path {
        let sea_weather_bps = sea_zone_weather_bps
            .get(sea_zone_id)
            .copied()
            .unwrap_or(CONVOY_WEATHER_CLEAR_BPS);
        worst_weather_bps = worst_weather_bps.min(sea_weather_bps);
    }

    let capacity_u32 =
        (u32::from(port_factor_bps) * u32::from(worst_weather_bps)) / u32::from(BPS_SCALE);
    u16::try_from(capacity_u32).map_err(|_| {
        EconomyError::new(
            EconomyErrorCode::IntegerOverflow,
            "convoy capacity exceeded u16 bounds",
        )
    })
}

/// Evaluates one active convoy route, deducting shipped amounts from `staged_outbound` and
/// staging delivered amounts in `staged_inbound` without same-tick chaining.
fn evaluate_active_route(
    world: &WorldState,
    route_id: &ConvoyRouteId,
    route: &ConvoyRouteDef,
    capacity_bps: u16,
    staged_outbound: &mut BTreeMap<MajorPowerId, PowerEconomyState>,
    staged_inbound: &mut StagedInboundDeliveries,
    modified_powers: &mut BTreeSet<MajorPowerId>,
) -> Result<ConvoyRouteOutcome, EconomyError> {
    let interdiction_bps = world
        .economy()
        .convoy_interdiction_bps
        .get(route_id)
        .copied()
        .unwrap_or(0)
        .min(BPS_SCALE);
    let survival_bps = i32::from(BPS_SCALE - interdiction_bps);
    let capacity_i32 = i32::from(capacity_bps);

    let sender_stockpile = staged_outbound.get_mut(&route.sender).ok_or_else(|| {
        EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "convoy route sender stockpile missing from world state",
        )
    })?;

    let mut shipped_materials = MaterialMap::new();
    let mut delivered_materials = MaterialMap::new();
    let mut lost_materials = MaterialMap::new();

    for (material_id, &route_amount) in &route.materials {
        if route_amount <= 0 {
            continue;
        }
        let planned_ship = scale_bps_i64(route_amount, capacity_i32).map_err(map_sim_error)?;
        let sender_available = material_amount(&sender_stockpile.materials, material_id);
        let actual_shipped = planned_ship.min(sender_available).max(0);
        if actual_shipped == 0 {
            continue;
        }
        let delivered = scale_bps_i64(actual_shipped, survival_bps).map_err(map_sim_error)?;
        let lost = actual_shipped - delivered;

        shipped_materials.insert(material_id.clone(), actual_shipped);
        if delivered > 0 {
            delivered_materials.insert(material_id.clone(), delivered);
            staged_inbound.credit_material(&route.receiver, material_id, delivered)?;
        }
        if lost > 0 {
            lost_materials.insert(material_id.clone(), lost);
        }
    }

    if !shipped_materials.is_empty() {
        checked_sub_materials(&mut sender_stockpile.materials, &shipped_materials)
            .map_err(map_sim_error)?;
        modified_powers.insert(route.sender.clone());
    }
    if !delivered_materials.is_empty() {
        modified_powers.insert(route.receiver.clone());
    }

    let (shipped_fuel, delivered_fuel, lost_fuel) = if route.fuel > 0 {
        let planned_fuel = scale_bps_i64(route.fuel, capacity_i32).map_err(map_sim_error)?;
        let actual_shipped_fuel = planned_fuel.min(sender_stockpile.fuel).max(0);
        if actual_shipped_fuel > 0 {
            let delivered =
                scale_bps_i64(actual_shipped_fuel, survival_bps).map_err(map_sim_error)?;
            let lost = actual_shipped_fuel - delivered;
            sender_stockpile.fuel -= actual_shipped_fuel;
            modified_powers.insert(route.sender.clone());
            if delivered > 0 {
                staged_inbound.credit_fuel(&route.receiver, delivered)?;
                modified_powers.insert(route.receiver.clone());
            }
            (actual_shipped_fuel, delivered, lost)
        } else {
            (0, 0, 0)
        }
    } else {
        (0, 0, 0)
    };

    Ok(ConvoyRouteOutcome {
        route_id: route_id.clone(),
        sender: route.sender.clone(),
        receiver: route.receiver.clone(),
        active: true,
        capacity_bps,
        interdiction_bps,
        shipped_materials,
        delivered_materials,
        lost_materials,
        shipped_fuel,
        delivered_fuel,
        lost_fuel,
    })
}

/// Applies all staged non-chaining inbound convoy deliveries onto `staged_outbound` with
/// deterministic `MAX_JS_SAFE_INT` saturation.
fn apply_inbound_deliveries(
    staged_outbound: &mut BTreeMap<MajorPowerId, PowerEconomyState>,
    staged_inbound: StagedInboundDeliveries,
) -> Result<(), EconomyError> {
    for (receiver, inbound_materials) in staged_inbound.materials {
        let receiver_stockpile = staged_outbound.get_mut(&receiver).ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::PreconditionFailed,
                "convoy route receiver stockpile missing from world state",
            )
        })?;
        for (material_id, delivered_amount) in inbound_materials {
            let current = i128::from(material_amount(&receiver_stockpile.materials, &material_id));
            let summed = current.checked_add(delivered_amount).ok_or_else(|| {
                EconomyError::new(
                    EconomyErrorCode::IntegerOverflow,
                    "convoy receiver material credit overflowed i128",
                )
            })?;
            let clamped = clamp_i128_to_safe_i64(summed);
            if clamped > 0 {
                receiver_stockpile.materials.insert(material_id, clamped);
            }
        }
    }

    for (receiver, delivered_fuel) in staged_inbound.fuel {
        let receiver_stockpile = staged_outbound.get_mut(&receiver).ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::PreconditionFailed,
                "convoy route receiver stockpile missing from world state",
            )
        })?;
        let summed_fuel = i128::from(receiver_stockpile.fuel)
            .checked_add(delivered_fuel)
            .ok_or_else(|| {
                EconomyError::new(
                    EconomyErrorCode::IntegerOverflow,
                    "convoy receiver fuel credit overflowed i128",
                )
            })?;
        receiver_stockpile.fuel = clamp_i128_to_safe_i64(summed_fuel);
    }

    Ok(())
}

/// Resolves all declared sea convoy routes in canonical `ConvoyRouteId` order with two-phase
/// non-chaining settlement.
///
/// Outbound shipments cap strictly against each sender's pre-convoy stockpile minus earlier
/// outbound routes in ascending `ConvoyRouteId` order; inbound deliveries are staged separately
/// and credited to receivers only after all routes finish evaluating. Receiver stockpiles
/// saturate at `sim_core::MAX_JS_SAFE_INT` while [`ConvoyRouteOutcome`] records pre-clamp
/// delivered amounts preserving `delivered + lost == shipped`.
///
/// # Errors
///
/// Returns [`EconomyErrorCode::MatchEnded`] when a victor is declared,
/// [`EconomyErrorCode::PreconditionFailed`] on corrupted route definitions or missing stockpiles,
/// [`EconomyErrorCode::IntegerOverflow`], or [`EconomyErrorCode::SimCoreError`] with strictly
/// zero `WorldState` mutation.
pub fn resolve_convoy_routes(world: &mut WorldState) -> Result<ConvoyPhaseReport, EconomyError> {
    ensure_match_active(world)?;

    let sea_zone_weather_bps = index_sea_zone_weather_bps(world)?;
    let mut staged_outbound = world.economy().stockpiles.clone();
    let mut staged_inbound = StagedInboundDeliveries::new();
    let mut modified_powers: BTreeSet<MajorPowerId> = BTreeSet::new();
    let mut route_outcomes = Vec::with_capacity(world.static_scenario().convoy_routes().len());

    for (route_id, route) in world.static_scenario().convoy_routes() {
        let Some((origin_hex_id, dest_hex_id)) = check_convoy_route_eligibility(world, route)?
        else {
            route_outcomes.push(inactive_route_outcome(route_id, route));
            continue;
        };

        let capacity_bps = compute_route_capacity_bps(
            world,
            route,
            origin_hex_id,
            dest_hex_id,
            &sea_zone_weather_bps,
        )?;
        let outcome = evaluate_active_route(
            world,
            route_id,
            route,
            capacity_bps,
            &mut staged_outbound,
            &mut staged_inbound,
            &mut modified_powers,
        )?;
        route_outcomes.push(outcome);
    }

    apply_inbound_deliveries(&mut staged_outbound, staged_inbound)?;

    // Commit modified power stockpiles in ascending MajorPowerId order.
    for power_id in modified_powers {
        if let Some(updated_stockpile) = staged_outbound.remove(&power_id) {
            world
                .set_power_economy(&power_id, updated_stockpile)
                .map_err(map_sim_error)?;
        }
    }

    Ok(ConvoyPhaseReport {
        routes: route_outcomes,
    })
}
