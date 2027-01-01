//! The standing-order summary: JSON shape, content, sources and caps (design §2.4, goal G-6,
//! invariant INV-7).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::collections::BTreeSet;

use common::catalog::INFANTRY;
use common::planning::directives;
use common::scenario::{
    UK_MAIN, add_city, add_ground_unit, add_theater, at, attacking_britain_bundle, duel,
    front_bundle, give_hexes, hex_mut, set_peace, slug, start,
};
use sim_core::{BPS_SCALE, HexCoord, ScenarioBundle};
use standard_ai::{StandingOrderSource, StandingOrderSummary};
use tactical_executor::OperationalPosture;

/// Longest `national_intent`, in bytes.
const MAX_INTENT_BYTES: usize = 1_024;
/// Longest `objectives_summary`, in bytes.
const MAX_OBJECTIVES_BYTES: usize = 256;
/// Most entries of a summary, and most theatres of a power.
const MAX_ENTRIES: usize = 32;
/// Size that the serialized summary stays below.
const MAX_SUMMARY_BYTES: usize = 16_384;

/// Returns the summary that the directive planner writes at the start of a game on `bundle`.
fn summary_of(bundle: ScenarioBundle) -> StandingOrderSummary {
    directives(&start(bundle)).standing_orders
}

/// Lists the keys of a JSON object.
fn keys(json: &serde_json::Value) -> BTreeSet<&str> {
    let object = json.as_object().expect("a JSON object");
    object.keys().map(String::as_str).collect()
}

/// The JSON form has the fields of `StandingDirectivesSnapshot` in
/// `packages/agent-prompts-and-memory`, all of them and no other.
#[test]
fn json_form_has_exactly_the_fields_of_the_snapshot() {
    let json = serde_json::to_value(summary_of(attacking_britain_bundle())).expect("serializable");

    assert_eq!(
        keys(&json),
        BTreeSet::from([
            "fallback_reason",
            "major_power_id",
            "national_intent",
            "side_id",
            "source",
            "theater_directives",
            "turn",
        ])
    );
    assert_eq!(
        keys(&json["theater_directives"][0]),
        BTreeSet::from([
            "constraints",
            "objectives_summary",
            "posture_guidance",
            "priority",
            "theater_command_id",
        ])
    );
}

/// The fields that do not depend on the plan hold the fixed values of §2.4.
#[test]
fn json_form_identifies_power_round_and_source() {
    let mut json =
        serde_json::to_value(summary_of(attacking_britain_bundle())).expect("serializable");
    let object = json.as_object_mut().expect("a JSON object");
    object.remove("national_intent");
    let entry = object["theater_directives"][0]
        .as_object_mut()
        .expect("an entry");
    entry.remove("objectives_summary");

    assert_eq!(
        json,
        serde_json::json!({
            "side_id": "allies",
            "major_power_id": "uk",
            "turn": 1,
            "source": "fallback_synthesized",
            "fallback_reason": null,
            "theater_directives": [{
                "theater_command_id": "uk_main",
                "posture_guidance": "offensive",
                "priority": 1,
                "constraints": [],
            }],
        })
    );
}

/// The summary repeats the posture and priority of every directive, in the same order.
#[test]
fn entries_match_the_directives() {
    let mut bundle = attacking_britain_bundle();
    add_theater(&mut bundle, "uk", "uk_reserve");
    let plan = directives(&start(bundle));

    let directives: Vec<_> = plan
        .theater_directives
        .iter()
        .map(|directive| {
            let theater = directive.theater_command_id.clone();
            (theater, directive.posture, directive.priority)
        })
        .collect();
    let entries: Vec<_> = plan
        .standing_orders
        .theater_directives
        .iter()
        .map(|entry| {
            let theater = entry.theater_command_id.clone();
            (theater, entry.posture_guidance, entry.priority)
        })
        .collect();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries, directives);
}

/// Intent and objectives name the target by coordinates and by the place name of the static data.
#[test]
fn texts_name_the_main_target() {
    let summary = summary_of(attacking_britain_bundle());

    let objectives = &summary.theater_directives[0].objectives_summary;
    assert!(summary.national_intent.contains(UK_MAIN));
    assert!(summary.national_intent.contains("(15, 0)"));
    assert!(objectives.contains("(15, 0)"), "{objectives}");
    assert!(objectives.contains("Berlin"), "{objectives}");
}

/// A power at peace returns a summary too, in which every theatre holds.
#[test]
fn a_power_at_peace_leaves_a_summary() {
    let mut bundle = attacking_britain_bundle();
    set_peace(&mut bundle);

    let summary = summary_of(bundle);

    assert_eq!(summary.source, StandingOrderSource::FallbackSynthesized);
    assert_eq!(summary.major_power_id, slug("uk"));
    assert_eq!(
        summary.theater_directives[0].posture_guidance,
        OperationalPosture::Hold
    );
}

/// Builds a Britain with as many theatres as the schema allows, all before three German cities
/// whose names are as long as the schema allows and consist of two-byte letters after `padding`
/// one-byte letters.
fn wordy_scenario(padding: usize) -> ScenarioBundle {
    let mut bundle = front_bundle(16, 16);
    let name = format!("{}{}", "a".repeat(padding), "ö".repeat((256 - padding) / 2));
    for row in [0, 5, 10] {
        give_hexes(&mut bundle, "germany", vec![at(15, row)]);
        add_city(&mut bundle, at(15, row), &name, 5);
    }
    hex_mut(&mut bundle, at(15, 0)).victory_points = 10;
    for number in 0..MAX_ENTRIES {
        let theater = format!("uk_theater_with_a_rather_long_name_{number:02}");
        if number > 0 {
            add_theater(&mut bundle, "uk", &theater);
        }
        let commander = if number > 0 { &theater } else { UK_MAIN };
        let (column, row) = (number % 2, number / 2);
        let hex = at(12 + column as u16, row as u16);
        add_ground_unit(
            &mut bundle,
            &format!("unit_{number}"),
            INFANTRY,
            commander,
            hex,
        );
    }
    bundle
}

/// Returns the last whole number in `text`.
fn last_number(text: &str) -> Option<usize> {
    let digits = text.split(|character: char| !character.is_ascii_digit());
    digits.filter_map(|number| number.parse().ok()).next_back()
}

/// Three targets with names of 100 letters do not fit in one summary: it names the best of them,
/// Berlin, and ends with the number of those it leaves out.
#[test]
fn a_crowded_summary_names_the_best_target_and_counts_the_rest() {
    let targets = [at(15, 0), at(15, 2), at(15, 3)];
    let mut bundle = attacking_britain_bundle();
    give_hexes(&mut bundle, "germany", targets.to_vec());
    for target in targets {
        let victory_points = if target.y == 0 { 10 } else { 1 };
        add_city(&mut bundle, target, &"n".repeat(100), victory_points);
    }

    let summary = summary_of(bundle);

    let objectives = &summary.theater_directives[0].objectives_summary;
    let is_named =
        |target: &&HexCoord| objectives.contains(&format!("({}, {})", target.x, target.y));
    let named = targets.iter().filter(is_named).count();
    assert!(objectives.contains("(15, 0)"), "{objectives}");
    assert!(named < targets.len(), "{objectives}");
    assert_eq!(
        last_number(objectives),
        Some(targets.len() - named),
        "{objectives}"
    );
}

/// The intent says whether the power is at war, even when neither case has a main effort.
#[test]
fn the_intent_tells_war_from_peace() {
    let war = duel(at(1, 1), BPS_SCALE, None);
    let mut peace = war.clone();
    set_peace(&mut peace);

    assert_ne!(
        summary_of(war).national_intent,
        summary_of(peace).national_intent
    );
}

/// Long multi-byte place names are cut at a character boundary, whatever their alignment, and the
/// whole summary stays within its caps.
#[test]
fn summaries_stay_within_their_caps() {
    for padding in 0..2 {
        let summary = summary_of(wordy_scenario(padding));

        assert_eq!(summary.theater_directives.len(), MAX_ENTRIES);
        assert!(summary.national_intent.len() <= MAX_INTENT_BYTES);
        for entry in &summary.theater_directives {
            let length = entry.objectives_summary.len();
            assert!(length <= MAX_OBJECTIVES_BYTES, "{length} bytes");
            assert!((1..=5).contains(&entry.priority));
        }
        let serialized = serde_json::to_string(&summary).expect("serializable");
        assert!(serialized.len() < MAX_SUMMARY_BYTES, "{}", serialized.len());
    }
}
