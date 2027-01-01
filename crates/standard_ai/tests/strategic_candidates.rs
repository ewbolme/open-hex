//! The candidate list of `plan_strategic_turn` as a whole: decision answers, order, kinds and the
//! cap of 64 (design §2.2.2 and §2.3.1, goal G-1, invariants INV-1 and INV-5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::planning::{decision_answers, is_decision_or_economy, strategic_candidates};
use common::scenario::{
    add_decision, front_bundle, outdate_forces, set_british_factories, small_war, start,
    strained_britain,
};
use sim_core::{CampaignAction, EconomyAction, TurnAction};

/// Most candidates that one plan may hold.
const MAX_CANDIDATES: usize = 64;

/// Every decision of the planned power is answered with the event's default option.
#[test]
fn own_pending_decisions_get_their_default_option() {
    let mut bundle = front_bundle(12, 3);
    add_decision(&mut bundle, "first_offer", "uk", Vec::new());
    add_decision(&mut bundle, "second_offer", "uk", Vec::new());
    add_decision(&mut bundle, "german_offer", "germany", Vec::new());

    let candidates = strategic_candidates(&start(bundle));

    assert_eq!(
        decision_answers(&candidates),
        [("first_offer", "take"), ("second_offer", "take")]
    );
}

/// The decision answer precedes every economy action.
#[test]
fn decision_answers_come_before_economy_actions() {
    let candidates = strategic_candidates(&start(small_war()));

    assert!(candidates.len() > 1, "the plan also spends the economy");
    assert_eq!(decision_answers(&candidates[..1]), [("aid_offer", "take")]);
    assert_eq!(decision_answers(&candidates[1..]), []);
}

/// Returns the number that the rule behind `candidate` has in the table of §2.3.1.
fn rule_number(candidate: &TurnAction) -> u8 {
    use EconomyAction::{
        ConvertCivilianFactory, DevelopMine, InvestResearch, QueueProduction, RefitEntity,
        ReinforceAirWing, ReinforceGroundUnit, RepairPortShip,
    };
    match candidate {
        TurnAction::Campaign {
            action: CampaignAction::RespondDecision { .. },
        } => 1,
        TurnAction::Economy { action } => match action {
            ReinforceGroundUnit { .. } | RepairPortShip { .. } | ReinforceAirWing { .. } => 2,
            QueueProduction { .. } => 3,
            InvestResearch { .. } => 4,
            ConvertCivilianFactory { .. } | DevelopMine { .. } => 5,
            RefitEntity { .. } => 6,
            other => panic!("no rule proposes {other:?}"),
        },
        other => panic!("no rule proposes {other:?}"),
    }
}

/// A Britain with work and capacity for all six rules gets the candidates of each, in the order of
/// the rules, because the order decides what is paid for.
#[test]
fn candidates_follow_the_order_of_the_rules() {
    let mut bundle = strained_britain();
    set_british_factories(&mut bundle, 100);
    add_decision(&mut bundle, "aid_offer", "uk", Vec::new());

    let candidates = strategic_candidates(&outdate_forces(&start(bundle)));

    let mut rules: Vec<u8> = candidates.iter().map(rule_number).collect();
    assert!(rules.is_sorted(), "{rules:?}");
    rules.dedup();
    assert_eq!(rules, [1, 2, 3, 4, 5, 6]);
}

/// A power at war with something to decide and to spend proposes no war, influence or order.
#[test]
fn candidates_are_only_decision_answers_and_economy_actions() {
    let candidates = strategic_candidates(&start(small_war()));

    assert!(!candidates.is_empty());
    assert!(candidates.iter().all(is_decision_or_economy));
}

/// Seventy decisions fill the whole plan and leave no room for the economy.
#[test]
fn a_plan_never_holds_more_than_64_candidates() {
    let mut bundle = front_bundle(12, 3);
    for number in 0..70 {
        add_decision(&mut bundle, &format!("offer_{number}"), "uk", Vec::new());
    }

    let candidates = strategic_candidates(&start(bundle));

    assert_eq!(candidates.len(), MAX_CANDIDATES);
    assert_eq!(decision_answers(&candidates).len(), MAX_CANDIDATES);
}
