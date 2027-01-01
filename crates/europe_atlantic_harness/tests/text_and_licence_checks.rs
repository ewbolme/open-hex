//! The Text and Licence checks on packs broken in one respect (goal G-5, design §2.2.3 and §2.5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::collections::BTreeMap;

use common::{
    PackFault, assert_faults_are_found, city, edit_hex, first_sea_zone, released_pack,
    run_release_check, slug,
};
use europe_atlantic_harness::{AuthoringCheck, LoadedPack};
use scenario_schema::{DecisionOptionDef, DecisionSpec, ScenarioError, WeatherZoneDef};

/// A prompt of 120 bytes that names the deciding power and the option taken on expiry.
const LONGEST_PROMPT: &str = "The USSR decides whether to accept the offer; if it gives no answer by the end of this round, it will decline the offer.";

/// A label of 120 bytes that states its option's effect.
const LONGEST_LABEL: &str = "Decline the offer, which keeps the USSR out of every new agreement and leaves its borders and its army just as they are.";

/// Renames the first sea zone and returns its identifier.
fn rename_sea_zone(pack: &mut LoadedPack, name: &str) -> String {
    let zone = first_sea_zone(pack);
    let definition = pack.bundle.map.sea_zones.get_mut(&zone);
    definition.expect("the zone exists").name = name.to_owned();
    zone.to_string()
}

/// Returns the weather zone whose identifier sorts first, with its identifier.
fn first_weather_zone(pack: &mut LoadedPack) -> (String, &mut WeatherZoneDef) {
    let mut zones = pack.bundle.weather.zones.iter_mut();
    let (zone, definition) = zones.next().expect("the pack has a weather zone");
    (zone.to_string(), definition)
}

/// Replaces the first decision of the pack by a sound one with the given prompt and the given
/// label of its default option, and returns the identifier of its event.
fn set_decision_text(pack: &mut LoadedPack, prompt: &str, default_label: &str) -> String {
    let (event, decision) = pack
        .bundle
        .events
        .events
        .iter_mut()
        .find_map(|(event, definition)| Some((event, definition.decision_prompt.as_mut()?)))
        .expect("the pack has a decision");
    let option = |label: &str| DecisionOptionDef {
        label_key: label.to_owned(),
        effects: Vec::new(),
    };
    *decision = DecisionSpec {
        target_major_power: slug("ussr"),
        prompt_key: prompt.to_owned(),
        default_option_id: slug("decline"),
        options: [
            (slug("accept"), option("Accept the offer.")),
            (slug("decline"), option(default_label)),
        ]
        .into(),
    };
    event.to_string()
}

/// Renames Lisbon and returns the new name.
fn rename_lisbon(pack: &mut LoadedPack, name: &str) -> String {
    let (lisbon, _) = city(pack, "Lisbon");
    edit_hex(pack, lisbon, |hex| hex.city_name = Some(name.to_owned()));
    name.to_owned()
}

/// Gives the first entry of a table a new identifier and returns that identifier.
fn rename_first<Identifier, Entry>(
    table: &mut BTreeMap<Identifier, Entry>,
    identifier: &str,
) -> String
where
    Identifier: Ord + for<'text> TryFrom<&'text str, Error = ScenarioError>,
{
    let (_, entry) = table.pop_first().expect("the table has an entry");
    table.insert(slug(identifier), entry);
    identifier.to_owned()
}

/// Checks the length and uniqueness of names.
#[test]
fn text_check_names_an_empty_long_or_repeated_name() {
    let faults: [PackFault; 7] = [
        ("an empty display name", |pack| {
            pack.metadata.display_name.clear();
            "display_name".to_owned()
        }),
        ("a display name of 41 bytes", |pack| {
            pack.metadata.display_name = "a".repeat(41);
            "display_name".to_owned()
        }),
        ("an empty sea zone name", |pack| rename_sea_zone(pack, "")),
        ("a sea zone name of 21 letters and 42 bytes", |pack| {
            rename_sea_zone(pack, &"é".repeat(21))
        }),
        ("a sea zone name used twice", |pack| {
            let mut names = pack.bundle.map.sea_zones.values().map(|zone| &zone.name);
            let last_name = names.next_back().expect("the map has a sea zone").clone();
            rename_sea_zone(pack, &last_name)
        }),
        ("a city name of 41 bytes", |pack| {
            rename_lisbon(pack, &"a".repeat(41))
        }),
        ("a city name used twice", |pack| {
            rename_lisbon(pack, "Madrid")
        }),
    ];
    assert_faults_are_found(AuthoringCheck::Text, &faults);
}

/// Checks the weather zones of the pack against the legend of the map source.
#[test]
fn text_check_names_a_weather_zone_that_differs_from_the_legend() {
    let faults: [PackFault; 3] = [
        ("another name than the legend's", |pack| {
            let (zone, definition) = first_weather_zone(pack);
            definition.name = "Some Other Climate".to_owned();
            zone
        }),
        ("an identifier that the legend does not have", |pack| {
            let mut definition = first_weather_zone(pack).1.clone();
            definition.name = "Unlisted Climate".to_owned();
            let zones = &mut pack.bundle.weather.zones;
            zones.insert(slug("unlisted_climate"), definition);
            "unlisted_climate".to_owned()
        }),
        ("a zone of the legend that the pack lacks", |pack| {
            let missing_zone = pack.bundle.weather.zones.pop_first();
            missing_zone
                .expect("the pack has a weather zone")
                .0
                .to_string()
        }),
    ];
    assert_faults_are_found(AuthoringCheck::Text, &faults);
}

/// Checks identifiers that leave gaps when `_` is shown as a space.
#[test]
fn text_check_names_an_identifier_with_a_stray_underscore() {
    let faults: [PackFault; 4] = [
        ("a technology track with a doubled underscore", |pack| {
            rename_first(&mut pack.bundle.tech.tracks, "heavy__industry")
        }),
        ("a unit type with an underscore at the end", |pack| {
            rename_first(&mut pack.bundle.unit_types.ground, "infantry_")
        }),
        ("a command node with a doubled underscore", |pack| {
            rename_first(&mut pack.bundle.oob.command_nodes, "army__group")
        }),
        ("an event with an underscore at the end", |pack| {
            rename_first(&mut pack.bundle.events.events, "war_begins_")
        }),
    ];
    assert_faults_are_found(AuthoringCheck::Text, &faults);
}

/// Checks prompts and labels that are one byte too long or are keys instead of sentences. The
/// check names the decision's event.
#[test]
fn text_check_names_a_decision_whose_text_is_no_short_sentence() {
    let faults: [PackFault; 4] = [
        ("a prompt of 121 bytes", |pack| {
            let prompt = LONGEST_PROMPT.replacen("offer", "offers", 1);
            set_decision_text(pack, &prompt, "Decline the offer.")
        }),
        ("a prompt that is an identifier", |pack| {
            set_decision_text(pack, "ussr_offer_prompt", "Decline the offer.")
        }),
        ("a label of 121 bytes", |pack| {
            let label = LONGEST_LABEL.replacen("offer", "offers", 1);
            set_decision_text(pack, LONGEST_PROMPT, &label)
        }),
        ("a label that is an identifier", |pack| {
            set_decision_text(pack, LONGEST_PROMPT, "decline_label")
        }),
    ];
    assert_faults_are_found(AuthoringCheck::Text, &faults);
}

/// Checks that the longest name the design allows is accepted.
#[test]
fn text_check_accepts_a_name_of_40_bytes() {
    let mut pack = released_pack();
    rename_sea_zone(&mut pack, &"a".repeat(40));
    assert_eq!(run_release_check(AuthoringCheck::Text, &pack), []);
}

/// Checks that the longest prompt and label the design allows are accepted.
#[test]
fn text_check_accepts_a_prompt_and_a_label_of_120_bytes() {
    assert_eq!([LONGEST_PROMPT.len(), LONGEST_LABEL.len()], [120, 120]);
    let mut pack = released_pack();
    set_decision_text(&mut pack, LONGEST_PROMPT, LONGEST_LABEL);
    assert_eq!(run_release_check(AuthoringCheck::Text, &pack), []);
}

/// Checks the manifest's licence and the licence file.
#[test]
fn licence_check_names_the_field_or_file_at_fault() {
    let faults: [PackFault; 4] = [
        ("no licence in the manifest", |pack| {
            pack.metadata.license = None;
            "license".to_owned()
        }),
        ("another licence in the manifest", |pack| {
            pack.metadata.license = Some("CC-BY-4.0".to_owned());
            "license".to_owned()
        }),
        ("no licence file", |pack| {
            pack.license_text = None;
            "LICENSE".to_owned()
        }),
        ("a licence file with another licence", |pack| {
            pack.license_text = Some("Attribution 4.0 International".to_owned());
            "LICENSE".to_owned()
        }),
    ];
    assert_faults_are_found(AuthoringCheck::Licence, &faults);
}
