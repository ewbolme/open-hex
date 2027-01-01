//! The Text check: names, identifiers, prompts and labels can be shown to a player.

use std::collections::{BTreeMap, BTreeSet};

use scenario_schema::{DecisionSpec, WeatherZoneDef, WeatherZoneId};

use super::Fault;
use super::embedded_source::embedded_source;
use super::map_grid::MapGrid;
use super::text_identifiers::collect_identifiers;
use crate::hex_label::hex_label;
use crate::loaded_pack::LoadedPack;

/// Largest length of a name in bytes.
const LONGEST_NAME: usize = 40;

/// Largest length of a prompt or a label in bytes.
const LONGEST_SENTENCE: usize = 120;

/// A name shown to players, with the item under which its faults are reported.
struct ShownName<'pack> {
    /// Item of a fault.
    item: String,
    /// Text that the player reads.
    name: &'pack str,
}

/// Finds names, identifiers, prompts and labels that break the rules for text.
pub(super) fn find_faults(pack: &LoadedPack) -> Vec<Fault> {
    let grid = MapGrid::new(&pack.bundle.map);
    let mut faults = Vec::new();
    for names in [
        vec![ShownName {
            item: "display_name".to_owned(),
            name: &pack.metadata.display_name,
        }],
        sea_zone_names(pack),
        weather_zone_names(pack),
        city_names(&grid),
    ] {
        faults.extend(find_name_faults(&names));
    }
    faults.extend(find_legend_differences(&pack.bundle.weather.zones));
    faults.extend(find_unreadable_identifiers(pack));
    faults.extend(find_decision_text_faults(pack));
    faults
}

/// Lists the sea zones' names.
fn sea_zone_names(pack: &LoadedPack) -> Vec<ShownName<'_>> {
    let sea_zones = pack.bundle.map.sea_zones.iter();
    sea_zones
        .map(|(zone, definition)| ShownName {
            item: zone.to_string(),
            name: &definition.name,
        })
        .collect()
}

/// Lists the weather zones' names.
fn weather_zone_names(pack: &LoadedPack) -> Vec<ShownName<'_>> {
    let weather_zones = pack.bundle.weather.zones.iter();
    weather_zones
        .map(|(zone, definition)| ShownName {
            item: zone.to_string(),
            name: &definition.name,
        })
        .collect()
}

/// Lists the cities' names; a blank name is reported under its hex.
fn city_names(grid: &MapGrid) -> Vec<ShownName<'_>> {
    grid.hexes()
        .filter_map(|(coord, hex)| Some((coord, hex.city_name.as_deref()?)))
        .map(|(coord, name)| ShownName {
            item: if name.trim().is_empty() {
                hex_label(coord)
            } else {
                name.to_owned()
            },
            name,
        })
        .collect()
}

/// Finds the names of one kind that are blank, too long or used more than once.
fn find_name_faults(names: &[ShownName<'_>]) -> Vec<Fault> {
    let mut uses: BTreeMap<&str, usize> = BTreeMap::new();
    for shown in names {
        *uses.entry(shown.name).or_default() += 1;
    }
    let describe_name = |name: &str| {
        let length = name.len();
        if name.trim().is_empty() {
            Some("the name is empty; write one".to_owned())
        } else if length > LONGEST_NAME {
            Some(format!(
                "the name has {length} bytes; shorten it to at most {LONGEST_NAME}"
            ))
        } else if uses.get(name).is_some_and(|&count| count > 1) {
            Some(format!(
                "the name \"{name}\" is used more than once; give each its own name"
            ))
        } else {
            None
        }
    };
    names
        .iter()
        .filter_map(|shown| Some(Fault::new(&*shown.item, describe_name(shown.name)?)))
        .collect()
}

/// Finds the weather zones whose identifier or name differs between the pack and the legend.
fn find_legend_differences(weather_zones: &BTreeMap<WeatherZoneId, WeatherZoneDef>) -> Vec<Fault> {
    let legend_names = match embedded_source() {
        Ok(source) => &source.weather_zone_names,
        Err(fault) => return vec![fault],
    };
    let zones: BTreeSet<&WeatherZoneId> = weather_zones.keys().chain(legend_names.keys()).collect();
    zones
        .into_iter()
        .filter_map(|zone| {
            let pack_name = weather_zones.get(zone).map(|definition| &definition.name);
            let difference = describe_difference(pack_name, legend_names.get(zone))?;
            Some(Fault::new(zone.as_str(), difference))
        })
        .collect()
}

/// Says how the name of a weather zone in the pack differs from the one in the legend.
fn describe_difference(pack_name: Option<&String>, legend_name: Option<&String>) -> Option<String> {
    let difference = match (pack_name, legend_name) {
        (Some(pack_name), Some(legend_name)) if pack_name == legend_name => return None,
        (Some(pack_name), Some(legend_name)) => {
            format!("is called \"{pack_name}\" in the pack and \"{legend_name}\" in the legend")
        }
        (Some(_), None) => "is missing from the legend of the map source".to_owned(),
        (None, _) => "is in the legend of the map source and missing from the pack".to_owned(),
    };
    Some(format!(
        "the weather zone {difference}; make data/weather.toml and the legend agree"
    ))
}

/// Finds the identifiers that do not read as words when `_` is shown as a space.
fn find_unreadable_identifiers(pack: &LoadedPack) -> Vec<Fault> {
    collect_identifiers(&pack.bundle)
        .into_iter()
        .filter(|identifier| !identifier.split('_').all(is_plain_word))
        .map(|identifier| {
            Fault::new(
                identifier,
                "the identifier does not read well with `_` shown as a space; \
                 write lower-case words with a single `_` between them",
            )
        })
        .collect()
}

/// Tells whether a part of an identifier is a word of lower-case letters and digits.
fn is_plain_word(part: &str) -> bool {
    let is_word_byte = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    !part.is_empty() && part.bytes().all(is_word_byte)
}

/// Finds the decisions whose prompt or labels are no short sentences, under their events.
fn find_decision_text_faults(pack: &LoadedPack) -> Vec<Fault> {
    let mut faults = Vec::new();
    for (event_id, event) in &pack.bundle.events.events {
        let Some(decision) = &event.decision_prompt else {
            continue;
        };
        for (role, sentence) in decision_sentences(decision) {
            if let Some(problem) = describe_sentence_problem(sentence) {
                let reason = format!("the {role} {problem}: \"{sentence}\"");
                faults.push(Fault::new(event_id.as_str(), reason));
            }
        }
    }
    faults
}

/// Lists the prompt and the labels of a decision, each with words that say which it is.
fn decision_sentences(decision: &DecisionSpec) -> Vec<(String, &str)> {
    let labels = decision
        .options
        .iter()
        .map(|(option_id, option)| (format!("label of {option_id}"), option.label_key.as_str()));
    std::iter::once(("prompt".to_owned(), decision.prompt_key.as_str()))
        .chain(labels)
        .collect()
}

/// Says why a text is no short sentence.
fn describe_sentence_problem(text: &str) -> Option<String> {
    let length = text.len();
    if length > LONGEST_SENTENCE {
        return Some(format!(
            "has {length} bytes; shorten it to at most {LONGEST_SENTENCE}"
        ));
    }
    let is_sentence = text.starts_with(char::is_uppercase)
        && text.ends_with(['.', '?', '!'])
        && text.contains(' ');
    (!is_sentence).then(|| {
        "is no sentence; write words that start with a capital letter and end with a full stop"
            .to_owned()
    })
}
