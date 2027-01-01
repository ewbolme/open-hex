//! What the runner reads from the public diplomacy of the active view to fill its summary.

use fog_of_war::FowView;
use sim_core::{MajorPowerId, NationId};

use crate::situation::war_status::{WarStatus, major_nation};

/// Lists the nations that the view shows as capitulated, major powers first, each group in
/// identifier order.
pub(super) fn capitulated_nations(view: &FowView) -> Vec<NationId> {
    let major_powers = view.diplomacy.major_powers.iter();
    let minor_nations = view.diplomacy.minor_nations.iter();
    let fallen_powers = major_powers
        .filter(|(_, power)| power.capitulated)
        .map(|(id, _)| major_nation(id));
    let fallen_minors = minor_nations
        .filter(|(_, minor)| minor.capitulated)
        .map(|(id, _)| NationId::Minor { id: id.clone() });
    fallen_powers.chain(fallen_minors).collect()
}

/// Lists the major powers that are at war, in identifier order.
pub(super) fn powers_at_war(view: &FowView) -> Vec<MajorPowerId> {
    let major_powers = view.diplomacy.major_powers.keys();
    major_powers
        .filter(|power| WarStatus::read(view, power).is_at_war())
        .cloned()
        .collect()
}
