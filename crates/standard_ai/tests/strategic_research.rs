//! Research candidates of `plan_strategic_turn`: which track and how much (design §2.3.1 rule 4,
//! goal G-4).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::planning::{economy_actions, strategic_candidates};
use common::scenario::{
    add_tech_track, front_bundle, set_british_factories, set_peace, start, unlock_british_tier,
};
use sim_core::{EconomyAction, ScenarioBundle};
use standard_ai::tuning::{PEACETIME_RESEARCH_CAPACITY_PERCENT, WARTIME_RESEARCH_CAPACITY_PERCENT};
use turn_engine::TurnEngine;

/// Industrial capacity of Britain in [`britain_with_tracks`].
const BRITISH_CAPACITY: i64 = 500;

/// Builds a Britain at war with three tracks of two tiers each and the given unlocked tiers.
fn britain_with_tracks(unlocked: [u8; 3]) -> ScenarioBundle {
    let mut bundle = front_bundle(20, 4);
    set_british_factories(&mut bundle, 50);
    for (track, tier) in ["aircraft", "engines", "radar"].into_iter().zip(unlocked) {
        add_tech_track(&mut bundle, track, 2);
        if tier > 0 {
            unlock_british_tier(&mut bundle, track, tier);
        }
    }
    bundle
}

/// Lists the track and the spent capacity of every research candidate.
fn research_investments(engine: &TurnEngine) -> Vec<(String, i64)> {
    economy_actions(&strategic_candidates(engine))
        .into_iter()
        .filter_map(|action| match action {
            EconomyAction::InvestResearch {
                tech_track_id,
                ic_spend,
            } => Some((tech_track_id.as_str().to_owned(), ic_spend.get())),
            _ => None,
        })
        .collect()
}

/// The one investment goes to the lowest unlocked tier, ties to the lower identifier, and never
/// to a finished track.
#[test]
fn research_goes_to_the_track_with_the_lowest_tier() {
    let cases = [
        ("last track is lowest", [2, 1, 0], "radar"),
        ("middle track is lowest", [1, 0, 1], "engines"),
        ("all are equal", [1, 1, 1], "aircraft"),
        ("the others are finished", [2, 2, 1], "radar"),
    ];
    for (case, unlocked, expected_track) in cases {
        let investments = research_investments(&start(britain_with_tracks(unlocked)));
        let tracks: Vec<&str> = investments
            .iter()
            .map(|(track, _)| track.as_str())
            .collect();
        assert_eq!(tracks, [expected_track], "{case}");
    }
}

/// With every track finished the plan holds production but no research.
#[test]
fn finished_tracks_get_no_research() {
    let engine = start(britain_with_tracks([2, 2, 2]));

    assert!(!economy_actions(&strategic_candidates(&engine)).is_empty());
    assert_eq!(research_investments(&engine), []);
}

/// The invested share differs between war and peace.
#[test]
fn research_takes_its_fixed_share_of_the_capacity() {
    let cases = [
        ("war", false, WARTIME_RESEARCH_CAPACITY_PERCENT),
        ("peace", true, PEACETIME_RESEARCH_CAPACITY_PERCENT),
    ];
    for (case, at_peace, share_percent) in cases {
        let mut bundle = britain_with_tracks([0, 0, 0]);
        if at_peace {
            set_peace(&mut bundle);
        }

        let investments = research_investments(&start(bundle));

        let expected_spend = BRITISH_CAPACITY * i64::from(share_percent) / 100;
        assert_eq!(
            investments,
            [("aircraft".to_owned(), expected_spend)],
            "{case}"
        );
    }
}
