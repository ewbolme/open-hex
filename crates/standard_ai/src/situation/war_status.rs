//! Whether the power is at war, and what other nations are to it: whom it may attack, which nations
//! it controls and which are friendly.

use std::collections::BTreeSet;

use fog_of_war::FowView;
use sim_core::{
    DiplomaticStatusView, MajorPowerId, NationId, can_attack_or_raid, can_share_friendly_access,
};

/// The enemies of one power.
#[derive(Debug)]
pub(crate) struct WarStatus {
    /// Nations that the power may attack or raid.
    attackable_nations: BTreeSet<NationId>,
}

impl WarStatus {
    /// Reads from the public diplomacy of `view` whom `power` may attack.
    pub(crate) fn read(view: &FowView, power: &MajorPowerId) -> Self {
        let major_powers = view.diplomacy.major_powers.keys();
        let minor_nations = view.diplomacy.minor_nations.keys();
        let nations = major_powers
            .map(major_nation)
            .chain(minor_nations.map(|id| NationId::Minor { id: id.clone() }));
        Self {
            // The nations come from the view's own lists, so the lookup fails only for a `power`
            // that the view does not know, and such a power may attack nobody.
            attackable_nations: nations
                .filter(|nation| can_attack_or_raid(view, power, nation).unwrap_or(false))
                .collect(),
        }
    }

    /// Tells whether the power is belligerent and has at least one nation to attack. The engine
    /// lets only a belligerent power attack, so the second condition includes the first.
    pub(crate) fn is_at_war(&self) -> bool {
        !self.attackable_nations.is_empty()
    }

    /// Tells whether the power may attack or raid `nation`.
    pub(crate) fn may_attack(&self, nation: &NationId) -> bool {
        self.attackable_nations.contains(nation)
    }
}

/// Tells whether `nation` is `power` itself or a minor nation it controls, and still in the game.
pub(crate) fn controls_nation(view: &FowView, power: &MajorPowerId, nation: &NationId) -> bool {
    view.nation_diplomatic_status(nation).is_some_and(|status| {
        status.spawned
            && !status.capitulated
            && status.controlling_major_power.as_ref() == Some(power)
    })
}

/// Tells whether `power` may use the land and ports of `nation`.
pub(crate) fn is_friendly(view: &FowView, power: &MajorPowerId, nation: &NationId) -> bool {
    // A nation that the view's diplomacy does not know has granted no access.
    can_share_friendly_access(view, power, nation).unwrap_or(false)
}

/// Names a major power as a nation.
pub(crate) fn major_nation(power: &MajorPowerId) -> NationId {
    NationId::Major { id: power.clone() }
}
