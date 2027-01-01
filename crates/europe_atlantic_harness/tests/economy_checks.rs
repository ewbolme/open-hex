//! The Convoys and Materials checks on packs broken in one respect (goal G-5, design §2.5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::{PackFault, assert_faults_are_found, edit_hex, minor, slug};
use europe_atlantic_harness::{AuthoringCheck, LoadedPack};
use scenario_schema::{
    ConvoyRouteDef, ConvoyRouteId, DecisionOptionDef, EventEffect, MaterialMap, SeaZoneId,
};

/// Returns the convoy route whose identifier sorts first.
fn first_route(pack: &mut LoadedPack) -> (ConvoyRouteId, &mut ConvoyRouteDef) {
    let mut routes = pack.bundle.economy.convoy_routes.iter_mut();
    let (route_id, route) = routes.next().expect("the pack has a convoy route");
    (route_id.clone(), route)
}

/// Gives the origin port of a route to a nation that takes no part in it.
fn give_origin_port_away(pack: &mut LoadedPack) -> String {
    let (route_id, route) = first_route(pack);
    let port = route.origin_port;
    edit_hex(pack, port, |hex| hex.initial_owner = Some(minor("sweden")));
    route_id.to_string()
}

/// Gives the destination port of a route to a nation that takes no part in it.
fn give_destination_port_away(pack: &mut LoadedPack) -> String {
    let (route_id, route) = first_route(pack);
    let port = route.dest_port;
    edit_hex(pack, port, |hex| hex.initial_owner = Some(minor("sweden")));
    route_id.to_string()
}

/// Makes a route start at the receiver's port and end at the sender's.
fn swap_ports(pack: &mut LoadedPack) -> String {
    let (route_id, route) = first_route(pack);
    std::mem::swap(&mut route.origin_port, &mut route.dest_port);
    route_id.to_string()
}

/// Leads a route through a zone that is declared adjacent to its first zone but does not touch it.
fn add_false_step(pack: &mut LoadedPack) -> String {
    let (route_id, route) = first_route(pack);
    let first_zone: SeaZoneId = route.sea_zone_path[0].clone();
    let sea_zones = &mut pack.bundle.map.sea_zones;
    let stranger = sea_zones
        .keys()
        .find(|zone| {
            **zone != first_zone && !sea_zones[&first_zone].adjacent_sea_zones.contains(*zone)
        })
        .expect("some zone is not adjacent to the first")
        .clone();
    for (zone, neighbour) in [(&first_zone, &stranger), (&stranger, &first_zone)] {
        let definition = sea_zones.get_mut(zone).expect("the zone exists");
        definition.adjacent_sea_zones.insert(neighbour.clone());
    }
    let (_, route) = first_route(pack);
    route.sea_zone_path = vec![first_zone, stranger];
    route_id.to_string()
}

/// Checks the owners of a route's ports and the steps of its path.
#[test]
fn convoys_check_names_the_route_at_fault() {
    let faults: [PackFault; 4] = [
        ("an origin port of another nation", give_origin_port_away),
        (
            "a destination port of another nation",
            give_destination_port_away,
        ),
        ("the ports in the wrong order", swap_ports),
        ("a step between zones that do not touch", add_false_step),
    ];
    assert_faults_are_found(AuthoringCheck::Convoys, &faults);
}

/// Adds a material that the release does not declare and returns its identifier.
fn misspell(materials: &mut MaterialMap) -> String {
    materials.insert(slug("raw_material_misspelled"), 1);
    "raw_material_misspelled".to_owned()
}

/// Returns an effect that grants the misspelled material to France, and the material.
fn misspelled_grant() -> (EventEffect, String) {
    let mut materials = MaterialMap::new();
    let material = misspell(&mut materials);
    let grant = EventEffect::GrantResources {
        major_power: slug("france"),
        materials,
        fuel: 0,
        manpower: 0,
    };
    (grant, material)
}

/// Returns an option of some decision of the pack.
fn decision_option(pack: &mut LoadedPack) -> &mut DecisionOptionDef {
    pack.bundle
        .events
        .events
        .values_mut()
        .filter_map(|event| event.decision_prompt.as_mut())
        .flat_map(|decision| decision.options.values_mut())
        .next()
        .expect("the pack has a decision")
}

/// Checks an undeclared material in every place where the pack can name one.
#[test]
fn materials_check_names_an_undeclared_material_wherever_it_appears() {
    let faults: [PackFault; 11] = [
        ("ground unit cost", |pack| {
            let mut unit_types = pack.bundle.unit_types.ground.values_mut();
            misspell(&mut unit_types.next().expect("a ground type").material_costs)
        }),
        ("ground unit refit cost", |pack| {
            let mut unit_types = pack.bundle.unit_types.ground.values_mut();
            misspell(
                &mut unit_types
                    .next()
                    .expect("a ground type")
                    .refit_material_costs,
            )
        }),
        ("ship cost", |pack| {
            let mut unit_types = pack.bundle.unit_types.naval.values_mut();
            misspell(&mut unit_types.next().expect("a naval type").material_costs)
        }),
        ("air wing cost", |pack| {
            let mut unit_types = pack.bundle.unit_types.air.values_mut();
            misspell(&mut unit_types.next().expect("an air type").material_costs)
        }),
        ("air wing refit cost", |pack| {
            let mut unit_types = pack.bundle.unit_types.air.values_mut();
            misspell(&mut unit_types.next().expect("an air type").refit_material_costs)
        }),
        ("factory recipe", |pack| {
            misspell(&mut pack.bundle.economy.factory_rules.input_recipe)
        }),
        ("deposit yield", |pack| {
            let mut deposits = pack.bundle.economy.deposit_hexes.values_mut();
            misspell(&mut deposits.next().expect("a deposit").yield_per_turn)
        }),
        ("starting stockpile", |pack| {
            let mut stockpiles = pack.bundle.economy.initial_stockpiles.values_mut();
            misspell(&mut stockpiles.next().expect("a stockpile").materials)
        }),
        ("convoy cargo", |pack| {
            misspell(&mut first_route(pack).1.materials)
        }),
        ("event grant", |pack| {
            let (grant, material) = misspelled_grant();
            let mut events = pack.bundle.events.events.values_mut();
            events.next().expect("an event").effects.push(grant);
            material
        }),
        ("decision option grant", |pack| {
            let (grant, material) = misspelled_grant();
            decision_option(pack).effects.push(grant);
            material
        }),
    ];
    assert_faults_are_found(AuthoringCheck::Materials, &faults);
}
