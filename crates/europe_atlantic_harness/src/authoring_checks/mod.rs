//! The checks for faults that `scenario_schema` accepts.
//!
//! Each check is a plain function over the pack in a file of its own and returns [`Fault`]s;
//! [`run_authoring_check`] adds the name of the check to them.

mod coast;
mod command;
mod convoys;
mod date_text;
mod embedded_source;
mod event_conditions;
mod event_effects;
mod events;
mod licence;
mod map_grid;
mod material_places;
mod materials;
mod nations;
mod rail;
mod scope;
mod sea_zones;
mod straits;
mod text;
mod text_identifiers;
mod victory;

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
    /// The pack has the calendar, map size, counts, ship classes, nations, named places, routes and
    /// staff of design §2.3, but not every member that §2.3 requires by name; see
    /// [`run_authoring_check`].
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

/// A fault as one check reports it, before the name of the check is added.
struct Fault {
    /// The offending item, as [`AuthoringFailure::item`] names it.
    item: String,
    /// What is wrong with the item and what to do next.
    reason: String,
}

impl Fault {
    /// Records what is wrong with an item and what to do next.
    fn new(item: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            item: item.into(),
            reason: reason.into(),
        }
    }
}

/// Runs `check` on `pack` and returns every fault it finds; a sound pack gives none.
///
/// Each check names its items as follows. No check panics on a pack that the schema would reject.
///
/// - **Sea zones:** the zone that is empty or in pieces, both zones of a wrong adjacency, or the
///   closed strait as `Gibraltar`, `Dover`, `Danish straits`, `Messina`, `Dardanelles` or
///   `Bosporus`.
/// - **Coast:** the hex of a port that cannot reach the open sea, or the zone that no open-sea
///   port reaches.
/// - **Convoys:** the route. **Materials:** the material. **Rail:** the hex. **Command:** the
///   theatre or the force.
/// - **Events:** the event. A listed event that the pack lacks and an event on both lists are
///   faults too.
/// - **Victory:** the objective at fault, `victory points` when the objectives are worth too
///   little, or `allies` or `axis` for a side that has already won, also by the capitulations of
///   round 1.
/// - **Text:** a zone or other element by its identifier (every zone that shares a repeated
///   name), a city by its name, the scenario's name as `display_name`, and a prompt or label by
///   the event of its decision. A zone that only the legend has is named too.
/// - **Licence:** the manifest field `license` or the file `LICENSE`.
/// - **Scope** covers the counts, ship classes, nations, named places, routes and staff of design
///   §2.3. It does not check the members that §2.3 requires by name: the kinds of ground and air
///   unit, the Ploesti, Baku and northern Swedish deposits, and the required events. The test file
///   `tests/released_content.rs` asserts those on the released pack. The item is exactly one of
///   these:
///   - `calendar` or `map size`;
///   - for a count over the whole pack: `sea zones`, `weather zones`, `ground unit types`,
///     `naval unit types`, `air unit types`, `ground units`, `ships`, `air wings`, `materials`,
///     `deposits`, `convoy routes`, `technology tracks`, `events` or `decisions`;
///   - for a rule about one nation, `nation: content`, where the content is `ground units`,
///     `ships`, `air wings`, `theatres`, `field headquarters`, `mobilization forces`,
///     `technology affinity`, `convoy route to ussr` (and so on) or a staff role as the pack
///     writes it, such as `intelligence_office`;
///   - the identifier of a nation that is missing or has a wrong place in the roster;
///   - the name of a named place that is missing, has another owner, or is not the capital it
///     should be;
///   - a missing ship class or staff phase as the pack writes it, such as `carrier`;
///   - the event of a faulty decision or of a victory effect;
///   - the hex of victory points away from every named place.
pub fn run_authoring_check(
    check: AuthoringCheck,
    pack: &LoadedPack,
    lists: &HarnessLists,
) -> Vec<AuthoringFailure> {
    let faults = match check {
        AuthoringCheck::SeaZones => sea_zones::find_faults(pack),
        AuthoringCheck::Coast => coast::find_faults(pack),
        AuthoringCheck::Convoys => convoys::find_faults(pack),
        AuthoringCheck::Materials => materials::find_faults(pack, lists),
        AuthoringCheck::Rail => rail::find_faults(pack),
        AuthoringCheck::Command => command::find_faults(pack),
        AuthoringCheck::Events => events::find_faults(pack, lists),
        AuthoringCheck::Victory => victory::find_faults(pack, lists),
        AuthoringCheck::Text => text::find_faults(pack),
        AuthoringCheck::Licence => licence::find_faults(pack),
        AuthoringCheck::Scope => scope::find_faults(pack),
    };
    faults
        .into_iter()
        .map(|fault| AuthoringFailure {
            check,
            item: fault.item,
            reason: fault.reason,
        })
        .collect()
}
