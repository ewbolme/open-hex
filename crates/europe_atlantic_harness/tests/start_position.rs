//! The start position under the rule crates: entities, views, supply, industry and the first round
//! (goal G-6, design §2.6).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::collections::BTreeMap;
use std::sync::LazyLock;

use common::named_places::MAJOR_POWERS;
use common::{major, minor, released_pack, try_released_pack};
use europe_atlantic_harness::{
    LoadedPack, StartPositionReport, SupplyReport, UnitsInSupply, check_start_position,
};
use scenario_schema::{MajorPowerId, NationId, PlayableSide};

/// Report on the released pack, built once for all tests of this file.
static RELEASED_REPORT: LazyLock<Result<StartPositionReport, String>> =
    LazyLock::new(|| report_on(&try_released_pack()?));

/// Examines the start position of a pack.
fn report_on(pack: &LoadedPack) -> Result<StartPositionReport, String> {
    check_start_position(pack).map_err(|rule_error| rule_error.to_string())
}

/// Returns the report on the released pack.
fn released_report() -> &'static StartPositionReport {
    RELEASED_REPORT
        .as_ref()
        .expect("the rule crates accept the start position")
}

/// Counts the ground units of each major power and its aligned minor nations in the pack.
fn placed_ground_units(pack: &LoadedPack) -> BTreeMap<MajorPowerId, u32> {
    let mut counts = BTreeMap::new();
    for unit in pack.bundle.oob.ground_units.values() {
        let power = match &unit.owner_nation {
            NationId::Major { id } => id.clone(),
            NationId::Minor { id } => pack.bundle.factions.minor_nations[id]
                .controlling_major_power
                .clone()
                .expect("a minor nation with units is aligned"),
        };
        *counts.entry(power).or_default() += 1;
    }
    counts
}

/// Asserts that the capitals of all major powers and aligned minor nations are in supply.
fn assert_capitals_in_supply(supply: &SupplyReport) {
    let mut expected_capitals: BTreeMap<NationId, bool> = MAJOR_POWERS
        .into_iter()
        .map(|power| (major(power), true))
        .collect();
    expected_capitals.insert(minor("poland"), true);
    expected_capitals.insert(minor("slovakia"), true);
    assert_eq!(supply.capitals, expected_capitals);
}

/// Asserts that a percentage of the ground units of each major power is in supply.
fn assert_share_in_supply(supply: &SupplyReport, percent: u32) {
    for power in MAJOR_POWERS {
        let units = supply.ground_units[power];
        assert!(units.total > 0, "{power} has ground units");
        assert!(
            units.in_supply * 100 >= units.total * percent,
            "{power}: {} of {} units in supply",
            units.in_supply,
            units.total
        );
    }
}

/// Checks the entity conservation of `sim_core`.
#[test]
fn start_position_conserves_entities() {
    assert!(released_report().entities_conserved);
}

/// Checks that each side can be shown its own view.
#[test]
fn each_playable_side_has_a_view_of_the_start_position() {
    let both_sides = [PlayableSide::Allies, PlayableSide::Axis];
    assert_eq!(released_report().sides_with_view, both_sides.into());
}

/// Checks that the supply report counts minor nations' units with their protector's.
#[test]
fn supply_report_counts_every_ground_unit_with_its_major_power() {
    let reported: BTreeMap<MajorPowerId, u32> = released_report()
        .initial_supply
        .ground_units
        .iter()
        .map(|(power, units)| (power.clone(), units.total))
        .collect();
    assert_eq!(reported, placed_ground_units(&released_pack()));
}

/// Checks the capitals under the pack's initial weather.
#[test]
fn every_capital_starts_in_supply() {
    assert_capitals_in_supply(&released_report().initial_supply);
}

/// Checks the ground units under the pack's initial weather.
#[test]
fn nine_in_ten_ground_units_of_each_major_power_start_in_supply() {
    assert_share_in_supply(&released_report().initial_supply, 90);
}

/// Checks the capitals with snow in every weather zone.
#[test]
fn every_capital_is_in_supply_in_snow() {
    assert_capitals_in_supply(&released_report().snow_supply);
}

/// Checks the ground units with snow in every weather zone.
#[test]
fn six_in_ten_ground_units_of_each_major_power_are_in_supply_in_snow() {
    assert_share_in_supply(&released_report().snow_supply, 60);
}

/// Checks that the report follows the pack: without depots and rail, fewer units are in supply.
#[test]
fn fewer_ground_units_are_in_supply_in_snow_without_depots_and_rail() {
    let mut pack = released_pack();
    for hex in pack.bundle.map.hex_overrides.values_mut() {
        hex.depot_level = 0;
        hex.rail = false;
    }
    pack.bundle
        .map
        .hex_overrides
        .retain(|_, hex| !hex.is_noop());
    let stripped_report = report_on(&pack).expect("the schema accepts a map without rail");
    let units_in_supply = |supply: &SupplyReport| -> u32 {
        let counts = supply.ground_units.values();
        counts.map(|units: &UnitsInSupply| units.in_supply).sum()
    };
    assert!(
        units_in_supply(&stripped_report.snow_supply)
            < units_in_supply(&released_report().snow_supply)
    );
}

/// Checks that each major power can produce something in its first turn.
#[test]
fn every_major_power_has_industrial_capacity_in_its_first_turn() {
    let capacity = &released_report().industrial_capacity;
    for power in MAJOR_POWERS {
        assert!(capacity[power] > 0, "{power}: {}", capacity[power]);
    }
}

/// Checks that the first round fires no event.
#[test]
fn no_event_fires_in_round_one() {
    assert_eq!(released_report().events_in_round_one, []);
}

/// Checks that no nation is beaten before the game starts.
#[test]
fn no_nation_capitulates_in_round_one() {
    assert_eq!(released_report().capitulations_in_round_one, []);
}

/// Checks that the game is open at the start.
#[test]
fn no_side_has_won_in_round_one() {
    assert_eq!(released_report().victor_in_round_one, None);
}

/// Returns the report on a pack whose Axis powers start at war without any morale.
fn report_on_a_collapsed_axis() -> StartPositionReport {
    let mut pack = released_pack();
    for power in ["germany", "italy"] {
        let axis_power = pack.bundle.factions.major_powers.get_mut(power);
        let axis_power = axis_power.expect("the Axis power exists");
        axis_power.initial_belligerent = true;
        axis_power.initial_morale_bps = 0;
    }
    report_on(&pack).expect("the schema accepts powers without morale")
}

/// Checks that the report follows the pack: a power without morale capitulates.
#[test]
fn powers_without_morale_capitulate_in_round_one() {
    let capitulations = report_on_a_collapsed_axis().capitulations_in_round_one;
    for power in ["germany", "italy"] {
        assert!(capitulations.contains(&major(power)), "{capitulations:?}");
    }
}

/// Checks that the report follows the pack: the Allies win when the Axis has collapsed.
#[test]
fn allies_win_in_round_one_when_the_axis_has_collapsed() {
    let victor = report_on_a_collapsed_axis().victor_in_round_one;
    assert_eq!(victor, Some(PlayableSide::Allies));
}
