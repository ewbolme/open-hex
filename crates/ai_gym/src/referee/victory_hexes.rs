//! Who holds the victory hexes, and what changed since the last look (design §2.3.1, "Events").

use sim_core::{HexId, MajorPowerId, PlayableSide, WorldState};

use super::allegiance::Allegiances;
use crate::record::{ControlChange, HexSide, LostUndefended, VictoryHex};
use crate::sides::opposing_side;

/// Holder of one victory hex when the referee last looked.
struct Holding {
    /// The hex.
    hex: HexId,
    /// The side that held it.
    side: HexSide,
    /// The major power that controlled its owner.
    controller: Option<MajorPowerId>,
    /// Side of the ground unit that stood on it when the current power turn began.
    garrison: Option<PlayableSide>,
}

/// Follows the holders of all victory hexes through a game.
#[derive(Default)]
pub(super) struct VictoryHexes {
    /// One entry per hex with victory points, in the order of the record's header.
    holdings: Vec<Holding>,
}

/// A change of control with what is needed to judge whether it was an undefended loss.
struct Change {
    /// The change as the record holds it.
    control_change: ControlChange,
    /// The power that controlled the owner before.
    lost_by: Option<MajorPowerId>,
    /// Whether a ground unit of the losing side stood on the hex when the turn began.
    was_defended: bool,
}

impl VictoryHexes {
    /// Finds every hex with victory points in `world` and returns them with their header entries.
    pub(super) fn read(world: &WorldState) -> (Self, Vec<VictoryHex>) {
        let scenario = world.static_scenario();
        let allegiances = Allegiances::read(world);
        let mut holdings = Vec::new();
        let mut header = Vec::new();
        for (hex, static_hex) in (0..).map(HexId).zip(scenario.static_hexes()) {
            let Ok(coordinate) = scenario.hex_coord(hex) else {
                continue;
            };
            if static_hex.victory_points == 0 {
                continue;
            }
            let side = HexSide::of(allegiances.hex_side(hex));
            header.push(VictoryHex {
                hex: coordinate,
                name: scenario.city_name(hex).map(str::to_owned),
                victory_points: static_hex.victory_points,
                start_side: side,
            });
            holdings.push(Holding {
                hex,
                side,
                controller: allegiances.hex_controller(hex).cloned(),
                garrison: None,
            });
        }
        (Self { holdings }, header)
    }

    /// Notes whose ground units stand on the victory hexes when a power turn begins.
    pub(super) fn note_garrisons(&mut self, world: &WorldState) {
        let allegiances = Allegiances::read(world);
        for holding in &mut self.holdings {
            holding.garrison = world
                .ground_unit_at(holding.hex)
                .and_then(|unit_id| world.entities().ground_units.get(unit_id))
                .and_then(|unit| allegiances.side(&unit.owner_nation));
        }
    }

    /// Returns the control changes since the last look, with `round` as their round, and among
    /// them the undefended losses. `rear_idle_units` tells the figure of a power's last own turn.
    pub(super) fn take_changes_in_steps(
        &mut self,
        world: &WorldState,
        round: u32,
        rear_idle_units: impl Fn(&MajorPowerId) -> u32,
    ) -> (Vec<ControlChange>, Vec<LostUndefended>) {
        let changes = self.take_changes(world, round);
        let losses = changes
            .iter()
            .filter(|change| change.is_loss_to_the_enemy() && !change.was_defended)
            .filter_map(|change| {
                let major_power_id = change.lost_by.clone()?;
                Some(LostUndefended {
                    hex: change.control_change.hex,
                    round,
                    rear_idle_ground_units: rear_idle_units(&major_power_id),
                    major_power_id,
                })
            })
            .collect();
        (into_control_changes(changes), losses)
    }

    /// Returns the control changes since the last look, none of which is an undefended loss
    /// because they happened in the end of a turn.
    pub(super) fn take_changes_in_end_turn(
        &mut self,
        world: &WorldState,
        round: u32,
    ) -> Vec<ControlChange> {
        into_control_changes(self.take_changes(world, round))
    }

    /// Brings the holders up to date and returns what changed.
    fn take_changes(&mut self, world: &WorldState, round: u32) -> Vec<Change> {
        let scenario = world.static_scenario();
        let allegiances = Allegiances::read(world);
        let mut changes = Vec::new();
        for holding in &mut self.holdings {
            let controller = allegiances.hex_controller(holding.hex).cloned();
            let lost_by = std::mem::replace(&mut holding.controller, controller);
            let to_side = HexSide::of(allegiances.hex_side(holding.hex));
            let from_side = std::mem::replace(&mut holding.side, to_side);
            let Ok(hex) = scenario.hex_coord(holding.hex) else {
                continue;
            };
            if from_side == to_side {
                continue;
            }
            changes.push(Change {
                control_change: ControlChange {
                    hex,
                    name: scenario.city_name(holding.hex).map(str::to_owned),
                    round,
                    from_side,
                    to_side,
                },
                lost_by,
                was_defended: HexSide::of(holding.garrison) == from_side,
            });
        }
        changes
    }
}

impl Change {
    /// Tells whether the hex went from one playable side to the other.
    fn is_loss_to_the_enemy(&self) -> bool {
        [PlayableSide::Allies, PlayableSide::Axis]
            .into_iter()
            .any(|side| {
                self.control_change.from_side == HexSide::of(Some(side))
                    && self.control_change.to_side == HexSide::of(Some(opposing_side(side)))
            })
    }
}

/// Keeps only what the record holds of `changes`.
fn into_control_changes(changes: Vec<Change>) -> Vec<ControlChange> {
    changes
        .into_iter()
        .map(|change| change.control_change)
        .collect()
}
