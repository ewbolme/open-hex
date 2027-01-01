//! The candidate list of `plan_strategic_turn` as a whole: decision answers, order, kinds and the
//! cap of 64 (design §2.2.2 and §2.3.1, goal G-1, invariants INV-1 and INV-5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::planning::{decision_answers, strategic_candidates};
use common::scenario::{add_decision, front_bundle, small_war, start};
use sim_core::{CampaignAction, TurnAction};

/// Most candidates that one plan may hold.
const MAX_CANDIDATES: usize = 64;

/// Tells whether `candidate` is of one of the two kinds that the planner may propose.
fn is_decision_or_economy(candidate: &TurnAction) -> bool {
    matches!(
        candidate,
        TurnAction::Economy { .. }
            | TurnAction::Campaign {
                action: CampaignAction::RespondDecision { .. }
            }
    )
}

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
