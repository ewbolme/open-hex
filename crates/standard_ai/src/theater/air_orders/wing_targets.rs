//! What the wings of a theatre can fly to: targets, hostile factories and own airfields.

use std::collections::BTreeSet;

use sim_core::{HexCoord, HexId, hex_distance};
use tactical_executor::OperationalPosture;

use crate::situation::hex_map::HexMap;
use crate::situation::{PowerSituation, TheaterSituation};

/// Destinations of the wings of one theatre of a power at war.
pub(super) struct WingTargets<'facts, 'a> {
    /// Map that the hexes lie on.
    map: &'facts HexMap<'a>,
    /// Hexes among which each wing takes the nearest as its target.
    targets: BTreeSet<HexId>,
    /// Supplied airfields of the power.
    airfields: Vec<HexId>,
}

impl<'facts, 'a> WingTargets<'facts, 'a> {
    /// Finds the destinations for `theater`, which is planned with `posture`. A theatre without
    /// ground units takes `national_focus` as its only target when there is one.
    pub(super) fn find(
        situation: &'facts PowerSituation<'a>,
        theater: &TheaterSituation<'_>,
        posture: OperationalPosture,
        national_focus: Option<HexCoord>,
    ) -> Self {
        let map = &situation.map;
        let focus = national_focus
            .filter(|_| theater.forces.ground_units.is_empty())
            .and_then(|coord| map.grid().id(coord));
        let targets = match focus {
            Some(focus) => BTreeSet::from([focus]),
            None => situation.capture_targets_of_power(theater, posture),
        };
        let airfields = map
            .own_hexes()
            .filter(|&hex| map.airfield_level(hex) > 0 && map.is_supplied(hex))
            .collect();
        Self {
            map,
            targets,
            airfields,
        }
    }

    /// Target of a wing based at `base`: the nearest one, in range or not.
    pub(super) fn nearest_target(&self, base: HexCoord) -> Option<HexCoord> {
        self.map.nearest_to(base, self.targets.iter().copied())
    }

    /// Nearest hostile hex at most `range` hexes from `base` on which the view shows factories.
    pub(super) fn nearest_factories(&self, base: HexCoord, range: u32) -> Option<HexCoord> {
        let hostile_hexes = self.map.hostile_hexes().iter().copied();
        let factories_in_range = hostile_hexes.filter(|&hex| {
            hex_distance(base, self.map.coord(hex)) <= range && self.map.visible_factories(hex) > 0
        });
        self.map.nearest_to(base, factories_in_range)
    }

    /// Airfield closest to `target` among those at most `ferry_range` hexes from `base` and strictly
    /// closer to `target` than `base` is.
    pub(super) fn hop_toward(
        &self,
        target: HexCoord,
        base: HexCoord,
        ferry_range: u32,
    ) -> Option<HexCoord> {
        let distance_to_cover = hex_distance(base, target);
        let hops = self.airfields.iter().copied().filter(|&airfield| {
            let airfield = self.map.coord(airfield);
            hex_distance(base, airfield) <= ferry_range
                && hex_distance(airfield, target) < distance_to_cover
        });
        self.map.nearest_to(target, hops)
    }
}
