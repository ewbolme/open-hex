//! Industry candidates of `plan_strategic_turn`: converting a civilian factory or opening a mine
//! (design §2.3.1 rule 5, goal G-4).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::planning::{economy_actions, strategic_candidates};
use common::scenario::{
    at, front_bundle, hex_id, materials, set_british_factories, set_peace, start,
};
use scenario_schema::DepositDef;
use sim_core::{EconomyAction, ScenarioBundle};
use turn_engine::TurnEngine;

/// Builds a Britain at war with 50 military factories and two undeveloped coal deposits. The first
/// lies out of supply at `(14, 0)`, the second in supply at `(2, 1)`.
fn britain_with_deposits() -> ScenarioBundle {
    let mut bundle = front_bundle(20, 4);
    set_british_factories(&mut bundle, 50);
    for coord in [at(14, 0), at(2, 1)] {
        let deposit = DepositDef {
            yield_per_turn: materials(&[("coal", 10)]),
            fuel_yield: 0,
            starts_developed: false,
        };
        let deposit_hex = hex_id(&bundle, coord);
        bundle.economy.deposit_hexes.insert(deposit_hex, deposit);
    }
    bundle
}

/// Lists the conversions, mines and new factories that the plan proposes.
fn industry_actions(engine: &TurnEngine) -> Vec<EconomyAction> {
    let candidates = strategic_candidates(engine);
    let actions = economy_actions(&candidates);
    assert!(!actions.is_empty(), "the plan also spends the economy");
    actions
        .into_iter()
        .filter(|action| {
            matches!(
                action,
                EconomyAction::ConvertCivilianFactory { .. }
                    | EconomyAction::DevelopMine { .. }
                    | EconomyAction::BuildMilitaryFactory { .. }
            )
        })
        .cloned()
        .collect()
}

/// A power at war whose factories were fully supplied converts one civilian factory.
#[test]
fn a_supplied_war_industry_converts_one_factory() {
    assert_eq!(
        industry_actions(&start(britain_with_deposits())),
        [EconomyAction::ConvertCivilianFactory {
            hex: at(0, 0),
            count: 1
        }]
    );
}

/// Leaves Britain coal for only half of its factories.
fn cut_coal(bundle: &mut ScenarioBundle) {
    let stock = bundle.economy.initial_stockpiles.get_mut("uk");
    let coal_for_half_of_the_factories = materials(&[("coal", 50), ("steel", 100_000)]);
    stock.expect("fixture: stock").materials = coal_for_half_of_the_factories;
}

/// Coal for only half of the factories makes the power open the mine that is in supply.
#[test]
fn a_shortage_of_raw_materials_opens_a_supplied_mine_instead() {
    let mut bundle = britain_with_deposits();
    cut_coal(&mut bundle);
    let engine = start(bundle);

    assert_eq!(
        industry_actions(&engine),
        [EconomyAction::DevelopMine { hex: at(2, 1) }]
    );
}

/// Nothing is converted at peace, below the mobilization threshold of the pack or at a cost that
/// does not fit in the capacity share of the rule; no mine is opened at such a cost or twice.
#[test]
fn industry_is_left_alone_when_a_condition_fails() {
    /// Breaks one condition of the rule.
    type BreakCondition = fn(&mut ScenarioBundle);
    let cases: [(&str, BreakCondition); 5] = [
        ("peace", set_peace),
        ("low mobilization", |bundle| {
            let power = bundle.factions.major_powers.get_mut("uk");
            power.expect("fixture: power").initial_mobilization_bps = 1_000;
        }),
        ("conversion costs most of the capacity", |bundle| {
            bundle.economy.factory_rules.conversion_ic_cost = 400;
        }),
        ("mine costs most of the capacity", |bundle| {
            cut_coal(bundle);
            bundle.economy.factory_rules.mine_build_ic_cost = 200;
        }),
        ("supplied deposit is developed", |bundle| {
            cut_coal(bundle);
            let supplied_hex = hex_id(bundle, at(2, 1));
            let deposit = bundle.economy.deposit_hexes.get_mut(&supplied_hex);
            deposit.expect("fixture: deposit").starts_developed = true;
        }),
    ];
    for (case, break_condition) in cases {
        let mut bundle = britain_with_deposits();
        break_condition(&mut bundle);
        assert_eq!(industry_actions(&start(bundle)), [], "{case}");
    }
}
