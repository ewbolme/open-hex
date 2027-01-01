//! Names and sides of nations.

use scenario_schema::{FactionsSpec, NationId, PlayableSide, SideDef, SideId};

/// Returns the identifier of a major power or a minor nation.
pub(super) fn nation_identifier(nation: &NationId) -> &str {
    match nation {
        NationId::Major { id } => id.as_str(),
        NationId::Minor { id } => id.as_str(),
    }
}

/// Returns the playable side behind a side identifier, or `None` for a neutral or unknown side.
pub(super) fn playable_side(factions: &FactionsSpec, side: &SideId) -> Option<PlayableSide> {
    match factions.sides.get(side)? {
        SideDef::Playable { side } => Some(*side),
        SideDef::Neutral => None,
    }
}

/// Returns the playable side that a nation starts on, or `None` when it is neutral or unknown.
pub(super) fn side_of_nation(factions: &FactionsSpec, nation: &NationId) -> Option<PlayableSide> {
    let side = match nation {
        NationId::Major { id } => &factions.major_powers.get(id)?.side_id,
        NationId::Minor { id } => &factions.minor_nations.get(id)?.side_id,
    };
    playable_side(factions, side)
}
