//! The powers and nations of the release, and the named places that they own.

use std::collections::BTreeSet;

use scenario_schema::{
    FactionsSpec, HexCoord, MinorNationDef, NationId, PlayableSide, ScenarioBundle,
};

use super::super::Fault;
use super::super::embedded_source::embedded_source;
use super::super::map_grid::MapGrid;
use super::super::nations::playable_side;
use crate::hex_label::hex_label;
use crate::map_source::ReferencePlace;
use crate::nation_identifier::nation_identifier;

/// A major power of the release.
pub(super) struct RosterPower {
    /// Identifier of the power.
    pub(super) identifier: &'static str,
    /// Side that the power is on.
    side: PlayableSide,
    /// Whether the power is at war from the start.
    pub(super) starts_at_war: bool,
}

/// Every major power of the release.
pub(super) const MAJOR_POWERS: [RosterPower; 6] = [
    RosterPower::new("france", PlayableSide::Allies, true),
    RosterPower::new("germany", PlayableSide::Axis, true),
    RosterPower::new("italy", PlayableSide::Axis, false),
    RosterPower::new("uk", PlayableSide::Allies, true),
    RosterPower::new("usa", PlayableSide::Allies, false),
    RosterPower::new("ussr", PlayableSide::Allies, false),
];

/// Minor nations that start aligned, each with the power that controls it.
const ALIGNED_MINORS: [(&str, &str); 2] = [("poland", "uk"), ("slovakia", "germany")];

/// Minor nations that start unaligned.
pub(super) const UNALIGNED_MINORS: [&str; 18] = [
    "norway",
    "denmark",
    "iceland",
    "netherlands",
    "belgium",
    "sweden",
    "switzerland",
    "spain",
    "portugal",
    "ireland",
    "finland",
    "baltic_states",
    "romania",
    "hungary",
    "bulgaria",
    "yugoslavia",
    "greece",
    "turkey",
];

impl RosterPower {
    /// Describes one major power.
    const fn new(identifier: &'static str, side: PlayableSide, starts_at_war: bool) -> Self {
        Self {
            identifier,
            side,
            starts_at_war,
        }
    }
}

/// Finds nations that are missing or misplaced and named places with a wrong owner or role.
pub(super) fn find_faults(bundle: &ScenarioBundle, grid: &MapGrid) -> Vec<Fault> {
    let factions = &bundle.factions;
    let mut faults = find_major_power_faults(factions);
    faults.extend(find_minor_nation_faults(factions));
    faults.extend(find_unplanned_nations(factions));
    faults.extend(find_place_faults(factions, grid));
    faults
}

/// Finds the major powers that are missing, on the wrong side, or wrongly at war or at peace.
fn find_major_power_faults(factions: &FactionsSpec) -> Vec<Fault> {
    let mut faults = Vec::new();
    for planned in &MAJOR_POWERS {
        let Some(power) = factions.major_powers.get(planned.identifier) else {
            faults.push(missing_nation(planned.identifier));
            continue;
        };
        if playable_side(factions, &power.side_id) != Some(planned.side) {
            faults.push(Fault::new(
                planned.identifier,
                format!(
                    "the power must be on the side of the {:?}; correct side_id",
                    planned.side
                ),
            ));
        }
        if power.initial_belligerent != planned.starts_at_war {
            let planned_state = if planned.starts_at_war {
                "at war"
            } else {
                "at peace"
            };
            faults.push(Fault::new(
                planned.identifier,
                format!("the power must start {planned_state}; correct initial_belligerent"),
            ));
        }
    }
    faults
}

/// Finds the minor nations that are missing, or aligned otherwise than the design has them.
fn find_minor_nation_faults(factions: &FactionsSpec) -> Vec<Fault> {
    let aligned = ALIGNED_MINORS.map(|(nation, power)| (nation, Some(power)));
    let unaligned = UNALIGNED_MINORS.map(|nation| (nation, None));
    aligned
        .into_iter()
        .chain(unaligned)
        .filter_map(|(identifier, controlling_power)| {
            let Some(nation) = factions.minor_nations.get(identifier) else {
                return Some(missing_nation(identifier));
            };
            let has_planned_place = match controlling_power {
                Some(power) => is_aligned_with(factions, nation, power),
                None => is_unaligned(factions, nation),
            };
            let planned_place = controlling_power.map_or_else(
                || "be unaligned on a neutral side of its own".to_owned(),
                |power| format!("be aligned with {power}"),
            );
            (!has_planned_place).then(|| {
                Fault::new(
                    identifier,
                    format!("the nation must {planned_place}; correct data/factions.toml"),
                )
            })
        })
        .collect()
}

/// Tells whether a minor nation starts under `power` and on its side.
fn is_aligned_with(factions: &FactionsSpec, nation: &MinorNationDef, power: &str) -> bool {
    let controlling_power = nation.controlling_major_power.as_ref();
    let power_side = factions.major_powers.get(power).map(|power| &power.side_id);
    controlling_power.is_some_and(|controller| controller.as_str() == power)
        && power_side == Some(&nation.side_id)
}

/// Tells whether a minor nation starts on the map without a power or a playable side.
fn is_unaligned(factions: &FactionsSpec, nation: &MinorNationDef) -> bool {
    nation.controlling_major_power.is_none()
        && !nation.spawnable_midgame
        && playable_side(factions, &nation.side_id).is_none()
}

/// Reports a nation that the pack lacks.
fn missing_nation(identifier: &str) -> Fault {
    Fault::new(
        identifier,
        "the nation is missing; add it to data/factions.toml",
    )
}

/// Finds the powers and nations of the pack that the release does not have.
fn find_unplanned_nations(factions: &FactionsSpec) -> Vec<Fault> {
    let planned_powers: BTreeSet<&str> =
        MAJOR_POWERS.iter().map(|power| power.identifier).collect();
    let planned_minors: BTreeSet<&str> = ALIGNED_MINORS
        .iter()
        .map(|(nation, _)| *nation)
        .chain(UNALIGNED_MINORS)
        .collect();
    let powers = factions.major_powers.keys().map(|power| power.as_str());
    let minors = factions.minor_nations.keys().map(|nation| nation.as_str());
    powers
        .filter(|power| !planned_powers.contains(power))
        .chain(minors.filter(|nation| !planned_minors.contains(nation)))
        .map(|nation| {
            Fault::new(
                nation,
                "the release has no such power or nation in this place; \
                 remove it from data/factions.toml",
            )
        })
        .collect()
}

/// Finds the named places that are missing, have another owner, or are not the capital they
/// should be.
fn find_place_faults(factions: &FactionsSpec, grid: &MapGrid) -> Vec<Fault> {
    let reference_places = match embedded_source() {
        Ok(source) => &source.reference_places,
        Err(fault) => return vec![fault],
    };
    reference_places
        .iter()
        .filter_map(|place| {
            let reason = describe_place_fault(factions, grid, place)?;
            Some(Fault::new(place.name.as_str(), reason))
        })
        .collect()
}

/// Says what is wrong with a named place.
fn describe_place_fault(
    factions: &FactionsSpec,
    grid: &MapGrid,
    place: &ReferencePlace,
) -> Option<String> {
    let owner = nation_identifier(&place.owner);
    let Some((coord, hex)) = grid.city(&place.name) else {
        return Some("the city is not on the map; add it to the sites table".to_owned());
    };
    if hex.initial_owner.as_ref() != Some(&place.owner) {
        let actual_owner = hex.initial_owner.as_ref();
        let actual_owner = actual_owner.map_or("no nation", nation_identifier);
        return Some(format!(
            "the city belongs to {actual_owner} and must belong to {owner}; correct the owner grid"
        ));
    }
    (place.capital && capital_of(factions, &place.owner) != Some(coord)).then(|| {
        format!(
            "the city must be the capital of {owner}; set capital_hex to {}",
            hex_label(coord)
        )
    })
}

/// Returns the capital of a nation as the factions module states it.
fn capital_of(factions: &FactionsSpec, nation: &NationId) -> Option<HexCoord> {
    match nation {
        NationId::Major { id } => Some(factions.major_powers.get(id)?.capital_hex),
        NationId::Minor { id } => Some(factions.minor_nations.get(id)?.capital_hex),
    }
}
