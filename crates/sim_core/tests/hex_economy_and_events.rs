#![cfg(not(target_arch = "wasm32"))]

//! Shared-field hex, economy, technology, production queue, convoy interdiction, weather,
//! declarative event, decision flag, combat support, and transient reveal mutator tests
//! (`INV-3`, `INV-5`, `G-2`, `G-4`).

mod common;

use std::collections::BTreeSet;

use common::{fresh_world_state, hex_id_6x4, major_nation, material_map, minor_nation, slug};
use sim_core::{
    BPS_SCALE, CombatSupportInput, HexId, PlayableSide, PowerEconomyState, ProductionQueueItem,
    SimErrorCode, WeatherState,
};

/// Verifies hex mutators apply exact post-state updates on valid land hexes and fail closed on
/// sea, unowned, non-deposit, or infrastructure-occupied hexes (`INV-3`, `INV-5`).
#[test]
fn hex_mutators_enforce_terrain_ownership_deposit_and_positive_updates() {
    let mut state = fresh_world_state(401);
    let initial_hash = state.compute_hash();
    let sea_hex = hex_id_6x4(2, 0);

    // Sea hexes reject all land-only hex mutators.
    assert_eq!(
        state
            .set_hex_owner(sea_hex, Some(major_nation("uk")))
            .expect_err("sea owner rejected")
            .code,
        SimErrorCode::InvalidTerrain
    );
    assert_eq!(
        state
            .set_hex_factories(sea_hex, 1, 1)
            .expect_err("sea factories rejected")
            .code,
        SimErrorCode::InvalidTerrain
    );
    assert_eq!(
        state
            .set_hex_fort_level(sea_hex, 2)
            .expect_err("sea fort rejected")
            .code,
        SimErrorCode::InvalidTerrain
    );
    assert_eq!(
        state
            .set_hex_infra_damage(sea_hex, 5)
            .expect_err("sea infra damage rejected")
            .code,
        SimErrorCode::InvalidTerrain
    );
    assert_eq!(
        state
            .set_hex_supply_level(sea_hex, 100)
            .expect_err("sea supply rejected")
            .code,
        SimErrorCode::InvalidTerrain
    );
    assert_eq!(
        state
            .set_hex_air_interdiction(sea_hex, 100)
            .expect_err("sea interdiction rejected")
            .code,
        SimErrorCode::InvalidTerrain
    );

    // Unowned land rejects factories; non-deposit rejects mine_developed(true); unspawned minor rejected.
    assert_eq!(
        state
            .set_hex_factories(hex_id_6x4(4, 3), 1, 0)
            .expect_err("unowned land factories rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    let non_deposit_mine_error = state
        .set_hex_mine_developed(hex_id_6x4(1, 1), true)
        .expect_err("non-deposit mine rejected");
    assert!(matches!(
        non_deposit_mine_error.code,
        SimErrorCode::InvalidStateTransition | SimErrorCode::InvalidTerrain
    ));
    assert_eq!(
        state
            .set_hex_owner(hex_id_6x4(4, 3), Some(minor_nation("poland")))
            .expect_err("unspawned minor cannot own hex")
            .code,
        SimErrorCode::InvalidStateTransition
    );

    // Clearing owner to None rejected on hex holding factories (0, 1), FieldHq (1, 1), or FixedAttachment (4, 0).
    for blocked_hex in [hex_id_6x4(0, 1), hex_id_6x4(1, 1), hex_id_6x4(4, 0)] {
        assert_eq!(
            state
                .set_hex_owner(blocked_hex, None)
                .expect_err("hex with factories, FieldHq, or attachment cannot become unowned")
                .code,
            SimErrorCode::InvalidStateTransition
        );
    }
    assert_eq!(state.compute_hash(), initial_hash);

    // Valid land hex updates mutate exact dynamic fields.
    state
        .set_hex_owner(hex_id_6x4(4, 3), Some(major_nation("germany")))
        .expect("claim unowned land hex");
    let owner_slot = state
        .hex_dynamic(hex_id_6x4(4, 3))
        .expect("claimed hex")
        .owner
        .expect("owner slot present");
    assert_eq!(
        state.nation_for_slot(owner_slot).expect("resolve owner"),
        &major_nation("germany")
    );

    state
        .set_hex_factories(hex_id_6x4(4, 3), 1, 2)
        .expect("build factories");
    let factory_hex = state.hex_dynamic(hex_id_6x4(4, 3)).expect("hex");
    assert_eq!(factory_hex.civilian_factories, 1);
    assert_eq!(factory_hex.military_factories, 2);

    state
        .set_hex_fort_level(hex_id_6x4(4, 2), 3)
        .expect("set fort level");
    assert_eq!(
        state.hex_dynamic(hex_id_6x4(4, 2)).expect("hex").fort_level,
        3
    );

    state
        .set_hex_infra_damage(hex_id_6x4(1, 1), 15)
        .expect("set infra damage");
    assert_eq!(
        state
            .hex_dynamic(hex_id_6x4(1, 1))
            .expect("hex")
            .infra_damage,
        15
    );

    state
        .set_hex_mine_developed(hex_id_6x4(5, 2), true)
        .expect("develop deposit mine");
    assert!(
        state
            .hex_dynamic(hex_id_6x4(5, 2))
            .expect("hex")
            .mine_developed
    );

    state
        .set_hex_supply_level(hex_id_6x4(1, 1), 8_000)
        .expect("set supply");
    assert_eq!(
        state
            .hex_dynamic(hex_id_6x4(1, 1))
            .expect("hex")
            .supply_level,
        8_000
    );

    state
        .set_hex_air_interdiction(hex_id_6x4(4, 1), 1_200)
        .expect("set air interdiction");
    assert_eq!(
        state
            .hex_dynamic(hex_id_6x4(4, 1))
            .expect("hex")
            .air_interdiction,
        1_200
    );
    state
        .verify_cinv6()
        .expect("CINV-6 holds after hex updates");
}

/// Verifies `set_power_economy`, `advance_unlocked_tech_tier`, `set_tech_progress_ic`,
/// `set_production_queue`, and `set_convoy_interdiction_bps` enforce bounds and fail closed (`INV-3`).
#[test]
fn economy_and_tech_mutators_enforce_normalization_monotonicity_and_queue_rules() {
    let mut state = fresh_world_state(402);

    // Valid set_power_economy strips explicit zeros; negative values and > BPS_SCALE fail closed.
    state
        .set_power_economy(
            &slug("uk"),
            PowerEconomyState {
                materials: material_map(&[("steel", 40), ("raw_materials", 0)]),
                fuel: 150,
                manpower: 4_000,
                available_ic: 25,
                last_ic_headroom_bps: 2_500,
            },
        )
        .expect("valid power economy");
    assert!(
        !state.economy().stockpiles["uk"]
            .materials
            .contains_key("raw_materials")
    );
    let after_valid_economy = state.compute_hash();
    assert!(
        state
            .set_power_economy(
                &slug("uk"),
                PowerEconomyState {
                    materials: material_map(&[("steel", -5)]),
                    fuel: 100,
                    manpower: 100,
                    available_ic: 10,
                    last_ic_headroom_bps: 0,
                },
            )
            .is_err()
    );
    assert_eq!(
        state
            .set_power_economy(
                &slug("uk"),
                PowerEconomyState {
                    materials: material_map(&[]),
                    fuel: 100,
                    manpower: 100,
                    available_ic: 10,
                    last_ic_headroom_bps: BPS_SCALE + 1,
                },
            )
            .expect_err("headroom > BPS_SCALE rejected")
            .code,
        SimErrorCode::OutOfBounds
    );
    assert_eq!(state.compute_hash(), after_valid_economy);

    // Tech monotonicity and negative progress rejection.
    assert_eq!(
        state
            .advance_unlocked_tech_tier(&slug("germany"), &slug("armor"), 1)
            .expect_err("non-increasing tech tier rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        state
            .advance_unlocked_tech_tier(&slug("germany"), &slug("armor"), 3)
            .expect_err("tier > max_tier rejected")
            .code,
        SimErrorCode::OutOfBounds
    );
    state
        .advance_unlocked_tech_tier(&slug("germany"), &slug("armor"), 2)
        .expect("advance armor tier to 2");
    assert_eq!(
        state
            .unlocked_tech_tier(&slug("germany"), &slug("armor"))
            .expect("query unlocked tier"),
        2
    );
    let negative_tech_error = state
        .set_tech_progress_ic(&slug("uk"), &slug("armor"), -1)
        .expect_err("negative tech progress rejected");
    assert!(matches!(
        negative_tech_error.code,
        SimErrorCode::InvalidStateTransition | SimErrorCode::OutOfBounds
    ));
    state
        .set_tech_progress_ic(&slug("uk"), &slug("armor"), 75)
        .expect("set positive tech progress");
    assert_eq!(state.economy().tech_progress_ic["uk"]["armor"], 75);

    // Production queue rejects foreign owner, NationalHighCommand, invalid IC, and sea target;
    // permits clearing to vec![] on a capitulated power (`RSK-133`).
    assert!(
        state
            .set_production_queue(
                &slug("uk"),
                vec![ProductionQueueItem {
                    unit_type_id: slug("infantry_div"),
                    target_hex: hex_id_6x4(0, 1),
                    command_node_id: slug("uk_theater_west"),
                    owner_nation: major_nation("usa"),
                    remaining_ic: 10,
                    total_ic: 10,
                }],
            )
            .is_err()
    );
    assert!(
        state
            .set_production_queue(
                &slug("uk"),
                vec![ProductionQueueItem {
                    unit_type_id: slug("infantry_div"),
                    target_hex: hex_id_6x4(0, 1),
                    command_node_id: slug("uk_theater_west"),
                    owner_nation: major_nation("uk"),
                    remaining_ic: 20,
                    total_ic: 10,
                }],
            )
            .is_err()
    );
    state
        .capitulate_nation(&major_nation("usa"))
        .expect("capitulate usa");
    state
        .set_production_queue(&slug("usa"), Vec::new())
        .expect("empty queue cleanup permitted on capitulated power");

    // Convoy interdiction bounds.
    state
        .set_convoy_interdiction_bps(&slug("atlantic_lend_lease"), 3_500)
        .expect("set convoy interdiction");
    assert_eq!(
        state.economy().convoy_interdiction_bps["atlantic_lend_lease"],
        3_500
    );
    assert_eq!(
        state
            .set_convoy_interdiction_bps(&slug("atlantic_lend_lease"), BPS_SCALE + 1)
            .expect_err("interdiction > BPS_SCALE rejected")
            .code,
        SimErrorCode::OutOfBounds
    );
    state
        .verify_cinv6()
        .expect("CINV-6 holds after economy updates");
}

/// Verifies weather, decision flag hygiene, one-shot/pending events, transient reveals (including
/// vacated neutral sides), and `set_combat_support`/`clear_combat_support` (`INV-2`, `INV-3`).
#[test]
fn weather_events_flags_reveals_and_combat_support_mutators_fail_closed() {
    let mut state = fresh_world_state(403);

    state
        .set_weather_zone_state(&slug("temperate"), WeatherState::SnowBlizzard)
        .expect("update weather state");
    assert_eq!(
        state.diplomacy_weather().weather_zones["temperate"],
        WeatherState::SnowBlizzard
    );

    assert_eq!(
        state
            .set_decision_flag("bad\u{202E}flag", true)
            .expect_err("bidi flag key rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        state
            .mark_one_shot_event_fired(&slug("event_recurring"))
            .expect_err("non-one-shot event rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    state
        .mark_one_shot_event_fired(&slug("event_usa_entry"))
        .expect("mark one-shot event fired");
    assert!(
        state
            .diplomacy_weather()
            .fired_one_shot_events
            .contains("event_usa_entry")
    );
    assert_eq!(
        state
            .mark_one_shot_event_fired(&slug("event_usa_entry"))
            .expect_err("already-fired one-shot event rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );

    // Pending decisions assert exact insertion and removal.
    assert_eq!(
        state
            .set_pending_decision(slug("event_usa_entry"), slug("uk"))
            .expect_err("wrong target_major_power rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    state
        .set_pending_decision(slug("event_usa_entry"), slug("usa"))
        .expect("register pending decision");
    assert_eq!(
        state
            .diplomacy_weather()
            .pending_decisions
            .get("event_usa_entry"),
        Some(&slug("usa"))
    );
    state
        .clear_pending_decision(&slug("event_usa_entry"))
        .expect("clear pending decision");
    assert!(
        !state
            .diplomacy_weather()
            .pending_decisions
            .contains_key("event_usa_entry")
    );

    // Transient reveals reject unspawned neutral side, vacated neutral side, and OOB hex.
    assert_eq!(
        state
            .apply_transient_reveals(&slug("neutral_poland"), &[hex_id_6x4(5, 2)])
            .expect_err("unspawned neutral side rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    state
        .align_or_spawn_minor_nation(&slug("norway"), &slug("uk"), None)
        .expect("align norway vacating neutral_norway");
    assert_eq!(
        state
            .apply_transient_reveals(&slug("neutral_norway"), &[hex_id_6x4(1, 3)])
            .expect_err("vacated neutral side rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        state
            .apply_transient_reveals(&slug("allies"), &[HexId(999)])
            .expect_err("OOB hex rejected")
            .code,
        SimErrorCode::OutOfBounds
    );

    // Combat support rejects sea target and wrong-side supporting wing; clear_combat_support clears to None.
    assert_eq!(
        state
            .set_combat_support(CombatSupportInput {
                target_hex: hex_id_6x4(2, 0),
                attacker_side: PlayableSide::Allies,
                cas_attack_bonus_bps: 100,
                cas_defense_penalty_bps: 0,
                shore_bombardment_attack_bonus_bps: 0,
                shore_bombardment_defense_penalty_bps: 0,
                supporting_air_wings: BTreeSet::new(),
                supporting_task_forces: BTreeSet::new(),
            })
            .expect_err("sea target_hex rejected")
            .code,
        SimErrorCode::InvalidTerrain
    );
    assert!(
        state
            .set_combat_support(CombatSupportInput {
                target_hex: hex_id_6x4(4, 1),
                attacker_side: PlayableSide::Allies,
                cas_attack_bonus_bps: 100,
                cas_defense_penalty_bps: 0,
                shore_bombardment_attack_bonus_bps: 0,
                shore_bombardment_defense_penalty_bps: 0,
                supporting_air_wings: BTreeSet::from([slug("germany_air_wing_1")]),
                supporting_task_forces: BTreeSet::new(),
            })
            .is_err()
    );
    state
        .set_combat_support(CombatSupportInput {
            target_hex: hex_id_6x4(4, 1),
            attacker_side: PlayableSide::Allies,
            cas_attack_bonus_bps: 250,
            cas_defense_penalty_bps: 100,
            shore_bombardment_attack_bonus_bps: 0,
            shore_bombardment_defense_penalty_bps: 0,
            supporting_air_wings: BTreeSet::from([slug("uk_air_wing_1")]),
            supporting_task_forces: BTreeSet::new(),
        })
        .expect("valid combat support succeeds");
    assert!(state.turn_meta().combat_support.is_some());
    state.clear_combat_support();
    assert_eq!(state.turn_meta().combat_support, None);
    state
        .verify_cinv6()
        .expect("CINV-6 holds after event and support updates");
}

/// Verifies `set_production_queue` rejects non-empty queues for a capitulated enclosing major power
/// (even for non-capitulated aligned-minor items) while permitting empty cleanup (`CODE-003`, `INV-3`).
#[test]
fn set_production_queue_rejects_non_empty_queues_for_capitulated_major_power() {
    let mut state = fresh_world_state(507);
    state
        .capitulate_nation(&major_nation("uk"))
        .expect("capitulate uk while leaving aligned minor canada active");

    let before_queue_hash = state.compute_hash();
    let minor_owned_item = ProductionQueueItem {
        unit_type_id: slug("infantry_div"),
        target_hex: hex_id_6x4(0, 2),
        command_node_id: slug("uk_theater_west"),
        owner_nation: minor_nation("canada"),
        remaining_ic: 10,
        total_ic: 10,
    };
    assert_eq!(
        state
            .set_production_queue(&slug("uk"), vec![minor_owned_item])
            .expect_err("capitulated major power cannot queue aligned minor production")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(state.compute_hash(), before_queue_hash);

    let major_owned_item = ProductionQueueItem {
        unit_type_id: slug("infantry_div"),
        target_hex: hex_id_6x4(0, 1),
        command_node_id: slug("uk_theater_west"),
        owner_nation: major_nation("uk"),
        remaining_ic: 10,
        total_ic: 10,
    };
    assert_eq!(
        state
            .set_production_queue(&slug("uk"), vec![major_owned_item])
            .expect_err("capitulated major power cannot queue its own production")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(state.compute_hash(), before_queue_hash);

    // Empty cleanup remains allowed on the capitulated power, and active powers still queue normally.
    state
        .set_production_queue(&slug("uk"), Vec::new())
        .expect("empty queue cleanup succeeds for capitulated major power");
    state
        .set_production_queue(
            &slug("germany"),
            vec![ProductionQueueItem {
                unit_type_id: slug("infantry_div"),
                target_hex: hex_id_6x4(5, 0),
                command_node_id: slug("germany_theater_west"),
                owner_nation: major_nation("germany"),
                remaining_ic: 10,
                total_ic: 10,
            }],
        )
        .expect("active major power queues valid production item");
    state
        .verify_cinv6()
        .expect("CINV-6 holds after production queue checks");
}
