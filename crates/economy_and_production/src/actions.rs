//! Atomic two-phase execution of all 10 `sim_core::EconomyAction` variants with strict parity
//! against `EconomyActionValidator` and zero `WorldState` mutation on error (`G-5`, `INV-2`,
//! `INV-3`, `INV-4`, `INV-5`, `INV-6`).

use sim_core::{
    AirWingId, BPS_SCALE, CommandNodeId, EconomyAction, GroundUnitLocation, HexCoord, HexId,
    MAX_JS_SAFE_INT, MajorPowerId, MaterialMap, NationId, PowerEconomyState, ProductionQueueItem,
    RefitEntityRef, ShipId, TechTrackId, UnitId, UnitTypeId, VeterancyXp, WorldState,
    checked_sub_materials,
};

use crate::diplomacy::{
    clone_power_stockpile, ensure_active_major_power, ensure_match_active, hex_owner_nation,
    is_actively_controlled_by_power,
};
use crate::error::{EconomyError, EconomyErrorCode, map_sim_error};
use crate::queue_sanitization::{is_operational_command_node, sanitize_power_production_queue};
use crate::quotes::{compute_infra_repair_points, compute_reinforce_cost, strip_zero_materials};
use crate::templates::{UnitDomain, UnitTemplateRef, resolve_unit_template};
use crate::types::{
    EconomyActionOutcome, InfraRepairQuoteInput, ReinforceBaseCosts, ReinforceCostQuote,
};
use crate::{
    MAX_INFRA_DAMAGE, MAX_PRODUCTION_QUEUE_LEN, MIN_SUPPLY_LEVEL_FOR_REFIT, REFIT_IC_COST,
};

/// Borrowed entity reference unifying ground units, port ships, and air wings for maintenance.
enum MaintenanceTargetRef<'a> {
    GroundUnit(&'a UnitId),
    PortShip(&'a ShipId),
    AirWing(&'a AirWingId),
}

impl<'a> From<&'a RefitEntityRef> for MaintenanceTargetRef<'a> {
    /// Converts a [`RefitEntityRef`] into a borrowed [`MaintenanceTargetRef`].
    fn from(target: &'a RefitEntityRef) -> Self {
        match target {
            RefitEntityRef::GroundUnit { id } => Self::GroundUnit(id),
            RefitEntityRef::PortShip { id } => Self::PortShip(id),
            RefitEntityRef::AirWing { id } => Self::AirWing(id),
        }
    }
}

/// Domain-specific entity handle carrying preserved fields needed for atomic maintenance commits.
enum MaintenanceCommitTarget {
    GroundUnit {
        unit_id: UnitId,
        strength_bps: u16,
        veterancy: VeterancyXp,
    },
    PortShip {
        ship_id: ShipId,
        hp_bps: u16,
        veterancy: VeterancyXp,
    },
    AirWing {
        air_wing_id: AirWingId,
        strength_bps: u16,
        veterancy: VeterancyXp,
    },
}

/// Authoritative snapshot of a ground unit, port ship, or air wing resolved for reinforce or refit.
struct ResolvedMaintenanceTarget<'a> {
    owner_nation: &'a NationId,
    hex_id: HexId,
    has_acted: bool,
    current_bps: u16,
    current_veterancy: VeterancyXp,
    current_refit_tier: u8,
    tech_track: Option<&'a TechTrackId>,
    base_costs: ReinforceBaseCosts<'a>,
    commit_target: MaintenanceCommitTarget,
}

/// Pre-validated stockpile deduction, quote, restored strength/HP, and diluted XP ready to commit.
struct StagedReinforceUpdate {
    staged_stockpile: PowerEconomyState,
    quote: ReinforceCostQuote,
    updated_bps: u16,
    diluted_veterancy: VeterancyXp,
}

/// Pre-validated refit stockpile deduction, spent materials, unlocked tier, and target handle.
struct StagedRefitUpdate {
    staged_stockpile: PowerEconomyState,
    materials_spent: MaterialMap,
    unlocked_tier: u8,
    commit_target: MaintenanceCommitTarget,
}

/// Verified land hex and unit template resolved for `QueueProduction`.
struct ValidatedQueueTarget<'a> {
    target_hex_id: HexId,
    template: UnitTemplateRef<'a>,
}

/// Validates and atomically executes a single [`EconomyAction`] against `world`.
///
/// Re-verifies match victory, active non-capitulated `active_power`, and every domain precondition
/// before issuing any `WorldState` mutator. Never increments `world.turn_meta().action_seq`.
///
/// # Errors
///
/// Returns [`EconomyErrorCode::MatchEnded`], [`EconomyErrorCode::InactivePower`],
/// [`EconomyErrorCode::PreconditionFailed`], [`EconomyErrorCode::IntegerOverflow`], or
/// [`EconomyErrorCode::SimCoreError`] with strictly zero `WorldState` mutation.
pub fn execute_economy_action(
    world: &mut WorldState,
    action: &EconomyAction,
) -> Result<EconomyActionOutcome, EconomyError> {
    ensure_match_active(world)?;
    let active_power = world.active_power().clone();
    let power_mobilization_bps = ensure_active_major_power(world, &active_power)?.mobilization_bps;

    match action {
        EconomyAction::ConvertCivilianFactory { hex, count } => execute_convert_civilian_factory(
            world,
            &active_power,
            power_mobilization_bps,
            *hex,
            *count,
        ),
        EconomyAction::BuildMilitaryFactory { hex, count } => {
            execute_build_military_factory(world, &active_power, *hex, *count)
        }
        EconomyAction::DevelopMine { hex } => execute_develop_mine(world, &active_power, *hex),
        EconomyAction::RepairInfra { hex, ic_spend } => {
            execute_repair_infra(world, &active_power, *hex, ic_spend.get())
        }
        EconomyAction::InvestResearch {
            tech_track_id,
            ic_spend,
        } => execute_invest_research(world, &active_power, tech_track_id, ic_spend.get()),
        EconomyAction::QueueProduction {
            unit_type_id,
            target_hex,
            command_node_id,
            owner_nation,
        } => execute_queue_production(
            world,
            &active_power,
            unit_type_id,
            *target_hex,
            command_node_id,
            owner_nation,
        ),
        EconomyAction::ReinforceGroundUnit { unit_id } => execute_reinforce_target(
            world,
            &active_power,
            MaintenanceTargetRef::GroundUnit(unit_id),
        ),
        EconomyAction::RepairPortShip { ship_id } => execute_reinforce_target(
            world,
            &active_power,
            MaintenanceTargetRef::PortShip(ship_id),
        ),
        EconomyAction::ReinforceAirWing { air_wing_id } => execute_reinforce_target(
            world,
            &active_power,
            MaintenanceTargetRef::AirWing(air_wing_id),
        ),
        EconomyAction::RefitEntity { target } => execute_refit_entity(world, &active_power, target),
    }
}

/// Resolves an in-bounds land hex coordinate to [`HexId`], failing with `PreconditionFailed`.
fn resolve_land_hex_in_world(world: &WorldState, coord: HexCoord) -> Result<HexId, EconomyError> {
    let scenario = world.static_scenario();
    let hex_id = scenario.hex_id(coord).map_err(|_| {
        EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "target hex coordinate lies outside map bounds",
        )
    })?;
    let static_hex = scenario.static_hex(hex_id).map_err(map_sim_error)?;
    if !static_hex.terrain.is_land() {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "economy action requires a land hex",
        ));
    }
    Ok(hex_id)
}

/// Verifies `hex_id` is owned by `active_power` or its active aligned minor.
fn ensure_hex_controlled_in_world(
    world: &WorldState,
    active_power: &MajorPowerId,
    hex_id: HexId,
) -> Result<(), EconomyError> {
    let Some(owner_nation) = hex_owner_nation(world, hex_id)? else {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "target hex is unowned",
        ));
    };
    if !is_actively_controlled_by_power(world, owner_nation, active_power) {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "target hex is not controlled by the active major power",
        ));
    }
    Ok(())
}

/// Verifies `hex_id` is owned by a nation satisfying `can_share_friendly_access` for `active_power`.
fn ensure_hex_friendly_accessible_in_world(
    world: &WorldState,
    active_power: &MajorPowerId,
    hex_id: HexId,
) -> Result<(), EconomyError> {
    let Some(owner_nation) = hex_owner_nation(world, hex_id)? else {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "target hex is unowned",
        ));
    };
    if !world
        .can_share_friendly_access(active_power, owner_nation)
        .map_err(map_sim_error)?
    {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "active power lacks friendly diplomatic access to target hex",
        ));
    }
    Ok(())
}

/// Verifies friendly access and `supply_level >= MIN_SUPPLY_LEVEL_FOR_REFIT` on `hex_id`.
fn ensure_supplied_friendly_hex(
    world: &WorldState,
    active_power: &MajorPowerId,
    hex_id: HexId,
) -> Result<(), EconomyError> {
    ensure_hex_friendly_accessible_in_world(world, active_power, hex_id)?;
    let supply_level = world
        .hex_dynamic(hex_id)
        .map_err(map_sim_error)?
        .supply_level;
    if supply_level < MIN_SUPPLY_LEVEL_FOR_REFIT {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "hex supply level is below MIN_SUPPLY_LEVEL_FOR_REFIT",
        ));
    }
    Ok(())
}

/// Builds an [`EconomyActionOutcome`] recording strictly Military IC expenditure.
fn ic_only_outcome(ic_spent: i64) -> EconomyActionOutcome {
    EconomyActionOutcome {
        ic_spent,
        manpower_spent: 0,
        materials_spent: MaterialMap::new(),
        infra_repaired: 0,
        restored_bps: 0,
        new_refit_tier: None,
    }
}

/// Computes `count * cost_per_unit` in checked `i128` and deducts it from `staged_stockpile`.
fn deduct_scaled_factory_ic(
    staged_stockpile: &mut PowerEconomyState,
    count: u16,
    cost_per_unit: i64,
) -> Result<i64, EconomyError> {
    if count == 0 || cost_per_unit < 0 {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "factory count must be positive and IC cost must be non-negative",
        ));
    }
    let total_cost_i128 = i128::from(count)
        .checked_mul(i128::from(cost_per_unit))
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::IntegerOverflow,
                "factory IC cost overflowed i128",
            )
        })?;
    if total_cost_i128 > i128::from(staged_stockpile.available_ic) {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "insufficient available IC for factory action",
        ));
    }
    let ic_spent = i64::try_from(total_cost_i128).map_err(|_| {
        EconomyError::new(
            EconomyErrorCode::IntegerOverflow,
            "factory IC cost exceeded i64 bounds",
        )
    })?;
    staged_stockpile.available_ic -= ic_spent;
    Ok(ic_spent)
}

/// Enforces mobilization, civilian factory availability, u16 capacity, and IC funds before
/// converting `count` civilian factories into military factories on a controlled land hex.
fn execute_convert_civilian_factory(
    world: &mut WorldState,
    active_power: &MajorPowerId,
    mobilization_bps: u16,
    coord: HexCoord,
    count: u16,
) -> Result<EconomyActionOutcome, EconomyError> {
    let hex_id = resolve_land_hex_in_world(world, coord)?;
    ensure_hex_controlled_in_world(world, active_power, hex_id)?;

    let factory_rules = world.static_scenario().economy_rules();
    if mobilization_bps < factory_rules.min_mobilization_bps_for_conversion {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "national mobilization below threshold for factory conversion",
        ));
    }
    let dynamic_hex = *world.hex_dynamic(hex_id).map_err(map_sim_error)?;
    if count == 0 || dynamic_hex.civilian_factories < count {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "hex has insufficient civilian factories for conversion",
        ));
    }
    let new_military_factories = dynamic_hex
        .military_factories
        .checked_add(count)
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::IntegerOverflow,
                "converting factories overflowed hex military_factories",
            )
        })?;
    let new_civilian_factories = dynamic_hex.civilian_factories - count;

    let mut staged_stockpile = clone_power_stockpile(world, active_power)?;
    let ic_spent = deduct_scaled_factory_ic(
        &mut staged_stockpile,
        count,
        factory_rules.conversion_ic_cost,
    )?;

    world
        .set_power_economy(active_power, staged_stockpile)
        .map_err(map_sim_error)?;
    world
        .set_hex_factories(hex_id, new_civilian_factories, new_military_factories)
        .map_err(map_sim_error)?;

    Ok(ic_only_outcome(ic_spent))
}

/// Verifies controlled land hex ownership, positive count, u16 capacity, and IC funds before
/// adding new military factories while preserving civilian factories.
fn execute_build_military_factory(
    world: &mut WorldState,
    active_power: &MajorPowerId,
    coord: HexCoord,
    count: u16,
) -> Result<EconomyActionOutcome, EconomyError> {
    let hex_id = resolve_land_hex_in_world(world, coord)?;
    ensure_hex_controlled_in_world(world, active_power, hex_id)?;

    let dynamic_hex = *world.hex_dynamic(hex_id).map_err(map_sim_error)?;
    if count == 0 {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "military factory build count must be positive",
        ));
    }
    let new_military_factories = dynamic_hex
        .military_factories
        .checked_add(count)
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::IntegerOverflow,
                "building military factories overflowed u16",
            )
        })?;

    let build_cost = world
        .static_scenario()
        .economy_rules()
        .new_military_factory_ic_cost;
    let mut staged_stockpile = clone_power_stockpile(world, active_power)?;
    let ic_spent = deduct_scaled_factory_ic(&mut staged_stockpile, count, build_cost)?;

    world
        .set_power_economy(active_power, staged_stockpile)
        .map_err(map_sim_error)?;
    world
        .set_hex_factories(
            hex_id,
            dynamic_hex.civilian_factories,
            new_military_factories,
        )
        .map_err(map_sim_error)?;

    Ok(ic_only_outcome(ic_spent))
}

/// Verifies controlled undeveloped deposit ownership and IC funds before deducting mine cost and
/// enabling extraction on the hex.
fn execute_develop_mine(
    world: &mut WorldState,
    active_power: &MajorPowerId,
    coord: HexCoord,
) -> Result<EconomyActionOutcome, EconomyError> {
    let hex_id = resolve_land_hex_in_world(world, coord)?;
    if !world
        .static_scenario()
        .deposit_hexes()
        .contains_key(&hex_id)
    {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "target hex does not contain a resource deposit",
        ));
    }
    ensure_hex_controlled_in_world(world, active_power, hex_id)?;

    if world
        .hex_dynamic(hex_id)
        .map_err(map_sim_error)?
        .mine_developed
    {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "resource deposit mine is already developed",
        ));
    }

    let mine_cost = world.static_scenario().economy_rules().mine_build_ic_cost;
    let mut staged_stockpile = clone_power_stockpile(world, active_power)?;
    if mine_cost < 0 || staged_stockpile.available_ic < mine_cost {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "insufficient available IC to develop mine",
        ));
    }
    staged_stockpile.available_ic -= mine_cost;

    world
        .set_power_economy(active_power, staged_stockpile)
        .map_err(map_sim_error)?;
    world
        .set_hex_mine_developed(hex_id, true)
        .map_err(map_sim_error)?;

    Ok(ic_only_outcome(mine_cost))
}

/// Deducts positive IC spend and reduces clamped infrastructure damage by bounded repair points
/// on a friendly-accessible damaged land hex.
fn execute_repair_infra(
    world: &mut WorldState,
    active_power: &MajorPowerId,
    coord: HexCoord,
    ic_spend: i64,
) -> Result<EconomyActionOutcome, EconomyError> {
    if ic_spend <= 0 {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "infrastructure repair IC spend must be positive",
        ));
    }
    let hex_id = resolve_land_hex_in_world(world, coord)?;
    ensure_hex_friendly_accessible_in_world(world, active_power, hex_id)?;

    let current_damage = world
        .hex_dynamic(hex_id)
        .map_err(map_sim_error)?
        .infra_damage;
    if current_damage == 0 {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "target hex has no infrastructure damage to repair",
        ));
    }
    let repair_points = compute_infra_repair_points(InfraRepairQuoteInput {
        ic_spend,
        cost_per_step: world.static_scenario().economy_rules().infra_repair_ic_cost,
    })?;
    if repair_points == 0 {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "IC spend is too small to repair any infrastructure damage points",
        ));
    }

    let mut staged_stockpile = clone_power_stockpile(world, active_power)?;
    if staged_stockpile.available_ic < ic_spend {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "insufficient available IC for infrastructure repair",
        ));
    }
    staged_stockpile.available_ic -= ic_spend;

    let effective_before = current_damage.min(MAX_INFRA_DAMAGE);
    let new_damage = effective_before.saturating_sub(repair_points);
    world
        .set_power_economy(active_power, staged_stockpile)
        .map_err(map_sim_error)?;
    world
        .set_hex_infra_damage(hex_id, new_damage)
        .map_err(map_sim_error)?;

    let mut outcome = ic_only_outcome(ic_spend);
    outcome.infra_repaired = effective_before - new_damage;
    Ok(outcome)
}

/// Validates track existence, non-maxed tier, and `0..=MAX_JS_SAFE_INT` progress bounds,
/// returning the updated cumulative research progress for `tech_track_id`.
fn compute_invested_research_progress(
    world: &WorldState,
    active_power: &MajorPowerId,
    tech_track_id: &TechTrackId,
    ic_spend: i64,
) -> Result<i64, EconomyError> {
    if ic_spend <= 0 {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "research investment IC spend must be positive",
        ));
    }
    let track_definition = world
        .static_scenario()
        .tech()
        .tracks
        .get(tech_track_id)
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::PreconditionFailed,
                "technology track identifier does not exist",
            )
        })?;
    let unlocked_tier = world
        .unlocked_tech_tier(active_power, tech_track_id)
        .map_err(map_sim_error)?;
    if unlocked_tier >= track_definition.max_tier {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "technology track has already reached maximum tier",
        ));
    }

    let current_progress = world
        .economy()
        .tech_progress_ic
        .get(active_power)
        .and_then(|tracks| tracks.get(tech_track_id).copied())
        .unwrap_or(0);
    let updated_progress = current_progress.checked_add(ic_spend).ok_or_else(|| {
        EconomyError::new(
            EconomyErrorCode::IntegerOverflow,
            "research progress investment overflowed i64",
        )
    })?;
    if !(0..=MAX_JS_SAFE_INT).contains(&updated_progress) {
        return Err(EconomyError::new(
            EconomyErrorCode::IntegerOverflow,
            "research progress investment lies outside 0..=MAX_JS_SAFE_INT",
        ));
    }
    Ok(updated_progress)
}

/// Verifies positive IC spend, non-maxed tier, and `0..=MAX_JS_SAFE_INT` progress bounds before
/// deducting IC and crediting hardware tech research progress.
fn execute_invest_research(
    world: &mut WorldState,
    active_power: &MajorPowerId,
    tech_track_id: &TechTrackId,
    ic_spend: i64,
) -> Result<EconomyActionOutcome, EconomyError> {
    let updated_progress =
        compute_invested_research_progress(world, active_power, tech_track_id, ic_spend)?;

    let mut staged_stockpile = clone_power_stockpile(world, active_power)?;
    if staged_stockpile.available_ic < ic_spend {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "insufficient available IC for research investment",
        ));
    }
    staged_stockpile.available_ic -= ic_spend;

    world
        .set_power_economy(active_power, staged_stockpile)
        .map_err(map_sim_error)?;
    world
        .set_tech_progress_ic(active_power, tech_track_id, updated_progress)
        .map_err(map_sim_error)?;

    Ok(ic_only_outcome(ic_spend))
}

/// Validates target land hex, unit template existence, and domain port/airfield facility.
fn validate_queue_production_target<'a>(
    world: &'a WorldState,
    unit_type_id: &UnitTypeId,
    target_hex: HexCoord,
) -> Result<ValidatedQueueTarget<'a>, EconomyError> {
    let target_hex_id = resolve_land_hex_in_world(world, target_hex)?;
    let scenario = world.static_scenario();
    let template = resolve_unit_template(scenario, unit_type_id).ok_or_else(|| {
        EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "production unit_type_id does not exist",
        )
    })?;
    let target_static = scenario.static_hex(target_hex_id).map_err(map_sim_error)?;
    match template.domain {
        UnitDomain::Ground => {}
        UnitDomain::Naval => {
            if target_static.port_level == 0 {
                return Err(EconomyError::new(
                    EconomyErrorCode::PreconditionFailed,
                    "naval production requires a land hex with port_level > 0",
                ));
            }
        }
        UnitDomain::Air => {
            if target_static.airfield_level == 0 {
                return Err(EconomyError::new(
                    EconomyErrorCode::PreconditionFailed,
                    "air production requires a land hex with airfield_level > 0",
                ));
            }
        }
    }
    Ok(ValidatedQueueTarget {
        target_hex_id,
        template,
    })
}

/// Checks controlled `owner_nation`, friendly `target_hex_id`, operational `command_node_id`,
/// safe template IC bounds, and `MAX_PRODUCTION_QUEUE_LEN` capacity.
fn validate_queue_production_rules(
    world: &WorldState,
    active_power: &MajorPowerId,
    target_hex_id: HexId,
    command_node_id: &CommandNodeId,
    owner_nation: &NationId,
    template_ic_cost: i64,
) -> Result<(), EconomyError> {
    if !is_actively_controlled_by_power(world, owner_nation, active_power) {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "production owner_nation must be active and controlled by active power",
        ));
    }
    ensure_hex_friendly_accessible_in_world(world, active_power, target_hex_id)?;
    if !is_operational_command_node(
        &world.entities().command_nodes,
        command_node_id,
        active_power,
    ) {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "production command_node_id is not an operational node owned by active power",
        ));
    }
    if template_ic_cost < 0 {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "unit template IC cost cannot be negative",
        ));
    }
    if template_ic_cost > MAX_JS_SAFE_INT {
        return Err(EconomyError::new(
            EconomyErrorCode::IntegerOverflow,
            "unit template IC cost exceeds MAX_JS_SAFE_INT",
        ));
    }
    let raw_queue_len = world
        .economy()
        .production_queue
        .get(active_power)
        .map_or(0, Vec::len);
    if raw_queue_len >= MAX_PRODUCTION_QUEUE_LEN {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "production queue has reached MAX_PRODUCTION_QUEUE_LEN",
        ));
    }
    Ok(())
}

/// Clones `active_power`'s stockpile and deducts upfront manpower and raw material costs.
fn stage_queue_production_stockpile(
    world: &WorldState,
    active_power: &MajorPowerId,
    template: UnitTemplateRef<'_>,
) -> Result<PowerEconomyState, EconomyError> {
    let mut staged_stockpile = clone_power_stockpile(world, active_power)?;
    if template.manpower_cost < 0 || staged_stockpile.manpower < template.manpower_cost {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "insufficient manpower reserve for production order",
        ));
    }
    staged_stockpile.manpower -= template.manpower_cost;
    checked_sub_materials(&mut staged_stockpile.materials, template.material_costs).map_err(
        |_| {
            EconomyError::new(
                EconomyErrorCode::PreconditionFailed,
                "insufficient raw materials for production order",
            )
        },
    )?;
    Ok(staged_stockpile)
}

/// Validates template, facility, ownership, command node, queue cap, and upfront funds before
/// committing the sanitized queue strictly ahead of the stockpile deduction.
fn execute_queue_production(
    world: &mut WorldState,
    active_power: &MajorPowerId,
    unit_type_id: &UnitTypeId,
    target_hex: HexCoord,
    command_node_id: &CommandNodeId,
    owner_nation: &NationId,
) -> Result<EconomyActionOutcome, EconomyError> {
    let (staged_stockpile, queue_items, manpower_spent, materials_spent) = {
        let validated = validate_queue_production_target(world, unit_type_id, target_hex)?;
        validate_queue_production_rules(
            world,
            active_power,
            validated.target_hex_id,
            command_node_id,
            owner_nation,
            validated.template.ic_cost,
        )?;
        let staged_stockpile =
            stage_queue_production_stockpile(world, active_power, validated.template)?;
        let mut sanitized_queue = sanitize_power_production_queue(world, active_power)?;
        sanitized_queue.items.push(ProductionQueueItem {
            unit_type_id: unit_type_id.clone(),
            target_hex: validated.target_hex_id,
            command_node_id: command_node_id.clone(),
            owner_nation: owner_nation.clone(),
            remaining_ic: validated.template.ic_cost,
            total_ic: validated.template.ic_cost,
        });
        let materials_spent = strip_zero_materials(validated.template.material_costs);
        (
            staged_stockpile,
            sanitized_queue.items,
            validated.template.manpower_cost,
            materials_spent,
        )
    };

    // Commit set_production_queue strictly before deducting resources via set_power_economy.
    world
        .set_production_queue(active_power, queue_items)
        .map_err(map_sim_error)?;
    world
        .set_power_economy(active_power, staged_stockpile)
        .map_err(map_sim_error)?;

    Ok(EconomyActionOutcome {
        ic_spent: 0,
        manpower_spent,
        materials_spent,
        infra_repaired: 0,
        restored_bps: 0,
        new_refit_tier: None,
    })
}

/// Resolves a land-stationed ground unit and its ground template for reinforce or refit execution.
fn resolve_ground_maintenance_target<'a>(
    world: &'a WorldState,
    unit_id: &UnitId,
) -> Result<ResolvedMaintenanceTarget<'a>, EconomyError> {
    let unit = world.entities().ground_units.get(unit_id).ok_or_else(|| {
        EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "ground unit does not exist",
        )
    })?;
    let GroundUnitLocation::LandHex { hex } = unit.location else {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "embarked ground unit cannot undergo maintenance",
        ));
    };
    let unit_definition = world
        .static_scenario()
        .unit_types()
        .ground
        .get(&unit.unit_type_id)
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::PreconditionFailed,
                "ground unit template missing from scenario",
            )
        })?;
    Ok(ResolvedMaintenanceTarget {
        owner_nation: &unit.owner_nation,
        hex_id: hex,
        has_acted: unit.has_acted,
        current_bps: unit.strength_bps,
        current_veterancy: unit.veterancy,
        current_refit_tier: unit.refit_tier,
        tech_track: unit_definition.tech_track.as_ref(),
        base_costs: ReinforceBaseCosts {
            ic_cost: unit_definition.ic_cost,
            manpower_cost: unit_definition.manpower_cost,
            material_costs: &unit_definition.refit_material_costs,
        },
        commit_target: MaintenanceCommitTarget::GroundUnit {
            unit_id: unit_id.clone(),
            strength_bps: unit.strength_bps,
            veterancy: unit.veterancy,
        },
    })
}

/// Resolves a port-stationed ship and its naval template for repair or refit (no `has_acted` flag).
fn resolve_port_ship_maintenance_target<'a>(
    world: &'a WorldState,
    ship_id: &ShipId,
) -> Result<ResolvedMaintenanceTarget<'a>, EconomyError> {
    let ship = world.entities().port_ships.get(ship_id).ok_or_else(|| {
        EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "port ship does not exist",
        )
    })?;
    let ship_definition = world
        .static_scenario()
        .unit_types()
        .naval
        .get(&ship.unit_type_id)
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::PreconditionFailed,
                "naval ship template missing from scenario",
            )
        })?;
    Ok(ResolvedMaintenanceTarget {
        owner_nation: &ship.owner_nation,
        hex_id: ship.port_hex,
        has_acted: false,
        current_bps: ship.hp_bps,
        current_veterancy: ship.veterancy,
        current_refit_tier: ship.refit_tier,
        tech_track: ship_definition.tech_track.as_ref(),
        base_costs: ReinforceBaseCosts {
            ic_cost: ship_definition.ic_cost,
            manpower_cost: ship_definition.manpower_cost,
            material_costs: &ship_definition.refit_material_costs,
        },
        commit_target: MaintenanceCommitTarget::PortShip {
            ship_id: ship_id.clone(),
            hp_bps: ship.hp_bps,
            veterancy: ship.veterancy,
        },
    })
}

/// Resolves an airfield-stationed air wing and its air template for reinforce or refit execution.
fn resolve_air_wing_maintenance_target<'a>(
    world: &'a WorldState,
    air_wing_id: &AirWingId,
) -> Result<ResolvedMaintenanceTarget<'a>, EconomyError> {
    let air_wing = world.entities().air_wings.get(air_wing_id).ok_or_else(|| {
        EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "air wing does not exist",
        )
    })?;
    let air_definition = world
        .static_scenario()
        .unit_types()
        .air
        .get(&air_wing.unit_type_id)
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::PreconditionFailed,
                "air wing template missing from scenario",
            )
        })?;
    Ok(ResolvedMaintenanceTarget {
        owner_nation: &air_wing.owner_nation,
        hex_id: air_wing.airfield_hex,
        has_acted: air_wing.has_acted,
        current_bps: air_wing.strength_bps,
        current_veterancy: air_wing.veterancy,
        current_refit_tier: air_wing.refit_tier,
        tech_track: air_definition.tech_track.as_ref(),
        base_costs: ReinforceBaseCosts {
            ic_cost: air_definition.ic_cost,
            manpower_cost: air_definition.manpower_cost,
            material_costs: &air_definition.refit_material_costs,
        },
        commit_target: MaintenanceCommitTarget::AirWing {
            air_wing_id: air_wing_id.clone(),
            strength_bps: air_wing.strength_bps,
            veterancy: air_wing.veterancy,
        },
    })
}

/// Dispatches entity lookup into a domain-agnostic [`ResolvedMaintenanceTarget`].
fn resolve_maintenance_target<'a>(
    world: &'a WorldState,
    target: MaintenanceTargetRef<'_>,
) -> Result<ResolvedMaintenanceTarget<'a>, EconomyError> {
    match target {
        MaintenanceTargetRef::GroundUnit(unit_id) => {
            resolve_ground_maintenance_target(world, unit_id)
        }
        MaintenanceTargetRef::PortShip(ship_id) => {
            resolve_port_ship_maintenance_target(world, ship_id)
        }
        MaintenanceTargetRef::AirWing(air_wing_id) => {
            resolve_air_wing_maintenance_target(world, air_wing_id)
        }
    }
}

/// Enforces active-power control, friendly supplied hex access, and unacted status for maintenance.
fn ensure_maintenance_target_eligible(
    world: &WorldState,
    active_power: &MajorPowerId,
    resolved: &ResolvedMaintenanceTarget<'_>,
) -> Result<(), EconomyError> {
    if !is_actively_controlled_by_power(world, resolved.owner_nation, active_power) {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "entity is not controlled by the active major power",
        ));
    }
    ensure_supplied_friendly_hex(world, active_power, resolved.hex_id)?;
    if resolved.has_acted {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "entity has already acted this turn",
        ));
    }
    Ok(())
}

/// Stages proportional reinforcement/repair deductions and replacement-diluted `VeterancyXp`.
fn stage_reinforce_deduction_and_xp(
    world: &WorldState,
    active_power: &MajorPowerId,
    current_bps: u16,
    current_veterancy: VeterancyXp,
    base_costs: ReinforceBaseCosts<'_>,
) -> Result<StagedReinforceUpdate, EconomyError> {
    if current_bps == 0 || current_bps >= BPS_SCALE {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "entity is already at full strength or hull hit points",
        ));
    }
    let quote = compute_reinforce_cost(base_costs, current_bps)?;
    let mut staged_stockpile = clone_power_stockpile(world, active_power)?;
    if staged_stockpile.available_ic < quote.ic_cost {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "insufficient available IC for reinforcement or repair",
        ));
    }
    if staged_stockpile.manpower < quote.manpower_cost {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "insufficient manpower reserve for reinforcement or repair",
        ));
    }
    checked_sub_materials(&mut staged_stockpile.materials, &quote.material_costs).map_err(
        |_| {
            EconomyError::new(
                EconomyErrorCode::PreconditionFailed,
                "insufficient raw materials for reinforcement or repair",
            )
        },
    )?;
    staged_stockpile.available_ic -= quote.ic_cost;
    staged_stockpile.manpower -= quote.manpower_cost;

    let updated_bps = current_bps.checked_add(quote.added_bps).ok_or_else(|| {
        EconomyError::new(
            EconomyErrorCode::IntegerOverflow,
            "restored strength basis points overflowed u16",
        )
    })?;
    let diluted_veterancy = current_veterancy
        .dilute_with_replacements(current_bps, quote.added_bps, VeterancyXp::ZERO)
        .map_err(map_sim_error)?;

    Ok(StagedReinforceUpdate {
        staged_stockpile,
        quote,
        updated_bps,
        diluted_veterancy,
    })
}

/// Commits restored strength/HP and diluted XP, marking ground units and air wings acted while
/// leaving port ships eligible for bounded multi-step repair.
fn commit_reinforce_target(
    world: &mut WorldState,
    commit_target: &MaintenanceCommitTarget,
    updated_bps: u16,
    diluted_veterancy: VeterancyXp,
) -> Result<(), EconomyError> {
    match commit_target {
        MaintenanceCommitTarget::GroundUnit { unit_id, .. } => world
            .set_ground_unit_strength_and_xp(
                unit_id,
                updated_bps,
                diluted_veterancy,
                None,
                Some(true),
            )
            .map_err(map_sim_error),
        MaintenanceCommitTarget::PortShip { ship_id, .. } => world
            .set_port_ship_hp_and_xp(ship_id, updated_bps, diluted_veterancy, None)
            .map_err(map_sim_error),
        MaintenanceCommitTarget::AirWing { air_wing_id, .. } => world
            .set_air_wing_strength_and_xp(
                air_wing_id,
                updated_bps,
                diluted_veterancy,
                None,
                Some(true),
            )
            .map_err(map_sim_error),
    }
}

/// Enforces control, supply, single-step vs. multi-repair rules, and proportional costs before
/// committing strength/HP restoration and diluted `VeterancyXp`.
fn execute_reinforce_target(
    world: &mut WorldState,
    active_power: &MajorPowerId,
    target: MaintenanceTargetRef<'_>,
) -> Result<EconomyActionOutcome, EconomyError> {
    let (staged, commit_target) = {
        let resolved = resolve_maintenance_target(world, target)?;
        ensure_maintenance_target_eligible(world, active_power, &resolved)?;
        let staged = stage_reinforce_deduction_and_xp(
            world,
            active_power,
            resolved.current_bps,
            resolved.current_veterancy,
            resolved.base_costs,
        )?;
        (staged, resolved.commit_target)
    };

    world
        .set_power_economy(active_power, staged.staged_stockpile)
        .map_err(map_sim_error)?;
    commit_reinforce_target(
        world,
        &commit_target,
        staged.updated_bps,
        staged.diluted_veterancy,
    )?;

    Ok(EconomyActionOutcome {
        ic_spent: staged.quote.ic_cost,
        manpower_spent: staged.quote.manpower_cost,
        materials_spent: staged.quote.material_costs,
        infra_repaired: 0,
        restored_bps: staged.quote.added_bps,
        new_refit_tier: None,
    })
}

/// Validates tech-track upgrade eligibility, supply, and refit costs, staging stockpile deductions
/// and preserved target fields prior to commit.
fn stage_refit_update(
    world: &WorldState,
    active_power: &MajorPowerId,
    target: &RefitEntityRef,
) -> Result<StagedRefitUpdate, EconomyError> {
    let resolved = resolve_maintenance_target(world, target.into())?;
    let track_id = resolved.tech_track.ok_or_else(|| {
        EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "entity unit template does not declare a hardware tech track",
        )
    })?;
    ensure_maintenance_target_eligible(world, active_power, &resolved)?;

    let unlocked_tier = world
        .unlocked_tech_tier(active_power, track_id)
        .map_err(map_sim_error)?;
    if unlocked_tier <= resolved.current_refit_tier {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "active power has not unlocked a higher hardware tech tier for this entity",
        ));
    }

    let mut staged_stockpile = clone_power_stockpile(world, active_power)?;
    if staged_stockpile.available_ic < REFIT_IC_COST {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "insufficient available IC for hardware refit",
        ));
    }
    checked_sub_materials(
        &mut staged_stockpile.materials,
        resolved.base_costs.material_costs,
    )
    .map_err(|_| {
        EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "insufficient raw materials for hardware refit",
        )
    })?;
    staged_stockpile.available_ic -= REFIT_IC_COST;
    let materials_spent = strip_zero_materials(resolved.base_costs.material_costs);

    Ok(StagedRefitUpdate {
        staged_stockpile,
        materials_spent,
        unlocked_tier,
        commit_target: resolved.commit_target,
    })
}

/// Applies the prepared refit tier update while preserving strength/HP, XP, and movement,
/// marking ground units and air wings acted.
fn commit_refit_target(
    world: &mut WorldState,
    commit_target: &MaintenanceCommitTarget,
    unlocked_tier: u8,
) -> Result<(), EconomyError> {
    match commit_target {
        MaintenanceCommitTarget::GroundUnit {
            unit_id,
            strength_bps,
            veterancy,
        } => world
            .set_ground_unit_strength_and_xp(
                unit_id,
                *strength_bps,
                *veterancy,
                Some(unlocked_tier),
                Some(true),
            )
            .map_err(map_sim_error),
        MaintenanceCommitTarget::PortShip {
            ship_id,
            hp_bps,
            veterancy,
        } => world
            .set_port_ship_hp_and_xp(ship_id, *hp_bps, *veterancy, Some(unlocked_tier))
            .map_err(map_sim_error),
        MaintenanceCommitTarget::AirWing {
            air_wing_id,
            strength_bps,
            veterancy,
        } => world
            .set_air_wing_strength_and_xp(
                air_wing_id,
                *strength_bps,
                *veterancy,
                Some(unlocked_tier),
                Some(true),
            )
            .map_err(map_sim_error),
    }
}

/// Deducts refit IC and materials and upgrades a supplied friendly entity to the unlocked
/// hardware tier while preserving strength/HP, `VeterancyXp`, and ground movement points.
fn execute_refit_entity(
    world: &mut WorldState,
    active_power: &MajorPowerId,
    target: &RefitEntityRef,
) -> Result<EconomyActionOutcome, EconomyError> {
    let staged = stage_refit_update(world, active_power, target)?;

    world
        .set_power_economy(active_power, staged.staged_stockpile)
        .map_err(map_sim_error)?;
    commit_refit_target(world, &staged.commit_target, staged.unlocked_tier)?;

    Ok(EconomyActionOutcome {
        ic_spent: REFIT_IC_COST,
        manpower_spent: 0,
        materials_spent: staged.materials_spent,
        infra_repaired: 0,
        restored_bps: 0,
        new_refit_tier: Some(staged.unlocked_tier),
    })
}
