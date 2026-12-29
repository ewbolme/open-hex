//! Read-only Fog-of-War-safe [`EconomyActionValidator`] operating strictly over
//! `fog_of_war::ValidationView` and `sim_core::StaticScenario` across all 10 `EconomyAction`
//! variants (`G-5`, `INV-2`, `INV-4`, `INV-5`, `INV-6`).

use fog_of_war::{
    DomainActionValidator, GroundUnitLocationView, ValidationError, ValidationErrorCode,
    ValidationView,
};
use sim_core::{
    AirWingId, BPS_SCALE, CommandNodeId, CommandNodeKind, DiplomaticStatusView, EconomyAction,
    HexCoord, HexId, MAX_JS_SAFE_INT, MajorPowerId, MaterialMap, NationId, RefitEntityRef, ShipId,
    StaticScenario, TechTrackId, TurnAction, UnitId, UnitTypeId,
};

use crate::diplomacy::{is_actively_controlled_by_power, validate_hex_friendly_access};
use crate::quotes::{compute_infra_repair_points, compute_reinforce_cost};
use crate::templates::{UnitDomain, UnitTemplateRef, resolve_unit_template};
use crate::types::{InfraRepairQuoteInput, ReinforceBaseCosts};
use crate::{MAX_PRODUCTION_QUEUE_LEN, MIN_SUPPLY_LEVEL_FOR_REFIT, REFIT_IC_COST};

/// Read-only Fog-of-War-safe validator for all 10 `sim_core::EconomyAction` variants.
///
/// Inspects strictly [`ValidationView`] and [`StaticScenario`] without ever accessing hidden
/// enemy ground truth (`CINV-2`, `CINV-4`).
#[derive(Debug, Clone, Copy, Default)]
pub struct EconomyActionValidator;

impl DomainActionValidator for EconomyActionValidator {
    /// Validates `action` against allowlisted `view` and immutable `scenario`.
    ///
    /// Rejects non-`TurnAction::Economy` variants with [`ValidationErrorCode::DomainNotSupported`],
    /// checks `victor.is_none()` (`MatchEnded`), enforces an active non-capitulated `active_power`
    /// (`NotActivePower`), and applies deterministic §2.3.5 domain validation order.
    ///
    /// # Errors
    ///
    /// Returns a strictly non-reflecting [`ValidationError`] describing the highest-precedence
    /// failed rule.
    fn validate(
        &self,
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        action: &TurnAction,
    ) -> Result<(), ValidationError> {
        let TurnAction::Economy {
            action: economy_action,
        } = action
        else {
            return Err(ValidationError::new(
                ValidationErrorCode::DomainNotSupported,
                "economy validator only supports TurnAction::Economy",
            ));
        };

        if view.victor().is_some() {
            return Err(ValidationError::new(
                ValidationErrorCode::MatchEnded,
                "campaign has already ended with a declared victor",
            ));
        }

        let active_power = view.active_power();
        let active_power_view = view
            .major_power_view(active_power)
            .filter(|power| !power.capitulated && &power.side_id == view.viewing_side())
            .ok_or_else(|| {
                ValidationError::new(
                    ValidationErrorCode::NotActivePower,
                    "active major power is missing, capitulated, or outside viewing side",
                )
            })?;

        validate_economy_action(
            view,
            scenario,
            active_power,
            active_power_view.mobilization_bps,
            economy_action,
        )
    }
}

/// Borrowed entity reference unifying ground units, port ships, and air wings for validation.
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

/// Extracted view and template attributes shared across reinforcement, port repair, and refit.
struct MaintenanceCandidateView<'a> {
    owner_nation: NationId,
    location_coord: Option<HexCoord>,
    has_acted: bool,
    current_bps: u16,
    current_refit_tier: u8,
    tech_track: Option<&'a TechTrackId>,
    base_costs: ReinforceBaseCosts<'a>,
}

/// Verified land hex and unit template checked against domain facility requirements.
struct ValidatedProductionFacility<'a> {
    target_hex_id: HexId,
    template: UnitTemplateRef<'a>,
}

/// Routes a validated active-power [`EconomyAction`] to its variant-specific precondition checker.
fn validate_economy_action(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    mobilization_bps: Option<u16>,
    economy_action: &EconomyAction,
) -> Result<(), ValidationError> {
    match economy_action {
        EconomyAction::ConvertCivilianFactory { hex, count } => validate_convert_civilian_factory(
            view,
            scenario,
            active_power,
            mobilization_bps,
            *hex,
            *count,
        ),
        EconomyAction::BuildMilitaryFactory { hex, count } => {
            validate_build_military_factory(view, scenario, active_power, *hex, *count)
        }
        EconomyAction::DevelopMine { hex } => {
            validate_develop_mine(view, scenario, active_power, *hex)
        }
        EconomyAction::RepairInfra { hex, ic_spend } => {
            validate_repair_infra(view, scenario, active_power, *hex, ic_spend.get())
        }
        EconomyAction::InvestResearch {
            tech_track_id,
            ic_spend,
        } => validate_invest_research(view, scenario, active_power, tech_track_id, ic_spend.get()),
        EconomyAction::QueueProduction {
            unit_type_id,
            target_hex,
            command_node_id,
            owner_nation,
        } => validate_queue_production(
            view,
            scenario,
            active_power,
            unit_type_id,
            *target_hex,
            command_node_id,
            owner_nation,
        ),
        EconomyAction::ReinforceGroundUnit { unit_id } => validate_reinforce_target(
            view,
            scenario,
            active_power,
            MaintenanceTargetRef::GroundUnit(unit_id),
        ),
        EconomyAction::RepairPortShip { ship_id } => validate_reinforce_target(
            view,
            scenario,
            active_power,
            MaintenanceTargetRef::PortShip(ship_id),
        ),
        EconomyAction::ReinforceAirWing { air_wing_id } => validate_reinforce_target(
            view,
            scenario,
            active_power,
            MaintenanceTargetRef::AirWing(air_wing_id),
        ),
        EconomyAction::RefitEntity { target } => {
            validate_refit_entity(view, scenario, active_power, target)
        }
    }
}

/// Resolves an in-bounds land hex coordinate to [`HexId`], mapping bounds and terrain errors.
fn resolve_land_hex_id(
    scenario: &StaticScenario,
    coord: HexCoord,
) -> Result<HexId, ValidationError> {
    let hex_id = scenario.hex_id(coord).map_err(|_| {
        ValidationError::new(
            ValidationErrorCode::OutOfBounds,
            "target hex coordinate lies outside map bounds",
        )
    })?;
    let static_hex = scenario.static_hex(hex_id).map_err(|_| {
        ValidationError::new(
            ValidationErrorCode::OutOfBounds,
            "target hex identifier lies outside map bounds",
        )
    })?;
    if !static_hex.terrain.is_land() {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidTerrain,
            "economy action requires a land hex",
        ));
    }
    Ok(hex_id)
}

/// Checks that `active_power`'s stockpile in `view` covers every positive entry in `required`.
fn ensure_materials_available(
    view: &ValidationView<'_>,
    active_power: &MajorPowerId,
    required: &MaterialMap,
) -> Result<(), ValidationError> {
    for (material_id, &required_quantity) in required {
        if required_quantity > 0 {
            let available = view.material_amount(active_power, material_id).unwrap_or(0);
            if available < required_quantity {
                return Err(ValidationError::new(
                    ValidationErrorCode::InsufficientResources,
                    "active major power lacks required raw materials",
                ));
            }
        }
    }
    Ok(())
}

/// Reads `available_ic` for `active_power` from `view`, failing closed with `NotActivePower`.
fn read_active_available_ic(
    view: &ValidationView<'_>,
    active_power: &MajorPowerId,
) -> Result<i64, ValidationError> {
    view.available_ic(active_power).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::NotActivePower,
            "active major power economy stockpile unavailable in view",
        )
    })
}

/// Reads `manpower` for `active_power` from `view`, failing closed with `NotActivePower`.
fn read_active_manpower(
    view: &ValidationView<'_>,
    active_power: &MajorPowerId,
) -> Result<i64, ValidationError> {
    view.manpower(active_power).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::NotActivePower,
            "active major power manpower reserve unavailable in view",
        )
    })
}

/// Verifies `hex_id` is strictly owned by `active_power` or its active aligned minor.
fn ensure_hex_controlled_by_active_power(
    view: &ValidationView<'_>,
    active_power: &MajorPowerId,
    hex_id: HexId,
) -> Result<(), ValidationError> {
    let Some(owner_nation) = view.hex_owner(hex_id) else {
        return Err(ValidationError::new(
            ValidationErrorCode::NotOwnedByActivePower,
            "target hex is unowned",
        ));
    };
    if !is_actively_controlled_by_power(view, owner_nation, active_power) {
        return Err(ValidationError::new(
            ValidationErrorCode::NotOwnedByActivePower,
            "target hex is not controlled by the active major power",
        ));
    }
    Ok(())
}

/// Enforces `hex.supply_level >= MIN_SUPPLY_LEVEL_FOR_REFIT` for reinforcement, repair, and refit.
fn ensure_hex_refit_supply(
    view: &ValidationView<'_>,
    hex_id: HexId,
) -> Result<(), ValidationError> {
    let supply_level = view
        .hex_view(hex_id)
        .and_then(|hex| hex.supply_level)
        .unwrap_or(0);
    if supply_level < MIN_SUPPLY_LEVEL_FOR_REFIT {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "hex supply level is below MIN_SUPPLY_LEVEL_FOR_REFIT",
        ));
    }
    Ok(())
}

/// Checks controlled land hex ownership, IC sufficiency, positive factory count, and u16 military
/// factory capacity, returning the hex's visible civilian factory count for conversion checks.
fn validate_factory_ic_and_capacity(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    coord: HexCoord,
    count: u16,
    cost_per_factory: i64,
) -> Result<Option<u16>, ValidationError> {
    let hex_id = resolve_land_hex_id(scenario, coord)?;
    ensure_hex_controlled_by_active_power(view, active_power, hex_id)?;

    let available_ic = read_active_available_ic(view, active_power)?;
    if cost_per_factory >= 0 {
        let required_ic = i128::from(count) * i128::from(cost_per_factory);
        if i128::from(available_ic) < required_ic {
            return Err(ValidationError::new(
                ValidationErrorCode::InsufficientResources,
                "insufficient available IC for factory action",
            ));
        }
    }

    if count == 0 || cost_per_factory < 0 {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "factory action count must be positive",
        ));
    }
    let hex_view = view.hex_view(hex_id).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "controlled land hex state unavailable in view",
        )
    })?;
    let military_factories = hex_view.military_factories.ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "military factory count unavailable in view",
        )
    })?;
    if military_factories.checked_add(count).is_none() {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "factory action would overflow hex military_factories",
        ));
    }
    Ok(hex_view.civilian_factories)
}

/// Checks shared factory IC/capacity rules plus the mobilization threshold and available civilian
/// factories required for civilian-to-military conversion.
fn validate_convert_civilian_factory(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    mobilization_bps: Option<u16>,
    coord: HexCoord,
    count: u16,
) -> Result<(), ValidationError> {
    let factory_rules = scenario.economy_rules();
    let civilian_factories = validate_factory_ic_and_capacity(
        view,
        scenario,
        active_power,
        coord,
        count,
        factory_rules.conversion_ic_cost,
    )?;

    let current_mobilization = mobilization_bps.ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "active power mobilization unavailable in view",
        )
    })?;
    if current_mobilization < factory_rules.min_mobilization_bps_for_conversion {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "national mobilization below threshold required for factory conversion",
        ));
    }
    let available_civilian_factories = civilian_factories.ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "civilian factory count unavailable in view",
        )
    })?;
    if available_civilian_factories < count {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "hex has fewer civilian factories than requested conversion count",
        ));
    }
    Ok(())
}

/// Checks controlled land hex ownership, IC sufficiency, positive build count, and u16 capacity
/// for building new military factories.
fn validate_build_military_factory(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    coord: HexCoord,
    count: u16,
) -> Result<(), ValidationError> {
    let build_cost = scenario.economy_rules().new_military_factory_ic_cost;
    let _ =
        validate_factory_ic_and_capacity(view, scenario, active_power, coord, count, build_cost)?;
    Ok(())
}

/// Checks land deposit existence, active-power control, IC funds, and undeveloped mine status.
fn validate_develop_mine(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    coord: HexCoord,
) -> Result<(), ValidationError> {
    let hex_id = resolve_land_hex_id(scenario, coord)?;
    if !scenario.deposit_hexes().contains_key(&hex_id) {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "target hex does not contain a resource deposit",
        ));
    }
    ensure_hex_controlled_by_active_power(view, active_power, hex_id)?;

    let factory_rules = scenario.economy_rules();
    let available_ic = read_active_available_ic(view, active_power)?;
    if available_ic < factory_rules.mine_build_ic_cost {
        return Err(ValidationError::new(
            ValidationErrorCode::InsufficientResources,
            "insufficient available IC to develop mine",
        ));
    }

    let mine_developed = view
        .hex_view(hex_id)
        .and_then(|hex| hex.mine_developed)
        .ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "mine development status unavailable in view",
            )
        })?;
    if mine_developed {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "resource deposit mine is already developed",
        ));
    }
    Ok(())
}

/// Checks friendly land hex access, IC funds, positive spend, existing damage, and non-zero
/// infrastructure repair yield.
fn validate_repair_infra(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    coord: HexCoord,
    ic_spend: i64,
) -> Result<(), ValidationError> {
    let hex_id = resolve_land_hex_id(scenario, coord)?;
    validate_hex_friendly_access(view, active_power, view.hex_owner(hex_id))?;

    let available_ic = read_active_available_ic(view, active_power)?;
    if ic_spend > 0 && available_ic < ic_spend {
        return Err(ValidationError::new(
            ValidationErrorCode::InsufficientResources,
            "insufficient available IC for infrastructure repair",
        ));
    }
    if ic_spend <= 0 {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "infrastructure repair IC spend must be positive",
        ));
    }
    let infra_damage = view
        .hex_view(hex_id)
        .and_then(|hex| hex.infra_damage)
        .ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "hex infrastructure damage unavailable in view",
            )
        })?;
    if infra_damage == 0 {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "target hex has no infrastructure damage to repair",
        ));
    }
    let repair_points = compute_infra_repair_points(InfraRepairQuoteInput {
        ic_spend,
        cost_per_step: scenario.economy_rules().infra_repair_ic_cost,
    })
    .map_err(|_| {
        ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "scenario infrastructure repair cost per step is invalid",
        )
    })?;
    if repair_points == 0 {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "IC spend is too small to repair any infrastructure damage points",
        ));
    }
    Ok(())
}

/// Checks tech track existence, IC funds, positive spend, non-maxed tier, and safe-JS progress
/// bounds for research acceleration.
fn validate_invest_research(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    tech_track_id: &TechTrackId,
    ic_spend: i64,
) -> Result<(), ValidationError> {
    let track_definition = scenario.tech().tracks.get(tech_track_id).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "technology track identifier does not exist",
        )
    })?;

    let available_ic = read_active_available_ic(view, active_power)?;
    if ic_spend > 0 && available_ic < ic_spend {
        return Err(ValidationError::new(
            ValidationErrorCode::InsufficientResources,
            "insufficient available IC for research investment",
        ));
    }
    if ic_spend <= 0 {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "research investment IC spend must be positive",
        ));
    }
    let unlocked_tier = view
        .unlocked_tech_tier(active_power, tech_track_id)
        .unwrap_or(0);
    if unlocked_tier >= track_definition.max_tier {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "technology track has already reached maximum tier",
        ));
    }
    let current_progress = view
        .tech_progress_ic(active_power, tech_track_id)
        .unwrap_or(0);
    let updated_progress = current_progress.checked_add(ic_spend).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "research progress investment overflows i64",
        )
    })?;
    if !(0..=MAX_JS_SAFE_INT).contains(&updated_progress) {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "research progress investment exceeds MAX_JS_SAFE_INT",
        ));
    }
    Ok(())
}

/// Enforces §2.3.5 Placement (1): validates land hex bounds/terrain, resolves `unit_type_id`,
/// and checks required naval port or air airfield facility on `target_hex`.
fn validate_production_facility<'a>(
    scenario: &'a StaticScenario,
    target_hex: HexCoord,
    unit_type_id: &UnitTypeId,
) -> Result<ValidatedProductionFacility<'a>, ValidationError> {
    let target_hex_id = resolve_land_hex_id(scenario, target_hex)?;
    let template = resolve_unit_template(scenario, unit_type_id).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "production unit_type_id does not exist",
        )
    })?;
    let target_static = scenario.static_hex(target_hex_id).map_err(|_| {
        ValidationError::new(
            ValidationErrorCode::OutOfBounds,
            "target hex identifier lies outside map bounds",
        )
    })?;
    match template.domain {
        UnitDomain::Ground => {}
        UnitDomain::Naval => {
            if target_static.port_level == 0 {
                return Err(ValidationError::new(
                    ValidationErrorCode::InvalidTerrain,
                    "naval production requires a land hex with port_level > 0",
                ));
            }
        }
        UnitDomain::Air => {
            if target_static.airfield_level == 0 {
                return Err(ValidationError::new(
                    ValidationErrorCode::InvalidTerrain,
                    "air production requires a land hex with airfield_level > 0",
                ));
            }
        }
    }
    Ok(ValidatedProductionFacility {
        target_hex_id,
        template,
    })
}

/// Verifies manpower/material stockpiles, active non-capitulated owner status, safe template IC
/// bounds, and `MAX_PRODUCTION_QUEUE_LEN` capacity for `QueueProduction`.
fn validate_production_resources_and_queue_cap(
    view: &ValidationView<'_>,
    active_power: &MajorPowerId,
    template: UnitTemplateRef<'_>,
    owner_spawned_and_active: bool,
) -> Result<(), ValidationError> {
    let manpower = read_active_manpower(view, active_power)?;
    if manpower < template.manpower_cost {
        return Err(ValidationError::new(
            ValidationErrorCode::InsufficientResources,
            "insufficient manpower reserve for production order",
        ));
    }
    ensure_materials_available(view, active_power, template.material_costs)?;

    if !owner_spawned_and_active {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "production owner_nation must be spawned and non-capitulated",
        ));
    }
    if template.ic_cost < 0 || template.ic_cost > MAX_JS_SAFE_INT {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "unit template IC cost lies outside 0..=MAX_JS_SAFE_INT",
        ));
    }
    let queue_len = view
        .production_queue_len(active_power)
        .unwrap_or(MAX_PRODUCTION_QUEUE_LEN);
    if queue_len >= MAX_PRODUCTION_QUEUE_LEN {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "production queue has reached MAX_PRODUCTION_QUEUE_LEN",
        ));
    }
    Ok(())
}

/// Checks land/facility terrain (Placement (1)), controlled owner, friendly hex access,
/// operational command node, upfront manpower/materials, queue cap, and template IC bounds.
fn validate_queue_production(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    unit_type_id: &UnitTypeId,
    target_hex: HexCoord,
    command_node_id: &CommandNodeId,
    owner_nation: &NationId,
) -> Result<(), ValidationError> {
    let facility = validate_production_facility(scenario, target_hex, unit_type_id)?;

    let owner_status = view.nation_diplomatic_status(owner_nation).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "production owner_nation does not exist",
        )
    })?;
    if owner_status.controlling_major_power.as_ref() != Some(active_power) {
        return Err(ValidationError::new(
            ValidationErrorCode::NotOwnedByActivePower,
            "production owner_nation is not controlled by the active major power",
        ));
    }

    validate_hex_friendly_access(view, active_power, view.hex_owner(facility.target_hex_id))?;

    let valid_command_node = view
        .friendly_command_node(command_node_id)
        .is_some_and(|node| {
            &node.major_power_id == active_power
                && !matches!(node.kind, CommandNodeKind::NationalHighCommand)
        });
    if !valid_command_node {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidCommandNode,
            "command node must be an active TheaterBranchCommand or FieldHq owned by active power",
        ));
    }

    validate_production_resources_and_queue_cap(
        view,
        active_power,
        facility.template,
        owner_status.spawned && !owner_status.capitulated,
    )
}

/// Extracts visible ground unit and template attributes into a [`MaintenanceCandidateView`].
fn resolve_ground_candidate_view<'a>(
    view: &ValidationView<'_>,
    scenario: &'a StaticScenario,
    unit_id: &UnitId,
) -> Result<MaintenanceCandidateView<'a>, ValidationError> {
    let unit = view.friendly_ground_unit(unit_id).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::UnknownVisibleEntity,
            "ground unit is not visible or does not belong to viewing side",
        )
    })?;
    let unit_definition = scenario
        .unit_types()
        .ground
        .get(&unit.unit_type_id)
        .ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::InvalidTarget,
                "ground unit references unknown unit template",
            )
        })?;
    let location_coord = match unit.location {
        GroundUnitLocationView::LandHex { coord } => Some(coord),
        GroundUnitLocationView::Embarked { .. } => None,
    };
    Ok(MaintenanceCandidateView {
        owner_nation: unit.owner_nation,
        location_coord,
        has_acted: unit.has_acted,
        current_bps: unit.strength_bps,
        current_refit_tier: unit.refit_tier,
        tech_track: unit_definition.tech_track.as_ref(),
        base_costs: ReinforceBaseCosts {
            ic_cost: unit_definition.ic_cost,
            manpower_cost: unit_definition.manpower_cost,
            material_costs: &unit_definition.refit_material_costs,
        },
    })
}

/// Extracts visible port ship and naval template attributes (with `has_acted = false` for v1
/// multi-repair) into a [`MaintenanceCandidateView`].
fn resolve_port_ship_candidate_view<'a>(
    view: &ValidationView<'_>,
    scenario: &'a StaticScenario,
    ship_id: &ShipId,
) -> Result<MaintenanceCandidateView<'a>, ValidationError> {
    let ship = view.friendly_port_ship(ship_id).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::UnknownVisibleEntity,
            "port ship is not visible or does not belong to viewing side",
        )
    })?;
    let ship_definition = scenario
        .unit_types()
        .naval
        .get(&ship.unit_type_id)
        .ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::InvalidTarget,
                "port ship references unknown naval template",
            )
        })?;
    Ok(MaintenanceCandidateView {
        owner_nation: ship.owner_nation,
        location_coord: Some(ship.port_hex),
        has_acted: false,
        current_bps: ship.hp_bps,
        current_refit_tier: ship.refit_tier,
        tech_track: ship_definition.tech_track.as_ref(),
        base_costs: ReinforceBaseCosts {
            ic_cost: ship_definition.ic_cost,
            manpower_cost: ship_definition.manpower_cost,
            material_costs: &ship_definition.refit_material_costs,
        },
    })
}

/// Extracts visible air wing and air template attributes into a [`MaintenanceCandidateView`].
fn resolve_air_wing_candidate_view<'a>(
    view: &ValidationView<'_>,
    scenario: &'a StaticScenario,
    air_wing_id: &AirWingId,
) -> Result<MaintenanceCandidateView<'a>, ValidationError> {
    let air_wing = view.friendly_air_wing(air_wing_id).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::UnknownVisibleEntity,
            "air wing is not visible or does not belong to viewing side",
        )
    })?;
    let air_definition = scenario
        .unit_types()
        .air
        .get(&air_wing.unit_type_id)
        .ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::InvalidTarget,
                "air wing references unknown air template",
            )
        })?;
    Ok(MaintenanceCandidateView {
        owner_nation: air_wing.owner_nation,
        location_coord: Some(air_wing.airfield_hex),
        has_acted: air_wing.has_acted,
        current_bps: air_wing.strength_bps,
        current_refit_tier: air_wing.refit_tier,
        tech_track: air_definition.tech_track.as_ref(),
        base_costs: ReinforceBaseCosts {
            ic_cost: air_definition.ic_cost,
            manpower_cost: air_definition.manpower_cost,
            material_costs: &air_definition.refit_material_costs,
        },
    })
}

/// Resolves a visible ground unit, port ship, or air wing and its domain template for
/// reinforcement, port repair, or hardware refit validation.
fn resolve_maintenance_candidate_view<'a>(
    view: &ValidationView<'_>,
    scenario: &'a StaticScenario,
    target: MaintenanceTargetRef<'_>,
) -> Result<MaintenanceCandidateView<'a>, ValidationError> {
    match target {
        MaintenanceTargetRef::GroundUnit(unit_id) => {
            resolve_ground_candidate_view(view, scenario, unit_id)
        }
        MaintenanceTargetRef::PortShip(ship_id) => {
            resolve_port_ship_candidate_view(view, scenario, ship_id)
        }
        MaintenanceTargetRef::AirWing(air_wing_id) => {
            resolve_air_wing_candidate_view(view, scenario, air_wing_id)
        }
    }
}

/// Enforces active-power ownership, non-embarked Placement (2), hex bounds, friendly hex access,
/// and `AlreadyActed` checks shared across reinforcement, port repair, and refit.
fn validate_maintenance_control_hex_and_acted(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    candidate: &MaintenanceCandidateView<'_>,
) -> Result<HexId, ValidationError> {
    if !is_actively_controlled_by_power(view, &candidate.owner_nation, active_power) {
        return Err(ValidationError::new(
            ValidationErrorCode::NotOwnedByActivePower,
            "entity is not controlled by the active major power",
        ));
    }
    // Placement (2): check Embarked before hex bounds and friendly-access lookup.
    let Some(location_coord) = candidate.location_coord else {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "embarked ground unit cannot undergo maintenance",
        ));
    };
    let hex_id = scenario.hex_id(location_coord).map_err(|_| {
        ValidationError::new(
            ValidationErrorCode::OutOfBounds,
            "entity location lies outside map bounds",
        )
    })?;
    validate_hex_friendly_access(view, active_power, view.hex_owner(hex_id))?;
    if candidate.has_acted {
        return Err(ValidationError::new(
            ValidationErrorCode::AlreadyActed,
            "entity has already acted this turn",
        ));
    }
    Ok(hex_id)
}

/// Checks entity visibility, control, non-embarked friendly access, `has_acted`, damaged strength
/// (Placement (3)), proportional IC/manpower/material costs, and `MIN_SUPPLY_LEVEL_FOR_REFIT`.
fn validate_reinforce_target(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    target: MaintenanceTargetRef<'_>,
) -> Result<(), ValidationError> {
    let candidate = resolve_maintenance_candidate_view(view, scenario, target)?;
    let hex_id =
        validate_maintenance_control_hex_and_acted(view, scenario, active_power, &candidate)?;

    // Placement (3): check damaged strength/HP ahead of cost calculation and resource checks.
    if candidate.current_bps == 0 || candidate.current_bps >= BPS_SCALE {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "entity is already at full strength or hull hit points",
        ));
    }
    let quote =
        compute_reinforce_cost(candidate.base_costs, candidate.current_bps).map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "reinforcement cost quote failed precondition or safe-integer bounds",
            )
        })?;

    let available_ic = read_active_available_ic(view, active_power)?;
    if available_ic < quote.ic_cost {
        return Err(ValidationError::new(
            ValidationErrorCode::InsufficientResources,
            "insufficient available IC for reinforcement or repair",
        ));
    }
    let manpower = read_active_manpower(view, active_power)?;
    if manpower < quote.manpower_cost {
        return Err(ValidationError::new(
            ValidationErrorCode::InsufficientResources,
            "insufficient manpower for reinforcement or repair",
        ));
    }
    ensure_materials_available(view, active_power, &quote.material_costs)?;
    ensure_hex_refit_supply(view, hex_id)
}

/// Checks entity visibility, declared tech track, active-power control, friendly access,
/// `has_acted`, refit IC/materials, higher unlocked tier, and `MIN_SUPPLY_LEVEL_FOR_REFIT`.
fn validate_refit_entity(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    target: &RefitEntityRef,
) -> Result<(), ValidationError> {
    let candidate = resolve_maintenance_candidate_view(view, scenario, target.into())?;
    let tech_track = candidate.tech_track.ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "entity unit template does not declare a hardware tech track",
        )
    })?;
    let hex_id =
        validate_maintenance_control_hex_and_acted(view, scenario, active_power, &candidate)?;

    let available_ic = read_active_available_ic(view, active_power)?;
    if available_ic < REFIT_IC_COST {
        return Err(ValidationError::new(
            ValidationErrorCode::InsufficientResources,
            "insufficient available IC for hardware refit",
        ));
    }
    ensure_materials_available(view, active_power, candidate.base_costs.material_costs)?;

    let unlocked_tier = view
        .unlocked_tech_tier(active_power, tech_track)
        .unwrap_or(0);
    if unlocked_tier <= candidate.current_refit_tier {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "active power has not unlocked a higher hardware tech tier for this entity",
        ));
    }
    ensure_hex_refit_supply(view, hex_id)
}
