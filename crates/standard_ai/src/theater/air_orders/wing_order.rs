//! The order of one wing by its class and what is in range (the table of design §2.3.2, Air).

use fog_of_war::DetailedAirWingView;
use naval_and_air_ops::{FERRY_RANGE_MULTIPLIER, MAX_AIR_DIRECTIVE_RADIUS_HEXES};
use sim_core::{AirDirectiveKind, HexCoord, StaticScenario, hex_distance};
use tactical_executor::AirWingObjective;

use crate::error::StandardAiError;
use crate::situation::planner_errors::unknown_unit_type;
use crate::situation::unit_classes::{AirWingClass, air_wing_class};

use super::wing_targets::WingTargets;

/// Radius of missions whose effect does not thin out over a larger sector. It is the largest that
/// the engine accepts.
const WIDE_SECTOR_RADIUS: u8 = MAX_AIR_DIRECTIVE_RADIUS_HEXES;
/// Radius of interdiction, whose effect on each hex is divided by the radius plus one.
const INTERDICTION_RADIUS: u8 = 1;

/// A wing with what its base and type let it do.
pub(super) struct WingStation<'a> {
    /// What the view shows of the wing.
    wing: &'a DetailedAirWingView,
    /// What the wing is for.
    class: AirWingClass,
    /// Longest distance from the base to a mission target.
    range: u32,
}

impl<'a> WingStation<'a> {
    /// Looks up the class and the range of `wing`, or reports a type that `scenario` lacks.
    pub(super) fn read(
        scenario: &StaticScenario,
        wing: &'a DetailedAirWingView,
    ) -> Result<Self, StandardAiError> {
        let unknown_type = || unknown_unit_type(wing.unit_type_id.as_str());
        let statistics = scenario
            .effective_air_stats(&wing.unit_type_id, wing.refit_tier)
            .map_err(|_| unknown_type())?;
        Ok(Self {
            wing,
            class: air_wing_class(scenario, &wing.unit_type_id).ok_or_else(unknown_type)?,
            range: u32::from(statistics.range_hexes),
        })
    }

    /// Chooses the order of the wing when its power is at war: a mission in range, else a hop toward
    /// the target, else what the class does without either.
    pub(super) fn wartime_order(&self, targets: &WingTargets<'_, '_>) -> AirWingObjective {
        let base = self.wing.airfield_hex;
        let target = targets.nearest_target(base);
        if let Some(mission) = self.mission_in_range(targets, target) {
            return mission;
        }
        let ferry_range = self.range.saturating_mul(FERRY_RANGE_MULTIPLIER);
        let hop = target.and_then(|target| targets.hop_toward(target, base, ferry_range));
        match (hop, self.class) {
            (Some(airfield), _) => self.rebase(airfield),
            (None, AirWingClass::Fighter) => self.fly(AirDirectiveKind::AirSuperiority, base),
            (None, _) => self.stand_down(),
        }
    }

    /// Chooses the mission of the wing when something it can act on is in range. A naval patrol
    /// always has one, because it watches the surroundings of its base.
    fn mission_in_range(
        &self,
        targets: &WingTargets<'_, '_>,
        target: Option<HexCoord>,
    ) -> Option<AirWingObjective> {
        let base = self.wing.airfield_hex;
        let target_in_range = target.filter(|&target| hex_distance(base, target) <= self.range);
        let fly_to_target = |kind| target_in_range.map(|target| self.fly(kind, target));
        match self.class {
            AirWingClass::Fighter => fly_to_target(AirDirectiveKind::AirSuperiority),
            AirWingClass::TacticalBomber => fly_to_target(AirDirectiveKind::CloseAirSupport),
            AirWingClass::StrategicBomber => targets
                .nearest_factories(base, self.range)
                .map(|factories| self.fly(AirDirectiveKind::StrategicBombing, factories))
                .or_else(|| fly_to_target(AirDirectiveKind::Interdiction)),
            AirWingClass::NavalPatrol => Some(self.fly(AirDirectiveKind::ReconNavalPatrol, base)),
        }
    }

    /// Orders the mission `directive` around `target_hex` from the present base.
    fn fly(&self, directive: AirDirectiveKind, target_hex: HexCoord) -> AirWingObjective {
        let radius_hexes = match directive {
            AirDirectiveKind::AirSuperiority
            | AirDirectiveKind::CloseAirSupport
            | AirDirectiveKind::ReconNavalPatrol => WIDE_SECTOR_RADIUS,
            AirDirectiveKind::Interdiction => INTERDICTION_RADIUS,
            // Bombing hits the target hex only, and a wing that stands down has no sector.
            AirDirectiveKind::StrategicBombing | AirDirectiveKind::StandDown => 0,
        };
        AirWingObjective {
            air_wing_id: self.wing.air_wing_id.clone(),
            directive,
            target_hex,
            radius_hexes,
            rebase_to_airfield: None,
        }
    }

    /// Orders the wing to stay at its base without a mission.
    pub(super) fn stand_down(&self) -> AirWingObjective {
        self.fly(AirDirectiveKind::StandDown, self.wing.airfield_hex)
    }

    /// Orders the move to `airfield`. It spends the wing for the turn, so the directive beside it
    /// is to stand down.
    fn rebase(&self, airfield: HexCoord) -> AirWingObjective {
        AirWingObjective {
            rebase_to_airfield: Some(airfield),
            ..self.fly(AirDirectiveKind::StandDown, airfield)
        }
    }
}
