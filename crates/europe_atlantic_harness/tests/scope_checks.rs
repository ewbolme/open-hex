//! The Scope check on packs that fall just short of one requirement (goals G-2 and G-5, design
//! §2.2.2, §2.3 and §2.5). Each case expects the item that belongs to its own rule, so that
//! another rule broken by the same edit cannot hide a missing one.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::collections::BTreeMap;

use common::event_fixtures::first_decision;
use common::{
    PackFault, city, edit_hex, hex_label, hexes, minor, released_pack, run_release_check, slug,
};
use europe_atlantic_harness::{AuthoringCheck, LoadedPack};
use scenario_schema::{
    CommandNodeKind, EventEffect, MobilizationUnitDef, NavalShipClass, PlayableSide, RoleArchetype,
    ScenarioError,
};

/// One shortfall: what is wrong, the item that the check reports, and the edit that causes it.
type Shortfall = (&'static str, &'static str, fn(&mut LoadedPack));

/// Asserts that the Scope check reports exactly the given item, among others or alone.
fn assert_scope_item(pack: &LoadedPack, item: &str, shortfall: &str) {
    let failures = run_release_check(AuthoringCheck::Scope, pack);
    assert!(
        failures
            .iter()
            .any(|failure| failure.check == AuthoringCheck::Scope && failure.item == item),
        "{shortfall}: the Scope check must name {item}, but reported {failures:?}"
    );
}

/// Asserts that the Scope check reports the item of each shortfall.
fn assert_shortfalls_are_found(shortfalls: &[Shortfall]) {
    for (shortfall, item, edit) in shortfalls {
        let mut pack = released_pack();
        edit(&mut pack);
        assert_scope_item(&pack, item, shortfall);
    }
}

/// Removes the last entries of a table that satisfy a condition until `count` of them are left.
fn keep_matching<Key: Ord + Clone, Entry>(
    table: &mut BTreeMap<Key, Entry>,
    count: usize,
    is_counted: impl Fn(&Entry) -> bool,
) {
    let counted = table.iter().filter(|(_, entry)| is_counted(entry));
    let surplus: Vec<Key> = counted.skip(count).map(|(key, _)| key.clone()).collect();
    for key in surplus {
        table.remove(&key);
    }
}

/// Removes the last entries of a table until `count` are left.
fn keep<Key: Ord + Clone, Entry>(table: &mut BTreeMap<Key, Entry>, count: usize) {
    keep_matching(table, count, |_| true);
}

/// Adds copies of a table's first entry until it has `count` entries.
fn pad<Key, Entry: Clone>(table: &mut BTreeMap<Key, Entry>, count: usize)
where
    Key: Ord + for<'text> TryFrom<&'text str, Error = ScenarioError>,
{
    let (_, entry) = table.first_key_value().expect("the table has an entry");
    let entry = entry.clone();
    for number in table.len()..count {
        table.insert(slug(&format!("added_entry_{number}")), entry.clone());
    }
}

/// Checks calendar and map size.
#[test]
fn scope_check_finds_a_wrong_calendar_or_map_size() {
    assert_shortfalls_are_found(&[
        ("a later start", "calendar", |pack| {
            pack.bundle.meta.calendar.start_day = 2;
        }),
        ("rounds of a week", "calendar", |pack| {
            pack.bundle.meta.calendar.days_per_round = 7;
        }),
        ("149 rounds", "calendar", |pack| {
            pack.bundle.meta.calendar.max_rounds = 149;
        }),
        ("a map of 191 columns", "map size", |pack| {
            pack.bundle.map.width = 191;
        }),
        ("a map of 107 rows", "map size", |pack| {
            pack.bundle.map.height = 107;
        }),
    ]);
}

/// Checks the bounds on sea zones and weather zones from both sides.
#[test]
fn scope_check_finds_too_few_or_too_many_zones() {
    assert_shortfalls_are_found(&[
        ("29 sea zones", "sea zones", |pack| {
            keep(&mut pack.bundle.map.sea_zones, 29);
        }),
        ("61 sea zones", "sea zones", |pack| {
            pad(&mut pack.bundle.map.sea_zones, 61);
        }),
        ("5 weather zones", "weather zones", |pack| {
            keep(&mut pack.bundle.weather.zones, 5);
        }),
        ("13 weather zones", "weather zones", |pack| {
            pad(&mut pack.bundle.weather.zones, 13);
        }),
    ]);
}

/// Checks the roster of powers and minor nations and the ownership of named places.
#[test]
fn scope_check_finds_a_wrong_roster_or_owner() {
    assert_shortfalls_are_found(&[
        ("the USA missing", "usa", |pack| {
            pack.bundle.factions.major_powers.remove("usa");
        }),
        ("Italy at war from the start", "italy", |pack| {
            let italy = pack.bundle.factions.major_powers.get_mut("italy");
            italy.expect("Italy is a major power").initial_belligerent = true;
        }),
        ("France on the side of the Axis", "france", |pack| {
            let major_powers = &mut pack.bundle.factions.major_powers;
            let axis = major_powers["germany"].side_id.clone();
            let france = major_powers.get_mut("france");
            france.expect("France is a major power").side_id = axis;
        }),
        ("an unplanned major power", "japan", |pack| {
            let major_powers = &mut pack.bundle.factions.major_powers;
            let japan = major_powers["italy"].clone();
            major_powers.insert(slug("japan"), japan);
        }),
        ("an unplanned minor nation", "luxembourg", |pack| {
            let minor_nations = &mut pack.bundle.factions.minor_nations;
            let luxembourg = minor_nations["belgium"].clone();
            minor_nations.insert(slug("luxembourg"), luxembourg);
        }),
        ("Ireland missing", "ireland", |pack| {
            pack.bundle.factions.minor_nations.remove("ireland");
        }),
        ("Slovakia unaligned", "slovakia", |pack| {
            let slovakia = pack.bundle.factions.minor_nations.get_mut("slovakia");
            slovakia
                .expect("Slovakia is a minor nation")
                .controlling_major_power = None;
        }),
        ("Narvik missing", "Narvik", |pack| {
            let (narvik, _) = city(pack, "Narvik");
            edit_hex(pack, narvik, |hex| hex.city_name = None);
        }),
        ("Tirana not Italian", "Tirana", |pack| {
            let (tirana, _) = city(pack, "Tirana");
            edit_hex(pack, tirana, |hex| {
                hex.initial_owner = Some(minor("greece"));
            });
        }),
        ("Oslo not the capital of Norway", "Oslo", |pack| {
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
        ("5 ground unit types", "ground unit types", |pack| {
            keep(&mut pack.bundle.unit_types.ground, 5);
        }),
        ("no carrier type", "carrier", |pack| {
            let naval_types = &mut pack.bundle.unit_types.naval;
            keep_matching(naval_types, 0, |ship_type| {
                ship_type.ship_class == NavalShipClass::Carrier
            });
        }),
        ("5 naval unit types", "naval unit types", |pack| {
            keep(&mut pack.bundle.unit_types.naval, 5);
        }),
        ("3 air unit types", "air unit types", |pack| {
            keep(&mut pack.bundle.unit_types.air, 3);
        }),
        ("399 ground units", "ground units", |pack| {
            keep(&mut pack.bundle.oob.ground_units, 399);
        }),
        ("no Task Force and 99 ships in port", "ships", |pack| {
            pack.bundle.oob.task_forces.clear();
            keep(&mut pack.bundle.oob.port_ships, 99);
        }),
        ("49 air wings", "air wings", |pack| {
            keep(&mut pack.bundle.oob.air_wings, 49);
        }),
        ("24 Polish ground units", "poland: ground units", |pack| {
            let ground_units = &mut pack.bundle.oob.ground_units;
            keep_matching(ground_units, 24, |unit| {
                unit.owner_nation == minor("poland")
            });
        }),
        ("1 Slovak ground unit", "slovakia: ground units", |pack| {
            let ground_units = &mut pack.bundle.oob.ground_units;
            keep_matching(ground_units, 1, |unit| {
                unit.owner_nation == minor("slovakia")
            });
        }),
        ("1 Polish air wing", "poland: air wings", |pack| {
            let air_wings = &mut pack.bundle.oob.air_wings;
            keep_matching(air_wings, 1, |wing| wing.owner_nation == minor("poland"));
        }),
        ("no Polish ship", "poland: ships", |pack| {
            let oob = &mut pack.bundle.oob;
            keep_matching(&mut oob.port_ships, 0, |ship| {
                ship.owner_nation == minor("poland")
            });
            keep_matching(&mut oob.task_forces, 0, |task_force| {
                task_force.owner_nation == minor("poland")
            });
        }),
        (
            "1 mobilization force of Norway",
            "norway: mobilization forces",
            |pack| {
                let mobilization = &mut pack.bundle.oob.minor_mobilization_forces;
                let norway = mobilization.get_mut("norway");
                norway.expect("Norway mobilizes forces").truncate(1);
            },
        ),
        (
            "a mobilization force of Iceland",
            "iceland: mobilization forces",
            |pack| {
                let (reykjavik, _) = city(pack, "Reykjavik");
                let oob = &mut pack.bundle.oob;
                let unit = oob.ground_units.values().next().expect("a ground unit");
                let force = MobilizationUnitDef {
                    unit_type_id: unit.unit_type_id.clone(),
                    hex: reykjavik,
                };
                oob.minor_mobilization_forces
                    .insert(slug("iceland"), vec![force]);
            },
        ),
    ]);
}

/// Checks command nodes and staff one short of what a power needs.
#[test]
fn scope_check_finds_an_incomplete_command_or_staff() {
    assert_shortfalls_are_found(&[
        ("Italy with two theatres", "italy: theatres", |pack| {
            keep_matching(&mut pack.bundle.oob.command_nodes, 2, |node| {
                node.major_power_id.as_str() == "italy"
                    && node.kind == CommandNodeKind::TheaterBranchCommand
            });
        }),
        (
            "Germany with one field headquarters",
            "germany: field headquarters",
            |pack| {
                keep_matching(&mut pack.bundle.oob.command_nodes, 1, |node| {
                    node.major_power_id.as_str() == "germany"
                        && matches!(node.kind, CommandNodeKind::FieldHq { .. })
                });
            },
        ),
        (
            "no intelligence office in the USA",
            "usa: intelligence_office",
            |pack| {
                let roles = pack.bundle.roles.power_roles.get_mut("usa");
                keep_matching(roles.expect("the USA has roles"), 0, |role| {
                    role.archetype == RoleArchetype::IntelligenceOffice
                });
            },
        ),
        (
            "a British theatre without a commander",
            "uk: theater_branch_commander",
            |pack| {
                let roles = pack.bundle.roles.power_roles.get_mut("uk");
                let roles = roles.expect("the UK has roles");
                let commanders = roles
                    .values()
                    .filter(|role| role.archetype == RoleArchetype::TheaterBranchCommander)
                    .count();
                keep_matching(roles, commanders - 1, |role| {
                    role.archetype == RoleArchetype::TheaterBranchCommander
                });
            },
        ),
        ("no operational stage", "operational", |pack| {
            pack.bundle.roles.staff_cycle.pop();
        }),
    ]);
}

/// Removes every convoy route that joins two powers, in either direction.
fn remove_routes_between(pack: &mut LoadedPack, powers: [&str; 2]) {
    keep_matching(&mut pack.bundle.economy.convoy_routes, 0, |route| {
        powers.contains(&route.sender.as_str()) && powers.contains(&route.receiver.as_str())
    });
}

/// Checks economy, technology and events that fall short of their minimum.
#[test]
fn scope_check_finds_an_incomplete_economy_technology_or_event_list() {
    assert_shortfalls_are_found(&[
        ("29 deposits", "deposits", |pack| {
            keep(&mut pack.bundle.economy.deposit_hexes, 29);
        }),
        ("4 convoy routes", "convoy routes", |pack| {
            keep(&mut pack.bundle.economy.convoy_routes, 4);
        }),
        (
            "no convoy route to the USSR",
            "uk: convoy route to ussr",
            |pack| {
                keep_matching(&mut pack.bundle.economy.convoy_routes, 0, |route| {
                    route.receiver.as_str() == "ussr"
                });
            },
        ),
        (
            "no convoy route between the UK and France",
            "uk: convoy route to france",
            |pack| remove_routes_between(pack, ["uk", "france"]),
        ),
        (
            "no convoy route between the USA and the UK",
            "usa: convoy route to uk",
            |pack| remove_routes_between(pack, ["usa", "uk"]),
        ),
        ("5 materials", "materials", |pack| {
            let recipe = &mut pack.bundle.economy.factory_rules.input_recipe;
            for material in ["added_rubber", "added_tungsten"] {
                recipe.insert(slug(material), 1);
            }
        }),
        ("3 technology tracks", "technology tracks", |pack| {
            keep(&mut pack.bundle.tech.tracks, 3);
        }),
        (
            "no technology affinity of Italy",
            "italy: technology affinity",
            |pack| {
                pack.bundle.tech.national_affinities.remove("italy");
            },
        ),
        ("12 events", "events", |pack| {
            keep(&mut pack.bundle.events.events, 12);
        }),
        ("no decision", "decisions", |pack| {
            for event in pack.bundle.events.events.values_mut() {
                event.decision_prompt = None;
            }
        }),
    ]);
}

/// Leaves the first decision of the pack with one option.
fn take_choice_away(pack: &mut LoadedPack) -> String {
    let (event, decision) = first_decision(pack);
    keep(&mut decision.options, 1);
    event.to_string()
}

/// Gives the first decision of the pack a default that is none of its options.
fn misname_default_option(pack: &mut LoadedPack) -> String {
    let (event, decision) = first_decision(pack);
    decision.default_option_id = slug("forgotten_option");
    event.to_string()
}

/// Lets the first event of the pack end the game.
fn trigger_victory(pack: &mut LoadedPack) -> String {
    let mut events = pack.bundle.events.events.iter_mut();
    let (event, definition) = events.next().expect("the pack has an event");
    definition.effects.push(EventEffect::TriggerVictory {
        winner: PlayableSide::Allies,
    });
    event.to_string()
}

/// Puts victory points on an owned hex without a city.
fn scatter_victory_points(pack: &mut LoadedPack) -> String {
    let (countryside, _) = hexes(pack)
        .into_iter()
        .find(|(_, hex)| hex.initial_owner.is_some() && hex.city_name.is_none())
        .expect("most owned hexes have no city");
    edit_hex(pack, countryside, |hex| hex.victory_points = 10);
    hex_label(countryside)
}

/// Checks content that is present but breaks a rule of its own.
#[test]
fn scope_check_finds_a_faulty_decision_victory_effect_or_victory_hex() {
    let faults: [PackFault; 4] = [
        ("a decision with a single option", take_choice_away),
        (
            "a decision whose default is not an option",
            misname_default_option,
        ),
        ("an event that triggers victory", trigger_victory),
        (
            "victory points away from named places",
            scatter_victory_points,
        ),
    ];
    for (fault, break_pack) in faults {
        let mut pack = released_pack();
        let item = break_pack(&mut pack);
        assert_scope_item(&pack, &item, fault);
    }
}
