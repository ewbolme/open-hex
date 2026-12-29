//! Start-of-power-turn developed deposit extraction, controlled land-hex VP × mobilization
//! manpower replenishment, and pure national-aggregate Military Factory scaling (`G-2`, `INV-4`).

use std::collections::BTreeMap;

use sim_core::{
    BPS_SCALE, MajorPowerId, MaterialId, MaterialMap, NationId, PowerEconomyState, WorldState,
    checked_sub_materials, material_amount, scale_bps_i64,
};

use crate::MANPOWER_PER_VP_FULL_MOBILIZATION;
use crate::diplomacy::is_actively_controlled_by_power;
use crate::error::{EconomyError, EconomyErrorCode, map_sim_error};
use crate::quotes::{
    clamp_i128_to_safe_i64, hex_efficiency_bps, saturating_add_material_amount,
    saturating_add_safe_i64,
};

/// Staged outputs of extraction, manpower replenishment, and factory scaling prior to commit.
pub(crate) struct StagedIndustrialTick {
    /// Updated stockpile ready for atomic `set_power_economy`.
    pub(crate) staged_stockpile: PowerEconomyState,
    /// Saturated total materials extracted from developed controlled deposits.
    pub(crate) extracted_materials: MaterialMap,
    /// Saturated total fuel extracted from developed controlled deposits.
    pub(crate) extracted_fuel: i64,
    /// Saturated total manpower gained across controlled major and aligned-minor land hexes.
    pub(crate) manpower_gained: i64,
    /// Nominal full-capacity Military IC prior to raw-material coverage scaling.
    pub(crate) nominal_ic: i64,
    /// Actual Military IC produced and written to `available_ic`.
    pub(crate) produced_ic: i64,
    /// Raw materials consumed by Military Factory scaling.
    pub(crate) consumed_materials: MaterialMap,
    /// Raw-material coverage ratio written to `last_ic_headroom_bps`.
    pub(crate) ic_headroom_bps: u16,
}

/// Aggregated controlled-territory victory points per nation and effective military factory bps.
struct ControlledTerritoryTotals {
    victory_points_by_nation: BTreeMap<NationId, i128>,
    total_effective_factory_bps: i128,
}

/// Extracts developed deposits controlled by `power` in ascending `HexId` order, saturating both
/// `staged_stockpile` and report totals at `MAX_JS_SAFE_INT`.
fn extract_developed_deposits(
    world: &WorldState,
    power: &MajorPowerId,
    staged_stockpile: &mut PowerEconomyState,
) -> Result<(MaterialMap, i64), EconomyError> {
    let mut extracted_materials = MaterialMap::new();
    let mut extracted_fuel: i64 = 0;

    for (hex_id, deposit) in world.static_scenario().deposit_hexes() {
        let dynamic_hex = world.hex_dynamic(*hex_id).map_err(map_sim_error)?;
        if !dynamic_hex.mine_developed {
            continue;
        }
        let Some(owner_slot) = dynamic_hex.owner else {
            continue;
        };
        let owner_nation = world.nation_for_slot(owner_slot).map_err(map_sim_error)?;
        if !is_actively_controlled_by_power(world, owner_nation, power) {
            continue;
        }

        let efficiency_bps = i32::from(hex_efficiency_bps(dynamic_hex.infra_damage));
        for (material_id, &base_yield) in &deposit.yield_per_turn {
            if base_yield <= 0 {
                continue;
            }
            let mined_quantity =
                scale_bps_i64(base_yield, efficiency_bps).map_err(map_sim_error)?;
            if mined_quantity > 0 {
                saturating_add_material_amount(
                    &mut extracted_materials,
                    material_id,
                    mined_quantity,
                );
                saturating_add_material_amount(
                    &mut staged_stockpile.materials,
                    material_id,
                    mined_quantity,
                );
            }
        }

        if deposit.fuel_yield > 0 {
            let mined_fuel =
                scale_bps_i64(deposit.fuel_yield, efficiency_bps).map_err(map_sim_error)?;
            if mined_fuel > 0 {
                extracted_fuel = saturating_add_safe_i64(extracted_fuel, mined_fuel);
                staged_stockpile.fuel = saturating_add_safe_i64(staged_stockpile.fuel, mined_fuel);
            }
        }
    }

    Ok((extracted_materials, extracted_fuel))
}

/// Scans all land hexes in ascending `HexId` order to sum controlled victory points per nation
/// and total damage-adjusted military factory capacity in basis points.
fn collect_controlled_territory_totals(
    world: &WorldState,
    power: &MajorPowerId,
) -> Result<ControlledTerritoryTotals, EconomyError> {
    let mut victory_points_by_nation: BTreeMap<NationId, i128> = BTreeMap::new();
    let mut total_effective_factory_bps: i128 = 0;

    for (static_hex, dynamic_hex) in world
        .static_scenario()
        .static_hexes()
        .iter()
        .zip(world.hexes().iter())
    {
        if !static_hex.terrain.is_land() {
            continue;
        }
        let Some(owner_slot) = dynamic_hex.owner else {
            continue;
        };
        let owner_nation = world.nation_for_slot(owner_slot).map_err(map_sim_error)?;
        if !is_actively_controlled_by_power(world, owner_nation, power) {
            continue;
        }

        if static_hex.victory_points > 0 {
            let victory_points_entry = victory_points_by_nation
                .entry(owner_nation.clone())
                .or_insert(0);
            *victory_points_entry = victory_points_entry
                .checked_add(i128::from(static_hex.victory_points))
                .ok_or_else(|| {
                    EconomyError::new(
                        EconomyErrorCode::IntegerOverflow,
                        "victory point sum overflowed i128",
                    )
                })?;
        }

        if dynamic_hex.military_factories > 0 {
            let efficiency_bps = i128::from(hex_efficiency_bps(dynamic_hex.infra_damage));
            let hex_factory_bps = i128::from(dynamic_hex.military_factories)
                .checked_mul(efficiency_bps)
                .ok_or_else(|| {
                    EconomyError::new(
                        EconomyErrorCode::IntegerOverflow,
                        "effective military factory capacity overflowed i128",
                    )
                })?;
            total_effective_factory_bps = total_effective_factory_bps
                .checked_add(hex_factory_bps)
                .ok_or_else(|| {
                    EconomyError::new(
                        EconomyErrorCode::IntegerOverflow,
                        "national effective military factory capacity overflowed i128",
                    )
                })?;
        }
    }

    Ok(ControlledTerritoryTotals {
        victory_points_by_nation,
        total_effective_factory_bps,
    })
}

/// Resolves `mobilization_bps` for a major power or minor nation from `world`.
fn nation_mobilization_bps(world: &WorldState, nation: &NationId) -> Result<u16, EconomyError> {
    match nation {
        NationId::Major { id } => world
            .diplomacy_weather()
            .major_powers
            .get(id)
            .map(|power_state| power_state.mobilization_bps)
            .ok_or_else(|| {
                EconomyError::new(
                    EconomyErrorCode::PreconditionFailed,
                    "major power missing from diplomacy state",
                )
            }),
        NationId::Minor { id } => world
            .diplomacy_weather()
            .minor_nations
            .get(id)
            .map(|minor_state| minor_state.mobilization_bps)
            .ok_or_else(|| {
                EconomyError::new(
                    EconomyErrorCode::PreconditionFailed,
                    "minor nation missing from diplomacy state",
                )
            }),
    }
}

/// Computes controlled land-hex VP × mobilization manpower replenishment and credits
/// `staged_stockpile.manpower` with `MAX_JS_SAFE_INT` saturation.
fn apply_manpower_replenishment(
    world: &WorldState,
    victory_points_by_nation: &BTreeMap<NationId, i128>,
    staged_stockpile: &mut PowerEconomyState,
) -> Result<i64, EconomyError> {
    let mut manpower_gained: i64 = 0;

    for (nation_id, &nation_vp_sum) in victory_points_by_nation {
        let mobilization_bps = nation_mobilization_bps(world, nation_id)?;
        let numerator = nation_vp_sum
            .checked_mul(i128::from(MANPOWER_PER_VP_FULL_MOBILIZATION))
            .and_then(|product| product.checked_mul(i128::from(mobilization_bps)))
            .ok_or_else(|| {
                EconomyError::new(
                    EconomyErrorCode::IntegerOverflow,
                    "manpower replenishment product overflowed i128",
                )
            })?;
        let nation_manpower = numerator / i128::from(BPS_SCALE);
        manpower_gained = clamp_i128_to_safe_i64(
            i128::from(manpower_gained)
                .checked_add(nation_manpower)
                .ok_or_else(|| {
                    EconomyError::new(
                        EconomyErrorCode::IntegerOverflow,
                        "total manpower gained overflowed i128",
                    )
                })?,
        );
        staged_stockpile.manpower = clamp_i128_to_safe_i64(
            i128::from(staged_stockpile.manpower)
                .checked_add(nation_manpower)
                .ok_or_else(|| {
                    EconomyError::new(
                        EconomyErrorCode::IntegerOverflow,
                        "manpower reserve accumulation overflowed i128",
                    )
                })?,
        );
    }

    Ok(manpower_gained)
}

/// Full-capacity demand and available balance for one positive factory recipe material.
struct FactoryMaterialDemand<'a> {
    material_id: &'a MaterialId,
    full_demand: i128,
    available: i128,
}

/// Evaluates national-aggregate raw-material coverage ratios across positive factory recipe inputs.
fn compute_factory_material_coverage<'a>(
    input_recipe: &'a MaterialMap,
    available_materials: &MaterialMap,
    total_effective_factory_bps: i128,
) -> Result<(u16, Vec<FactoryMaterialDemand<'a>>), EconomyError> {
    let mut positive_demands = Vec::new();
    let mut min_ratio_bps = BPS_SCALE;

    for (material_id, &recipe_per_factory) in input_recipe {
        if recipe_per_factory <= 0 {
            continue;
        }
        let demand_numerator = total_effective_factory_bps
            .checked_mul(i128::from(recipe_per_factory))
            .and_then(|product| product.checked_add(i128::from(BPS_SCALE - 1)))
            .ok_or_else(|| {
                EconomyError::new(
                    EconomyErrorCode::IntegerOverflow,
                    "factory material demand overflowed i128",
                )
            })?;
        let full_demand = demand_numerator / i128::from(BPS_SCALE);
        let available = i128::from(material_amount(available_materials, material_id));
        let ratio_bps_i128 = if available >= full_demand {
            i128::from(BPS_SCALE)
        } else {
            let scaled_available =
                available
                    .checked_mul(i128::from(BPS_SCALE))
                    .ok_or_else(|| {
                        EconomyError::new(
                            EconomyErrorCode::IntegerOverflow,
                            "factory material coverage ratio overflowed i128",
                        )
                    })?;
            scaled_available / full_demand
        };
        let ratio_bps = u16::try_from(ratio_bps_i128).map_err(|_| {
            EconomyError::new(
                EconomyErrorCode::IntegerOverflow,
                "factory coverage ratio exceeded u16 bounds",
            )
        })?;
        min_ratio_bps = min_ratio_bps.min(ratio_bps);
        positive_demands.push(FactoryMaterialDemand {
            material_id,
            full_demand,
            available,
        });
    }

    Ok((min_ratio_bps, positive_demands))
}

/// Computes ceiling raw-material consumption for `produced_ic > 0` bounded by `available`.
fn bill_factory_material_consumption(
    positive_demands: &[FactoryMaterialDemand<'_>],
    nominal_ic: i64,
    produced_ic: i64,
) -> Result<MaterialMap, EconomyError> {
    let mut consumed_materials = MaterialMap::new();
    let nominal_ic_i128 = i128::from(nominal_ic);
    let produced_ic_i128 = i128::from(produced_ic);

    for demand in positive_demands {
        let billed_numerator = demand
            .full_demand
            .checked_mul(produced_ic_i128)
            .and_then(|product| product.checked_add(nominal_ic_i128 - 1))
            .ok_or_else(|| {
                EconomyError::new(
                    EconomyErrorCode::IntegerOverflow,
                    "factory material ceiling billing overflowed i128",
                )
            })?;
        let consumed_i128 = (billed_numerator / nominal_ic_i128).min(demand.available);
        let consumed = i64::try_from(consumed_i128).map_err(|_| {
            EconomyError::new(
                EconomyErrorCode::IntegerOverflow,
                "consumed material quantity exceeded i64 bounds",
            )
        })?;
        if consumed > 0 {
            consumed_materials.insert(demand.material_id.clone(), consumed);
        }
    }

    Ok(consumed_materials)
}

/// Computes pure national-aggregate Military Factory scaling over `staged_stockpile` using
/// turn-start pre-breakthrough `effective_ic_efficiency_bps`.
fn scale_national_military_factories(
    world: &WorldState,
    power: &MajorPowerId,
    total_effective_factory_bps: i128,
    staged_stockpile: &mut PowerEconomyState,
) -> Result<(i64, i64, MaterialMap, u16), EconomyError> {
    let factory_rules = world.static_scenario().economy_rules();
    let tech_ic_bonus_bps = world
        .effective_ic_efficiency_bps(power)
        .map_err(map_sim_error)?;
    let tech_multiplier_bps = (i128::from(BPS_SCALE) + i128::from(tech_ic_bonus_bps)).max(0);

    let bps_squared = i128::from(BPS_SCALE) * i128::from(BPS_SCALE);
    let nominal_numerator = total_effective_factory_bps
        .checked_mul(i128::from(factory_rules.ic_per_military_factory))
        .and_then(|product| product.checked_mul(tech_multiplier_bps))
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::IntegerOverflow,
                "nominal Military IC numerator overflowed i128",
            )
        })?;
    let nominal_ic = clamp_i128_to_safe_i64(nominal_numerator / bps_squared);

    if total_effective_factory_bps == 0 || nominal_ic == 0 {
        staged_stockpile.available_ic = 0;
        staged_stockpile.last_ic_headroom_bps = 0;
        return Ok((nominal_ic, 0, MaterialMap::new(), 0));
    }

    let (min_ratio_bps, positive_demands) = compute_factory_material_coverage(
        &factory_rules.input_recipe,
        &staged_stockpile.materials,
        total_effective_factory_bps,
    )?;

    let produced_ic = scale_bps_i64(nominal_ic, i32::from(min_ratio_bps)).map_err(map_sim_error)?;
    if produced_ic == 0 {
        staged_stockpile.available_ic = 0;
        staged_stockpile.last_ic_headroom_bps = min_ratio_bps;
        return Ok((nominal_ic, 0, MaterialMap::new(), min_ratio_bps));
    }

    let consumed_materials =
        bill_factory_material_consumption(&positive_demands, nominal_ic, produced_ic)?;
    checked_sub_materials(&mut staged_stockpile.materials, &consumed_materials)
        .map_err(map_sim_error)?;
    staged_stockpile.available_ic = produced_ic;
    staged_stockpile.last_ic_headroom_bps = min_ratio_bps;
    Ok((nominal_ic, produced_ic, consumed_materials, min_ratio_bps))
}

/// Precomputes start-of-turn deposit extraction, manpower replenishment, and Military Factory
/// scaling for `power` without mutating `world`.
pub(crate) fn stage_industrial_tick(
    world: &WorldState,
    power: &MajorPowerId,
) -> Result<StagedIndustrialTick, EconomyError> {
    let mut staged_stockpile = world
        .economy()
        .stockpiles
        .get(power)
        .cloned()
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::PreconditionFailed,
                "major power stockpile missing from world state",
            )
        })?;

    let (extracted_materials, extracted_fuel) =
        extract_developed_deposits(world, power, &mut staged_stockpile)?;
    let territory_totals = collect_controlled_territory_totals(world, power)?;
    let manpower_gained = apply_manpower_replenishment(
        world,
        &territory_totals.victory_points_by_nation,
        &mut staged_stockpile,
    )?;
    let (nominal_ic, produced_ic, consumed_materials, ic_headroom_bps) =
        scale_national_military_factories(
            world,
            power,
            territory_totals.total_effective_factory_bps,
            &mut staged_stockpile,
        )?;

    Ok(StagedIndustrialTick {
        staged_stockpile,
        extracted_materials,
        extracted_fuel,
        manpower_gained,
        nominal_ic,
        produced_ic,
        consumed_materials,
        ic_headroom_bps,
    })
}
