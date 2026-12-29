//! Read-only Fog-of-War-safe [`EconomyActionValidator`] operating strictly over
//! `fog_of_war::ValidationView` and `sim_core::StaticScenario` across all 10 `EconomyAction`
//! variants (`G-5`, `INV-2`, `INV-4`, `INV-5`, `INV-6`).

use fog_of_war::{
    DomainActionValidator, GroundUnitLocationView, ValidationError, ValidationErrorCode,
    ValidationView,
};
use sim_core::{
    BPS_SCALE, CommandNodeKind, DiplomaticStatusView, EconomyAction, HexCoord, HexId,
    MAX_JS_SAFE_INT, MajorPowerId, MaterialMap, RefitEntityRef, StaticScenario, TechTrackId,
    TurnAction,
};

use crate::diplomacy::{
    UnitDomain, is_actively_controlled_by_power, resolve_unit_template,
    validate_hex_friendly_access,
};
use crate::quotes::{compute_infra_repair_points, compute_reinforce_cost};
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

        match economy_action {
            EconomyAction::ConvertCivilianFactory { hex, count } => {
                validate_convert_civilian_factory(
                    view,
                    scenario,
                    active_power,
                    active_power_view.mobilization_bps,
                    *hex,
                    *count,
                )
            }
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
            } => validate_invest_research(
                view,
                scenario,
                active_power,
                tech_track_id,
                ic_spend.get(),
            ),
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
            EconomyAction::ReinforceGroundUnit { unit_id } => {
                validate_reinforce_ground_unit(view, scenario, active_power, unit_id)
            }
            EconomyAction::RepairPortShip { ship_id } => {
                validate_repair_port_ship(view, scenario, active_power, ship_id)
            }
            EconomyAction::ReinforceAirWing { air_wing_id } => {
                validate_reinforce_air_wing(view, scenario, active_power, air_wing_id)
            }
            EconomyAction::RefitEntity { target } => {
                validate_refit_entity(view, scenario, active_power, target)
            }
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

/// Validates `EconomyAction::ConvertCivilianFactory`.
fn validate_convert_civilian_factory(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    mobilization_bps: Option<u16>,
    coord: HexCoord,
    count: u16,
) -> Result<(), ValidationError> {
    let hex_id = resolve_land_hex_id(scenario, coord)?;
    ensure_hex_controlled_by_active_power(view, active_power, hex_id)?;

    let factory_rules = scenario.economy_rules();
    let available_ic = read_active_available_ic(view, active_power)?;
    if factory_rules.conversion_ic_cost >= 0 {
        let required_ic = i128::from(count) * i128::from(factory_rules.conversion_ic_cost);
        if i128::from(available_ic) < required_ic {
            return Err(ValidationError::new(
                ValidationErrorCode::InsufficientResources,
                "insufficient available IC for civilian factory conversion",
            ));
        }
    }

    if count == 0 || factory_rules.conversion_ic_cost < 0 {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "factory conversion count must be positive",
        ));
    }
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

    let hex_view = view.hex_view(hex_id).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "controlled land hex state unavailable in view",
        )
    })?;
    let civilian_factories = hex_view.civilian_factories.ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "civilian factory count unavailable in view",
        )
    })?;
    let military_factories = hex_view.military_factories.ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "military factory count unavailable in view",
        )
    })?;
    if civilian_factories < count {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "hex has fewer civilian factories than requested conversion count",
        ));
    }
    if military_factories.checked_add(count).is_none() {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "converting factories would overflow hex military_factories",
        ));
    }
    Ok(())
}

/// Validates `EconomyAction::BuildMilitaryFactory`.
fn validate_build_military_factory(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    coord: HexCoord,
    count: u16,
) -> Result<(), ValidationError> {
    let hex_id = resolve_land_hex_id(scenario, coord)?;
    ensure_hex_controlled_by_active_power(view, active_power, hex_id)?;

    let factory_rules = scenario.economy_rules();
    let available_ic = read_active_available_ic(view, active_power)?;
    if factory_rules.new_military_factory_ic_cost >= 0 {
        let required_ic =
            i128::from(count) * i128::from(factory_rules.new_military_factory_ic_cost);
        if i128::from(available_ic) < required_ic {
            return Err(ValidationError::new(
                ValidationErrorCode::InsufficientResources,
                "insufficient available IC for military factory construction",
            ));
        }
    }

    if count == 0 || factory_rules.new_military_factory_ic_cost < 0 {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "military factory build count must be positive",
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
            "building factories would overflow hex military_factories",
        ));
    }
    Ok(())
}

/// Validates `EconomyAction::DevelopMine`.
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

/// Validates `EconomyAction::RepairInfra`.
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

/// Validates `EconomyAction::InvestResearch`.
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

/// Validates `EconomyAction::QueueProduction` respecting data-dependency placement (1).
fn validate_queue_production(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    unit_type_id: &sim_core::UnitTypeId,
    target_hex: HexCoord,
    command_node_id: &sim_core::CommandNodeId,
    owner_nation: &sim_core::NationId,
) -> Result<(), ValidationError> {
    // Placement (1): OutOfBounds -> land InvalidTerrain -> unit_type_id InvalidTarget -> facility InvalidTerrain.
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

    validate_hex_friendly_access(view, active_power, view.hex_owner(target_hex_id))?;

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

    let manpower = read_active_manpower(view, active_power)?;
    if manpower < template.manpower_cost {
        return Err(ValidationError::new(
            ValidationErrorCode::InsufficientResources,
            "insufficient manpower reserve for production order",
        ));
    }
    ensure_materials_available(view, active_power, template.material_costs)?;

    if !owner_status.spawned || owner_status.capitulated {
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

/// Shared validation core for `ReinforceGroundUnit`, `RepairPortShip`, and `ReinforceAirWing`
/// after entity lookup, ownership, and land-hex extraction.
fn validate_reinforce_common(
    view: &ValidationView<'_>,
    active_power: &MajorPowerId,
    hex_id: HexId,
    has_acted: bool,
    current_bps: u16,
    base_costs: ReinforceBaseCosts<'_>,
) -> Result<(), ValidationError> {
    validate_hex_friendly_access(view, active_power, view.hex_owner(hex_id))?;
    if has_acted {
        return Err(ValidationError::new(
            ValidationErrorCode::AlreadyActed,
            "entity has already acted this turn",
        ));
    }
    // Placement (3): check damaged strength/HP ahead of cost calculation and resource checks.
    if current_bps == 0 || current_bps >= BPS_SCALE {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "entity is already at full strength or hull hit points",
        ));
    }
    let quote = compute_reinforce_cost(base_costs, current_bps).map_err(|_| {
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

/// Validates `EconomyAction::ReinforceGroundUnit`.
fn validate_reinforce_ground_unit(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    unit_id: &sim_core::UnitId,
) -> Result<(), ValidationError> {
    let unit = view.friendly_ground_unit(unit_id).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::UnknownVisibleEntity,
            "ground unit is not visible or does not belong to viewing side",
        )
    })?;
    if !is_actively_controlled_by_power(view, &unit.owner_nation, active_power) {
        return Err(ValidationError::new(
            ValidationErrorCode::NotOwnedByActivePower,
            "ground unit is not controlled by the active major power",
        ));
    }
    // Placement (2): check Embarked before hex friendly-access lookup.
    let GroundUnitLocationView::LandHex { coord } = unit.location else {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "embarked ground unit cannot be reinforced",
        ));
    };
    let hex_id = scenario.hex_id(coord).map_err(|_| {
        ValidationError::new(
            ValidationErrorCode::OutOfBounds,
            "ground unit coordinate lies outside map bounds",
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
    validate_reinforce_common(
        view,
        active_power,
        hex_id,
        unit.has_acted,
        unit.strength_bps,
        ReinforceBaseCosts {
            ic_cost: unit_definition.ic_cost,
            manpower_cost: unit_definition.manpower_cost,
            material_costs: &unit_definition.refit_material_costs,
        },
    )
}

/// Validates `EconomyAction::RepairPortShip`.
fn validate_repair_port_ship(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    ship_id: &sim_core::ShipId,
) -> Result<(), ValidationError> {
    let ship = view.friendly_port_ship(ship_id).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::UnknownVisibleEntity,
            "port ship is not visible or does not belong to viewing side",
        )
    })?;
    if !is_actively_controlled_by_power(view, &ship.owner_nation, active_power) {
        return Err(ValidationError::new(
            ValidationErrorCode::NotOwnedByActivePower,
            "port ship is not controlled by the active major power",
        ));
    }
    let hex_id = scenario.hex_id(ship.port_hex).map_err(|_| {
        ValidationError::new(
            ValidationErrorCode::OutOfBounds,
            "port ship coordinate lies outside map bounds",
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
    validate_reinforce_common(
        view,
        active_power,
        hex_id,
        false,
        ship.hp_bps,
        ReinforceBaseCosts {
            ic_cost: ship_definition.ic_cost,
            manpower_cost: ship_definition.manpower_cost,
            material_costs: &ship_definition.refit_material_costs,
        },
    )
}

/// Validates `EconomyAction::ReinforceAirWing`.
fn validate_reinforce_air_wing(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    air_wing_id: &sim_core::AirWingId,
) -> Result<(), ValidationError> {
    let air_wing = view.friendly_air_wing(air_wing_id).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::UnknownVisibleEntity,
            "air wing is not visible or does not belong to viewing side",
        )
    })?;
    if !is_actively_controlled_by_power(view, &air_wing.owner_nation, active_power) {
        return Err(ValidationError::new(
            ValidationErrorCode::NotOwnedByActivePower,
            "air wing is not controlled by the active major power",
        ));
    }
    let hex_id = scenario.hex_id(air_wing.airfield_hex).map_err(|_| {
        ValidationError::new(
            ValidationErrorCode::OutOfBounds,
            "air wing coordinate lies outside map bounds",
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
    validate_reinforce_common(
        view,
        active_power,
        hex_id,
        air_wing.has_acted,
        air_wing.strength_bps,
        ReinforceBaseCosts {
            ic_cost: air_definition.ic_cost,
            manpower_cost: air_definition.manpower_cost,
            material_costs: &air_definition.refit_material_costs,
        },
    )
}

/// Extracted view attributes common across all three refittable entity domains.
struct RefitCandidateView<'a> {
    owner_nation: sim_core::NationId,
    location_coord: Option<HexCoord>,
    has_acted: bool,
    current_refit_tier: u8,
    tech_track: Option<&'a TechTrackId>,
    refit_material_costs: &'a MaterialMap,
}

/// Resolves a refit target from `view` and `scenario` into a domain-agnostic [`RefitCandidateView`].
fn resolve_refit_candidate_view<'a>(
    view: &ValidationView<'_>,
    scenario: &'a StaticScenario,
    target: &RefitEntityRef,
) -> Result<RefitCandidateView<'a>, ValidationError> {
    match target {
        RefitEntityRef::GroundUnit { id } => {
            let unit = view.friendly_ground_unit(id).ok_or_else(|| {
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
            Ok(RefitCandidateView {
                owner_nation: unit.owner_nation,
                location_coord,
                has_acted: unit.has_acted,
                current_refit_tier: unit.refit_tier,
                tech_track: unit_definition.tech_track.as_ref(),
                refit_material_costs: &unit_definition.refit_material_costs,
            })
        }
        RefitEntityRef::PortShip { id } => {
            let ship = view.friendly_port_ship(id).ok_or_else(|| {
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
            Ok(RefitCandidateView {
                owner_nation: ship.owner_nation,
                location_coord: Some(ship.port_hex),
                has_acted: false,
                current_refit_tier: ship.refit_tier,
                tech_track: ship_definition.tech_track.as_ref(),
                refit_material_costs: &ship_definition.refit_material_costs,
            })
        }
        RefitEntityRef::AirWing { id } => {
            let air_wing = view.friendly_air_wing(id).ok_or_else(|| {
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
            Ok(RefitCandidateView {
                owner_nation: air_wing.owner_nation,
                location_coord: Some(air_wing.airfield_hex),
                has_acted: air_wing.has_acted,
                current_refit_tier: air_wing.refit_tier,
                tech_track: air_definition.tech_track.as_ref(),
                refit_material_costs: &air_definition.refit_material_costs,
            })
        }
    }
}

/// Validates `EconomyAction::RefitEntity`.
fn validate_refit_entity(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    target: &RefitEntityRef,
) -> Result<(), ValidationError> {
    let candidate = resolve_refit_candidate_view(view, scenario, target)?;
    let tech_track = candidate.tech_track.ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "entity unit template does not declare a hardware tech track",
        )
    })?;
    if !is_actively_controlled_by_power(view, &candidate.owner_nation, active_power) {
        return Err(ValidationError::new(
            ValidationErrorCode::NotOwnedByActivePower,
            "entity is not controlled by the active major power",
        ));
    }
    let Some(location_coord) = candidate.location_coord else {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "embarked ground unit cannot be refitted",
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
    let available_ic = read_active_available_ic(view, active_power)?;
    if available_ic < REFIT_IC_COST {
        return Err(ValidationError::new(
            ValidationErrorCode::InsufficientResources,
            "insufficient available IC for hardware refit",
        ));
    }
    ensure_materials_available(view, active_power, candidate.refit_material_costs)?;

    let unlocked_tier = view
        .unlocked_tech_tier(active_power, tech_track)
        .unwrap_or(0);
    if unlocked_tier <= candidate.current_refit_tier {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "active power has not unlocked a higher hardware tech tier for this entity",
        ));
    }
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
