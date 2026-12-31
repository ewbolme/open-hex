//! Shared target-agnostic (`native` and `wasm32`) test utilities, validation/execution parity
//! assertions, multi-option decision builders, entity-spawning helpers, and re-exported sandbox
//! fixtures for `campaign_and_events` integration tests.

#![allow(dead_code)]

mod sandbox_fixture;

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::str::FromStr;

use campaign_and_events::{
    CampaignActionOutcome, CampaignActionValidator, CampaignErrorCode, execute_campaign_action,
};
use fog_of_war::{
    CompositeActionValidator, FowSession, ValidationErrorCode, validate_live_action,
    validate_stage2_action,
};
use scenario_schema::{DecisionOptionDef, DecisionSpec, DeclarativeEventDef, EventEffect};
use sim_core::{
    AirWingState, CampaignAction, ConditionExpr, FixedAttachmentState, GroundUnitLocation,
    GroundUnitState, HexCoord, HexId, MaterialMap, NationId, PortShipState, PowerEconomyState,
    SafeI64, TurnAction, VeterancyXp, WorldDynamicState, WorldState,
};

#[allow(unused_imports)]
pub use sandbox_fixture::{
    AlignedMinorParameters, MajorPowerParameters, SANDBOX_HEIGHT, SANDBOX_WIDTH, add_aligned_minor,
    add_allied_france, add_axis_italy, add_axis_minor_hungary, add_italy_minor_albania,
    add_major_power, add_spawnable_czech, add_usa_minor_philippines, campaign_sandbox_bundle,
    campaign_sandbox_world, world_with_active_power, world_with_uk_active,
};

/// Plain parameters for spawning a land-deployed ground unit in integration tests.
pub struct LandUnitSpawnParameters<'a> {
    /// Unique identifier slug for the spawned ground unit.
    pub unit_slug: &'a str,
    /// Unit template slug in `unit_types.ground`.
    pub unit_type_slug: &'a str,
    /// Owning major power or aligned minor nation.
    pub owner_nation: NationId,
    /// Operational `TheaterBranchCommand` or `FieldHq` slug.
    pub command_node_slug: &'a str,
    /// Destination land hex coordinate.
    pub coordinate: HexCoord,
}

/// Parses a validated identifier newtype from a static test slug.
pub fn slug<Identifier>(raw_slug: &str) -> Identifier
where
    Identifier: FromStr,
    Identifier::Err: Debug,
{
    raw_slug.parse().expect("valid test identifier slug")
}

/// Constructs a `NationId::Major` reference from a major power slug.
pub fn major_nation(power_slug: &str) -> NationId {
    NationId::Major {
        id: slug(power_slug),
    }
}

/// Constructs a `NationId::Minor` reference from a minor nation slug.
pub fn minor_nation(minor_slug: &str) -> NationId {
    NationId::Minor {
        id: slug(minor_slug),
    }
}

/// Constructs a canonical non-zero `MaterialMap` from `(material_slug, quantity)` pairs.
pub fn material_map(entries: &[(&str, i64)]) -> MaterialMap {
    entries
        .iter()
        .map(|&(material_slug, quantity)| (slug(material_slug), quantity))
        .collect()
}

/// Constructs a validated wire [`SafeI64`] for action payloads in tests.
pub fn safe_i64(amount: i64) -> SafeI64 {
    SafeI64::new(amount).expect("valid safe JavaScript integer")
}

/// Computes row-major [`HexId`] on the standard `12x6` Cut 9 sandbox map.
pub const fn sandbox_hex_id(column: u16, row: u16) -> HexId {
    HexId((row as u32) * (SANDBOX_WIDTH as u32) + (column as u32))
}

/// Builds a multi-option [`DeclarativeEventDef`] decision prompt targeting `target_power_slug`
/// with explicit `default_option_slug` and `options` list `(option_slug, effects)`.
pub fn make_multi_option_decision_event(
    target_power_slug: &str,
    default_option_slug: &str,
    options: Vec<(&str, Vec<EventEffect>)>,
    condition_turn: u32,
) -> DeclarativeEventDef {
    let option_map = options
        .into_iter()
        .map(|(option_slug, effects)| {
            (
                slug(option_slug),
                DecisionOptionDef {
                    label_key: format!("label_{option_slug}"),
                    effects,
                },
            )
        })
        .collect::<BTreeMap<_, _>>();
    DeclarativeEventDef {
        one_shot: true,
        condition: ConditionExpr::TurnAtLeast {
            turn: condition_turn,
        },
        decision_prompt: Some(DecisionSpec {
            target_major_power: slug(target_power_slug),
            prompt_key: format!("prompt_{target_power_slug}"),
            default_option_id: slug(default_option_slug),
            options: option_map,
        }),
        effects: Vec::new(),
    }
}

/// Builds a single-option [`DeclarativeEventDef`] decision prompt targeting `target_power_slug`.
pub fn make_decision_event(
    target_power_slug: &str,
    option_slug: &str,
    effects: Vec<EventEffect>,
) -> DeclarativeEventDef {
    make_multi_option_decision_event(
        target_power_slug,
        option_slug,
        vec![(option_slug, effects)],
        99,
    )
}

/// Sets `power_slug`'s `available_ic` while preserving all other stockpile fields.
pub fn set_power_available_ic(world: &mut WorldState, power_slug: &str, available_ic: i64) {
    let power_id = slug(power_slug);
    let mut economy_state = world
        .economy()
        .stockpiles
        .get(&power_id)
        .expect("declared power stockpile")
        .clone();
    economy_state.available_ic = available_ic;
    world
        .set_power_economy(&power_id, economy_state)
        .expect("set_power_economy must succeed");
}

/// Replaces `power_slug`'s entire [`PowerEconomyState`] via `WorldState::set_power_economy`.
pub fn set_power_stockpile(
    world: &mut WorldState,
    power_slug: &str,
    materials: MaterialMap,
    fuel: i64,
    manpower: i64,
    available_ic: i64,
    last_ic_headroom_bps: u16,
) {
    world
        .set_power_economy(
            &slug(power_slug),
            PowerEconomyState {
                materials,
                fuel,
                manpower,
                available_ic,
                last_ic_headroom_bps,
            },
        )
        .expect("set_power_economy must succeed");
}

/// Reconstructs `world` via `WorldState::from_checkpoint` after applying `mutate_dynamic`.
pub fn with_checkpoint_override(
    world: &WorldState,
    mutate_dynamic: impl FnOnce(&mut WorldDynamicState),
) -> WorldState {
    let mut dynamic_state = world.to_dynamic_state();
    mutate_dynamic(&mut dynamic_state);
    WorldState::from_checkpoint(world.static_scenario().clone(), dynamic_state)
        .expect("modified checkpoint must restore cleanly")
}

/// Counts live entities across `ground_units`, `port_ships`, `task_forces[*].ships`, and
/// `air_wings` matching §2.3.1's conservative `next_entity_seq` headroom formula.
pub fn live_entity_count(world: &WorldState) -> u64 {
    let entities = world.entities();
    let task_force_ships: usize = entities
        .task_forces
        .values()
        .map(|task_force| task_force.ships.len())
        .sum();
    let total = entities.ground_units.len()
        + entities.port_ships.len()
        + task_force_ships
        + entities.air_wings.len();
    u64::try_from(total).expect("test entity count fits u64")
}

/// Spawns a full-strength land-deployed ground unit on `world`.
pub fn spawn_land_unit(world: &mut WorldState, parameters: LandUnitSpawnParameters<'_>) {
    let target_hex = world
        .hex_id(parameters.coordinate)
        .expect("valid land coordinate");
    let ground_stats = world
        .static_scenario()
        .effective_ground_stats(&slug(parameters.unit_type_slug), 0)
        .expect("valid ground unit type");
    world
        .spawn_ground_unit(
            slug(parameters.unit_slug),
            GroundUnitState {
                unit_type_id: slug(parameters.unit_type_slug),
                owner_nation: parameters.owner_nation,
                command_node_id: slug(parameters.command_node_slug),
                location: GroundUnitLocation::LandHex { hex: target_hex },
                strength_bps: sim_core::BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                entrenchment: 0,
                movement_points_remaining: ground_stats.movement_points,
                has_acted: false,
                refit_tier: 0,
            },
        )
        .expect("spawn_land_unit must succeed");
}

/// Spawns a full-HP port ship on `world`.
pub fn spawn_port_ship(
    world: &mut WorldState,
    ship_slug: &str,
    unit_type_slug: &str,
    owner_nation: NationId,
    command_node_slug: &str,
    port_coordinate: HexCoord,
) {
    let port_hex = world.hex_id(port_coordinate).expect("valid port hex");
    world
        .add_port_ship(
            slug(ship_slug),
            PortShipState {
                unit_type_id: slug(unit_type_slug),
                owner_nation,
                command_node_id: slug(command_node_slug),
                port_hex,
                hp_bps: sim_core::BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
            },
        )
        .expect("add_port_ship must succeed");
}

/// Spawns a full-strength air wing on `world`.
pub fn spawn_air_wing(
    world: &mut WorldState,
    wing_slug: &str,
    owner_nation: NationId,
    command_node_slug: &str,
    airfield_coordinate: HexCoord,
) {
    let airfield_hex = world
        .hex_id(airfield_coordinate)
        .expect("valid airfield hex");
    world
        .add_air_wing(
            slug(wing_slug),
            AirWingState {
                unit_type_id: slug("fighter_wing"),
                owner_nation,
                command_node_id: slug(command_node_slug),
                airfield_hex,
                strength_bps: sim_core::BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
                directive: None,
                has_acted: false,
            },
        )
        .expect("add_air_wing must succeed");
}

/// Adds a fixed fortification/AA attachment on an owned land hex in `world`.
pub fn add_fort_attachment(
    world: &mut WorldState,
    attachment_slug: &str,
    owner_power_slug: &str,
    coordinate: HexCoord,
) {
    let hex_id = world.hex_id(coordinate).expect("valid land hex");
    world
        .add_fixed_attachment(FixedAttachmentState {
            id: slug(attachment_slug),
            owner_power: slug(owner_power_slug),
            hex: hex_id,
            fort_bonus: 1,
            aa_rating: 4,
            coastal_battery: 0,
        })
        .expect("add_fixed_attachment must succeed");
}

/// Builds a `CompositeActionValidator` mounting [`CampaignActionValidator`].
pub fn composite_with_campaign() -> CompositeActionValidator {
    CompositeActionValidator::new().with_campaign(CampaignActionValidator)
}

/// Asserts that `action` fails read-only validation across `FowSession::validate_action`,
/// `validate_live_action`, and (when pre-victory) `validate_stage2_action` with
/// `expected_validation_code`.
pub fn assert_validation_rejected_across_views(
    world: &WorldState,
    action: &CampaignAction,
    expected_validation_code: ValidationErrorCode,
    label: &str,
) {
    let validator = composite_with_campaign();
    let turn_action = TurnAction::Campaign {
        action: action.clone(),
    };
    let mut session = FowSession::new(world.clone());

    let live_error = session
        .validate_action(&validator, &turn_action)
        .expect_err(label);
    assert_eq!(live_error.code(), expected_validation_code, "{label}");

    let fow_view = session
        .fow_view(session.active_side_id())
        .expect("project active fow_view");
    let fow_error =
        validate_live_action(&validator, &fow_view, world.static_scenario(), &turn_action)
            .expect_err(label);
    assert_eq!(fow_error.code(), expected_validation_code, "{label}");

    if world.turn_meta().victor.is_none() {
        session.begin_stage2().expect("enter Stage 2");
        let stage2_error = validate_stage2_action(
            &validator,
            session.stage2_validation_view().expect("Stage 2 view"),
            session.static_scenario(),
            &turn_action,
        )
        .expect_err(label);
        assert_eq!(stage2_error.code(), expected_validation_code, "{label}");
    }
}

/// Validates `action` across live `FowSession::validate_action`, `validate_live_action`, and
/// `validate_stage2_action`, executes `execute_campaign_action`, and asserts `action_seq`
/// invariance and `verify_cinv6()`.
pub fn assert_campaign_action_accepted_and_execute(
    world: &mut WorldState,
    action: &CampaignAction,
    label: &str,
) -> CampaignActionOutcome {
    let validator = composite_with_campaign();
    let turn_action = TurnAction::Campaign {
        action: action.clone(),
    };
    let mut session = FowSession::new(world.clone());
    session
        .validate_action(&validator, &turn_action)
        .expect(label);

    let fow_view = session
        .fow_view(session.active_side_id())
        .expect("project active fow_view");
    validate_live_action(&validator, &fow_view, world.static_scenario(), &turn_action)
        .expect(label);

    session.begin_stage2().expect("enter Stage 2");
    validate_stage2_action(
        &validator,
        session.stage2_validation_view().expect("Stage 2 view"),
        session.static_scenario(),
        &turn_action,
    )
    .expect(label);

    let action_seq_before = world.turn_meta().action_seq;
    let outcome = execute_campaign_action(world, action).expect(label);
    assert_eq!(
        world.turn_meta().action_seq,
        action_seq_before,
        "{label}: execute_campaign_action must never mutate action_seq"
    );
    world.verify_cinv6().expect(label);
    outcome
}

/// Asserts that `action` fails all three read-only validation views with `expected_validation_code`
/// and fails `execute_campaign_action` with `expected_campaign_code`, leaving `WorldStateHash`
/// and `action_seq` strictly unchanged.
pub fn assert_campaign_action_rejected_atomically(
    world: &mut WorldState,
    action: &CampaignAction,
    expected_validation_code: ValidationErrorCode,
    expected_campaign_code: CampaignErrorCode,
    label: &str,
) {
    let hash_before = world.compute_hash();
    let action_seq_before = world.turn_meta().action_seq;
    assert_validation_rejected_across_views(world, action, expected_validation_code, label);

    let executor_error = execute_campaign_action(world, action).expect_err(label);
    assert_eq!(executor_error.code, expected_campaign_code, "{label}");
    assert_eq!(world.compute_hash(), hash_before, "{label}");
    assert_eq!(world.turn_meta().action_seq, action_seq_before, "{label}");
}
