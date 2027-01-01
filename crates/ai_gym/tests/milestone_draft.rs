//! The milestone draft of this cut on the real pack (design §3.1, §4.3.1; G-4): the format can
//! express the milestones H-1 to H-12.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::path::Path;

use ai_gym::{Expectations, MilestoneCondition, load_expectations};
use common::milestones::{axis_peaks, capitulates, side_holds, side_never_holds, side_regains};
use common::scenario::{at, major, minor};
use sim_core::PlayableSide::{Allies, Axis};
use sim_core::{HexCoord, StaticScenario};

/// Root of this repository.
const REPOSITORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Loads the draft against the real pack.
fn load_draft() -> Expectations {
    let repository = Path::new(REPOSITORY);
    let pack = scenario_schema::load_from_dir(&repository.join("scenarios/europe_atlantic"))
        .expect("the real pack loads");
    let scenario = StaticScenario::from_bundle(pack.bundle).expect("the real pack is valid");
    let draft = repository.join("docs/openspec/specs/ai_gym/milestones_draft.toml");
    load_expectations(&draft, &scenario).expect("the draft fits the real pack")
}

/// The thresholds come from the `standard_ai` cut, so the draft has none.
#[test]
fn draft_holds_no_thresholds() {
    assert_eq!(load_draft().competence, None);
}

/// London on the real map.
const LONDON: HexCoord = at(91, 50);
/// Paris on the real map.
const PARIS: HexCoord = at(93, 57);
/// Minsk on the real map.
const MINSK: HexCoord = at(137, 44);
/// Kiev on the real map.
const KIEV: HexCoord = at(144, 52);
/// Moscow on the real map.
const MOSCOW: HexCoord = at(152, 37);

/// Lists the conditions of H-1 to H-12 from the table in §2.2.7 of the Standard AI's design, each
/// milestone's nations, hexes and conditions in the order of its sentence.
fn history() -> [Vec<MilestoneCondition>; 12] {
    let never_capitulates = |power| MilestoneCondition::NeverCapitulates {
        nation: major(power),
    };
    [
        vec![capitulates(&[minor("poland")], 2, 5)],
        vec![capitulates(
            &[minor("netherlands"), minor("belgium")],
            19,
            26,
        )],
        vec![capitulates(&[major("france")], 20, 30)],
        vec![never_capitulates("uk"), side_never_holds(Axis, &[LONDON])],
        vec![side_holds(Axis, &[MINSK, KIEV], 65)],
        vec![never_capitulates("ussr"), side_never_holds(Axis, &[MOSCOW])],
        vec![axis_peaks(40, 90, 150)],
        vec![side_regains(Allies, KIEV, 85, 125)],
        vec![capitulates(&[major("italy")], 95, 125)],
        vec![
            side_holds(Axis, &[PARIS], 100),
            side_holds(Allies, &[PARIS], 140),
        ],
        vec![capitulates(&[major("germany")], 130, 150)],
        vec![MilestoneCondition::Victor { side: Allies }],
    ]
}

/// The draft holds the milestones H-1 to H-12 in order, each with a text and with the conditions
/// of the Standard AI's design.
#[test]
fn draft_holds_the_twelve_milestones_of_the_design() {
    let milestones = load_draft().milestones;
    let expected: Vec<_> = (1..).zip(history()).collect();
    assert_eq!(milestones.len(), expected.len());
    for (milestone, (number, conditions)) in milestones.iter().zip(expected) {
        assert_eq!(milestone.id, format!("H-{number}"));
        assert!(!milestone.text.trim().is_empty(), "H-{number}");
        assert_eq!(milestone.conditions, conditions, "H-{number}");
    }
}
