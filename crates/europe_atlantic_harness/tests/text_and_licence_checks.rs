//! The Text and Licence checks on packs broken in one respect (goal G-5, design §2.2.3 and §2.5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::{
    PackFault, assert_faults_are_found, city, edit_hex, released_pack, run_release_check, slug,
};
use europe_atlantic_harness::{AuthoringCheck, LoadedPack};
use scenario_schema::{DecisionSpec, SeaZoneDef, WeatherZoneDef};

/// Returns the sea zone whose identifier sorts first, with its identifier.
fn first_sea_zone(pack: &mut LoadedPack) -> (String, &mut SeaZoneDef) {
    let mut zones = pack.bundle.map.sea_zones.iter_mut();
    let (zone, definition) = zones.next().expect("the map has a sea zone");
    (zone.to_string(), definition)
}

/// Returns the weather zone whose identifier sorts first, with its identifier.
fn first_weather_zone(pack: &mut LoadedPack) -> (String, &mut WeatherZoneDef) {
    let mut zones = pack.bundle.weather.zones.iter_mut();
    let (zone, definition) = zones.next().expect("the pack has a weather zone");
    (zone.to_string(), definition)
}

/// Returns the first decision of the pack, with the identifier of its event.
fn first_decision(pack: &mut LoadedPack) -> (String, &mut DecisionSpec) {
    pack.bundle
        .events
        .events
        .iter_mut()
        .find_map(|(event, definition)| {
            Some((event.to_string(), definition.decision_prompt.as_mut()?))
        })
        .expect("the pack has a decision")
}

/// Renames Lisbon and returns the new name.
fn rename_lisbon(pack: &mut LoadedPack, name: &str) -> String {
    let (lisbon, _) = city(pack, "Lisbon");
    edit_hex(pack, lisbon, |hex| hex.city_name = Some(name.to_owned()));
    name.to_owned()
}

/// Renames the first technology track and returns the new identifier.
fn rename_technology_track(pack: &mut LoadedPack, identifier: &str) -> String {
    let (_, track) = pack
        .bundle
        .tech
        .tracks
        .pop_first()
        .expect("the pack has a technology track");
    pack.bundle.tech.tracks.insert(slug(identifier), track);
    identifier.to_owned()
}

/// Checks the length and uniqueness of names.
#[test]
fn text_check_names_an_empty_long_or_repeated_name() {
    let faults: [PackFault; 6] = [
        ("an empty display name", |pack| {
            pack.metadata.display_name.clear();
            "display_name".to_owned()
        }),
        ("a display name of 41 bytes", |pack| {
            pack.metadata.display_name = "a".repeat(41);
            "display_name".to_owned()
        }),
        ("a sea zone name of 21 letters and 42 bytes", |pack| {
            let (zone, definition) = first_sea_zone(pack);
            definition.name = "é".repeat(21);
            zone
        }),
        ("a sea zone name used twice", |pack| {
            let mut names = pack.bundle.map.sea_zones.values().map(|zone| &zone.name);
            let last_name = names.next_back().expect("the map has a sea zone").clone();
            let (zone, definition) = first_sea_zone(pack);
            definition.name = last_name;
            zone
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
    let faults: [PackFault; 2] = [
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
    ];
    assert_faults_are_found(AuthoringCheck::Text, &faults);
}

/// Checks identifiers that leave gaps when `_` is shown as a space.
#[test]
fn text_check_names_an_identifier_with_a_stray_underscore() {
    let faults: [PackFault; 2] = [
        ("a doubled underscore", |pack| {
            rename_technology_track(pack, "heavy__industry")
        }),
        ("an underscore at the end", |pack| {
            rename_technology_track(pack, "heavy_industry_")
        }),
    ];
    assert_faults_are_found(AuthoringCheck::Text, &faults);
}

/// Checks prompts and labels that are too long or are keys instead of sentences. The check names
/// the decision's event.
#[test]
fn text_check_names_a_decision_whose_text_is_no_short_sentence() {
    let faults: [PackFault; 4] = [
        ("a prompt of more than 120 bytes", |pack| {
            let (event, decision) = first_decision(pack);
            decision.prompt_key = format!("Italy {}.", "waits ".repeat(20));
            event
        }),
        ("a prompt that is an identifier", |pack| {
            let (event, decision) = first_decision(pack);
            decision.prompt_key = "italy_decides_prompt".to_owned();
            event
        }),
        ("a label of more than 120 bytes", |pack| {
            let (event, decision) = first_decision(pack);
            let option = decision.options.values_mut().next().expect("an option");
            option.label_key = format!("Italy {}.", "waits ".repeat(20));
            event
        }),
        ("a label that is an identifier", |pack| {
            let (event, decision) = first_decision(pack);
            let option = decision.options.values_mut().next().expect("an option");
            option.label_key = "italy_waits_label".to_owned();
            event
        }),
    ];
    assert_faults_are_found(AuthoringCheck::Text, &faults);
}

/// Checks that the longest name the design allows is accepted.
#[test]
fn text_check_accepts_a_name_of_40_bytes() {
    let mut pack = released_pack();
    first_sea_zone(&mut pack).1.name = "a".repeat(40);
    assert_eq!(run_release_check(AuthoringCheck::Text, &pack), []);
}

/// Checks that the longest prompt the design allows is accepted.
#[test]
fn text_check_accepts_a_prompt_of_120_bytes() {
    let mut pack = released_pack();
    let prompt = format!("Italy {}now.", "waits ".repeat(20))[..119].to_owned() + ".";
    assert_eq!(prompt.len(), 120);
    first_decision(&mut pack).1.prompt_key = prompt;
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
