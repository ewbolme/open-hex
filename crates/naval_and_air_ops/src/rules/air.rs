//! Rules of rebasing and air missions.

use fog_of_war::ValidationErrorCode;
use ground_and_supply::attack_fuel_cost;
use sim_core::{AirDirectiveKind, AirWingId, HexCoord, HexId, hex_distance};

use super::{
    RuleBreach, RuleResult, acting_air_wing, has_friendly_owner, on_map, require_fuel,
    require_land, require_no_storm,
};
use crate::diplomacy::is_hostile;
use crate::facts::RuleFacts;
use crate::{FERRY_RANGE_MULTIPLIER, MAX_AIR_DIRECTIVE_RADIUS_HEXES};

/// Checks `RebaseAirWing`: a different friendly airfield within the ferry range, and fuel.
pub(super) fn check_rebase(
    facts: &impl RuleFacts,
    air_wing_id: &AirWingId,
    target_airfield_hex: HexCoord,
) -> RuleResult {
    let wing = acting_air_wing(facts, air_wing_id, true)?;
    let target = on_map(facts, target_airfield_hex)?;
    let scenario = facts.scenario();
    let target_static = scenario.static_hex(target)?;
    let stats = scenario.effective_air_stats(&wing.unit_type_id, wing.refit_tier)?;
    let ferry_range = u32::from(stats.range_hexes).saturating_mul(FERRY_RANGE_MULTIPLIER);
    let is_valid_airfield = target_airfield_hex != wing.airfield_hex
        && !target_static.terrain.is_sea()
        && target_static.airfield_level > 0
        && has_friendly_owner(facts, target)
        && hex_distance(wing.airfield_hex, target_airfield_hex) <= ferry_range;
    if !is_valid_airfield {
        return Err(RuleBreach::new(
            ValidationErrorCode::InvalidTarget,
            "the target is not another friendly airfield within ferry range",
        ));
    }
    require_fuel(facts, attack_fuel_cost(stats.fuel_use))
}

/// Requires a target owned by a nation at war with the active power, for the missions that
/// damage a hex.
fn require_hostile_target(
    facts: &impl RuleFacts,
    directive: AirDirectiveKind,
    target: HexId,
) -> RuleResult {
    let needs_hostile_owner = matches!(
        directive,
        AirDirectiveKind::Interdiction | AirDirectiveKind::StrategicBombing
    );
    let has_hostile_owner = facts
        .hex_owner(target)
        .is_some_and(|owner| is_hostile(facts, facts.active_power(), &owner));
    if needs_hostile_owner && !has_hostile_owner {
        Err(RuleBreach::new(
            ValidationErrorCode::BelligerentRequired,
            "the owner of the target is not at war with the active power",
        ))
    } else {
        Ok(())
    }
}

/// Checks `SetAirDirective`. `StandDown` needs only a controlled wing, spent or not. Any other
/// mission needs an unspent wing, a target in range with a permitted radius, no storm at the
/// airfield or target, land for missions against the ground, a hostile owner for interdiction
/// and bombing, and fuel.
pub(super) fn check_directive(
    facts: &impl RuleFacts,
    air_wing_id: &AirWingId,
    directive: AirDirectiveKind,
    target_hex: HexCoord,
    radius_hexes: u8,
) -> RuleResult {
    let is_stand_down = directive == AirDirectiveKind::StandDown;
    let wing = acting_air_wing(facts, air_wing_id, !is_stand_down)?;
    if is_stand_down {
        return Ok(());
    }
    let target = on_map(facts, target_hex)?;
    let airfield = on_map(facts, wing.airfield_hex)?;
    let strikes_land = matches!(
        directive,
        AirDirectiveKind::CloseAirSupport
            | AirDirectiveKind::Interdiction
            | AirDirectiveKind::StrategicBombing
    );
    if strikes_land {
        require_land(facts, target)?;
    }
    let scenario = facts.scenario();
    let is_in_range =
        scenario.is_hex_in_airfield_range(airfield, target, &wing.unit_type_id, wing.refit_tier)?;
    if !is_in_range || radius_hexes > MAX_AIR_DIRECTIVE_RADIUS_HEXES {
        return Err(RuleBreach::new(
            ValidationErrorCode::InvalidTarget,
            "the mission is out of range or its radius is too large",
        ));
    }
    require_no_storm(facts, airfield, target)?;
    require_hostile_target(facts, directive, target)?;
    let stats = scenario.effective_air_stats(&wing.unit_type_id, wing.refit_tier)?;
    require_fuel(facts, i64::from(stats.fuel_use))
}
