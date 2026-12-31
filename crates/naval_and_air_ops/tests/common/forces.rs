//! Test access to world state: placement of forces, direct changes through `sim_core` mutators,
//! readers for the values that tests compare, and a check for a call's only combat report.

use fog_of_war::{CombatDomain, RawCombatReport};
use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, ActiveConvoyMissionKind, AirWingState,
    CombatSupportInput, ConvoyMissionAssignment, FixedAttachmentState, GroundUnitLocation,
    GroundUnitState, HexCoord, HexId, PlayableSide, PortShipState, ShipRecord, TaskForceState,
    VeterancyXp, WeatherState, WorldState,
};

use super::scenario::{DOVER, EMDEN, GERMAN_BEACH, KIEL, RAIDED_ROUTE, at, hex, nation, slug};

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
pub fn place_wing(
    world: &mut WorldState,
    wing: &str,
    wing_type: &str,
    owner: &str,
    airfield: HexCoord,
) {
    world
        .add_air_wing(
            slug(wing),
            AirWingState {
                unit_type_id: slug(wing_type),
                owner_nation: nation(owner),
                command_node_id: slug(&theater(owner)),
                airfield_hex: hex(airfield),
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

/// Places the German fighter wing `jagd_1` in Kiel, covering the German beach.
pub fn place_interceptor(world: &mut WorldState) {
    let fighter = ("jagd_1", "fighter", "germany", KIEL);
    let cover = ActiveAirDirectiveKind::AirSuperiority;
    place_wing_on_mission(world, fighter, cover, (GERMAN_BEACH, 1));
}

/// Places a UK bomber wing in Dover that supports attacks on the German beach alone.
pub fn place_beach_support(world: &mut WorldState, wing: &str) {
    let bomber = (wing, "bomber", "uk", DOVER);
    let mission = ActiveAirDirectiveKind::CloseAirSupport;
    place_wing_on_mission(world, bomber, mission, (GERMAN_BEACH, 0));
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

/// Places the UK transport group `landing_force` at `sea_hex` with rested `marines` aboard.
pub fn place_landing_force(world: &mut WorldState, sea_hex: HexCoord, ships: &[(&str, &str)]) {
    place_task_force(world, "landing_force", "uk", sea_hex, ships);
    place_embarked_unit(world, "marines", "uk", "landing_force");
}

/// Places the pre-war USA's Task Force `americans` with the destroyer `reuben`.
pub fn place_neutral_destroyer(world: &mut WorldState, sea_hex: HexCoord) {
    place_task_force(
        world,
        "americans",
        "usa",
        sea_hex,
        &[("reuben", "destroyer")],
    );
}

/// Places the German Task Force `hunters` with the destroyer `z_1`.
pub fn place_german_destroyer(world: &mut WorldState, sea_hex: HexCoord) {
    place_task_force(
        world,
        "hunters",
        "germany",
        sea_hex,
        &[("z_1", "destroyer")],
    );
}

/// Places the German Task Force `wolfpack` with the submarine `u_1`.
pub fn place_german_submarine(world: &mut WorldState, sea_hex: HexCoord) {
    place_task_force(
        world,
        "wolfpack",
        "germany",
        sea_hex,
        &[("u_1", "submarine")],
    );
}

/// Builds a battery with an anti-aircraft and a coastal rating on `land_hex`.
pub fn place_battery(
    world: &mut WorldState,
    battery: &str,
    owner_power: &str,
    land_hex: HexCoord,
    (aa_rating, coastal_battery): (u16, u16),
) {
    world
        .add_fixed_attachment(FixedAttachmentState {
            id: slug(battery),
            owner_power: slug(owner_power),
            hex: hex(land_hex),
            fort_bonus: 0,
            aa_rating,
            coastal_battery,
        })
        .expect("place battery");
}

/// Gives the German beach two batteries that defend it, with 10 + 5 anti-aircraft and 12 + 8
/// coastal rating, and two that must not count: a UK battery there and a German one in Kiel.
pub fn place_mixed_batteries(world: &mut WorldState) {
    place_battery(world, "beach_battery_1", "germany", GERMAN_BEACH, (10, 12));
    place_battery(world, "beach_battery_2", "germany", GERMAN_BEACH, (5, 8));
    place_battery(world, "uk_battery", "uk", GERMAN_BEACH, (40, 40));
    place_battery(world, "kiel_battery", "germany", KIEL, (40, 40));
}

/// Leaves combat support for an attack on Emden set, as if it had not been cleared.
pub fn leave_stale_support(world: &mut WorldState) {
    world
        .set_combat_support(CombatSupportInput {
            target_hex: hex(EMDEN),
            attacker_side: PlayableSide::Allies,
            cas_attack_bonus_bps: 1_000,
            cas_defense_penalty_bps: 0,
            shore_bombardment_attack_bonus_bps: 0,
            shore_bombardment_defense_penalty_bps: 0,
            supporting_air_wings: [].into(),
            supporting_task_forces: [].into(),
        })
        .expect("leave stale support");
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

/// Places a Task Force with a mission on the raided route and one ship, `<task_force>_ship`.
pub fn place_convoy_force(
    world: &mut WorldState,
    (task_force, owner, ship_type): (&str, &str, &str),
    sea_hex: HexCoord,
    mission: ActiveConvoyMissionKind,
) {
    let ship = format!("{task_force}_ship");
    place_task_force(world, task_force, owner, sea_hex, &[(&ship, ship_type)]);
    assign_convoy_mission(world, task_force, RAIDED_ROUTE, mission);
}

/// Sets the hit points and experience of a ship at sea.
pub fn set_ship_hp_and_experience(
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

/// Sets the strength and experience of a wing.
pub fn set_wing_strength_and_experience(
    world: &mut WorldState,
    wing: &str,
    strength_bps: u16,
    experience: u32,
) {
    let veterancy = VeterancyXp::new(experience).expect("experience in range");
    world
        .set_air_wing_strength_and_xp(&slug(wing), strength_bps, veterancy, None, None)
        .expect("set wing strength");
}

/// Refits a full-strength wing to the first `hardware` tier.
pub fn refit_wing(world: &mut WorldState, wing: &str) {
    world
        .set_air_wing_strength_and_xp(&slug(wing), 10_000, VeterancyXp::ZERO, Some(1), None)
        .expect("refit wing");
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

/// Returns the location of a unit aboard the landing force.
pub fn aboard() -> GroundUnitLocation {
    GroundUnitLocation::Embarked {
        task_force_id: slug("landing_force"),
    }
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
