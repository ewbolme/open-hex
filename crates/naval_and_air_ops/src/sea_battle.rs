//! One naval engagement from plan to report: a naval attack, a meeting engagement or a convoy
//! fight (design sections 2.4, 2.5 and 2.8).

use fog_of_war::{CombatDomain, RawCombatReport};
use sim_core::{HexId, SideId, SimPhaseId, TaskForceId, WorldState};

use crate::error::{NavalAirError, map_sim_error};
use crate::exchange::DrawContext;
use crate::fleet::{Squadron, muster, plan_naval_exchange};
use crate::fleet_losses::commit_fleet;
use crate::reports::{ReportSide, engagement_report};

/// Where and how an engagement is fought.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SeaBattleSetting<'sides> {
    /// Random streams of the call.
    pub context: DrawContext,
    /// Phase that keys the draws.
    pub phase_id: SimPhaseId,
    /// Whether every ship fires (distance `0` or `1`) or only carriers (longer range).
    pub all_ships_fire: bool,
    /// Hex the report names.
    pub report_hex: HexId,
    /// Side of the attacking or raiding fleet.
    pub attacker_side: &'sides SideId,
    /// Side of the defending or escorting fleet.
    pub defender_side: &'sides SideId,
}

/// An engagement whose losses are drawn but not yet written.
#[derive(Debug, Clone)]
pub(crate) struct PlannedSeaBattle {
    /// Fleet that attacks or raids.
    pub attackers: Vec<Squadron>,
    /// Fleet that defends or escorts.
    pub defenders: Vec<Squadron>,
    /// Side of the attacking fleet.
    attacker_side: SideId,
    /// Side of the defending fleet.
    defender_side: SideId,
    /// Hex the report names.
    report_hex: HexId,
}

/// Draws the losses of both fleets without changing the world.
///
/// # Errors
///
/// Returns `PreconditionFailed` when a Task Force is missing, and `IntegerOverflow` or
/// `SimCoreError` when a total or a draw fails.
pub(crate) fn plan_sea_battle(
    world: &WorldState,
    setting: &SeaBattleSetting<'_>,
    mut attackers: Vec<Squadron>,
    defender_ids: &[TaskForceId],
) -> Result<PlannedSeaBattle, NavalAirError> {
    let mut defenders = muster(world, defender_ids)?;
    plan_naval_exchange(
        &setting.context,
        setting.phase_id,
        &mut attackers,
        &mut defenders,
        setting.all_ships_fire,
    )?;
    Ok(PlannedSeaBattle {
        attackers,
        defenders,
        attacker_side: setting.attacker_side.clone(),
        defender_side: setting.defender_side.clone(),
        report_hex: setting.report_hex,
    })
}

/// Writes the drawn losses, sinks ships at zero, grants experience and builds the report.
///
/// # Errors
///
/// Returns `SimCoreError` when a mutator rejects a write, which is an internal fault.
pub(crate) fn commit_sea_battle(
    world: &mut WorldState,
    battle: PlannedSeaBattle,
) -> Result<RawCombatReport, NavalAirError> {
    let report_hex = world.hex_coord(battle.report_hex).map_err(map_sim_error)?;
    let attacker = ReportSide::of(
        battle.attacker_side,
        commit_fleet(world, &battle.attackers, true)?,
    );
    let defender = ReportSide::of(
        battle.defender_side,
        commit_fleet(world, &battle.defenders, true)?,
    );
    Ok(engagement_report(
        world,
        CombatDomain::Naval,
        report_hex,
        attacker,
        defender,
        0,
    ))
}
