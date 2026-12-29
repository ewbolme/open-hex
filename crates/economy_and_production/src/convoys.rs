//! Deterministic sea convoy route resolution with port-damage and weather capacity scaling,
//! interdiction loss conservation, and non-chaining two-phase settlement (`G-3`, `INV-1`,
//! `INV-2`, `INV-4`).

use std::collections::{BTreeMap, BTreeSet};

use sim_core::{
    BPS_SCALE, ConvoyRouteDef, ConvoyRouteId, HexId, MajorPowerId, MajorPowerState, MaterialId,
    MaterialMap, NationId, PowerEconomyState, SeaZoneId, WeatherState, WorldState,
    checked_sub_materials, material_amount, scale_bps_i64,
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

/// Verified origin and destination port [`HexId`]s for an eligible active convoy route.
struct EligibleRoutePorts {
    origin_hex_id: HexId,
    destination_hex_id: HexId,
}

/// Computed outbound shipment, interdiction survival, and loss quantities for one convoy payload.
struct ConvoyTransferOutcome {
    shipped: i64,
    delivered: i64,
    lost: i64,
}

/// Aggregated material shipment, delivery, and interdiction-loss maps for one active convoy route.
struct SettledRouteMaterials {
    shipped: MaterialMap,
    delivered: MaterialMap,
    lost: MaterialMap,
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

/// Resolves a route endpoint's [`MajorPowerState`], failing closed when absent from `world`.
fn route_endpoint_power_state<'a>(
    world: &'a WorldState,
    power_id: &MajorPowerId,
) -> Result<&'a MajorPowerState, EconomyError> {
    world
        .diplomacy_weather()
        .major_powers
        .get(power_id)
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::PreconditionFailed,
                "convoy route endpoint major power does not exist",
            )
        })
}

/// Evaluates whether a convoy route satisfies distinct-power, capitulation, diplomatic access,
/// and port-access gates, returning `Some(EligibleRoutePorts)` when active.
fn check_convoy_route_eligibility(
    world: &WorldState,
    route: &ConvoyRouteDef,
) -> Result<Option<EligibleRoutePorts>, EconomyError> {
    if route.sender == route.receiver {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "convoy route sender and receiver must be distinct major powers",
        ));
    }

    let sender_state = route_endpoint_power_state(world, &route.sender)?;
    let receiver_state = route_endpoint_power_state(world, &route.receiver)?;
    let scenario = world.static_scenario();
    let origin_hex_id = scenario.hex_id(route.origin_port).map_err(map_sim_error)?;
    let destination_hex_id = scenario.hex_id(route.dest_port).map_err(map_sim_error)?;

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

    let (Some(origin_owner), Some(destination_owner)) = (
        hex_owner_nation(world, origin_hex_id)?,
        hex_owner_nation(world, destination_hex_id)?,
    ) else {
        return Ok(None);
    };

    let origin_accessible = world
        .can_share_friendly_access(&route.sender, origin_owner)
        .map_err(map_sim_error)?;
    let destination_accessible = world
        .can_share_friendly_access(&route.receiver, destination_owner)
        .map_err(map_sim_error)?;

    if origin_accessible && destination_accessible {
        Ok(Some(EligibleRoutePorts {
            origin_hex_id,
            destination_hex_id,
        }))
    } else {
        Ok(None)
    }
}

/// Resolves the convoy throughput weather multiplier in basis points for a land port hex.
fn port_hex_weather_bps(world: &WorldState, hex_id: HexId) -> Result<u16, EconomyError> {
    let scenario = world.static_scenario();
    let static_hex = scenario.static_hex(hex_id).map_err(map_sim_error)?;
    let weather_zone_id = scenario
        .weather_zone_for_slot(static_hex.weather_zone)
        .map_err(map_sim_error)?;
    let weather_state = *world
        .diplomacy_weather()
        .weather_zones
        .get(weather_zone_id)
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::PreconditionFailed,
                "port hex weather zone missing from world state",
            )
        })?;
    Ok(weather_state_convoy_bps(weather_state))
}

/// Computes effective port-and-weather convoy throughput capacity in basis points (`0..=10_000`).
fn compute_route_capacity_bps(
    world: &WorldState,
    route: &ConvoyRouteDef,
    ports: &EligibleRoutePorts,
    sea_zone_weather_bps: &BTreeMap<SeaZoneId, u16>,
) -> Result<u16, EconomyError> {
    let origin_damage = world
        .hex_dynamic(ports.origin_hex_id)
        .map_err(map_sim_error)?
        .infra_damage;
    let destination_damage = world
        .hex_dynamic(ports.destination_hex_id)
        .map_err(map_sim_error)?
        .infra_damage;
    let port_factor_bps =
        hex_efficiency_bps(origin_damage).min(hex_efficiency_bps(destination_damage));

    let mut worst_weather_bps = port_hex_weather_bps(world, ports.origin_hex_id)?
        .min(port_hex_weather_bps(world, ports.destination_hex_id)?);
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

/// Scales `planned_amount` by route capacity, caps against `available`, and splits surviving
/// delivery from interdiction loss preserving `delivered + lost == shipped`.
fn compute_convoy_transfer(
    planned_amount: i64,
    available: i64,
    capacity_bps: i32,
    survival_bps: i32,
) -> Result<ConvoyTransferOutcome, EconomyError> {
    if planned_amount <= 0 {
        return Ok(ConvoyTransferOutcome {
            shipped: 0,
            delivered: 0,
            lost: 0,
        });
    }
    let planned_ship = scale_bps_i64(planned_amount, capacity_bps).map_err(map_sim_error)?;
    let shipped = planned_ship.min(available).max(0);
    if shipped == 0 {
        return Ok(ConvoyTransferOutcome {
            shipped: 0,
            delivered: 0,
            lost: 0,
        });
    }
    let delivered = scale_bps_i64(shipped, survival_bps).map_err(map_sim_error)?;
    let lost = shipped - delivered;
    Ok(ConvoyTransferOutcome {
        shipped,
        delivered,
        lost,
    })
}

/// Deducts shipped route materials from `sender_stockpile` and stages surviving deliveries in
/// `staged_inbound`.
fn settle_route_materials(
    route: &ConvoyRouteDef,
    capacity_bps: i32,
    survival_bps: i32,
    sender_stockpile: &mut PowerEconomyState,
    staged_inbound: &mut StagedInboundDeliveries,
    modified_powers: &mut BTreeSet<MajorPowerId>,
) -> Result<SettledRouteMaterials, EconomyError> {
    let mut shipped = MaterialMap::new();
    let mut delivered = MaterialMap::new();
    let mut lost = MaterialMap::new();

    for (material_id, &route_amount) in &route.materials {
        let sender_available = material_amount(&sender_stockpile.materials, material_id);
        let transfer =
            compute_convoy_transfer(route_amount, sender_available, capacity_bps, survival_bps)?;
        if transfer.shipped == 0 {
            continue;
        }
        shipped.insert(material_id.clone(), transfer.shipped);
        if transfer.delivered > 0 {
            delivered.insert(material_id.clone(), transfer.delivered);
            staged_inbound.credit_material(&route.receiver, material_id, transfer.delivered)?;
        }
        if transfer.lost > 0 {
            lost.insert(material_id.clone(), transfer.lost);
        }
    }

    if !shipped.is_empty() {
        checked_sub_materials(&mut sender_stockpile.materials, &shipped).map_err(map_sim_error)?;
        modified_powers.insert(route.sender.clone());
    }
    if !delivered.is_empty() {
        modified_powers.insert(route.receiver.clone());
    }

    Ok(SettledRouteMaterials {
        shipped,
        delivered,
        lost,
    })
}

/// Deducts shipped route fuel from `sender_stockpile` and stages surviving fuel delivery in
/// `staged_inbound`.
fn settle_route_fuel(
    route: &ConvoyRouteDef,
    capacity_bps: i32,
    survival_bps: i32,
    sender_stockpile: &mut PowerEconomyState,
    staged_inbound: &mut StagedInboundDeliveries,
    modified_powers: &mut BTreeSet<MajorPowerId>,
) -> Result<ConvoyTransferOutcome, EconomyError> {
    let transfer = compute_convoy_transfer(
        route.fuel,
        sender_stockpile.fuel,
        capacity_bps,
        survival_bps,
    )?;
    if transfer.shipped > 0 {
        sender_stockpile.fuel -= transfer.shipped;
        modified_powers.insert(route.sender.clone());
        if transfer.delivered > 0 {
            staged_inbound.credit_fuel(&route.receiver, transfer.delivered)?;
            modified_powers.insert(route.receiver.clone());
        }
    }
    Ok(transfer)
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

    let settled_materials = settle_route_materials(
        route,
        capacity_i32,
        survival_bps,
        sender_stockpile,
        staged_inbound,
        modified_powers,
    )?;
    let settled_fuel = settle_route_fuel(
        route,
        capacity_i32,
        survival_bps,
        sender_stockpile,
        staged_inbound,
        modified_powers,
    )?;

    Ok(ConvoyRouteOutcome {
        route_id: route_id.clone(),
        sender: route.sender.clone(),
        receiver: route.receiver.clone(),
        active: true,
        capacity_bps,
        interdiction_bps,
        shipped_materials: settled_materials.shipped,
        delivered_materials: settled_materials.delivered,
        lost_materials: settled_materials.lost,
        shipped_fuel: settled_fuel.shipped,
        delivered_fuel: settled_fuel.delivered,
        lost_fuel: settled_fuel.lost,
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
        let Some(ports) = check_convoy_route_eligibility(world, route)? else {
            route_outcomes.push(inactive_route_outcome(route_id, route));
            continue;
        };

        let capacity_bps = compute_route_capacity_bps(world, route, &ports, &sea_zone_weather_bps)?;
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
