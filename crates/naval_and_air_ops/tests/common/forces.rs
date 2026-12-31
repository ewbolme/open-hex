//! Placement of forces and direct state changes through `sim_core` mutators.

use fog_of_war::{CombatDomain, RawCombatReport};
use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, ActiveConvoyMissionKind, AirWingState,
    ConvoyMissionAssignment, FixedAttachmentState, GroundUnitLocation, GroundUnitState, HexCoord,
    HexId, PortShipState, ShipRecord, TaskForceState, VeterancyXp, WeatherState, WorldState,
};

use super::scenario::{DOVER, at, hex, nation, slug};

/// Names the theater of the power that controls `owner`.
fn theater(owner: &str) -> String {
    let power = match owner {
        "canada" => "uk",
        "finland" => "germany",
        major_power => major_power,
    };
    format!("{power}_theater")
}

/// Docks a full-strength ship at `port_hex`, whoever owns the port.
pub fn dock_ship(world: &mut WorldState, ship: &str, ship_type: &str, owner: &str, port: HexCoord) {
    world
        .add_port_ship(
            slug(ship),
            PortShipState {
                unit_type_id: slug(ship_type),
                owner_nation: nation(owner),
                command_node_id: slug(&theater(owner)),
                port_hex: hex(port),
                hp_bps: 10_000,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
            },
        )
        .expect("dock ship");
}

/// Places a rested full-strength Task Force of `(ship, type)` pairs at `sea_hex`.
pub fn place_task_force(
    world: &mut WorldState,
    task_force: &str,
    owner: &str,
    sea_hex: HexCoord,
    ships: &[(&str, &str)],
) {
    let mut ship_ids = Vec::new();
    for (ship, ship_type) in ships {
        dock_ship(world, ship, ship_type, owner, DOVER);
        ship_ids.push(slug(ship));
    }
    world
        .assemble_task_force(
            slug(task_force),
            nation(owner),
            slug(&theater(owner)),
            hex(at(3, 2)),
            &ship_ids,
        )
        .expect("assemble task force");
    let movement_points = task_force_state(world, task_force).movement_points_remaining;
    world
        .move_task_force(&slug(task_force), hex(sea_hex), movement_points, false)
        .expect("move task force into place");
}

/// Places a rested full-strength air wing at `airfield`.
pub fn place_wing(world: &mut WorldState, wing: &str, wing_type: &str, owner: &str, at: HexCoord) {
    world
        .add_air_wing(
            slug(wing),
            AirWingState {
                unit_type_id: slug(wing_type),
                owner_nation: nation(owner),
                command_node_id: slug(&theater(owner)),
                airfield_hex: hex(at),
                strength_bps: 10_000,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
                directive: None,
                has_acted: false,
            },
        )
        .expect("place air wing");
}

/// Gives a wing a standing mission without spending fuel or its action.
pub fn assign_standing_mission(
    world: &mut WorldState,
    wing: &str,
    directive: ActiveAirDirectiveKind,
    target: HexCoord,
    radius_hexes: u8,
) {
    world
        .set_air_wing_directive(
            &slug(wing),
            Some(ActiveAirDirective {
                directive,
                target_hex: hex(target),
                radius_hexes,
            }),
            false,
        )
        .expect("assign standing mission");
}

/// Places a full-strength wing that already covers `target` with a standing mission.
pub fn place_wing_on_mission(
    world: &mut WorldState,
    (wing, wing_type, owner, airfield): (&str, &str, &str, HexCoord),
    directive: ActiveAirDirectiveKind,
    (target, radius_hexes): (HexCoord, u8),
) {
    place_wing(world, wing, wing_type, owner, airfield);
    assign_standing_mission(world, wing, directive, target, radius_hexes);
}

/// Places a rested full-strength marine division on land.
pub fn place_unit(world: &mut WorldState, unit: &str, owner: &str, land_hex: HexCoord) {
    world
        .spawn_ground_unit(
            slug(unit),
            GroundUnitState {
                unit_type_id: slug("marine_division"),
                owner_nation: nation(owner),
                command_node_id: slug(&theater(owner)),
                location: GroundUnitLocation::LandHex { hex: hex(land_hex) },
                strength_bps: 10_000,
                veterancy: VeterancyXp::ZERO,
                entrenchment: 0,
                movement_points_remaining: 4,
                has_acted: false,
                refit_tier: 0,
            },
        )
        .expect("place ground unit");
}

/// Places a rested marine division aboard `task_force`.
pub fn place_embarked_unit(world: &mut WorldState, unit: &str, owner: &str, task_force: &str) {
    place_unit(world, unit, owner, at(1, 1));
    world
        .embark_ground_unit(&slug(unit), &slug(task_force))
        .expect("embark ground unit");
}

/// Builds a battery with an anti-aircraft and a coastal rating on `land_hex`.
pub fn place_battery(
    world: &mut WorldState,
    owner_power: &str,
    land_hex: HexCoord,
    aa_rating: u16,
    coastal_battery: u16,
) {
    world
        .add_fixed_attachment(FixedAttachmentState {
            id: slug("battery"),
            owner_power: slug(owner_power),
            hex: hex(land_hex),
            fort_bonus: 0,
            aa_rating,
            coastal_battery,
        })
        .expect("place battery");
}

/// Assigns a convoy mission without spending fuel or the Task Force's action.
pub fn assign_convoy_mission(
    world: &mut WorldState,
    task_force: &str,
    route: &str,
    mission: ActiveConvoyMissionKind,
) {
    world
        .set_task_force_convoy_mission(
            &slug(task_force),
            Some(ConvoyMissionAssignment {
                route_id: slug(route),
                mission,
            }),
        )
        .expect("assign convoy mission");
}

/// Sets the hit points and experience of a ship at sea.
pub fn set_ship(
    world: &mut WorldState,
    task_force: &str,
    ship: &str,
    hp_bps: u16,
    experience: u32,
) {
    let veterancy = VeterancyXp::new(experience).expect("experience in range");
    world
        .set_task_force_ship_hp_and_xp(&slug(task_force), &slug(ship), hp_bps, veterancy, None)
        .expect("set ship strength");
}

/// Refits a ship at sea to the first `hardware` tier.
pub fn refit_ship(world: &mut WorldState, task_force: &str, ship: &str) {
    world
        .set_task_force_ship_hp_and_xp(
            &slug(task_force),
            &slug(ship),
            10_000,
            VeterancyXp::ZERO,
            Some(1),
        )
        .expect("refit ship");
}

/// Sets the strength of a wing and leaves it without experience.
pub fn set_wing_strength(world: &mut WorldState, wing: &str, strength_bps: u16) {
    world
        .set_air_wing_strength_and_xp(&slug(wing), strength_bps, VeterancyXp::ZERO, None, None)
        .expect("set wing strength");
}

/// Sets a power's fuel stockpile.
pub fn set_fuel(world: &mut WorldState, power: &str, fuel: i64) {
    let mut stockpile = world.economy().stockpiles[power].clone();
    stockpile.fuel = fuel;
    world
        .set_power_economy(&slug(power), stockpile)
        .expect("set fuel");
}

/// Sets the weather of one zone.
pub fn set_weather(world: &mut WorldState, zone: &str, weather: WeatherState) {
    world
        .set_weather_zone_state(&slug(zone), weather)
        .expect("set weather");
}

/// Hands a land hex to another nation without any capture effects.
pub fn set_owner(world: &mut WorldState, land_hex: HexCoord, owner: &str) {
    world
        .set_hex_owner(hex(land_hex), Some(nation(owner)))
        .expect("set hex owner");
}

/// Capitulates a nation.
pub fn capitulate(world: &mut WorldState, nation_slug: &str) {
    world
        .capitulate_nation(&nation(nation_slug))
        .expect("capitulate nation");
}

/// Returns a power's fuel stockpile.
pub fn fuel(world: &WorldState, power: &str) -> i64 {
    world.economy().stockpiles[power].fuel
}

/// Returns a Task Force that must still exist.
pub fn task_force_state<'a>(world: &'a WorldState, task_force: &str) -> &'a TaskForceState {
    &world.entities().task_forces[task_force]
}

/// Returns `(movement points, has_acted)` of a Task Force.
pub fn readiness(world: &WorldState, task_force: &str) -> (u8, bool) {
    let state = task_force_state(world, task_force);
    (state.movement_points_remaining, state.has_acted)
}

/// Returns a ship that must still sail in `task_force`.
pub fn ship_at_sea<'a>(world: &'a WorldState, task_force: &str, ship: &str) -> &'a ShipRecord {
    &task_force_state(world, task_force).ships[ship]
}

/// Returns an air wing that must still exist.
pub fn wing_state<'a>(world: &'a WorldState, wing: &str) -> &'a AirWingState {
    &world.entities().air_wings[wing]
}

/// Returns a ground unit that must still exist.
pub fn unit_state<'a>(world: &'a WorldState, unit: &str) -> &'a GroundUnitState {
    &world.entities().ground_units[unit]
}

/// Lists the hexes transiently revealed to `side` in ascending order.
pub fn revealed_hexes(world: &WorldState, side: &str) -> Vec<HexId> {
    world
        .transient_reveals()
        .get(side)
        .map(|hexes| hexes.iter().copied().collect())
        .unwrap_or_default()
}

/// Returns the only report of a call and checks its domain and hex.
pub fn only_report(
    reports: &[RawCombatReport],
    domain: CombatDomain,
    report_hex: HexCoord,
) -> &RawCombatReport {
    assert_eq!(reports.len(), 1, "exactly one combat report");
    assert_eq!((reports[0].domain, reports[0].hex), (domain, report_hex));
    &reports[0]
}

/// Returns the air interdiction of a land hex.
pub fn air_interdiction(world: &WorldState, land_hex: HexCoord) -> u16 {
    world
        .hex_dynamic(hex(land_hex))
        .expect("hex in bounds")
        .air_interdiction
}

/// Returns the infrastructure damage of a land hex.
pub fn infra_damage(world: &WorldState, land_hex: HexCoord) -> u16 {
    world
        .hex_dynamic(hex(land_hex))
        .expect("hex in bounds")
        .infra_damage
}

/// Returns a route's interdiction, or `None` when it was never written.
pub fn route_interdiction(world: &WorldState, route: &str) -> Option<u16> {
    world.economy().convoy_interdiction_bps.get(route).copied()
}
