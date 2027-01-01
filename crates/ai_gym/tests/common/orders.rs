//! Steps of a scripted power turn.

use sim_core::{
    AirDirectiveKind, CampaignAction, CommandableEntityRef, EconomyAction, GroundAction, HexCoord,
    NavalAirAction, RefitEntityRef, SafeI64, TurnAction,
};
use turn_engine::ReplayStep;

use super::catalog::INFANTRY;
use super::scenario::{major, slug, theater};

/// Wraps a ground action.
fn ground(action: GroundAction) -> ReplayStep {
    ReplayStep::Action(TurnAction::Ground { action })
}

/// Wraps an economy action.
fn economy(action: EconomyAction) -> ReplayStep {
    ReplayStep::Action(TurnAction::Economy { action })
}

/// Moves a ground unit along `path`.
pub fn march(unit: &str, path: &[HexCoord]) -> ReplayStep {
    ground(GroundAction::MoveUnit {
        unit_id: slug(unit),
        path: path.to_vec(),
    })
}

/// Attacks the unit on a neighbouring hex.
pub fn attack(unit: &str, target_hex: HexCoord) -> ReplayStep {
    ground(GroundAction::AttackHex {
        attacker_id: slug(unit),
        target_hex,
    })
}

/// Lets a ground unit dig in.
pub fn entrench(unit: &str) -> ReplayStep {
    ground(GroundAction::EntrenchUnit {
        unit_id: slug(unit),
    })
}

/// Reinforces a damaged ground unit.
pub fn reinforce(unit: &str) -> ReplayStep {
    economy(EconomyAction::ReinforceGroundUnit {
        unit_id: slug(unit),
    })
}

/// Orders one infantry unit for `power` at `target_hex`.
pub fn order_infantry(power: &str, target_hex: HexCoord) -> ReplayStep {
    economy(EconomyAction::QueueProduction {
        unit_type_id: slug(INFANTRY),
        target_hex,
        command_node_id: slug(&theater(power)),
        owner_nation: major(power),
    })
}

/// Accepts the decision `event`.
pub fn accept(event: &str) -> ReplayStep {
    ReplayStep::Action(TurnAction::Campaign {
        action: CampaignAction::RespondDecision {
            event_id: slug(event),
            option_id: slug("accept"),
        },
    })
}

/// Sends a wing on close air support over `target_hex` and the hexes around it.
pub fn support_from_the_air(wing: &str, target_hex: HexCoord, radius_hexes: u8) -> ReplayStep {
    fly(
        wing,
        AirDirectiveKind::CloseAirSupport,
        target_hex,
        radius_hexes,
    )
}

/// Sends a wing on a mission over `target_hex` and the hexes around it.
pub fn fly(
    wing: &str,
    directive: AirDirectiveKind,
    target_hex: HexCoord,
    radius_hexes: u8,
) -> ReplayStep {
    ReplayStep::Action(TurnAction::NavalAir {
        action: NavalAirAction::SetAirDirective {
            air_wing_id: slug(wing),
            directive,
            target_hex,
            radius_hexes,
        },
    })
}

/// Loads a ground unit on the task force `convoy`.
pub fn embark(unit: &str) -> ReplayStep {
    ReplayStep::Action(TurnAction::NavalAir {
        action: NavalAirAction::EmbarkGroundUnit {
            unit_id: slug(unit),
            task_force_id: slug("convoy"),
        },
    })
}

/// Unloads a ground unit from the task force `convoy`.
pub fn disembark(unit: &str, target_hex: HexCoord) -> ReplayStep {
    ReplayStep::Action(TurnAction::NavalAir {
        action: NavalAirAction::DisembarkGroundUnit {
            unit_id: slug(unit),
            task_force_id: slug("convoy"),
            target_hex,
        },
    })
}

/// Lands a ground unit from the task force `convoy` on a hostile coast.
pub fn land_by_force(unit: &str, target_hex: HexCoord) -> ReplayStep {
    ReplayStep::Action(TurnAction::NavalAir {
        action: NavalAirAction::AmphibiousAssault {
            unit_id: slug(unit),
            task_force_id: slug("convoy"),
            target_hex,
        },
    })
}

/// Puts a ground unit under the command node `node`.
pub fn reassign(unit: &str, node: &str) -> ReplayStep {
    ground(GroundAction::ReassignCommand {
        target: CommandableEntityRef::GroundUnit { id: slug(unit) },
        new_command_node_id: slug(node),
    })
}

/// Brings a ground unit to the latest technology.
pub fn refit(unit: &str) -> ReplayStep {
    economy(EconomyAction::RefitEntity {
        target: RefitEntityRef::GroundUnit { id: slug(unit) },
    })
}

/// Spends industrial capacity on a technology.
pub fn research(track: &str, capacity: i64) -> ReplayStep {
    economy(EconomyAction::InvestResearch {
        tech_track_id: slug(track),
        ic_spend: SafeI64::new(capacity).expect("fixture: a small amount"),
    })
}
