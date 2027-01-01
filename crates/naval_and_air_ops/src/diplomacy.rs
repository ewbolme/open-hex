//! Who controls, befriends and fights whom, read from any diplomatic view (design section 2.1
//! terms).

use sim_core::{
    DiplomaticStatusView, MajorPowerId, NationId, PlayableSide, SideDef, SideId, StaticScenario,
    can_attack_or_raid, can_share_friendly_access,
};

/// Stance of a power towards the owner of a force or hex.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stance {
    /// The power may fire on, raid or bomb the owner.
    Hostile,
    /// The power may use the owner's bases and coasts.
    Friendly,
    /// Neither; this includes a pre-war power on the same side.
    Neutral,
}

/// Returns `true` when `nation` is spawned and has not capitulated.
pub(crate) fn is_active_nation(diplomacy: &impl DiplomaticStatusView, nation: &NationId) -> bool {
    diplomacy
        .nation_diplomatic_status(nation)
        .is_some_and(|status| status.spawned && !status.capitulated)
}

/// Returns the major power that commands `nation`: the power itself, or a minor's controller.
pub(crate) fn controlling_power(
    diplomacy: &impl DiplomaticStatusView,
    nation: &NationId,
) -> Option<MajorPowerId> {
    diplomacy
        .nation_diplomatic_status(nation)
        .and_then(|status| status.controlling_major_power)
}

/// Returns `true` when `nation` is `power` itself or an active minor nation that it controls.
pub(crate) fn is_controlled_by(
    diplomacy: &impl DiplomaticStatusView,
    nation: &NationId,
    power: &MajorPowerId,
) -> bool {
    is_active_nation(diplomacy, nation)
        && controlling_power(diplomacy, nation).as_ref() == Some(power)
}

/// Returns `true` when `power` may attack forces and territory of `owner`.
pub(crate) fn is_hostile(
    diplomacy: &impl DiplomaticStatusView,
    power: &MajorPowerId,
    owner: &NationId,
) -> bool {
    can_attack_or_raid(diplomacy, power, owner).unwrap_or(false)
}

/// Returns `true` when a ground unit of `owner` is fought by a landing of `power`: the owner is
/// hostile and its controlling power is active, which `ground_and_supply` requires of a defender.
pub(crate) fn can_be_fought(
    diplomacy: &impl DiplomaticStatusView,
    power: &MajorPowerId,
    owner: &NationId,
) -> bool {
    let has_active_controller = controlling_power(diplomacy, owner)
        .is_some_and(|controller| is_active_nation(diplomacy, &NationId::Major { id: controller }));
    is_hostile(diplomacy, power, owner) && has_active_controller
}

/// Returns `true` when `power` may use bases and coasts of `owner`.
pub(crate) fn is_friendly(
    diplomacy: &impl DiplomaticStatusView,
    power: &MajorPowerId,
    owner: &NationId,
) -> bool {
    can_share_friendly_access(diplomacy, power, owner).unwrap_or(false)
}

/// Classifies `owner` as hostile, friendly or neutral to `power`.
pub(crate) fn stance(
    diplomacy: &impl DiplomaticStatusView,
    power: &MajorPowerId,
    owner: &NationId,
) -> Stance {
    if is_hostile(diplomacy, power, owner) {
        Stance::Hostile
    } else if is_friendly(diplomacy, power, owner) {
        Stance::Friendly
    } else {
        Stance::Neutral
    }
}

/// Returns the side that `nation` belongs to.
pub(crate) fn side_of_nation(
    diplomacy: &impl DiplomaticStatusView,
    nation: &NationId,
) -> Option<SideId> {
    diplomacy
        .nation_diplomatic_status(nation)
        .map(|status| status.side_id)
}

/// Returns the identifier of a playable side as the scenario declares it.
pub(crate) fn side_id_of(scenario: &StaticScenario, playable_side: PlayableSide) -> Option<SideId> {
    scenario.sides().iter().find_map(|(side_id, definition)| {
        matches!(definition, SideDef::Playable { side } if *side == playable_side)
            .then(|| side_id.clone())
    })
}

/// Returns the playable side that opposes `playable_side`.
pub(crate) const fn opposing_side(playable_side: PlayableSide) -> PlayableSide {
    match playable_side {
        PlayableSide::Allies => PlayableSide::Axis,
        PlayableSide::Axis => PlayableSide::Allies,
    }
}
