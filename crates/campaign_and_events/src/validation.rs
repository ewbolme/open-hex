//! Read-only Fog-of-War-safe [`CampaignActionValidator`] achieving exact guard and domain
//! validation precedence (`G-2`, `INV-2`, `INV-3`).

use fog_of_war::{
    DomainActionValidator, MajorPowerPublicView, ValidationError, ValidationErrorCode,
    ValidationView,
};
use sim_core::{
    CampaignAction, DecisionOptionId, EventId, MajorPowerId, MinorNationId, NationId, SafeI64,
    StaticScenario, TurnAction,
};

use crate::diplomacy::{opposing_side, resolve_playable_side};
use crate::effect_validation::validate_static_effects;

/// Read-only Fog-of-War-safe validator for [`CampaignAction`] payloads mounted via
/// `fog_of_war::CompositeActionValidator::with_campaign`.
#[derive(Debug, Clone, Copy, Default)]
pub struct CampaignActionValidator;

impl DomainActionValidator for CampaignActionValidator {
    /// Validates `action` strictly against allowlisted `view` and immutable `scenario` in
    /// canonical precedence order:
    /// `MatchEnded -> NotActivePower -> DomainNotSupported -> InvalidTarget -> RuleViolation ->
    /// NotOwnedByActivePower -> InsufficientResources`.
    ///
    /// # Errors
    ///
    /// Returns a strictly non-reflecting [`ValidationError`] if any guard or precondition fails.
    fn validate(
        &self,
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        action: &TurnAction,
    ) -> Result<(), ValidationError> {
        if view.victor().is_some() {
            return Err(ValidationError::new(
                ValidationErrorCode::MatchEnded,
                "campaign actions are forbidden after a victor is declared",
            ));
        }

        let active_power_view = view.major_power_view(view.active_power());
        let Some(active_power) = active_power_view
            .filter(|power| !power.capitulated && &power.side_id == view.viewing_side())
        else {
            return Err(ValidationError::new(
                ValidationErrorCode::NotActivePower,
                "active major power is missing, capitulated, or outside viewing side",
            ));
        };

        let TurnAction::Campaign {
            action: campaign_action,
        } = action
        else {
            return Err(ValidationError::new(
                ValidationErrorCode::DomainNotSupported,
                "CampaignActionValidator handles TurnAction::Campaign variants only",
            ));
        };

        match campaign_action {
            CampaignAction::DeclareWar { target } => {
                validate_declare_war(view, scenario, &active_power, target)
            }
            CampaignAction::InfluenceMinor {
                minor_nation_id,
                ic_spend,
            } => validate_influence_minor(view, scenario, minor_nation_id, *ic_spend),
            CampaignAction::RespondDecision {
                event_id,
                option_id,
            } => validate_respond_decision(view, scenario, event_id, option_id),
        }
    }
}

/// Validates `CampaignAction::DeclareWar` strictly against `ValidationView` and `StaticScenario`.
fn validate_declare_war(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerPublicView,
    target: &NationId,
) -> Result<(), ValidationError> {
    match target {
        NationId::Major { id } => validate_declare_war_major(view, active_power, id),
        NationId::Minor { id } => validate_declare_war_minor(view, scenario, active_power, id),
    }
}

/// Validates `CampaignAction::DeclareWar` targeting a major power.
fn validate_declare_war_major(
    view: &ValidationView<'_>,
    active_power: &MajorPowerPublicView,
    target_major_id: &MajorPowerId,
) -> Result<(), ValidationError> {
    let Some(target_power) = view.major_power_view(target_major_id) else {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "war target major power does not exist",
        ));
    };
    if target_power.side_id == active_power.side_id {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "cannot declare war on a same-side major power",
        ));
    }
    if target_power.capitulated {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "cannot declare war on a capitulated major power",
        ));
    }
    if active_power.belligerent && target_power.belligerent {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "active power and target major power are already mutually at war",
        ));
    }
    Ok(())
}

/// Validates `CampaignAction::DeclareWar` targeting an aligned or unaligned minor nation.
fn validate_declare_war_minor(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    active_power: &MajorPowerPublicView,
    target_minor_id: &MinorNationId,
) -> Result<(), ValidationError> {
    let Some(target_minor) = view.minor_nation_view(target_minor_id) else {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "war target minor nation does not exist",
        ));
    };
    if target_minor.side_id == active_power.side_id {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "cannot declare war on a same-side minor nation",
        ));
    }
    if !target_minor.spawned || target_minor.capitulated {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "cannot declare war on an unspawned or capitulated minor nation",
        ));
    }
    if let Some(controller_id) = &target_minor.controlling_major_power {
        let controller_active = view
            .major_power_view(controller_id)
            .is_some_and(|controller| !controller.capitulated);
        if !controller_active {
            return Err(ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "cannot declare war on an aligned minor whose controlling power capitulated",
            ));
        }
        if active_power.belligerent && target_minor.belligerent {
            return Err(ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "active power and target minor nation are already mutually at war",
            ));
        }
        return Ok(());
    }

    let Some(active_playable_side) = resolve_playable_side(scenario, &active_power.side_id) else {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "active power side is not a playable side",
        ));
    };
    let enemy_side = opposing_side(active_playable_side);
    let has_surviving_opposing_major = scenario.major_power_defs().keys().any(|power_id| {
        view.major_power_view(power_id).is_some_and(|power| {
            !power.capitulated
                && resolve_playable_side(scenario, &power.side_id) == Some(enemy_side)
        })
    });
    if !has_surviving_opposing_major {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "cannot declare war on an unaligned neutral when zero opposing majors survive",
        ));
    }
    Ok(())
}

/// Validates `CampaignAction::InfluenceMinor` strictly against `ValidationView` and `StaticScenario`.
fn validate_influence_minor(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    minor_nation_id: &MinorNationId,
    ic_spend: SafeI64,
) -> Result<(), ValidationError> {
    let (Some(minor_def), Some(minor_view)) = (
        scenario.minor_nation_defs().get(minor_nation_id),
        view.minor_nation_view(minor_nation_id),
    ) else {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "target minor nation does not exist",
        ));
    };

    if !minor_view.spawned
        || minor_view.capitulated
        || minor_def.spawnable_midgame
        || minor_view.controlling_major_power.is_some()
    {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "InfluenceMinor requires a spawned, non-spawnable, unaligned, active minor nation",
        ));
    }

    let spend_amount = ic_spend.get();
    if spend_amount < 1 {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "InfluenceMinor requires positive ic_spend >= 1",
        ));
    }

    let available_ic = view.available_ic(view.active_power()).unwrap_or(0);
    if available_ic < spend_amount {
        return Err(ValidationError::new(
            ValidationErrorCode::InsufficientResources,
            "active power has insufficient available IC for InfluenceMinor",
        ));
    }
    Ok(())
}

/// Validates `CampaignAction::RespondDecision` strictly against `ValidationView` and `StaticScenario`.
fn validate_respond_decision(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    event_id: &EventId,
    option_id: &DecisionOptionId,
) -> Result<(), ValidationError> {
    let Some(event_def) = scenario.events().events.get(event_id) else {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "campaign decision event does not exist",
        ));
    };
    let Some(prompt) = &event_def.decision_prompt else {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "campaign event has no decision prompt",
        ));
    };
    let Some(option_def) = prompt.options.get(option_id) else {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "decision option does not exist for campaign event",
        ));
    };

    match view.pending_decision_owner(event_id) {
        None => {
            return Err(ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "campaign decision is not pending",
            ));
        }
        Some(owner) if owner != view.active_power() => {
            return Err(ValidationError::new(
                ValidationErrorCode::NotOwnedByActivePower,
                "pending campaign decision belongs to another power on this side",
            ));
        }
        Some(_) => {}
    }

    validate_static_effects(scenario, &option_def.effects).map_err(|_| {
        ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "decision option contains invalid static campaign effects",
        )
    })
}
