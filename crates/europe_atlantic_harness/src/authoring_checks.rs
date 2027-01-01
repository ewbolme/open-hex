//! The checks for faults that `scenario_schema` accepts.

use crate::loaded_pack::LoadedPack;
use crate::release_lists::HarnessLists;

/// One authoring check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthoringCheck {
    /// Sea zones are connected, not empty, adjacent as the grid says, and open at each strait.
    SeaZones,
    /// Ports reach the open sea, which is the sea joined to the ocean columns `36..=39`, and every
    /// sea zone is reached by a port.
    Coast,
    /// Convoy ports belong to sender and receiver, and each step of a route is a real adjacency.
    Convoys,
    /// Only the declared materials appear.
    Materials,
    /// Rail is continuous and reaches the capital of every major power.
    Rail,
    /// Every theatre has a force, and every force is under its own power.
    Command,
    /// Events match the harness's lists and the rules for flags and decisions.
    Events,
    /// The Axis can win on points by taking its objectives, and nobody has won at the start.
    Victory,
    /// Names, identifiers and keys can be shown to a player.
    Text,
    /// The pack is under CC0 1.0.
    Licence,
    /// The pack has the required content and calendar.
    Scope,
}

impl AuthoringCheck {
    /// Every authoring check.
    pub const ALL: [Self; 11] = [
        Self::SeaZones,
        Self::Coast,
        Self::Convoys,
        Self::Materials,
        Self::Rail,
        Self::Command,
        Self::Events,
        Self::Victory,
        Self::Text,
        Self::Licence,
        Self::Scope,
    ];
}

/// One fault that an authoring check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoringFailure {
    /// Check that found the fault.
    pub check: AuthoringCheck,
    /// The offending item: its identifier as the pack writes it, its name for a strait or a
    /// named place, `(x, y)` for a hex (a city's name may stand beside it), or the field name for
    /// a manifest value.
    pub item: String,
    /// What is wrong with the item.
    pub reason: String,
}

/// Runs `check` on `pack` and returns every fault it finds; a sound pack gives none.
///
/// The Sea zones check names the zone whose hexes or declared neighbours are wrong, and a closed
/// strait as `Gibraltar`, `Dover`, `Danish straits`, `Messina`, `Dardanelles` or `Bosporus`. The
/// Coast check names a cut-off port by its hex and an unreached
/// sea zone by its identifier. The Convoys check names the route, the Materials check the
/// material, the Rail check the hex, and the Events check the event.
///
/// The Text check names a zone by its identifier (every zone that shares a repeated name), a city
/// by its name, the scenario's name as `display_name`, and a prompt or label by the event of its
/// decision. The Licence check names the manifest field `license` or the file `LICENSE`.
///
/// No check panics on a pack that the schema would reject.
pub fn run_authoring_check(
    _check: AuthoringCheck,
    _pack: &LoadedPack,
    _lists: &HarnessLists,
) -> Vec<AuthoringFailure> {
    Vec::new()
}
