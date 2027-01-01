//! Shortest routes over the map, counted in hexes, from every hex to the nearest of many sources.
//!
//! One breadth-first search answers a question for all units at once. A route can be read in both
//! directions, because a hex may be entered from every side or from none.

use std::collections::VecDeque;

use sim_core::HexId;

use super::hex_grid::HexGrid;
use super::hex_map::HexMap;

/// Limit of a search that follows routes of any length.
pub(crate) const ANY_LENGTH: u32 = u32::MAX;
/// Mark of a hex that the search did not reach.
const NOT_REACHED: u32 = u32::MAX;

/// What a search knows about one hex.
#[derive(Debug, Clone, Copy)]
struct RouteStep {
    /// Length of the route from the hex to its source, or [`NOT_REACHED`].
    steps: u32,
    /// Next hex on that route; the source names itself.
    next: HexId,
    /// Source at which the route ends.
    source: HexId,
}

/// Result of one search: the shortest route from each reached hex to the nearest source.
///
/// Of several sources at the same distance the one with the lowest identifier counts.
#[derive(Debug)]
pub(crate) struct RouteField {
    /// Dimensions of the map.
    grid: HexGrid,
    /// Longest route that the search followed.
    max_steps: u32,
    /// Step of each hex, by hex index.
    route_steps: Vec<RouteStep>,
    /// Reached hexes, nearest first; the sources come before all others.
    reached: Vec<HexId>,
}

impl RouteField {
    /// Searches the routes of at most `max_steps` hexes that lead to one of `sources` over hexes
    /// that `may_enter` accepts. The sources themselves need not be accepted.
    pub(crate) fn search(
        grid: HexGrid,
        sources: impl IntoIterator<Item = HexId>,
        max_steps: u32,
        may_enter: impl Fn(HexId) -> bool,
    ) -> Self {
        let mut field = Self::with_sources(grid, sources, max_steps);
        let mut frontier: VecDeque<HexId> = field.reached.iter().copied().collect();
        while let Some(hex) = frontier.pop_front() {
            let Some(here) = field.entry(hex).filter(|here| here.steps < max_steps) else {
                continue;
            };
            for neighbor in grid.neighbors(hex) {
                if field.entry(neighbor).is_none() && may_enter(neighbor) {
                    field.reach(
                        neighbor,
                        RouteStep {
                            steps: here.steps + 1,
                            next: hex,
                            source: here.source,
                        },
                    );
                    frontier.push_back(neighbor);
                }
            }
        }
        field
    }

    /// Creates a field that has reached the sources only, in ascending order.
    fn with_sources(
        grid: HexGrid,
        sources: impl IntoIterator<Item = HexId>,
        max_steps: u32,
    ) -> Self {
        let not_reached = RouteStep {
            steps: NOT_REACHED,
            next: HexId(0),
            source: HexId(0),
        };
        let mut field = Self {
            grid,
            max_steps,
            route_steps: vec![not_reached; grid.hex_count()],
            reached: Vec::new(),
        };
        let mut ordered_sources: Vec<HexId> = sources.into_iter().collect();
        ordered_sources.sort_unstable();
        ordered_sources.dedup();
        for source in ordered_sources {
            field.reach(
                source,
                RouteStep {
                    steps: 0,
                    next: source,
                    source,
                },
            );
        }
        field
    }

    /// Records how `hex` was reached.
    fn reach(&mut self, hex: HexId, route_step: RouteStep) {
        if let Some(entry) = self.route_steps.get_mut(HexGrid::index(hex)) {
            *entry = route_step;
            self.reached.push(hex);
        }
    }

    /// Looks up a hex that the search reached.
    fn entry(&self, hex: HexId) -> Option<RouteStep> {
        let entry = self.route_steps.get(HexGrid::index(hex)).copied();
        entry.filter(|entry| entry.steps != NOT_REACHED)
    }

    /// Finds the first step of a route that starts on `start`. The start may be a hex that routes do
    /// not lead over, such as a port for a sea route: then the route begins with its best neighbour.
    fn departure(&self, start: HexId) -> Option<RouteStep> {
        self.entry(start).or_else(|| {
            let nearest = self
                .grid
                .neighbors(start)
                .filter_map(|neighbor| self.entry(neighbor).map(|entry| (neighbor, entry)))
                .min_by_key(|(neighbor, entry)| (entry.steps, entry.source, *neighbor));
            nearest
                .filter(|(_, entry)| entry.steps < self.max_steps)
                .map(|(neighbor, entry)| RouteStep {
                    steps: entry.steps + 1,
                    next: neighbor,
                    source: entry.source,
                })
        })
    }

    /// Length of the shortest route from `start` to a source, or `None` when no route within the
    /// limit exists.
    pub(crate) fn steps_from(&self, start: HexId) -> Option<u32> {
        self.departure(start).map(|departure| departure.steps)
    }

    /// Source that is nearest to `start` by route.
    pub(crate) fn nearest_source(&self, start: HexId) -> Option<HexId> {
        self.departure(start).map(|departure| departure.source)
    }

    /// Point of the route from `start` to its source that is `steps_ahead` hexes ahead, or the
    /// source when the route is shorter.
    pub(crate) fn point_ahead(&self, start: HexId, steps_ahead: u32) -> Option<HexId> {
        let departure = self.departure(start)?;
        let mut point = start;
        let mut next = departure.next;
        for _ in 0..steps_ahead.min(departure.steps) {
            point = next;
            next = self.entry(point)?.next;
        }
        Some(point)
    }

    /// Reached hexes with the length of their routes, nearest first. The sources are among them.
    pub(crate) fn reached(&self) -> impl Iterator<Item = (HexId, u32)> {
        self.reached
            .iter()
            .filter_map(|&hex| self.entry(hex).map(|entry| (hex, entry.steps)))
    }
}

/// Searches the routes over land that the power may enter and hostile land.
pub(super) fn land_routes(
    map: &HexMap<'_>,
    sources: impl IntoIterator<Item = HexId>,
    max_steps: u32,
) -> RouteField {
    RouteField::search(map.grid(), sources, max_steps, |hex| {
        map.is_on_land_routes(hex)
    })
}
