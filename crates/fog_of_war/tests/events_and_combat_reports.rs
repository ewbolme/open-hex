//! Eager emission-time per-side filtering across all 10 `FilteredDomainEvent` variants,
//! `RawCombatReport` / `CombatReport` redaction and melee-exemption boundaries, bounded per-side
//! drop-newest caps (`4_096` / `1_024`), and `FowSession::complete_turn` 8-step lifecycle
//! (`INV-2 / G-2`, `INV-5`).

mod common;

use std::collections::BTreeSet;

use common::{AllowAllValidator, baseline_world, hex_id, major_nation, minor_nation, slug};
use fog_of_war::{
    AnnotatedDomainEvent, CombatDomain, CombatParticipantRef, CombatReport, CombatReportLog,
    CombatSupportView, EventAttribution, FilteredDomainEvent, FowError, FowErrorCode, FowSession,
    MAX_COMBAT_REPORTS_PER_TURN, MAX_TURN_EVENT_LOG_ENTRIES, RawCombatParticipant, RawCombatReport,
    TurnEventLog,
};
use serde::Serialize;
use sim_core::{
    DomainEvent, EconomyAction, GroundAction, GroundUnitLocation, GroundUnitState, HexCoord,
    PlayableSide, SafeI64, SideId, TurnAction, VeterancyXp,
};

/// Creates an empty [`EventAttribution`] with all optional side attributions set to `None`.
fn empty_attribution() -> EventAttribution {
    EventAttribution {
        former_facility_owner_side: None,
        moving_entity_side: None,
        contacted_entity_side: None,
    }
}

/// Serializes `payload`, injects an unknown top-level key, and returns the mutated JSON string.
fn with_injected_unknown_field<T: Serialize>(payload: &T) -> String {
    let mut json_value = serde_json::to_value(payload).expect("serialize wire DTO to JSON value");
    json_value
        .as_object_mut()
        .expect("serialized DTO must be a JSON object")
        .insert("unexpected_extra_field".to_owned(), serde_json::json!(true));
    serde_json::to_string(&json_value).expect("serialize mutated JSON value")
}

/// Builds a minimal naval [`RawCombatReport`] between Allies and Axis at `hex`.
fn sample_naval_report(hex: HexCoord) -> RawCombatReport {
    RawCombatReport {
        turn: 1,
        domain: CombatDomain::Naval,
        hex,
        attacker_side: slug("allies"),
        defender_side: slug("axis"),
        attacker_nations: BTreeSet::from([major_nation("uk")]),
        defender_nations: BTreeSet::from([major_nation("germany")]),
        attacker_participants: Vec::new(),
        defender_participants: Vec::new(),
        attacker_losses_bps: 100,
        defender_losses_bps: 100,
        attacker_destroyed: Vec::new(),
        defender_destroyed: Vec::new(),
        hex_captured: false,
        cas_applied: false,
        shore_bombardment_applied: false,
        own_combat_support_summary: None,
        infra_damage_delta: 0,
    }
}

/// Verifies eager emission-time per-side filtering exact counts, monotonic sequences, and redaction
/// across all 10 `FilteredDomainEvent` variants for Allies, Axis, and neutral Norway (`INV-2 / G-2`).
#[test]
fn eager_event_filtering_enforces_exact_counts_and_redaction_across_all_ten_variants() {
    let mut session = FowSession::new(baseline_world(401));
    let allies: SideId = slug("allies");
    let axis: SideId = slug("axis");
    let neutral_norway: SideId = slug("neutral_norway");

    session
        .apply_recon_sweep(&allies, &[hex_id(4, 0)])
        .expect("reveal (4, 0) to Allies");

    let all_ten_events = vec![
        AnnotatedDomainEvent {
            event: DomainEvent::HexCaptured {
                hex: HexCoord::new(4, 1),
                old_owner: Some(major_nation("germany")),
                new_owner: major_nation("uk"),
                has_port: false,
                has_airfield: false,
            },
            attribution: empty_attribution(),
        },
        AnnotatedDomainEvent {
            event: DomainEvent::NationCapitulated {
                nation: minor_nation("canada"),
                victor_side: PlayableSide::Axis,
            },
            attribution: empty_attribution(),
        },
        AnnotatedDomainEvent {
            event: DomainEvent::SurpriseEncounter {
                moving_unit_id: slug("uk_infantry_1"),
                halting_hex: HexCoord::new(0, 2),
                spotted_enemy_hex: HexCoord::new(4, 1),
                spotted_enemy_unit_id: slug("germany_armor_1"),
            },
            attribution: EventAttribution {
                former_facility_owner_side: None,
                moving_entity_side: Some(allies.clone()),
                contacted_entity_side: Some(axis.clone()),
            },
        },
        AnnotatedDomainEvent {
            event: DomainEvent::SurpriseEncounter {
                moving_unit_id: slug("uk_infantry_1"),
                halting_hex: HexCoord::new(1, 1),
                spotted_enemy_hex: HexCoord::new(3, 0),
                spotted_enemy_unit_id: slug("germany_armor_1"),
            },
            attribution: EventAttribution {
                former_facility_owner_side: None,
                moving_entity_side: Some(allies.clone()),
                contacted_entity_side: Some(axis.clone()),
            },
        },
        AnnotatedDomainEvent {
            event: DomainEvent::ZocContact {
                moving_unit_id: slug("uk_infantry_1"),
                halted_hex: HexCoord::new(1, 1),
                contact_hexes: vec![HexCoord::new(4, 1)],
            },
            attribution: EventAttribution {
                former_facility_owner_side: None,
                moving_entity_side: Some(allies.clone()),
                contacted_entity_side: None,
            },
        },
        AnnotatedDomainEvent {
            event: DomainEvent::NonCombatSeaContact {
                task_force_id: slug("germany_task_force_1"),
                halted_hex: HexCoord::new(3, 0),
                neutral_hex: HexCoord::new(2, 0),
            },
            attribution: EventAttribution {
                former_facility_owner_side: None,
                moving_entity_side: Some(axis.clone()),
                contacted_entity_side: None,
            },
        },
        AnnotatedDomainEvent {
            event: DomainEvent::WarEntered {
                nation: major_nation("usa"),
                side_id: allies.clone(),
            },
            attribution: empty_attribution(),
        },
        AnnotatedDomainEvent {
            event: DomainEvent::MinorAligned {
                minor_nation_id: slug("norway"),
                controlling_major_power: slug("uk"),
                command_node_id: slug("uk_theater_west"),
            },
            attribution: empty_attribution(),
        },
        AnnotatedDomainEvent {
            event: DomainEvent::MinorSpawned {
                minor_nation_id: slug("poland"),
                controlling_major_power: slug("uk"),
                command_node_id: slug("uk_theater_west"),
            },
            attribution: empty_attribution(),
        },
        AnnotatedDomainEvent {
            event: DomainEvent::FacilityReconciled {
                hex: HexCoord::new(4, 0),
                relocated_ships: vec![slug("germany_port_ship_1")],
                destroyed_ships: vec![slug("germany_destroyer_1")],
                relocated_air_wings: vec![slug("germany_air_wing_1")],
                destroyed_air_wings: Vec::new(),
            },
            attribution: EventAttribution {
                former_facility_owner_side: Some(axis.clone()),
                moving_entity_side: None,
                contacted_entity_side: None,
            },
        },
        AnnotatedDomainEvent {
            event: DomainEvent::FacilityReconciled {
                hex: HexCoord::new(7, 0),
                relocated_ships: Vec::new(),
                destroyed_ships: Vec::new(),
                relocated_air_wings: vec![slug("germany_air_wing_1")],
                destroyed_air_wings: Vec::new(),
            },
            attribution: EventAttribution {
                former_facility_owner_side: Some(axis.clone()),
                moving_entity_side: None,
                contacted_entity_side: None,
            },
        },
        AnnotatedDomainEvent {
            event: DomainEvent::VictoryTriggered {
                winner: PlayableSide::Allies,
            },
            attribution: empty_attribution(),
        },
    ];

    session
        .mutate_world(move |_| Ok(((), all_ten_events, Vec::new())))
        .expect("emit all 10 domain event variants");

    let allies_log = session.turn_event_log(&allies).expect("allies log");
    let axis_log = session.turn_event_log(&axis).expect("axis log");
    let norway_log = session.turn_event_log(&neutral_norway).expect("norway log");

    assert_eq!(allies_log.entries.len(), 10);
    assert_eq!(axis_log.entries.len(), 11);
    assert_eq!(norway_log.entries.len(), 6);

    for log in [&allies_log, &axis_log, &norway_log] {
        for (index, entry) in log.entries.iter().enumerate() {
            assert_eq!(entry.sequence, index as u32);
        }
        assert!(
            log.entries
                .iter()
                .any(|entry| matches!(entry.event, FilteredDomainEvent::HexCaptured { .. }))
        );
        assert!(
            log.entries
                .iter()
                .any(|entry| matches!(entry.event, FilteredDomainEvent::NationCapitulated { .. }))
        );
        assert!(
            log.entries
                .iter()
                .any(|entry| matches!(entry.event, FilteredDomainEvent::WarEntered { .. }))
        );
        assert!(log.entries.iter().any(|entry| matches!(
            entry.event,
            FilteredDomainEvent::VictoryTriggered {
                winner: PlayableSide::Allies
            }
        )));
    }

    // MinorAligned and MinorSpawned expose command_node_id strictly to controlling side (Allies).
    assert!(allies_log.entries.iter().any(|entry| matches!(
        &entry.event,
        FilteredDomainEvent::MinorAligned { command_node_id: Some(node), .. }
            if node == &slug("uk_theater_west")
    )));
    assert!(allies_log.entries.iter().any(|entry| matches!(
        &entry.event,
        FilteredDomainEvent::MinorSpawned { command_node_id: Some(node), .. }
            if node == &slug("uk_theater_west")
    )));
    for non_controlling_log in [&axis_log, &norway_log] {
        assert!(non_controlling_log.entries.iter().any(|entry| matches!(
            entry.event,
            FilteredDomainEvent::MinorAligned {
                command_node_id: None,
                ..
            }
        )));
        assert!(non_controlling_log.entries.iter().any(|entry| matches!(
            entry.event,
            FilteredDomainEvent::MinorSpawned {
                command_node_id: None,
                ..
            }
        )));
    }

    // SurpriseEncounter: moving_entity_side sees both halting_hexes; contacted Axis redacts unseen (0, 2).
    let allies_encounters: Vec<Option<HexCoord>> = allies_log
        .entries
        .iter()
        .filter_map(|entry| match entry.event {
            FilteredDomainEvent::SurpriseEncounter { halting_hex, .. } => Some(halting_hex),
            _ => None,
        })
        .collect();
    assert_eq!(
        allies_encounters,
        vec![Some(HexCoord::new(0, 2)), Some(HexCoord::new(1, 1))]
    );
    let axis_encounters: Vec<Option<HexCoord>> = axis_log
        .entries
        .iter()
        .filter_map(|entry| match entry.event {
            FilteredDomainEvent::SurpriseEncounter { halting_hex, .. } => Some(halting_hex),
            _ => None,
        })
        .collect();
    assert_eq!(axis_encounters, vec![None, Some(HexCoord::new(1, 1))]);

    // Third-party Norway excludes SurpriseEncounter, ZocContact, NonCombatSeaContact, FacilityReconciled.
    assert!(!norway_log.entries.iter().any(|entry| matches!(
        entry.event,
        FilteredDomainEvent::SurpriseEncounter { .. }
            | FilteredDomainEvent::ZocContact { .. }
            | FilteredDomainEvent::NonCombatSeaContact { .. }
            | FilteredDomainEvent::FacilityReconciled { .. }
    )));
    assert!(
        allies_log
            .entries
            .iter()
            .any(|entry| matches!(entry.event, FilteredDomainEvent::ZocContact { .. }))
    );
    assert!(
        !axis_log
            .entries
            .iter()
            .any(|entry| matches!(entry.event, FilteredDomainEvent::ZocContact { .. }))
    );
    assert!(
        axis_log
            .entries
            .iter()
            .any(|entry| matches!(entry.event, FilteredDomainEvent::NonCombatSeaContact { .. }))
    );
    assert!(
        !allies_log
            .entries
            .iter()
            .any(|entry| matches!(entry.event, FilteredDomainEvent::NonCombatSeaContact { .. }))
    );

    // FacilityReconciled at visible (4, 0) redacts relocated_* for Allies; unseen (7, 0) dropped.
    let allies_reconciled: Vec<&FilteredDomainEvent> = allies_log
        .entries
        .iter()
        .map(|entry| &entry.event)
        .filter(|event| matches!(event, FilteredDomainEvent::FacilityReconciled { .. }))
        .collect();
    assert_eq!(allies_reconciled.len(), 1);
    assert!(matches!(
        allies_reconciled[0],
        FilteredDomainEvent::FacilityReconciled {
            hex,
            relocated_ships,
            destroyed_ships,
            relocated_air_wings,
            ..
        } if *hex == HexCoord::new(4, 0)
            && relocated_ships.is_empty()
            && relocated_air_wings.is_empty()
            && destroyed_ships == &vec![slug("germany_destroyer_1")]
    ));
    let axis_reconciled_count = axis_log
        .entries
        .iter()
        .filter(|entry| {
            matches!(
                &entry.event,
                FilteredDomainEvent::FacilityReconciled { relocated_air_wings, .. }
                    if !relocated_air_wings.is_empty()
            )
        })
        .count();
    assert_eq!(axis_reconciled_count, 2);
}

/// Verifies Stage 2 active-side event filtering evaluates against `frozen_fow` and `TurnEventLog`
/// enforces strict JSON round-trip and `deny_unknown_fields` (`INV-2`, `INV-3`).
#[test]
fn stage2_event_filtering_uses_frozen_fow_and_turn_event_log_enforces_strict_json() {
    let mut stage2_session = FowSession::new(baseline_world(402));
    stage2_session.begin_stage2().expect("enter Stage 2");
    let stage2_action = TurnAction::Economy {
        action: EconomyAction::InvestResearch {
            tech_track_id: slug("armor"),
            ic_spend: SafeI64::new(5).expect("safe"),
        },
    };
    let stage2_result = stage2_session
        .execute_action(&AllowAllValidator, &stage2_action, |world| {
            let unit_id = world.allocate_unit_id().map_err(|_| FowError {
                code: FowErrorCode::SimCoreError,
                message: "alloc failed",
            })?;
            world
                .spawn_ground_unit(
                    unit_id,
                    GroundUnitState {
                        unit_type_id: slug("armor_div"),
                        owner_nation: major_nation("uk"),
                        command_node_id: slug("uk_theater_west"),
                        location: GroundUnitLocation::LandHex { hex: hex_id(6, 0) },
                        strength_bps: 10_000,
                        veterancy: VeterancyXp::ZERO,
                        entrenchment: 0,
                        movement_points_remaining: 4,
                        has_acted: false,
                        refit_tier: 0,
                    },
                )
                .map_err(|_| FowError {
                    code: FowErrorCode::SimCoreError,
                    message: "spawn failed",
                })?;
            Ok((
                vec![AnnotatedDomainEvent {
                    event: DomainEvent::FacilityReconciled {
                        hex: HexCoord::new(7, 0),
                        relocated_ships: Vec::new(),
                        destroyed_ships: Vec::new(),
                        relocated_air_wings: vec![slug("germany_air_wing_1")],
                        destroyed_air_wings: Vec::new(),
                    },
                    attribution: EventAttribution {
                        former_facility_owner_side: Some(slug("axis")),
                        moving_entity_side: None,
                        contacted_entity_side: None,
                    },
                }],
                Vec::new(),
            ))
        })
        .expect("Stage 2 action succeeds");
    assert!(
        stage2_result.events.is_empty(),
        "Stage 2 active-side event filtering must evaluate visibility against frozen_fow"
    );

    let allies_log = stage2_session
        .turn_event_log(&slug("allies"))
        .expect("read TurnEventLog");
    let encoded_log = serde_json::to_string(&allies_log).expect("serialize TurnEventLog");
    assert_eq!(
        TurnEventLog::from_json_str(&encoded_log).expect("round-trip TurnEventLog"),
        allies_log
    );
    let poisoned_log = with_injected_unknown_field(&allies_log);
    assert_eq!(
        TurnEventLog::from_json_str(&poisoned_log)
            .expect_err("TurnEventLog must reject unknown fields")
            .code,
        FowErrorCode::SerializationError
    );
}

/// Verifies `RawCombatReport` -> `CombatReport` filtering across visible non-`report.hex`
/// participants (rule a), `report.hex` participants (rule b), melee-adjacent ground units (rule c),
/// destroyed lists, third-party unseen drop, public hex-owner `defender_nations` fallback,
/// `own_combat_support_summary` stripping, and strict `deny_unknown_fields` JSON (`INV-2 / G-2`).
#[test]
fn combat_report_filtering_enforces_visibility_destroyed_fallback_and_strict_json() {
    let mut session = FowSession::new(baseline_world(403));
    let allies: SideId = slug("allies");
    let axis: SideId = slug("axis");
    let neutral_norway: SideId = slug("neutral_norway");

    // Allies sees (4, 0) (for rule-a visible non-report.hex attachment) while (5, 1) and (7, 0)
    // remain unseen. Norway sees strictly (4, 1) as a third-party observer.
    session
        .apply_recon_sweep(&allies, &[hex_id(4, 0)])
        .expect("Allies sees (4, 0)");
    session
        .apply_recon_sweep(&neutral_norway, &[hex_id(4, 1)])
        .expect("Norway sees (4, 1)");

    let melee_report = RawCombatReport {
        turn: 1,
        domain: CombatDomain::Ground,
        hex: HexCoord::new(4, 1),
        attacker_side: allies.clone(),
        defender_side: axis.clone(),
        attacker_nations: BTreeSet::from([major_nation("uk"), minor_nation("canada")]),
        defender_nations: BTreeSet::from([major_nation("germany")]),
        attacker_participants: vec![
            RawCombatParticipant {
                participant: CombatParticipantRef::GroundUnit {
                    id: slug("uk_infantry_1"),
                },
                owner_nation: major_nation("uk"),
                hex: HexCoord::new(4, 1),
            },
            RawCombatParticipant {
                participant: CombatParticipantRef::AirWing {
                    id: slug("uk_air_wing_1"),
                },
                owner_nation: major_nation("uk"),
                hex: HexCoord::new(0, 1),
            },
            RawCombatParticipant {
                participant: CombatParticipantRef::GroundUnit {
                    id: slug("canada_infantry_1"),
                },
                owner_nation: minor_nation("canada"),
                hex: HexCoord::new(0, 2),
            },
        ],
        defender_participants: vec![
            RawCombatParticipant {
                participant: CombatParticipantRef::GroundUnit {
                    id: slug("germany_armor_1"),
                },
                owner_nation: major_nation("germany"),
                hex: HexCoord::new(4, 1),
            },
            RawCombatParticipant {
                participant: CombatParticipantRef::GroundUnit {
                    id: slug("germany_reserve_1"),
                },
                owner_nation: major_nation("germany"),
                hex: HexCoord::new(5, 1),
            },
            RawCombatParticipant {
                participant: CombatParticipantRef::FixedAttachment {
                    id: slug("coastal_battery_germany"),
                },
                owner_nation: major_nation("germany"),
                hex: HexCoord::new(4, 0),
            },
            RawCombatParticipant {
                participant: CombatParticipantRef::AirWing {
                    id: slug("germany_air_wing_1"),
                },
                owner_nation: major_nation("germany"),
                hex: HexCoord::new(7, 0),
            },
        ],
        attacker_losses_bps: 500,
        defender_losses_bps: 1_200,
        attacker_destroyed: vec![
            RawCombatParticipant {
                participant: CombatParticipantRef::GroundUnit {
                    id: slug("uk_infantry_1"),
                },
                owner_nation: major_nation("uk"),
                hex: HexCoord::new(4, 1),
            },
            RawCombatParticipant {
                participant: CombatParticipantRef::GroundUnit {
                    id: slug("canada_infantry_1"),
                },
                owner_nation: minor_nation("canada"),
                hex: HexCoord::new(0, 2),
            },
        ],
        defender_destroyed: vec![
            RawCombatParticipant {
                participant: CombatParticipantRef::GroundUnit {
                    id: slug("germany_armor_1"),
                },
                owner_nation: major_nation("germany"),
                hex: HexCoord::new(4, 1),
            },
            RawCombatParticipant {
                participant: CombatParticipantRef::GroundUnit {
                    id: slug("germany_reserve_1"),
                },
                owner_nation: major_nation("germany"),
                hex: HexCoord::new(5, 1),
            },
            RawCombatParticipant {
                participant: CombatParticipantRef::AirWing {
                    id: slug("germany_air_wing_1"),
                },
                owner_nation: major_nation("germany"),
                hex: HexCoord::new(7, 0),
            },
        ],
        hex_captured: false,
        cas_applied: true,
        shore_bombardment_applied: false,
        own_combat_support_summary: Some(CombatSupportView {
            target_hex: HexCoord::new(4, 1),
            attacker_side: PlayableSide::Allies,
            cas_attack_bonus_bps: 500,
            cas_defense_penalty_bps: 200,
            shore_bombardment_attack_bonus_bps: 0,
            shore_bombardment_defense_penalty_bps: 0,
            supporting_air_wings: BTreeSet::from([slug("uk_air_wing_1")]),
            supporting_task_forces: BTreeSet::new(),
        }),
        infra_damage_delta: 4,
    };

    // Unseen bombing at Berlin (7, 0) whose sole defender is at unseen (6, 0): dropped for Norway,
    // defender_participants empty for Allies, yet defender_nations retains Germany via hex owner.
    let bombing_fallback_report = RawCombatReport {
        turn: 1,
        domain: CombatDomain::StrategicBombing,
        hex: HexCoord::new(7, 0),
        attacker_side: allies.clone(),
        defender_side: axis.clone(),
        attacker_nations: BTreeSet::from([major_nation("uk")]),
        defender_nations: BTreeSet::from([major_nation("germany")]),
        attacker_participants: vec![RawCombatParticipant {
            participant: CombatParticipantRef::AirWing {
                id: slug("uk_air_wing_1"),
            },
            owner_nation: major_nation("uk"),
            hex: HexCoord::new(0, 1),
        }],
        defender_participants: vec![RawCombatParticipant {
            participant: CombatParticipantRef::AirWing {
                id: slug("germany_air_wing_1"),
            },
            owner_nation: major_nation("germany"),
            hex: HexCoord::new(6, 0),
        }],
        attacker_losses_bps: 50,
        defender_losses_bps: 0,
        attacker_destroyed: Vec::new(),
        defender_destroyed: Vec::new(),
        hex_captured: false,
        cas_applied: false,
        shore_bombardment_applied: false,
        own_combat_support_summary: None,
        infra_damage_delta: 6,
    };

    session
        .mutate_world(move |_| Ok(((), Vec::new(), vec![melee_report, bombing_fallback_report])))
        .expect("emit melee and bombing reports");

    let allies_reports = session.combat_reports(&allies).expect("allies reports");
    let axis_reports = session.combat_reports(&axis).expect("axis reports");
    let norway_reports = session
        .combat_reports(&neutral_norway)
        .expect("norway reports");

    assert_eq!(allies_reports.reports.len(), 2);
    assert_eq!(axis_reports.reports.len(), 2);
    assert_eq!(
        norway_reports.reports.len(),
        1,
        "third-party neutral must drop combat reports on unseen hexes"
    );

    // Allies melee report retains rule-(a) (4, 0), rule-(b) (4, 1), rule-(c) (5, 1), redacts (7, 0).
    let allies_melee = &allies_reports.reports[0];
    assert_eq!(allies_melee.report_seq, 0);
    assert!(allies_melee.own_combat_support_summary.is_some());
    assert_eq!(allies_melee.attacker_participants.len(), 3);
    assert_eq!(allies_melee.attacker_destroyed.len(), 2);
    assert_eq!(
        allies_melee.defender_participants,
        vec![
            CombatParticipantRef::GroundUnit {
                id: slug("germany_armor_1"),
            },
            CombatParticipantRef::GroundUnit {
                id: slug("germany_reserve_1"),
            },
            CombatParticipantRef::FixedAttachment {
                id: slug("coastal_battery_germany"),
            },
        ]
    );
    assert_eq!(
        allies_melee.defender_destroyed,
        vec![
            CombatParticipantRef::GroundUnit {
                id: slug("germany_armor_1"),
            },
            CombatParticipantRef::GroundUnit {
                id: slug("germany_reserve_1"),
            },
        ]
    );

    // Allies bombing report redacts unseen air wing yet retains Germany via public report.hex owner.
    let allies_bombing = &allies_reports.reports[1];
    assert!(allies_bombing.defender_participants.is_empty());
    assert_eq!(
        allies_bombing.defender_nations,
        BTreeSet::from([major_nation("germany")])
    );

    // Axis melee report strips support, redacts unseen (0, 1)/(0, 2) attackers/destroyed, narrows nations.
    let axis_melee = &axis_reports.reports[0];
    assert_eq!(axis_melee.own_combat_support_summary, None);
    assert_eq!(
        axis_melee.attacker_participants,
        vec![CombatParticipantRef::GroundUnit {
            id: slug("uk_infantry_1"),
        }]
    );
    assert_eq!(
        axis_melee.attacker_destroyed,
        vec![CombatParticipantRef::GroundUnit {
            id: slug("uk_infantry_1"),
        }]
    );
    assert_eq!(
        axis_melee.attacker_nations,
        BTreeSet::from([major_nation("uk")])
    );

    // Norway third-party sees strictly (4, 1) (no melee exemption, no (4, 0) rule-a, no support).
    let norway_melee = &norway_reports.reports[0];
    assert_eq!(norway_melee.own_combat_support_summary, None);
    assert_eq!(
        norway_melee.defender_participants,
        vec![CombatParticipantRef::GroundUnit {
            id: slug("germany_armor_1"),
        }]
    );
    assert_eq!(
        norway_melee.defender_destroyed,
        vec![CombatParticipantRef::GroundUnit {
            id: slug("germany_armor_1"),
        }]
    );

    // Round-trip & deny_unknown_fields (injecting extra field into valid JSON) on both DTOs.
    let encoded_report = serde_json::to_string(allies_melee).expect("ser CombatReport");
    assert_eq!(
        CombatReport::from_json_str(&encoded_report).expect("round-trip CombatReport"),
        *allies_melee
    );
    let encoded_log = serde_json::to_string(&allies_reports).expect("ser CombatReportLog");
    assert_eq!(
        CombatReportLog::from_json_str(&encoded_log).expect("round-trip CombatReportLog"),
        allies_reports
    );
    assert_eq!(
        CombatReport::from_json_str(&with_injected_unknown_field(allies_melee))
            .expect_err("CombatReport must reject unknown fields")
            .code,
        FowErrorCode::SerializationError
    );
    assert_eq!(
        CombatReportLog::from_json_str(&with_injected_unknown_field(&allies_reports))
            .expect_err("CombatReportLog must reject unknown fields")
            .code,
        FowErrorCode::SerializationError
    );
}

/// Verifies rule-(c) combat report melee exemption rejects non-melee domains (`Naval`, `Air`,
/// `StrategicBombing`), non-`GroundUnit` participants at distance 1, and sides lacking a melee
/// `GroundUnit`, while permitting `Ground`/`SurpriseAmbush`/`Amphibious` melee contacts (`INV-2`).
#[test]
fn combat_report_melee_exemption_enforces_domain_unit_kind_and_melee_side_guards() {
    let cases: &[(&str, CombatDomain, bool, bool, bool)] = &[
        // (label, domain, attacker_has_melee_ground, defender_is_ground_unit, expect_retained)
        (
            "naval_domain_no_exemption",
            CombatDomain::Naval,
            true,
            true,
            false,
        ),
        (
            "air_domain_no_exemption",
            CombatDomain::Air,
            true,
            true,
            false,
        ),
        (
            "strategic_bombing_no_exemption",
            CombatDomain::StrategicBombing,
            true,
            true,
            false,
        ),
        (
            "ground_non_ground_defender_at_dist_1_no_exemption",
            CombatDomain::Ground,
            true,
            false,
            false,
        ),
        (
            "ground_attacker_without_melee_ground_unit_no_exemption",
            CombatDomain::Ground,
            false,
            true,
            false,
        ),
        (
            "ground_melee_retains_adjacent_ground_unit",
            CombatDomain::Ground,
            true,
            true,
            true,
        ),
        (
            "surprise_ambush_retains_adjacent_ground_unit",
            CombatDomain::SurpriseAmbush,
            true,
            true,
            true,
        ),
        (
            "amphibious_retains_adjacent_ground_unit",
            CombatDomain::Amphibious,
            true,
            true,
            true,
        ),
    ];

    for &(label, domain, attacker_has_melee_ground, defender_is_ground_unit, expect_retained) in
        cases
    {
        let mut session = FowSession::new(baseline_world(410));
        let allies: SideId = slug("allies");
        let attacker_participant = if attacker_has_melee_ground {
            RawCombatParticipant {
                participant: CombatParticipantRef::GroundUnit {
                    id: slug("uk_infantry_1"),
                },
                owner_nation: major_nation("uk"),
                hex: HexCoord::new(4, 1),
            }
        } else {
            RawCombatParticipant {
                participant: CombatParticipantRef::AirWing {
                    id: slug("uk_air_wing_1"),
                },
                owner_nation: major_nation("uk"),
                hex: HexCoord::new(0, 1),
            }
        };
        let adjacent_defender_ref = if defender_is_ground_unit {
            CombatParticipantRef::GroundUnit {
                id: slug("germany_reserve_1"),
            }
        } else {
            CombatParticipantRef::FixedAttachment {
                id: slug("coastal_battery_germany"),
            }
        };
        let report = RawCombatReport {
            turn: 1,
            domain,
            hex: HexCoord::new(4, 1),
            attacker_side: allies.clone(),
            defender_side: slug("axis"),
            attacker_nations: BTreeSet::from([major_nation("uk")]),
            defender_nations: BTreeSet::from([major_nation("germany")]),
            attacker_participants: vec![attacker_participant],
            defender_participants: vec![RawCombatParticipant {
                participant: adjacent_defender_ref.clone(),
                owner_nation: major_nation("germany"),
                hex: HexCoord::new(5, 1),
            }],
            attacker_losses_bps: 100,
            defender_losses_bps: 100,
            attacker_destroyed: Vec::new(),
            defender_destroyed: Vec::new(),
            hex_captured: false,
            cas_applied: false,
            shore_bombardment_applied: false,
            own_combat_support_summary: None,
            infra_damage_delta: 0,
        };

        session
            .mutate_world(move |_| Ok(((), Vec::new(), vec![report])))
            .expect("emit melee matrix report");
        let allies_log = session.combat_reports(&allies).expect("allies combat log");
        let retained = allies_log.reports[0]
            .defender_participants
            .contains(&adjacent_defender_ref);
        assert_eq!(retained, expect_retained, "melee matrix case `{label}`");
    }
}

/// Verifies per-side drop-newest buffer caps (`MAX_TURN_EVENT_LOG_ENTRIES = 4_096` and
/// `MAX_COMBAT_REPORTS_PER_TURN = 1_024`) with isolated `truncated_count` while `ApplyActionResult`
/// continues returning the current action's filtered outputs (`INV-2`, `INV-5`).
#[test]
fn per_side_event_and_combat_buffers_enforce_drop_newest_caps_without_hiding_action_result() {
    assert_eq!(MAX_TURN_EVENT_LOG_ENTRIES, 4_096);
    assert_eq!(MAX_COMBAT_REPORTS_PER_TURN, 1_024);

    let mut session = FowSession::new(baseline_world(404));
    let allies: SideId = slug("allies");
    let axis: SideId = slug("axis");

    let burst_events: Vec<AnnotatedDomainEvent> = (0..(MAX_TURN_EVENT_LOG_ENTRIES + 2))
        .map(|_| AnnotatedDomainEvent {
            event: DomainEvent::ZocContact {
                moving_unit_id: slug("uk_infantry_1"),
                halted_hex: HexCoord::new(1, 1),
                contact_hexes: vec![HexCoord::new(4, 1)],
            },
            attribution: EventAttribution {
                former_facility_owner_side: None,
                moving_entity_side: Some(allies.clone()),
                contacted_entity_side: None,
            },
        })
        .collect();
    session
        .mutate_world(move |_| Ok(((), burst_events, Vec::new())))
        .expect("emit burst events");

    let allies_events = session.turn_event_log(&allies).expect("allies events");
    assert_eq!(allies_events.entries.len(), MAX_TURN_EVENT_LOG_ENTRIES);
    assert_eq!(allies_events.truncated_count, 2);
    let axis_events = session.turn_event_log(&axis).expect("axis events");
    assert_eq!(axis_events.entries.len(), 0);
    assert_eq!(axis_events.truncated_count, 0);

    let burst_reports: Vec<RawCombatReport> = (0..MAX_COMBAT_REPORTS_PER_TURN)
        .map(|_| sample_naval_report(HexCoord::new(3, 0)))
        .collect();
    session
        .mutate_world(move |_| Ok(((), Vec::new(), burst_reports)))
        .expect("fill combat report buffer to cap");

    let action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    let action_result = session
        .execute_action(&AllowAllValidator, &action, move |_| {
            Ok((
                vec![AnnotatedDomainEvent {
                    event: DomainEvent::ZocContact {
                        moving_unit_id: slug("uk_infantry_1"),
                        halted_hex: HexCoord::new(1, 1),
                        contact_hexes: vec![HexCoord::new(4, 1)],
                    },
                    attribution: EventAttribution {
                        former_facility_owner_side: None,
                        moving_entity_side: Some(slug("allies")),
                        contacted_entity_side: None,
                    },
                }],
                vec![sample_naval_report(HexCoord::new(3, 0))],
            ))
        })
        .expect("execute_action after caps");

    assert_eq!(action_result.events.len(), 1);
    assert_eq!(action_result.combat_reports.len(), 1);
    assert_eq!(
        action_result.combat_reports[0].report_seq,
        MAX_COMBAT_REPORTS_PER_TURN as u32
    );
    assert_eq!(
        session
            .turn_event_log(&allies)
            .expect("after")
            .truncated_count,
        3
    );
    let after_reports = session.combat_reports(&allies).expect("reports after");
    assert_eq!(after_reports.reports.len(), MAX_COMBAT_REPORTS_PER_TURN);
    assert_eq!(after_reports.truncated_count, 1);
}

/// Verifies `FowSession::complete_turn` 8-step lifecycle across co-allied retention (`uk -> usa`),
/// end-of-side-half reveal & event/combat buffer clearing (`usa -> germany`), neutral round-rollover
/// clearing (`turn 1 -> turn 2`), and vacated neutral pruning (`INV-2 / G-2`, `INV-5`).
#[test]
fn complete_turn_lifecycle_preserves_co_allied_logs_clears_side_half_and_rolls_over_neutrals() {
    let mut session = FowSession::new(baseline_world(405));
    let allies: SideId = slug("allies");
    let axis: SideId = slug("axis");
    let neutral_norway: SideId = slug("neutral_norway");

    session
        .apply_recon_sweep(&allies, &[hex_id(7, 0)])
        .expect("Allies transient reveal on (7, 0)");
    session
        .apply_recon_sweep(&neutral_norway, &[hex_id(3, 0)])
        .expect("Norway sees (3, 0) naval battle");
    session
        .mutate_world(|_| {
            Ok((
                (),
                vec![AnnotatedDomainEvent {
                    event: DomainEvent::HexCaptured {
                        hex: HexCoord::new(4, 1),
                        old_owner: Some(major_nation("germany")),
                        new_owner: major_nation("uk"),
                        has_port: false,
                        has_airfield: false,
                    },
                    attribution: empty_attribution(),
                }],
                vec![sample_naval_report(HexCoord::new(3, 0))],
            ))
        })
        .expect("emit Turn 1 event and combat report");

    // 1. Co-allied UK -> USA retains transient reveals AND both event and combat buffers.
    let uk_end = session
        .complete_turn(|world| {
            world
                .advance_turn(1, PlayableSide::Allies, slug("usa"))
                .map_err(|_| FowError {
                    code: FowErrorCode::SimCoreError,
                    message: "advance UK -> USA failed",
                })?;
            Ok((Vec::new(), Vec::new()))
        })
        .expect("UK complete_turn succeeds");
    assert_eq!(uk_end.completed_turn, 1);
    assert_eq!(uk_end.completed_power, slug("uk"));
    assert_eq!(uk_end.completed_side_id, allies);
    assert!(!uk_end.transient_reveals_cleared);
    assert_eq!(uk_end.turn_event_log.turn, 1);
    assert_eq!(uk_end.turn_event_log.entries.len(), 1);
    assert_eq!(uk_end.combat_reports.turn, 1);
    assert_eq!(uk_end.combat_reports.reports.len(), 1);
    assert_eq!(uk_end.next_active_power, slug("usa"));
    assert!(
        session
            .active_fow_view()
            .expect("USA view")
            .is_hex_visible(hex_id(7, 0))
    );
    assert_eq!(
        session
            .turn_event_log(&allies)
            .expect("retained")
            .entries
            .len(),
        1
    );
    assert_eq!(
        session
            .combat_reports(&allies)
            .expect("retained")
            .reports
            .len(),
        1
    );

    // 2. End-of-side-half USA -> Germany filters end-of-turn outputs before clearing Allies buffers.
    let usa_end = session
        .complete_turn(|world| {
            world
                .advance_turn(1, PlayableSide::Axis, slug("germany"))
                .map_err(|_| FowError {
                    code: FowErrorCode::SimCoreError,
                    message: "advance USA -> Germany failed",
                })?;
            Ok((
                vec![AnnotatedDomainEvent {
                    event: DomainEvent::FacilityReconciled {
                        hex: HexCoord::new(7, 0),
                        relocated_ships: Vec::new(),
                        destroyed_ships: Vec::new(),
                        relocated_air_wings: vec![slug("germany_air_wing_1")],
                        destroyed_air_wings: Vec::new(),
                    },
                    attribution: EventAttribution {
                        former_facility_owner_side: Some(slug("axis")),
                        moving_entity_side: None,
                        contacted_entity_side: None,
                    },
                }],
                vec![sample_naval_report(HexCoord::new(3, 0))],
            ))
        })
        .expect("USA complete_turn succeeds");
    assert!(usa_end.transient_reveals_cleared);
    assert_eq!(usa_end.turn_event_log.turn, 1);
    assert_eq!(usa_end.turn_event_log.entries.len(), 2);
    assert_eq!(usa_end.combat_reports.turn, 1);
    assert_eq!(usa_end.combat_reports.reports.len(), 2);
    assert!(
        !session
            .fow_view(&allies)
            .expect("Allies view")
            .is_hex_visible(hex_id(7, 0))
    );
    assert!(
        session
            .turn_event_log(&allies)
            .expect("cleared")
            .entries
            .is_empty()
    );
    assert!(
        session
            .combat_reports(&allies)
            .expect("cleared")
            .reports
            .is_empty()
    );
    assert_eq!(
        session
            .turn_event_log(&axis)
            .expect("Axis log")
            .entries
            .len(),
        2
    );
    assert_eq!(
        session
            .combat_reports(&axis)
            .expect("Axis reports")
            .reports
            .len(),
        2
    );
    assert_eq!(
        session
            .turn_event_log(&neutral_norway)
            .expect("Norway log")
            .entries
            .len(),
        1
    );
    assert_eq!(
        session
            .combat_reports(&neutral_norway)
            .expect("Norway reports")
            .reports
            .len(),
        2
    );

    // 3. Round rollover Germany (Turn 1) -> UK (Turn 2) clears Axis and neutral_norway buffers.
    let germany_end = session
        .complete_turn(|world| {
            world
                .advance_turn(2, PlayableSide::Allies, slug("uk"))
                .map_err(|_| FowError {
                    code: FowErrorCode::SimCoreError,
                    message: "advance Germany -> UK Turn 2 failed",
                })?;
            Ok((Vec::new(), Vec::new()))
        })
        .expect("Germany complete_turn round rollover succeeds");
    assert_eq!(germany_end.completed_turn, 1);
    assert_eq!(germany_end.next_turn, 2);
    assert!(germany_end.transient_reveals_cleared);
    assert_eq!(germany_end.combat_reports.turn, 1);
    assert_eq!(germany_end.combat_reports.reports.len(), 2);
    assert!(
        session
            .turn_event_log(&axis)
            .expect("Axis cleared")
            .entries
            .is_empty()
    );
    assert!(
        session
            .combat_reports(&axis)
            .expect("Axis cleared")
            .reports
            .is_empty()
    );
    assert!(
        session
            .turn_event_log(&neutral_norway)
            .expect("Norway cleared")
            .entries
            .is_empty()
    );
    assert!(
        session
            .combat_reports(&neutral_norway)
            .expect("Norway cleared")
            .reports
            .is_empty()
    );

    // 4. Aligning Norway vacates neutral_norway; complete_turn prunes vacated neutral buffers.
    session
        .mutate_world(|world| {
            world
                .align_or_spawn_minor_nation(
                    &slug("norway"),
                    &slug("uk"),
                    Some(slug("uk_theater_west")),
                )
                .map_err(|_| FowError {
                    code: FowErrorCode::SimCoreError,
                    message: "align Norway failed",
                })?;
            Ok(((), Vec::new(), Vec::new()))
        })
        .expect("align Norway to UK");
    session
        .complete_turn(|world| {
            world
                .advance_turn(2, PlayableSide::Allies, slug("usa"))
                .map_err(|_| FowError {
                    code: FowErrorCode::SimCoreError,
                    message: "advance Turn 2 UK -> USA failed",
                })?;
            Ok((Vec::new(), Vec::new()))
        })
        .expect("complete_turn prunes vacated neutral buffer");
    assert_eq!(
        session
            .turn_event_log(&neutral_norway)
            .expect_err("vacated neutral event log fails InactiveSide")
            .code,
        FowErrorCode::InactiveSide
    );
    assert_eq!(
        session
            .combat_reports(&neutral_norway)
            .expect_err("vacated neutral combat log fails InactiveSide")
            .code,
        FowErrorCode::InactiveSide
    );
}
