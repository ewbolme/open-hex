//! The milestone draft of this cut on the real pack (design §3.1, §4.3.1; G-4): the format can
//! express the milestones H-1 to H-12.

#![cfg(not(target_arch = "wasm32"))]

use std::path::Path;

use ai_gym::{Expectations, load_expectations};
use sim_core::StaticScenario;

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

/// The draft holds the milestones H-1 to H-12 in order, each with a text.
#[test]
fn draft_holds_the_twelve_milestones() {
    let milestones = load_draft().milestones;
    let identifiers: Vec<_> = milestones
        .iter()
        .map(|milestone| milestone.id.clone())
        .collect();
    let expected: Vec<_> = (1..=12).map(|number| format!("H-{number}")).collect();
    assert_eq!(identifiers, expected);
    for milestone in milestones {
        assert!(!milestone.text.trim().is_empty(), "{}", milestone.id);
    }
}
