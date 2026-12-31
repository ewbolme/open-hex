//! Pure trusted-host evaluator over all 10 [`ConditionExpr`] variants with full-AST
//! pre-validation and 1-based depth bounding (`G-4`, `INV-1`, `INV-2`).

use sim_core::{BPS_SCALE, ConditionExpr, HexCoord, MinorNationId, NationId, SideId, WorldState};

use crate::MAX_CONDITION_DEPTH;
use crate::calendar::{campaign_date_for_turn, validate_proleptic_gregorian_date};
use crate::diplomacy::{nation_status_or_error, resolve_playable_side};
use crate::error::{CampaignError, CampaignErrorCode, map_sim_error};
use crate::hex_transfer::resolve_hex_owner;

/// Pure trusted-host evaluator over all 10 [`ConditionExpr`] variants with full-AST validation
/// and `MAX_CONDITION_DEPTH` enforcement.
///
/// Must be invoked strictly by authoritative host/engine code holding `&WorldState` because
/// `ConditionExpr::DecisionFlagSet` reads host-private `decision_flags` (`CINV-2`).
///
/// # Errors
///
/// Returns [`CampaignErrorCode::PreconditionFailed`] on malformed ASTs, excessive nesting depth,
/// unknown IDs, invalid flag keys, or out-of-range bounds; [`CampaignErrorCode::InvalidCalendar`]
/// or [`CampaignErrorCode::IntegerOverflow`] on invalid Gregorian dates or calendar overflow.
pub fn evaluate_condition(
    world: &WorldState,
    condition: &ConditionExpr,
) -> Result<bool, CampaignError> {
    validate_condition_tree(world, condition, 1)?;
    evaluate_validated_condition(world, condition)
}

/// Validates the entire depth-bounded [`ConditionExpr`] tree before any short-circuit evaluation.
pub(crate) fn validate_condition_tree(
    world: &WorldState,
    condition: &ConditionExpr,
    depth: usize,
) -> Result<(), CampaignError> {
    if depth > MAX_CONDITION_DEPTH {
        return Err(CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "condition tree exceeded MAX_CONDITION_DEPTH",
        ));
    }

    match condition {
        ConditionExpr::All { conditions } | ConditionExpr::Any { conditions } => {
            if conditions.is_empty() {
                return Err(CampaignError::new(
                    CampaignErrorCode::PreconditionFailed,
                    "composite condition list must not be empty",
                ));
            }
            for child in conditions {
                validate_condition_tree(world, child, depth + 1)?;
            }
            Ok(())
        }
        ConditionExpr::Not { condition: child } => validate_condition_tree(world, child, depth + 1),
        ConditionExpr::TurnAtLeast { turn } => validate_turn_at_least(*turn),
        ConditionExpr::DateAtLeast { year, month, day } => {
            validate_proleptic_gregorian_date(*year, *month, *day)
        }
        ConditionExpr::HexControlledBy { hex, side } => {
            validate_hex_controlled_by_condition(world, *hex, side)
        }
        ConditionExpr::NationBelligerent { nation }
        | ConditionExpr::NationCapitulated { nation } => validate_known_nation(world, nation),
        ConditionExpr::DecisionFlagSet { flag } => validate_decision_flag_key(flag),
        ConditionExpr::AlignmentAtLeast {
            minor_nation,
            threshold_bps,
            ..
        } => validate_alignment_condition(world, minor_nation, *threshold_bps),
    }
}

/// Validates `HexControlledBy` bounds and side registration.
fn validate_hex_controlled_by_condition(
    world: &WorldState,
    hex: HexCoord,
    side: &SideId,
) -> Result<(), CampaignError> {
    let scenario = world.static_scenario();
    scenario.hex_id(hex).map_err(|_| {
        CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "condition references out-of-bounds hex coordinate",
        )
    })?;
    if !scenario.sides().contains_key(side) {
        return Err(CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "condition references unknown side identifier",
        ));
    }
    Ok(())
}

/// Validates `DecisionFlagSet` key syntax against `scenario_schema::is_valid_key_string`.
fn validate_decision_flag_key(flag: &str) -> Result<(), CampaignError> {
    if !scenario_schema::is_valid_key_string(flag) {
        return Err(CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "condition references invalid decision flag key",
        ));
    }
    Ok(())
}

/// Validates `AlignmentAtLeast` minor registration and basis-point threshold bounds.
fn validate_alignment_condition(
    world: &WorldState,
    minor_nation: &MinorNationId,
    threshold_bps: u16,
) -> Result<(), CampaignError> {
    if !world
        .static_scenario()
        .minor_nation_defs()
        .contains_key(minor_nation)
    {
        return Err(CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "condition references unknown minor nation identifier",
        ));
    }
    if threshold_bps > BPS_SCALE {
        return Err(CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "alignment threshold_bps exceeds BPS_SCALE",
        ));
    }
    Ok(())
}

/// Validates that `TurnAtLeast.turn` is at least 1.
fn validate_turn_at_least(turn: u32) -> Result<(), CampaignError> {
    if turn == 0 {
        return Err(CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "TurnAtLeast condition requires turn >= 1",
        ));
    }
    Ok(())
}

/// Validates that `nation` exists in the immutable scenario faction registries.
fn validate_known_nation(world: &WorldState, nation: &NationId) -> Result<(), CampaignError> {
    let scenario = world.static_scenario();
    let known = match nation {
        NationId::Major { id } => scenario.major_power_defs().contains_key(id),
        NationId::Minor { id } => scenario.minor_nation_defs().contains_key(id),
    };
    if !known {
        return Err(CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "condition references unknown nation identifier",
        ));
    }
    Ok(())
}

/// Evaluates a pre-validated [`ConditionExpr`] with short-circuiting boolean combinators.
fn evaluate_validated_condition(
    world: &WorldState,
    condition: &ConditionExpr,
) -> Result<bool, CampaignError> {
    match condition {
        ConditionExpr::All { conditions } => {
            for child in conditions {
                if !evaluate_validated_condition(world, child)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        ConditionExpr::Any { conditions } => {
            for child in conditions {
                if evaluate_validated_condition(world, child)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        ConditionExpr::Not { condition: child } => Ok(!evaluate_validated_condition(world, child)?),
        ConditionExpr::TurnAtLeast { turn } => Ok(world.turn_meta().turn >= *turn),
        ConditionExpr::DateAtLeast { year, month, day } => {
            let current_date = campaign_date_for_turn(
                &world.static_scenario().meta().calendar,
                world.turn_meta().turn,
            )?;
            Ok((current_date.year, current_date.month, current_date.day) >= (*year, *month, *day))
        }
        ConditionExpr::HexControlledBy { hex, side } => {
            evaluate_hex_controlled_by(world, *hex, side)
        }
        ConditionExpr::NationBelligerent { nation } => {
            let status = nation_status_or_error(world, nation)?;
            Ok(status.spawned && status.belligerent)
        }
        ConditionExpr::NationCapitulated { nation } => {
            let status = nation_status_or_error(world, nation)?;
            Ok(status.spawned && status.capitulated)
        }
        ConditionExpr::DecisionFlagSet { flag } => Ok(world
            .diplomacy_weather()
            .decision_flags
            .get(flag)
            .copied()
            .unwrap_or(false)),
        ConditionExpr::AlignmentAtLeast {
            minor_nation,
            side,
            threshold_bps,
        } => evaluate_alignment_at_least(world, minor_nation, *side, *threshold_bps),
    }
}

/// Evaluates `ConditionExpr::HexControlledBy`, returning `Ok(false)` for unowned or sea hexes.
fn evaluate_hex_controlled_by(
    world: &WorldState,
    hex: HexCoord,
    side: &SideId,
) -> Result<bool, CampaignError> {
    let hex_id = world.static_scenario().hex_id(hex).map_err(map_sim_error)?;
    let Some(owner_nation) = resolve_hex_owner(world, hex_id)? else {
        return Ok(false);
    };
    let status = nation_status_or_error(world, &owner_nation)?;
    Ok(status.spawned && !status.capitulated && &status.side_id == side)
}

/// Evaluates `ConditionExpr::AlignmentAtLeast` across unspawned, aligned, and unaligned minors.
fn evaluate_alignment_at_least(
    world: &WorldState,
    minor_nation: &MinorNationId,
    side: sim_core::PlayableSide,
    threshold_bps: u16,
) -> Result<bool, CampaignError> {
    let minor = world
        .diplomacy_weather()
        .minor_nations
        .get(minor_nation)
        .ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::PreconditionFailed,
                "minor nation missing from runtime diplomacy state",
            )
        })?;
    if !minor.spawned || minor.capitulated {
        return Ok(false);
    }
    if minor.controlling_major_power.is_some() {
        return Ok(resolve_playable_side(world.static_scenario(), &minor.side_id) == Some(side));
    }
    Ok(threshold_bps == 0
        || minor
            .alignment
            .as_ref()
            .is_some_and(|alignment| alignment.side == side && alignment.bps >= threshold_bps))
}
