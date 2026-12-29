//! Shared target-agnostic (`native` and `wasm32`) test utilities, validation/execution rejection
//! assertions, deterministic R&D PRNG oracles, and re-exported sandbox fixtures for
//! `economy_and_production` integration tests.

#![allow(dead_code)]

mod sandbox_fixture;

use std::fmt::Debug;
use std::str::FromStr;

use economy_and_production::{
    EconomyActionOutcome, EconomyActionValidator, EconomyErrorCode, PHASE_RESEARCH_TICK,
    TECH_VARIANCE_MAX_BPS, execute_economy_action,
};
use fog_of_war::{
    CompositeActionValidator, FowSession, ValidationErrorCode, validate_live_action,
    validate_stage2_action,
};
use sim_core::{
    CommandableEntityRef, EconomyAction, EntityRngKey, GroundUnitLocation, GroundUnitState,
    HexCoord, HexId, MaterialMap, NationId, PowerEconomyState, ProductionQueueItem, SafeI64,
    SimDomainId, SimRngKey, TurnAction, VeterancyXp, WorldDynamicState, WorldState,
};

#[allow(unused_imports)]
pub use sandbox_fixture::{
    SANDBOX_HEIGHT, SANDBOX_WIDTH, add_allied_france, add_usa_to_uk_convoy, economy_sandbox_bundle,
    economy_sandbox_world, economy_sandbox_world_with_allied_france, power_roles,
    world_with_uk_active,
};

/// Plain parameters for spawning a land-deployed ground unit in integration tests.
pub struct LandUnitSpawnParams<'a> {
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
    /// Starting combat strength in basis points (`1..=10_000`).
    pub strength_bps: u16,
    /// Starting cumulative combat veterancy experience (`0..=10_000`).
    pub veterancy_xp: u32,
}

/// Parses a validated identifier newtype from a static test slug.
pub fn slug<T>(raw_slug: &str) -> T
where
    T: FromStr,
    T::Err: Debug,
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

/// Computes row-major [`HexId`] on a map of `width` columns.
pub const fn hex_id_for(width: u16, column: u16, row: u16) -> HexId {
    HexId((row as u32) * (width as u32) + (column as u32))
}

/// Computes row-major [`HexId`] on the standard `12x6` Cut 8 sandbox map.
pub const fn sandbox_hex_id(column: u16, row: u16) -> HexId {
    hex_id_for(SANDBOX_WIDTH, column, row)
}

/// Replaces `power_slug`'s [`PowerEconomyState`] through `WorldState::set_power_economy`.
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

/// Spawns a land-deployed ground unit on `world` using [`LandUnitSpawnParams`].
pub fn spawn_land_unit(world: &mut WorldState, params: LandUnitSpawnParams<'_>) {
    let target_hex = world
        .hex_id(params.coordinate)
        .expect("valid land coordinate");
    let ground_stats = world
        .static_scenario()
        .effective_ground_stats(&slug(params.unit_type_slug), 0)
        .expect("valid ground unit type");
    world
        .spawn_ground_unit(
            slug(params.unit_slug),
            GroundUnitState {
                unit_type_id: slug(params.unit_type_slug),
                owner_nation: params.owner_nation,
                command_node_id: slug(params.command_node_slug),
                location: GroundUnitLocation::LandHex { hex: target_hex },
                strength_bps: params.strength_bps,
                veterancy: VeterancyXp::new(params.veterancy_xp).expect("valid veterancy"),
                entrenchment: 0,
                movement_points_remaining: ground_stats.movement_points,
                has_acted: false,
                refit_tier: 0,
            },
        )
        .expect("spawn_land_unit must succeed");
}

/// Builds a [`ProductionQueueItem`] with explicit remaining and total IC costs.
pub fn queue_item(
    unit_type_slug: &str,
    target_hex: HexId,
    command_node_slug: &str,
    owner_nation: NationId,
    remaining_ic: i64,
    total_ic: i64,
) -> ProductionQueueItem {
    ProductionQueueItem {
        unit_type_id: slug(unit_type_slug),
        target_hex,
        command_node_id: slug(command_node_slug),
        owner_nation,
        remaining_ic,
        total_ic,
    }
}

/// Builds a `CompositeActionValidator` mounting [`EconomyActionValidator`].
pub fn composite_with_economy() -> CompositeActionValidator {
    CompositeActionValidator::new().with_economy(EconomyActionValidator)
}

/// Validates `action` through live `FowSession::validate_action`, `validate_live_action`
/// (`FowView`), and `validate_stage2_action` (`Stage2ValidationView`), asserting `Ok(())` on all
/// three paths, and then executes `execute_economy_action` returning its [`EconomyActionOutcome`].
pub fn assert_accepted_and_execute(
    world: &mut WorldState,
    action: &EconomyAction,
    label: &str,
) -> EconomyActionOutcome {
    let validator = composite_with_economy();
    let turn_action = TurnAction::Economy {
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

    execute_economy_action(world, action).expect(label)
}

/// Asserts that `action` fails read-only `FowSession::validate_action` and `validate_live_action`
/// with `expected_validation_code` and fails `execute_economy_action` with a code in
/// `allowed_economy_codes`, leaving `WorldStateHash` unchanged.
pub fn assert_rejected_atomically(
    world: &mut WorldState,
    action: &EconomyAction,
    expected_validation_code: ValidationErrorCode,
    allowed_economy_codes: &[EconomyErrorCode],
    label: &str,
) {
    let hash_before = world.compute_hash();
    let validator = composite_with_economy();
    let turn_action = TurnAction::Economy {
        action: action.clone(),
    };
    let session = FowSession::new(world.clone());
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

    let executor_error = execute_economy_action(world, action).expect_err(label);
    assert!(
        allowed_economy_codes.contains(&executor_error.code),
        "{label}: expected one of {allowed_economy_codes:?}, got {:?}",
        executor_error.code
    );
    assert_eq!(world.compute_hash(), hash_before, "{label}");
}

/// Builds a fresh world whose UK and Canada orders were queued under `uk_hq_west`, then removes
/// `uk_hq_west` (verifying `sim_core` auto-reparented both items to parent `uk_theater_west`)
/// and capitulates `canada`.
pub fn build_post_remove_field_hq_world(match_seed: u64) -> WorldState {
    let mut world = economy_sandbox_world(match_seed);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 120), ("steel", 80), ("aluminum", 40)]),
        200,
        5_000,
        60,
        10_000,
    );
    world
        .reassign_command(
            CommandableEntityRef::GroundUnit {
                id: slug("uk_infantry_1"),
            },
            slug("uk_theater_west"),
        )
        .expect("detach uk_infantry_1 from uk_hq_west");
    world
        .set_production_queue(
            &slug("uk"),
            vec![
                queue_item(
                    "infantry_div",
                    sandbox_hex_id(1, 0),
                    "uk_hq_west",
                    major_nation("uk"),
                    10,
                    40,
                ),
                queue_item(
                    "infantry_div",
                    sandbox_hex_id(0, 2),
                    "uk_hq_west",
                    minor_nation("canada"),
                    20,
                    40,
                ),
            ],
        )
        .expect("queue UK and Canada orders under uk_hq_west");
    world
        .remove_field_hq(&slug("uk_hq_west"))
        .expect("remove uk_hq_west");
    // Explicitly assert sim_core already auto-reparented both items onto parent `uk_theater_west`.
    assert_eq!(
        world.economy().production_queue["uk"][0].command_node_id,
        slug("uk_theater_west")
    );
    assert_eq!(
        world.economy().production_queue["uk"][1].command_node_id,
        slug("uk_theater_west")
    );
    world
        .capitulate_nation(&minor_nation("canada"))
        .expect("capitulate Canada");
    world
}

/// Computes the exact signed ±10% Hardware Tech R&D variance in basis points matching
/// `design.md` §2.3.4 Step 6's canonical 6-element [`SimRngKey`].
pub fn predict_tech_variance_bps(
    match_seed: u64,
    turn: u32,
    action_seq: u64,
    power_slug: &str,
    track_slug: &str,
) -> i64 {
    let rng_key = SimRngKey {
        match_seed,
        turn,
        phase_id: PHASE_RESEARCH_TICK,
        domain_id: SimDomainId::Economy,
        entity_key: EntityRngKey::TechResearch {
            major_power: slug(power_slug),
            tech_track: slug(track_slug),
        },
        action_seq,
    };
    let mut draw_index = 0_u32;
    let span = u64::try_from(2 * TECH_VARIANCE_MAX_BPS + 1).expect("positive variance span");
    let raw_sample = rng_key
        .draw_bounded_u64(span, &mut draw_index)
        .expect("unbiased tech variance draw");
    i64::try_from(raw_sample).expect("variance sample fits i64") - i64::from(TECH_VARIANCE_MAX_BPS)
}

/// Deterministically searches small seeds (`1..=10_000`) for one whose R&D variance satisfies
/// `predicate`.
pub fn find_seed_matching_tech_variance(
    turn: u32,
    action_seq: u64,
    power_slug: &str,
    track_slug: &str,
    predicate: impl Fn(i64) -> bool,
) -> (u64, i64) {
    for candidate_seed in 1_u64..=10_000 {
        let variance_bps =
            predict_tech_variance_bps(candidate_seed, turn, action_seq, power_slug, track_slug);
        if predicate(variance_bps) {
            return (candidate_seed, variance_bps);
        }
    }
    panic!("expected deterministic seed matching tech variance predicate within 1..=10_000");
}
