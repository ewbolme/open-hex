//! The content scope of the released pack: powers and nations, minimum counts, required members,
//! events and staff (goal G-2, design §2.3).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use common::named_places::MAJOR_POWERS;
use common::{
    FIRST_EUROPEAN_COLUMN, LAST_AMERICAN_COLUMN, city, hexes, hexes_near, major, minor,
    released_pack, slug,
};
use europe_atlantic_harness::{HarnessLists, project};
use ground_and_supply::CalendarDate;
use scenario_schema::{
    CommandNodeKind, DeclarativeEventDef, DepositDef, EventEffect, EventId, HexCoord, MajorPowerId,
    NationId, NavalShipClass, PlayableSide, RoleArchetype, ScenarioBundle, SideDef,
    StaffStagePhase, UnitTypeId,
};

/// The minor nations that start unaligned.
const UNALIGNED_MINORS: [&str; 18] = [
    "baltic_states",
    "belgium",
    "bulgaria",
    "denmark",
    "finland",
    "greece",
    "hungary",
    "iceland",
    "ireland",
    "netherlands",
    "norway",
    "portugal",
    "romania",
    "spain",
    "sweden",
    "switzerland",
    "turkey",
    "yugoslavia",
];

/// Counts the command nodes of a power that satisfy a condition.
fn command_nodes(bundle: &ScenarioBundle, power: &str, kind: fn(CommandNodeKind) -> bool) -> usize {
    bundle
        .oob
        .command_nodes
        .values()
        .filter(|node| node.major_power_id.as_str() == power && kind(node.kind))
        .count()
}

/// Counts the ships of the owners that satisfy a condition, in ports and in Task Forces.
fn ships(bundle: &ScenarioBundle, is_counted: impl Fn(&NationId) -> bool) -> usize {
    let in_ports = bundle
        .oob
        .port_ships
        .values()
        .filter(|ship| is_counted(&ship.owner_nation))
        .count();
    let at_sea: usize = bundle
        .oob
        .task_forces
        .values()
        .filter(|task_force| is_counted(&task_force.owner_nation))
        .map(|task_force| task_force.ships.len())
        .sum();
    in_ports + at_sea
}

/// Counts the ground units of a nation.
fn ground_units(bundle: &ScenarioBundle, nation: &NationId) -> usize {
    let units = bundle.oob.ground_units.values();
    units.filter(|unit| unit.owner_nation == *nation).count()
}

/// Collects the effects of an event and of every option of its decision.
fn all_effects(event: &DeclarativeEventDef) -> Vec<&EventEffect> {
    let option_effects = event
        .decision_prompt
        .iter()
        .flat_map(|decision| decision.options.values())
        .flat_map(|option| &option.effects);
    event.effects.iter().chain(option_effects).collect()
}

/// Tells whether some event or decision option of the pack has an effect of the given kind.
fn has_effect(bundle: &ScenarioBundle, is_wanted: impl Fn(&EventEffect) -> bool) -> bool {
    bundle
        .events
        .events
        .values()
        .flat_map(all_effects)
        .any(is_wanted)
}

/// Checks each power's side and whether it starts at war.
#[test]
fn major_powers_start_on_their_side_at_war_or_at_peace() {
    let factions = released_pack().bundle.factions;
    let roster: Vec<(String, SideDef, bool)> = factions
        .major_powers
        .iter()
        .map(|(power, definition)| {
            let side = factions.sides[&definition.side_id];
            (power.to_string(), side, definition.initial_belligerent)
        })
        .collect();
    let allies = SideDef::Playable {
        side: PlayableSide::Allies,
    };
    let axis = SideDef::Playable {
        side: PlayableSide::Axis,
    };
    let expected_roster = [
        ("france", allies, true),
        ("germany", axis, true),
        ("italy", axis, false),
        ("uk", allies, true),
        ("usa", allies, false),
        ("ussr", allies, false),
    ]
    .map(|(power, side, at_war)| (power.to_owned(), side, at_war));
    assert_eq!(roster, expected_roster);
}

/// Checks that Poland and Slovakia are the only aligned minor nations.
#[test]
fn poland_and_slovakia_are_aligned_with_their_protectors() {
    let minor_nations = released_pack().bundle.factions.minor_nations;
    let aligned: Vec<(String, String)> = minor_nations
        .iter()
        .filter_map(|(nation, definition)| {
            let protector = definition.controlling_major_power.as_ref()?;
            Some((nation.to_string(), protector.to_string()))
        })
        .collect();
    let expected = [("poland", "uk"), ("slovakia", "germany")]
        .map(|(nation, protector)| (nation.to_owned(), protector.to_owned()));
    assert_eq!(aligned, expected);
}

/// Checks the list of unaligned minor nations and that each stands on a neutral side of its own.
#[test]
fn unaligned_minor_nations_each_have_their_own_neutral_side() {
    let factions = released_pack().bundle.factions;
    let mut neutral_sides = BTreeSet::new();
    let mut unaligned = Vec::new();
    for (nation, definition) in &factions.minor_nations {
        if definition.controlling_major_power.is_none() {
            assert_eq!(factions.sides[&definition.side_id], SideDef::Neutral);
            neutral_sides.insert(definition.side_id.clone());
            unaligned.push(nation.as_str());
        }
    }
    assert_eq!(unaligned, UNALIGNED_MINORS);
    assert_eq!(neutral_sides.len(), UNALIGNED_MINORS.len());
}

/// Checks that the release has no breakaway nation.
#[test]
fn no_minor_nation_appears_during_the_game() {
    let minor_nations = released_pack().bundle.factions.minor_nations;
    assert!(
        minor_nations
            .values()
            .all(|nation| !nation.spawnable_midgame)
    );
}

/// A count of the pack's content and the range it must lie in.
type ContentRule = (
    &'static str,
    fn(&ScenarioBundle) -> usize,
    RangeInclusive<usize>,
);

/// Every count that the design bounds for the pack as a whole.
const CONTENT_RULES: [ContentRule; 15] = [
    (
        "ground unit types",
        |bundle| bundle.unit_types.ground.len(),
        6..=usize::MAX,
    ),
    (
        "naval unit types",
        |bundle| bundle.unit_types.naval.len(),
        6..=usize::MAX,
    ),
    (
        "air unit types",
        |bundle| bundle.unit_types.air.len(),
        4..=usize::MAX,
    ),
    (
        "ground units",
        |bundle| bundle.oob.ground_units.len(),
        400..=usize::MAX,
    ),
    ("ships", |bundle| ships(bundle, |_| true), 100..=usize::MAX),
    (
        "air wings",
        |bundle| bundle.oob.air_wings.len(),
        50..=usize::MAX,
    ),
    (
        "deposits",
        |bundle| bundle.economy.deposit_hexes.len(),
        30..=usize::MAX,
    ),
    (
        "convoy routes",
        |bundle| bundle.economy.convoy_routes.len(),
        5..=usize::MAX,
    ),
    (
        "technology tracks",
        |bundle| bundle.tech.tracks.len(),
        4..=usize::MAX,
    ),
    (
        "events",
        |bundle| bundle.events.events.len(),
        13..=usize::MAX,
    ),
    (
        "decisions",
        |bundle| {
            let events = bundle.events.events.values();
            events
                .filter(|event| event.decision_prompt.is_some())
                .count()
        },
        3..=usize::MAX,
    ),
    (
        "Polish ground units",
        |bundle| ground_units(bundle, &minor("poland")),
        25..=usize::MAX,
    ),
    (
        "Polish air wings",
        |bundle| {
            let air_wings = bundle.oob.air_wings.values();
            air_wings
                .filter(|wing| wing.owner_nation == minor("poland"))
                .count()
        },
        2..=usize::MAX,
    ),
    (
        "Polish ships",
        |bundle| ships(bundle, |owner| *owner == minor("poland")),
        2..=usize::MAX,
    ),
    (
        "Slovak ground units",
        |bundle| ground_units(bundle, &minor("slovakia")),
        2..=usize::MAX,
    ),
];

/// Checks every count that the design bounds for the pack as a whole.
#[test]
fn content_counts_lie_within_the_bounds_of_the_design() {
    let bundle = released_pack().bundle;
    for (content, count, bounds) in CONTENT_RULES {
        let found = count(&bundle);
        assert!(bounds.contains(&found), "{found} {content}");
    }
}

/// Checks that the harness allows between two and four materials.
#[test]
fn release_declares_two_to_four_materials() {
    let materials = HarnessLists::release().allowed_materials;
    assert!((2..=4).contains(&materials.len()), "{materials:?}");
}

/// Checks that no entry of the release lists is misspelled: they name the events of the pack and
/// the materials of its stockpiles, no more and no fewer.
#[test]
fn release_lists_name_exactly_the_events_and_materials_of_the_pack() {
    let bundle = released_pack().bundle;
    let lists = HarnessLists::release();
    let history_events = lists
        .history_events
        .into_iter()
        .map(|history| history.event);
    let listed_events: BTreeSet<EventId> = history_events.chain(lists.conditional_events).collect();
    assert_eq!(listed_events, bundle.events.events.into_keys().collect());
    let stockpiles = bundle.economy.initial_stockpiles.into_values();
    let stocked_materials = stockpiles.flat_map(|stockpile| stockpile.materials.into_keys());
    assert_eq!(lists.allowed_materials, stocked_materials.collect());
}

/// A kind of unit that the pack must have, and the words of an identifier that stand for it.
type UnitKind = (&'static str, &'static [&'static str]);

/// Required kinds of ground unit. A type counts for the first kind it matches, so that motorized
/// infantry does not stand in for plain infantry.
const GROUND_KINDS: [UnitKind; 4] = [
    ("motorized infantry", &["motorized", "motorised"]),
    (
        "armour",
        &["armored", "armoured", "armor", "armour", "tank", "panzer"],
    ),
    ("mountain troops", &["mountain"]),
    ("infantry", &["infantry"]),
];

/// Required kinds of air unit.
const AIR_KINDS: [UnitKind; 4] = [
    ("fighter", &["fighter"]),
    ("tactical bomber", &["tactical"]),
    ("strategic bomber", &["strategic"]),
    ("naval patrol", &["patrol"]),
];

/// Tells whether an identifier has a word, where `_` separates words.
fn has_word(identifier: &str, word: &str) -> bool {
    identifier.split('_').any(|part| part == word)
}

/// Asserts that the unit types of one family cover every kind in the list.
fn assert_kinds_are_covered<'types>(
    unit_types: impl Iterator<Item = &'types UnitTypeId>,
    kinds: &[UnitKind],
) {
    let found_kinds: BTreeSet<&str> = unit_types
        .filter_map(|unit_type| {
            let matches = |word: &&str| has_word(unit_type.as_str(), word);
            kinds.iter().find(|(_, words)| words.iter().any(matches))
        })
        .map(|(kind, _)| *kind)
        .collect();
    let required_kinds: BTreeSet<&str> = kinds.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(found_kinds, required_kinds);
}

/// Checks the required kinds of ground unit.
#[test]
fn ground_unit_types_cover_the_required_kinds() {
    let ground_types = released_pack().bundle.unit_types.ground;
    assert_kinds_are_covered(ground_types.keys(), &GROUND_KINDS);
}

/// Checks the required kinds of air unit.
#[test]
fn air_unit_types_cover_the_required_kinds() {
    let air_types = released_pack().bundle.unit_types.air;
    assert_kinds_are_covered(air_types.keys(), &AIR_KINDS);
}

/// Checks that each ship class has a type and that class surface has two.
#[test]
fn naval_unit_types_cover_every_ship_class() {
    let naval_types = released_pack().bundle.unit_types.naval;
    for (ship_class, minimum) in [
        (NavalShipClass::Surface, 2),
        (NavalShipClass::Capital, 1),
        (NavalShipClass::Carrier, 1),
        (NavalShipClass::Submarine, 1),
        (NavalShipClass::Transport, 1),
    ] {
        let found = naval_types
            .values()
            .filter(|ship_type| ship_type.ship_class == ship_class)
            .count();
        assert!(found >= minimum, "{found} types of class {ship_class:?}");
    }
}

/// Checks high command, theatres and field headquarters of each major power.
#[test]
fn major_powers_have_the_required_command_nodes() {
    let bundle = released_pack().bundle;
    for power in MAJOR_POWERS {
        let high_commands = command_nodes(&bundle, power, |kind| {
            kind == CommandNodeKind::NationalHighCommand
        });
        let theatres = command_nodes(&bundle, power, |kind| {
            kind == CommandNodeKind::TheaterBranchCommand
        });
        let field_headquarters = command_nodes(&bundle, power, |kind| {
            matches!(kind, CommandNodeKind::FieldHq { .. })
        });
        let starts_at_war = bundle.factions.major_powers[power].initial_belligerent;
        let required_headquarters = if starts_at_war { 2 } else { 1 };
        assert_eq!(high_commands, 1, "{power}");
        assert!((3..=8).contains(&theatres), "{power}: {theatres} theatres");
        assert!(
            field_headquarters >= required_headquarters,
            "{power}: {field_headquarters} field headquarters"
        );
    }
}

/// Checks that every unaligned minor nation but Iceland can mobilize at least two forces.
#[test]
fn unaligned_minor_nations_except_iceland_mobilize_two_forces() {
    let mobilization = released_pack().bundle.oob.minor_mobilization_forces;
    for nation in UNALIGNED_MINORS {
        let forces = mobilization.get(nation).map_or(0, Vec::len);
        if nation == "iceland" {
            assert_eq!(forces, 0, "iceland");
        } else {
            assert!(forces >= 2, "{nation}: {forces} forces");
        }
    }
}

/// Checks the oil of Ploesti and Baku and the iron ore of northern Sweden.
#[test]
fn deposits_include_the_required_oil_and_iron() {
    let pack = released_pack();
    let map = &pack.bundle.map;
    let has_deposit = |latitude, longitude, is_wanted: fn(&DepositDef) -> bool| {
        hexes_near(&pack, project(latitude, longitude), 2)
            .into_iter()
            .filter_map(|(coord, _)| coord.checked_to_hex_id(map.width, map.height))
            .filter_map(|hex_id| pack.bundle.economy.deposit_hexes.get(&hex_id))
            .any(is_wanted)
    };
    let yields_oil = |deposit: &DepositDef| deposit.fuel_yield > 0;
    let yields_iron = |deposit: &DepositDef| {
        let mut materials = deposit.yield_per_turn.keys();
        materials.any(|material| has_word(material.as_str(), "iron"))
    };
    assert!(has_deposit(44.94, 26.02, yields_oil), "Ploesti");
    assert!(has_deposit(40.41, 49.87, yields_oil), "Baku");
    assert!(has_deposit(67.50, 20.45, yields_iron), "northern Sweden");
}

/// Checks the two routes that must join given powers in either direction.
#[test]
fn convoy_routes_join_the_uk_with_france_and_the_usa() {
    let routes = released_pack().bundle.economy.convoy_routes;
    for partner in ["france", "usa"] {
        let expected_pair: BTreeSet<MajorPowerId> = [slug("uk"), slug(partner)].into();
        assert!(
            routes.values().any(|route| {
                expected_pair == [route.sender.clone(), route.receiver.clone()].into()
            }),
            "a route between uk and {partner}"
        );
    }
}

/// Checks the northern route from the United Kingdom to the USSR.
#[test]
fn convoy_route_runs_from_the_uk_to_murmansk_or_arkhangelsk() {
    let pack = released_pack();
    let arctic_ports: [HexCoord; 2] = ["Murmansk", "Arkhangelsk"].map(|port| city(&pack, port).0);
    let routes = &pack.bundle.economy.convoy_routes;
    assert!(
        routes
            .values()
            .any(|route| route.sender.as_str() == "uk" && arctic_ports.contains(&route.dest_port))
    );
}

/// Checks that each major power is good at some technology.
#[test]
fn major_powers_have_a_technology_affinity() {
    let affinities = released_pack().bundle.tech.national_affinities;
    for power in MAJOR_POWERS {
        assert!(
            affinities
                .get(power)
                .is_some_and(|tracks| !tracks.is_empty()),
            "{power}"
        );
    }
}

/// Checks that Italy, the USSR and the USA can be drawn into the war by an event.
#[test]
fn events_bring_italy_the_ussr_and_the_usa_into_the_war() {
    let bundle = released_pack().bundle;
    let enters_war = |power: &str| {
        has_effect(&bundle, |effect| match effect {
            EventEffect::SetBelligerent { nation, .. } => *nation == major(power),
            EventEffect::DeclareWar { aggressor, target } => {
                aggressor.as_str() == power || *target == major(power)
            }
            _ => false,
        })
    };
    assert!(enters_war("italy"), "Italy's entry into the war");
    assert!(enters_war("usa"), "the entry of the USA");
    let germany_attacks_ussr = EventEffect::DeclareWar {
        aggressor: slug("germany"),
        target: major("ussr"),
    };
    assert!(has_effect(&bundle, |effect| *effect == germany_attacks_ussr));
}

/// Checks that events can align Hungary, Romania, Bulgaria and Finland with an Axis power.
#[test]
fn events_align_the_four_later_axis_partners() {
    let bundle = released_pack().bundle;
    for nation in ["hungary", "romania", "bulgaria", "finland"] {
        assert!(
            has_effect(&bundle, |effect| matches!(
                effect,
                EventEffect::AlignMinor { minor_nation, controlling_major_power }
                    if minor_nation.as_str() == nation
                        && ["germany", "italy"].contains(&controlling_major_power.as_str())
            )),
            "{nation}"
        );
    }
}

/// Checks the history event of 10 May 1940 that aligns Iceland with the United Kingdom.
#[test]
fn iceland_is_aligned_with_the_uk_on_10_may_1940() {
    let bundle = released_pack().bundle;
    let occupation_date = CalendarDate {
        year: 1940,
        month: 5,
        day: 10,
    };
    let alignment = EventEffect::AlignMinor {
        minor_nation: slug("iceland"),
        controlling_major_power: slug("uk"),
    };
    let lists = HarnessLists::release();
    let aligns_iceland = lists
        .history_events
        .iter()
        .filter(|history| history.date == occupation_date)
        .filter_map(|history| bundle.events.events.get(&history.event))
        .any(|event| event.effects.contains(&alignment));
    assert!(aligns_iceland);
}

/// Checks that each decision offers a choice and names a default among its options.
#[test]
fn decisions_offer_two_options_and_a_default() {
    for (event, definition) in released_pack().bundle.events.events {
        if let Some(decision) = definition.decision_prompt {
            assert!(decision.options.len() >= 2, "{event}");
            assert!(
                decision.options.contains_key(&decision.default_option_id),
                "{event}"
            );
        }
    }
}

/// Checks that only capitulation and victory points can end the game.
#[test]
fn no_event_triggers_victory() {
    let bundle = released_pack().bundle;
    assert!(!has_effect(&bundle, |effect| matches!(
        effect,
        EventEffect::TriggerVictory { .. }
    )));
}

/// Checks that victory points sit on capitals and named places only.
#[test]
fn victory_points_sit_on_named_places() {
    for (coord, hex) in hexes(&released_pack()) {
        assert!(
            hex.victory_points == 0 || hex.city_name.is_some(),
            "{coord:?}"
        );
    }
}

/// Checks that the staff cycle has one stage per phase, in order.
#[test]
fn staff_cycle_has_one_stage_for_each_phase() {
    let phases: Vec<StaffStagePhase> = released_pack()
        .bundle
        .roles
        .staff_cycle
        .iter()
        .map(|stage| stage.phase)
        .collect();
    assert_eq!(
        phases,
        [
            StaffStagePhase::Report,
            StaffStagePhase::Strategic,
            StaffStagePhase::Operational
        ]
    );
}

/// Checks that each power fills the national roles and has one commander per theatre.
#[test]
fn major_powers_fill_every_staff_role() {
    let bundle = released_pack().bundle;
    for power in MAJOR_POWERS {
        let roles = &bundle.roles.power_roles[power];
        for archetype in [
            RoleArchetype::CivilianLeadership,
            RoleArchetype::IntelligenceOffice,
            RoleArchetype::HighCommand,
        ] {
            assert!(
                roles.values().any(|role| role.archetype == archetype),
                "{power}: {archetype:?}"
            );
        }
        let commanded_theatres: Vec<_> = roles
            .values()
            .filter(|role| role.archetype == RoleArchetype::TheaterBranchCommander)
            .map(|role| &role.command_node_id)
            .collect();
        let theatres = command_nodes(&bundle, power, |kind| {
            kind == CommandNodeKind::TheaterBranchCommand
        });
        let distinct_theatres: BTreeSet<_> = commanded_theatres.iter().collect();
        assert_eq!(commanded_theatres.len(), theatres, "{power}");
        assert_eq!(distinct_theatres.len(), theatres, "{power}");
    }
}

/// Checks that a route of the USA crosses the ocean between the coast block and Europe.
#[test]
fn route_between_the_usa_and_the_uk_crosses_the_atlantic() {
    let routes = released_pack().bundle.economy.convoy_routes;
    let crosses_atlantic = routes.values().any(|route| {
        let joins_usa_and_uk = [&route.sender, &route.receiver]
            .iter()
            .all(|power| ["uk", "usa"].contains(&power.as_str()));
        let western_end = route.origin_port.x.min(route.dest_port.x);
        let eastern_end = route.origin_port.x.max(route.dest_port.x);
        joins_usa_and_uk
            && western_end <= LAST_AMERICAN_COLUMN
            && eastern_end >= FIRST_EUROPEAN_COLUMN
    });
    assert!(crosses_atlantic);
}
