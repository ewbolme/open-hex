//! Eager emission-time per-side filtering and bounded turn-log buffering for
//! [`AnnotatedDomainEvent`] and [`RawCombatReport`] (`CINV-2`, `RSK-035`, `RSK-076`).

use std::collections::{BTreeMap, BTreeSet};

use sim_core::{
    AirWingId, DomainEvent, HexCoord, NationId, ShipId, SideId, UnitId, WorldState, hex_distance,
};

use crate::dto::{
    CombatDomain, CombatParticipantRef, CombatReport, CombatReportLog, FilteredDomainEvent,
    FowView, RawCombatParticipant, RawCombatReport, TurnEventEntry, TurnEventLog,
};
use crate::session::{AnnotatedDomainEvent, EventAttribution};
use crate::visibility::{
    active_viewing_sides, is_power_on_side, nation_side_id, probe_hex_visible_for_side,
};
use crate::{MAX_COMBAT_REPORTS_PER_TURN, MAX_TURN_EVENT_LOG_ENTRIES};

/// Isolated per-side bounded turn buffers for filtered domain events and combat reports.
#[derive(Debug, Clone, Default)]
pub(crate) struct SideLogBuffer {
    event_entries: Vec<TurnEventEntry>,
    event_truncated_count: u32,
    combat_reports: Vec<CombatReport>,
    combat_truncated_count: u32,
    next_report_seq: u32,
}

impl SideLogBuffer {
    /// Records one filtered domain event under the drop-newest [`MAX_TURN_EVENT_LOG_ENTRIES`] cap.
    pub(crate) fn push_event(&mut self, event: FilteredDomainEvent) {
        if self.event_entries.len() < MAX_TURN_EVENT_LOG_ENTRIES {
            let sequence = u32::try_from(self.event_entries.len()).unwrap_or(u32::MAX);
            self.event_entries.push(TurnEventEntry { sequence, event });
        } else {
            self.event_truncated_count = self.event_truncated_count.saturating_add(1);
        }
    }

    /// Stamps `report.report_seq` monotonically, records it under [`MAX_COMBAT_REPORTS_PER_TURN`],
    /// and returns the stamped report for immediate `ApplyActionResult` delivery.
    pub(crate) fn push_combat_report(&mut self, mut report: CombatReport) -> CombatReport {
        let report_seq = self.next_report_seq;
        self.next_report_seq = self.next_report_seq.saturating_add(1);
        report.report_seq = report_seq;

        if self.combat_reports.len() < MAX_COMBAT_REPORTS_PER_TURN {
            self.combat_reports.push(report.clone());
        } else {
            self.combat_truncated_count = self.combat_truncated_count.saturating_add(1);
        }
        report
    }

    /// Produces a [`TurnEventLog`] snapshot stamped with `viewing_side` and `turn`.
    pub(crate) fn snapshot_turn_event_log(&self, viewing_side: &SideId, turn: u32) -> TurnEventLog {
        TurnEventLog {
            viewing_side: viewing_side.clone(),
            turn,
            truncated_count: self.event_truncated_count,
            entries: self.event_entries.clone(),
        }
    }

    /// Produces a [`CombatReportLog`] snapshot stamped with `viewing_side` and `turn`.
    pub(crate) fn snapshot_combat_report_log(
        &self,
        viewing_side: &SideId,
        turn: u32,
    ) -> CombatReportLog {
        CombatReportLog {
            viewing_side: viewing_side.clone(),
            turn,
            truncated_count: self.combat_truncated_count,
            reports: self.combat_reports.clone(),
        }
    }

    /// Clears all buffered events, combat reports, truncation counters, and sequence counters.
    pub(crate) fn clear(&mut self) {
        self.event_entries.clear();
        self.event_truncated_count = 0;
        self.combat_reports.clear();
        self.combat_truncated_count = 0;
        self.next_report_seq = 0;
    }
}

/// Emission-time visibility lookup context shared across event and combat report filters.
struct EmissionVisibilityContext<'a> {
    world: &'a WorldState,
    frozen_active_fow: Option<(&'a SideId, &'a FowView)>,
    max_sensor_range: u8,
}

/// Per-side combat report filtering context for non-own participants.
struct CombatFilterContext<'a> {
    visibility: &'a EmissionVisibilityContext<'a>,
    side: &'a SideId,
    report: &'a RawCombatReport,
    is_participant_side: bool,
    melee_ground_adjacent: bool,
}

/// Borrowed fields of `DomainEvent::SurpriseEncounter` for per-side allowlist filtering.
struct SurpriseEncounterFields<'a> {
    moving_unit_id: &'a UnitId,
    halting_hex: HexCoord,
    spotted_enemy_hex: HexCoord,
    spotted_enemy_unit_id: &'a UnitId,
}

/// Borrowed fields of `DomainEvent::FacilityReconciled` for per-side allowlist filtering.
struct FacilityReconciledFields<'a> {
    hex: HexCoord,
    relocated_ships: &'a [ShipId],
    destroyed_ships: &'a [ShipId],
    relocated_air_wings: &'a [AirWingId],
    destroyed_air_wings: &'a [AirWingId],
}

/// Filtered combat participants, destroyed entities, and retained nations for one combat side.
struct ProjectedCombatForce {
    participants: Vec<CombatParticipantRef>,
    destroyed: Vec<CombatParticipantRef>,
    nations: BTreeSet<NationId>,
}

/// Evaluates whether `coord` is visible to `side` at emission time without touching `FowTracker`.
fn is_coord_visible_at_emission(
    visibility: &EmissionVisibilityContext<'_>,
    side: &SideId,
    coord: HexCoord,
) -> bool {
    let Ok(hex_id) = visibility.world.static_scenario().hex_id(coord) else {
        return false;
    };
    if let Some((frozen_side, frozen_fow)) = visibility.frozen_active_fow
        && frozen_side == side
    {
        return frozen_fow.is_hex_visible(hex_id);
    }
    probe_hex_visible_for_side(visibility.world, side, hex_id, visibility.max_sensor_range)
}

/// Filters `DomainEvent::SurpriseEncounter` for `side`, redacting `halting_hex` unless `side` is
/// the moving side or observes `halting_hex` at emission time.
fn filter_surprise_encounter(
    visibility: &EmissionVisibilityContext<'_>,
    side: &SideId,
    attribution: &EventAttribution,
    fields: &SurpriseEncounterFields<'_>,
) -> Option<FilteredDomainEvent> {
    let is_moving_side = attribution.moving_entity_side.as_ref() == Some(side);
    let is_contacted_side = attribution.contacted_entity_side.as_ref() == Some(side);
    if !is_moving_side && !is_contacted_side {
        return None;
    }
    let visible_halting_hex =
        if is_moving_side || is_coord_visible_at_emission(visibility, side, fields.halting_hex) {
            Some(fields.halting_hex)
        } else {
            None
        };
    Some(FilteredDomainEvent::SurpriseEncounter {
        moving_unit_id: fields.moving_unit_id.clone(),
        halting_hex: visible_halting_hex,
        spotted_enemy_hex: fields.spotted_enemy_hex,
        spotted_enemy_unit_id: fields.spotted_enemy_unit_id.clone(),
    })
}

/// Filters `DomainEvent::FacilityReconciled` for `side`, emitting full lists to the former owner,
/// destroyed-only lists to other observing sides, and `None` otherwise.
fn filter_facility_reconciled(
    visibility: &EmissionVisibilityContext<'_>,
    side: &SideId,
    former_facility_owner_side: Option<&SideId>,
    fields: &FacilityReconciledFields<'_>,
) -> Option<FilteredDomainEvent> {
    if former_facility_owner_side == Some(side) {
        Some(FilteredDomainEvent::FacilityReconciled {
            hex: fields.hex,
            relocated_ships: fields.relocated_ships.to_vec(),
            destroyed_ships: fields.destroyed_ships.to_vec(),
            relocated_air_wings: fields.relocated_air_wings.to_vec(),
            destroyed_air_wings: fields.destroyed_air_wings.to_vec(),
        })
    } else if is_coord_visible_at_emission(visibility, side, fields.hex) {
        Some(FilteredDomainEvent::FacilityReconciled {
            hex: fields.hex,
            relocated_ships: Vec::new(),
            destroyed_ships: fields.destroyed_ships.to_vec(),
            relocated_air_wings: Vec::new(),
            destroyed_air_wings: fields.destroyed_air_wings.to_vec(),
        })
    } else {
        None
    }
}

/// Filters one [`AnnotatedDomainEvent`] for valid viewing `side` under §2.4 #7 allowlist rules.
fn filter_domain_event_for_side(
    visibility: &EmissionVisibilityContext<'_>,
    side: &SideId,
    annotated: &AnnotatedDomainEvent,
) -> Option<FilteredDomainEvent> {
    let world = visibility.world;
    let attribution = &annotated.attribution;
    match &annotated.event {
        DomainEvent::HexCaptured {
            hex,
            old_owner,
            new_owner,
            has_port,
            has_airfield,
        } => Some(FilteredDomainEvent::HexCaptured {
            hex: *hex,
            old_owner: old_owner.clone(),
            new_owner: new_owner.clone(),
            has_port: *has_port,
            has_airfield: *has_airfield,
        }),
        DomainEvent::NationCapitulated {
            nation,
            victor_side,
        } => Some(FilteredDomainEvent::NationCapitulated {
            nation: nation.clone(),
            victor_side: *victor_side,
        }),
        DomainEvent::WarEntered { nation, side_id } => Some(FilteredDomainEvent::WarEntered {
            nation: nation.clone(),
            side_id: side_id.clone(),
        }),
        DomainEvent::VictoryTriggered { winner } => {
            Some(FilteredDomainEvent::VictoryTriggered { winner: *winner })
        }
        DomainEvent::MinorAligned {
            minor_nation_id,
            controlling_major_power,
            command_node_id,
        } => {
            let visible_command_node = is_power_on_side(world, controlling_major_power, side)
                .then(|| command_node_id.clone());
            Some(FilteredDomainEvent::MinorAligned {
                minor_nation_id: minor_nation_id.clone(),
                controlling_major_power: controlling_major_power.clone(),
                command_node_id: visible_command_node,
            })
        }
        DomainEvent::MinorSpawned {
            minor_nation_id,
            controlling_major_power,
            command_node_id,
        } => {
            let visible_command_node = is_power_on_side(world, controlling_major_power, side)
                .then(|| command_node_id.clone());
            Some(FilteredDomainEvent::MinorSpawned {
                minor_nation_id: minor_nation_id.clone(),
                controlling_major_power: controlling_major_power.clone(),
                command_node_id: visible_command_node,
            })
        }
        DomainEvent::SurpriseEncounter {
            moving_unit_id,
            halting_hex,
            spotted_enemy_hex,
            spotted_enemy_unit_id,
        } => filter_surprise_encounter(
            visibility,
            side,
            attribution,
            &SurpriseEncounterFields {
                moving_unit_id,
                halting_hex: *halting_hex,
                spotted_enemy_hex: *spotted_enemy_hex,
                spotted_enemy_unit_id,
            },
        ),
        DomainEvent::ZocContact {
            moving_unit_id,
            halted_hex,
            contact_hexes,
        } => {
            if attribution.moving_entity_side.as_ref() != Some(side) {
                return None;
            }
            Some(FilteredDomainEvent::ZocContact {
                moving_unit_id: moving_unit_id.clone(),
                halted_hex: *halted_hex,
                contact_hexes: contact_hexes.clone(),
            })
        }
        DomainEvent::NonCombatSeaContact {
            task_force_id,
            halted_hex,
            neutral_hex,
        } => {
            if attribution.moving_entity_side.as_ref() != Some(side) {
                return None;
            }
            Some(FilteredDomainEvent::NonCombatSeaContact {
                task_force_id: task_force_id.clone(),
                halted_hex: *halted_hex,
                neutral_hex: *neutral_hex,
            })
        }
        DomainEvent::FacilityReconciled {
            hex,
            relocated_ships,
            destroyed_ships,
            relocated_air_wings,
            destroyed_air_wings,
        } => filter_facility_reconciled(
            visibility,
            side,
            attribution.former_facility_owner_side.as_ref(),
            &FacilityReconciledFields {
                hex: *hex,
                relocated_ships,
                destroyed_ships,
                relocated_air_wings,
                destroyed_air_wings,
            },
        ),
    }
}

/// Returns `true` when `participants` or `destroyed` contains a `GroundUnit` within distance `1`
/// of `battle_hex`.
fn side_has_adjacent_ground_unit(
    participants: &[RawCombatParticipant],
    destroyed: &[RawCombatParticipant],
    battle_hex: HexCoord,
) -> bool {
    participants.iter().chain(destroyed.iter()).any(|entry| {
        matches!(entry.participant, CombatParticipantRef::GroundUnit { .. })
            && hex_distance(entry.hex, battle_hex) <= 1
    })
}

/// Returns `true` if a non-own [`RawCombatParticipant`] is visible under §2.4 #7 rules (a)–(c).
fn retain_non_own_participant(
    context: &CombatFilterContext<'_>,
    entry: &RawCombatParticipant,
) -> bool {
    if is_coord_visible_at_emission(context.visibility, context.side, entry.hex) {
        return true;
    }
    if !context.is_participant_side {
        return false;
    }
    if entry.hex == context.report.hex {
        return true;
    }
    let is_melee_domain = matches!(
        context.report.domain,
        CombatDomain::Ground | CombatDomain::SurpriseAmbush | CombatDomain::Amphibious
    );
    is_melee_domain
        && context.melee_ground_adjacent
        && matches!(entry.participant, CombatParticipantRef::GroundUnit { .. })
        && hex_distance(entry.hex, context.report.hex) <= 1
}

/// Filters non-own participant and destroyed vectors and collects their retained owning nations.
fn filter_non_own_force(
    context: &CombatFilterContext<'_>,
    participants: &[RawCombatParticipant],
    destroyed: &[RawCombatParticipant],
) -> ProjectedCombatForce {
    let mut filtered_participants = Vec::new();
    let mut filtered_destroyed = Vec::new();
    let mut retained_nations = BTreeSet::new();

    for entry in participants {
        if retain_non_own_participant(context, entry) {
            filtered_participants.push(entry.participant.clone());
            retained_nations.insert(entry.owner_nation.clone());
        }
    }
    for entry in destroyed {
        if retain_non_own_participant(context, entry) {
            filtered_destroyed.push(entry.participant.clone());
            retained_nations.insert(entry.owner_nation.clone());
        }
    }

    ProjectedCombatForce {
        participants: filtered_participants,
        destroyed: filtered_destroyed,
        nations: retained_nations,
    }
}

/// Projects either complete own-side force details or visibility-filtered opposing force details.
fn project_combat_side_force(
    context: &CombatFilterContext<'_>,
    is_own_side: bool,
    participants: &[RawCombatParticipant],
    destroyed: &[RawCombatParticipant],
    all_nations: &BTreeSet<NationId>,
) -> ProjectedCombatForce {
    if is_own_side {
        ProjectedCombatForce {
            participants: participants
                .iter()
                .map(|entry| entry.participant.clone())
                .collect(),
            destroyed: destroyed
                .iter()
                .map(|entry| entry.participant.clone())
                .collect(),
            nations: all_nations.clone(),
        }
    } else {
        filter_non_own_force(context, participants, destroyed)
    }
}

/// Filters one [`RawCombatReport`] for valid viewing `side` under §2.4 #7 allowlist rules.
fn filter_combat_report_for_side(
    visibility: &EmissionVisibilityContext<'_>,
    side: &SideId,
    report: &RawCombatReport,
) -> Option<CombatReport> {
    let world = visibility.world;
    let is_attacker = side == &report.attacker_side;
    let is_defender = side == &report.defender_side;
    let is_participant_side = is_attacker || is_defender;
    if !is_participant_side && !is_coord_visible_at_emission(visibility, side, report.hex) {
        return None;
    }

    let own_melee_adjacent = (is_attacker
        && side_has_adjacent_ground_unit(
            &report.attacker_participants,
            &report.attacker_destroyed,
            report.hex,
        ))
        || (is_defender
            && side_has_adjacent_ground_unit(
                &report.defender_participants,
                &report.defender_destroyed,
                report.hex,
            ));

    let context = CombatFilterContext {
        visibility,
        side,
        report,
        is_participant_side,
        melee_ground_adjacent: own_melee_adjacent,
    };

    let attacker_force = project_combat_side_force(
        &context,
        is_attacker,
        &report.attacker_participants,
        &report.attacker_destroyed,
        &report.attacker_nations,
    );
    let mut defender_force = project_combat_side_force(
        &context,
        is_defender,
        &report.defender_participants,
        &report.defender_destroyed,
        &report.defender_nations,
    );

    if !is_defender
        && let Ok(hex_id) = world.static_scenario().hex_id(report.hex)
        && let Ok(dynamic_hex) = world.hex_dynamic(hex_id)
        && let Some(owner_slot) = dynamic_hex.owner
        && let Ok(owner_nation) = world.static_scenario().nation_for_slot(owner_slot)
        && nation_side_id(world, owner_nation) == Some(&report.defender_side)
    {
        defender_force.nations.insert(owner_nation.clone());
    }

    let own_combat_support_summary = if is_attacker {
        report.own_combat_support_summary.clone()
    } else {
        None
    };

    Some(CombatReport {
        report_seq: 0,
        turn: report.turn,
        domain: report.domain,
        hex: report.hex,
        attacker_side: report.attacker_side.clone(),
        defender_side: report.defender_side.clone(),
        attacker_nations: attacker_force.nations,
        defender_nations: defender_force.nations,
        attacker_participants: attacker_force.participants,
        defender_participants: defender_force.participants,
        attacker_losses_bps: report.attacker_losses_bps,
        defender_losses_bps: report.defender_losses_bps,
        attacker_destroyed: attacker_force.destroyed,
        defender_destroyed: defender_force.destroyed,
        hex_captured: report.hex_captured,
        cas_applied: report.cas_applied,
        shore_bombardment_applied: report.shore_bombardment_applied,
        own_combat_support_summary,
        infra_damage_delta: report.infra_damage_delta,
    })
}

/// Eagerly filters `events` and `combat_reports` into all valid active viewing sides' buffers and
/// returns the filtered `(events, combat_reports)` for `active_side_id`.
pub(crate) fn ingest_events_and_combat_reports(
    world: &WorldState,
    side_logs: &mut BTreeMap<SideId, SideLogBuffer>,
    active_side_id: &SideId,
    events: &[AnnotatedDomainEvent],
    combat_reports: &[RawCombatReport],
    frozen_active_fow: Option<(&SideId, &FowView)>,
    max_sensor_range: u8,
) -> (Vec<FilteredDomainEvent>, Vec<CombatReport>) {
    if events.is_empty() && combat_reports.is_empty() {
        return (Vec::new(), Vec::new());
    }

    let valid_sides = active_viewing_sides(world);
    let visibility = EmissionVisibilityContext {
        world,
        frozen_active_fow,
        max_sensor_range,
    };
    let mut active_events = Vec::new();
    let mut active_reports = Vec::new();

    for side in &valid_sides {
        let is_active = side == active_side_id;
        for annotated in events {
            if let Some(filtered) = filter_domain_event_for_side(&visibility, side, annotated) {
                side_logs
                    .entry(side.clone())
                    .or_default()
                    .push_event(filtered.clone());
                if is_active {
                    active_events.push(filtered);
                }
            }
        }
        for raw_report in combat_reports {
            if let Some(filtered) = filter_combat_report_for_side(&visibility, side, raw_report) {
                let stamped = side_logs
                    .entry(side.clone())
                    .or_default()
                    .push_combat_report(filtered);
                if is_active {
                    active_reports.push(stamped);
                }
            }
        }
    }

    (active_events, active_reports)
}
