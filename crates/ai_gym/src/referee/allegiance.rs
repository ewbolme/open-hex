//! Which major power and which playable side each nation belongs to at one moment.

use sim_core::{HexId, MajorPowerId, NationId, PlayableSide, StaticScenario, WorldState};

use crate::sides::playable_side;

/// Controller of one nation.
#[derive(Debug, Clone, Default)]
struct Allegiance {
    /// The major power that controls the nation.
    controller: Option<MajorPowerId>,
    /// Playable side of that power.
    side: Option<PlayableSide>,
}

/// Controllers of all nations of a world, resolved once so that reads over the whole map are cheap.
pub(super) struct Allegiances<'world> {
    /// The world they were read from.
    world: &'world WorldState,
    /// One entry per nation, in the order of the scenario's nation table.
    by_nation: Vec<Allegiance>,
}

/// Returns the position of `nation` in the scenario's nation table.
pub(super) fn nation_index(scenario: &StaticScenario, nation: &NationId) -> Option<usize> {
    scenario.nation_table().binary_search(nation).ok()
}

/// Returns the playable side of the major power `power`.
pub(super) fn side_of_power(world: &WorldState, power: &MajorPowerId) -> Option<PlayableSide> {
    let state = world.diplomacy_weather().major_powers.get(power)?;
    playable_side(world.static_scenario(), &state.side_id)
}

/// Returns the position of the owner of `hex` in the scenario's nation table.
pub(super) fn owner_index(world: &WorldState, hex: HexId) -> Option<usize> {
    let state = world.hexes().get(usize::try_from(hex.0).ok()?)?;
    state.owner.map(|slot| usize::from(slot.0))
}

impl<'world> Allegiances<'world> {
    /// Resolves the controller of every nation of `world`.
    pub(super) fn read(world: &'world WorldState) -> Self {
        let resolve = |nation| {
            let controller = world.controlling_major_power(nation).ok().flatten();
            let side = controller
                .as_ref()
                .and_then(|power| side_of_power(world, power));
            Allegiance { controller, side }
        };
        let nations = world.static_scenario().nation_table();
        Self {
            world,
            by_nation: nations.iter().map(resolve).collect(),
        }
    }

    /// Returns the major power that controls `nation`.
    pub(super) fn controller(&self, nation: &NationId) -> Option<&MajorPowerId> {
        self.find(nation)?.controller.as_ref()
    }

    /// Returns the playable side whose major power controls `nation`.
    pub(super) fn side(&self, nation: &NationId) -> Option<PlayableSide> {
        self.find(nation)?.side
    }

    /// Returns the major power that controls the owner of `hex`.
    pub(super) fn hex_controller(&self, hex: HexId) -> Option<&MajorPowerId> {
        self.find_owner(hex)?.controller.as_ref()
    }

    /// Returns the playable side that holds `hex`.
    pub(super) fn hex_side(&self, hex: HexId) -> Option<PlayableSide> {
        self.find_owner(hex)?.side
    }

    /// Looks up the entry of `nation`.
    fn find(&self, nation: &NationId) -> Option<&Allegiance> {
        self.by_nation
            .get(nation_index(self.world.static_scenario(), nation)?)
    }

    /// Looks up the entry of the owner of `hex`.
    fn find_owner(&self, hex: HexId) -> Option<&Allegiance> {
        self.by_nation.get(owner_index(self.world, hex)?)
    }
}
