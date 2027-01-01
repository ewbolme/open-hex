//! The Scope check on packs that fall just short of one requirement (goals G-2 and G-5, design
//! §2.2.2, §2.3 and §2.5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::collections::BTreeMap;

use common::{city, edit_hex, major, minor, released_pack, run_release_check, slug};
use europe_atlantic_harness::{AuthoringCheck, LoadedPack};
use scenario_schema::{
    CommandNodeKind, EventEffect, MobilizationUnitDef, NavalShipClass, PlayableSide, RoleArchetype,
};

/// One shortfall: what is missing, and the edit that removes it.
type Shortfall = (&'static str, fn(&mut LoadedPack));

/// Asserts that the Scope check fails after each edit.
fn assert_shortfalls_are_found(shortfalls: &[Shortfall]) {
    for (shortfall, edit) in shortfalls {
        let mut pack = released_pack();
        edit(&mut pack);
        let failures = run_release_check(AuthoringCheck::Scope, &pack);
        assert!(
            failures
                .iter()
                .any(|failure| failure.check == AuthoringCheck::Scope && !failure.item.is_empty()),
            "{shortfall} must fail the Scope check"
        );
    }
}

/// Removes the last entries of a table until `count` are left.
fn keep<Key: Ord, Entry>(table: &mut BTreeMap<Key, Entry>, count: usize) {
    while table.len() > count {
        table.pop_last();
    }
}

/// Removes ground units of a minor nation until `count` are left.
fn keep_ground_units_of(pack: &mut LoadedPack, nation: &str, count: usize) {
    let mut kept = 0;
    pack.bundle.oob.ground_units.retain(|_, unit| {
        let belongs = unit.owner_nation == minor(nation);
        kept += usize::from(belongs);
        !belongs || kept <= count
    });
}

/// Checks calendar and map size.
#[test]
fn scope_check_finds_a_wrong_calendar_or_map_size() {
    assert_shortfalls_are_found(&[
        ("a later start", |pack| {
            pack.bundle.meta.calendar.start_day = 2
        }),
        ("rounds of a week", |pack| {
            pack.bundle.meta.calendar.days_per_round = 7;
        }),
        ("149 rounds", |pack| {
            pack.bundle.meta.calendar.max_rounds = 149;
        }),
        ("a map of 191 columns", |pack| pack.bundle.map.width = 191),
        ("a map of 107 rows", |pack| pack.bundle.map.height = 107),
    ]);
}

/// Checks the bounds on sea zones and weather zones from both sides.
#[test]
fn scope_check_finds_too_few_or_too_many_zones() {
    assert_shortfalls_are_found(&[
        ("29 sea zones", |pack| {
            keep(&mut pack.bundle.map.sea_zones, 29);
        }),
        ("61 sea zones", |pack| {
            let zones = &mut pack.bundle.map.sea_zones;
            let (_, zone) = zones.first_key_value().expect("the map has a sea zone");
            let zone = zone.clone();
            for number in zones.len()..61 {
                zones.insert(slug(&format!("added_sea_{number}")), zone.clone());
            }
        }),
        ("5 weather zones", |pack| {
            keep(&mut pack.bundle.weather.zones, 5);
        }),
        ("13 weather zones", |pack| {
            let zones = &mut pack.bundle.weather.zones;
            let (_, zone) = zones
                .first_key_value()
                .expect("the pack has a weather zone");
            let zone = zone.clone();
            for number in zones.len()..13 {
                zones.insert(slug(&format!("added_climate_{number}")), zone.clone());
            }
        }),
    ]);
}

/// Checks the roster of powers and minor nations and the ownership of named places.
#[test]
fn scope_check_finds_a_wrong_roster_or_owner() {
    assert_shortfalls_are_found(&[
        ("the USA missing", |pack| {
            pack.bundle.factions.major_powers.remove("usa");
        }),
        ("Italy at war from the start", |pack| {
            let italy = pack.bundle.factions.major_powers.get_mut("italy");
            italy.expect("Italy is a major power").initial_belligerent = true;
        }),
        ("Ireland missing", |pack| {
            pack.bundle.factions.minor_nations.remove("ireland");
        }),
        ("Slovakia unaligned", |pack| {
            let slovakia = pack.bundle.factions.minor_nations.get_mut("slovakia");
            slovakia
                .expect("Slovakia is a minor nation")
                .controlling_major_power = None;
        }),
        ("Narvik missing", |pack| {
            let (narvik, _) = city(pack, "Narvik");
            edit_hex(pack, narvik, |hex| hex.city_name = None);
        }),
        ("Tirana not Italian", |pack| {
            let (tirana, _) = city(pack, "Tirana");
            edit_hex(pack, tirana, |hex| {
                hex.initial_owner = Some(minor("greece"));
            });
        }),
        ("Oslo not the capital of Norway", |pack| {
            let (narvik, _) = city(pack, "Narvik");
            let norway = pack.bundle.factions.minor_nations.get_mut("norway");
            norway.expect("Norway is a minor nation").capital_hex = narvik;
        }),
    ]);
}

/// Checks unit types and starting forces one below their minimum.
#[test]
fn scope_check_finds_too_few_unit_types_or_forces() {
    assert_shortfalls_are_found(&[
        ("5 ground unit types", |pack| {
            keep(&mut pack.bundle.unit_types.ground, 5);
        }),
        ("no carrier type", |pack| {
            let naval_types = &mut pack.bundle.unit_types.naval;
            for ship_type in naval_types.values_mut() {
                if ship_type.ship_class == NavalShipClass::Carrier {
                    ship_type.ship_class = NavalShipClass::Capital;
                }
            }
        }),
        ("3 air unit types", |pack| {
            keep(&mut pack.bundle.unit_types.air, 3);
        }),
        ("399 ground units", |pack| {
            keep(&mut pack.bundle.oob.ground_units, 399);
        }),
        ("no Task Force and 99 ships in port", |pack| {
            pack.bundle.oob.task_forces.clear();
            keep(&mut pack.bundle.oob.port_ships, 99);
        }),
        ("49 air wings", |pack| {
            keep(&mut pack.bundle.oob.air_wings, 49);
        }),
        ("24 Polish ground units", |pack| {
            keep_ground_units_of(pack, "poland", 24);
        }),
        ("1 Slovak ground unit", |pack| {
            keep_ground_units_of(pack, "slovakia", 1);
        }),
        ("no Polish air wing", |pack| {
            let air_wings = &mut pack.bundle.oob.air_wings;
            air_wings.retain(|_, wing| wing.owner_nation != minor("poland"));
        }),
        ("no Polish ship", |pack| {
            let oob = &mut pack.bundle.oob;
            oob.port_ships
                .retain(|_, ship| ship.owner_nation != minor("poland"));
            oob.task_forces
                .retain(|_, task_force| task_force.owner_nation != minor("poland"));
        }),
        ("1 mobilization force of Norway", |pack| {
            let mobilization = &mut pack.bundle.oob.minor_mobilization_forces;
            let norway = mobilization.get_mut("norway");
            norway.expect("Norway mobilizes forces").truncate(1);
        }),
        ("a mobilization force of Iceland", |pack| {
            let (reykjavik, _) = city(pack, "Reykjavik");
            let oob = &mut pack.bundle.oob;
            let unit = oob.ground_units.values().next().expect("a ground unit");
            let force = MobilizationUnitDef {
                unit_type_id: unit.unit_type_id.clone(),
                hex: reykjavik,
            };
            oob.minor_mobilization_forces
                .insert(slug("iceland"), vec![force]);
        }),
    ]);
}

/// Checks command nodes and staff one short of what a power needs.
#[test]
fn scope_check_finds_an_incomplete_command_or_staff() {
    assert_shortfalls_are_found(&[
        ("Italy with two theatres", |pack| {
            let mut kept = 0;
            pack.bundle.oob.command_nodes.retain(|_, node| {
                let is_italian_theatre = node.major_power_id.as_str() == "italy"
                    && node.kind == CommandNodeKind::TheaterBranchCommand;
                kept += usize::from(is_italian_theatre);
                !is_italian_theatre || kept <= 2
            });
        }),
        ("Germany with one field headquarters", |pack| {
            let mut kept = 0;
            pack.bundle.oob.command_nodes.retain(|_, node| {
                let is_german_headquarters = node.major_power_id.as_str() == "germany"
                    && matches!(node.kind, CommandNodeKind::FieldHq { .. });
                kept += usize::from(is_german_headquarters);
                !is_german_headquarters || kept <= 1
            });
        }),
        ("no intelligence office in the USA", |pack| {
            let roles = pack.bundle.roles.power_roles.get_mut("usa");
            roles
                .expect("the USA has roles")
                .retain(|_, role| role.archetype != RoleArchetype::IntelligenceOffice);
        }),
        ("no operational stage", |pack| {
            pack.bundle.roles.staff_cycle.pop();
        }),
    ]);
}

/// Checks economy, technology and events one below their minimum.
#[test]
fn scope_check_finds_too_little_economy_technology_or_events() {
    assert_shortfalls_are_found(&[
        ("29 deposits", |pack| {
            keep(&mut pack.bundle.economy.deposit_hexes, 29);
        }),
        ("4 convoy routes", |pack| {
            keep(&mut pack.bundle.economy.convoy_routes, 4);
        }),
        ("no convoy route to the USSR", |pack| {
            let routes = &mut pack.bundle.economy.convoy_routes;
            routes.retain(|_, route| route.receiver.as_str() != "ussr");
        }),
        ("3 technology tracks", |pack| {
            keep(&mut pack.bundle.tech.tracks, 3);
        }),
        ("no technology affinity of Italy", |pack| {
            pack.bundle.tech.national_affinities.remove("italy");
        }),
        ("12 events", |pack| {
            keep(&mut pack.bundle.events.events, 12);
        }),
        ("no decision", |pack| {
            for event in pack.bundle.events.events.values_mut() {
                event.decision_prompt = None;
            }
        }),
        ("decisions with a single option", |pack| {
            let events = pack.bundle.events.events.values_mut();
            for decision in events.filter_map(|event| event.decision_prompt.as_mut()) {
                keep(&mut decision.options, 1);
            }
        }),
        ("an event that triggers victory", |pack| {
            let mut events = pack.bundle.events.events.values_mut();
            let victory = EventEffect::TriggerVictory {
                winner: PlayableSide::Allies,
            };
            events.next().expect("an event").effects.push(victory);
        }),
        ("victory points away from every named place", |pack| {
            let (paris, _) = city(pack, "Paris");
            edit_hex(pack, paris, |hex| {
                hex.initial_owner = Some(major("france"));
                hex.city_name = None;
                hex.victory_points = 10;
            });
        }),
    ]);
}
