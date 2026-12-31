//! Integration tests for `annotate_campaign_events` and eager per-side `FowSession` event
//! redaction across `execute_action`, `mutate_world`, and `complete_turn` (`G-1`, `INV-2`).

mod common;

use campaign_and_events::{
    annotate_campaign_events, evaluate_campaign_events, evaluate_victory, execute_campaign_action,
};
use common::{
    campaign_sandbox_bundle, campaign_sandbox_world, composite_with_campaign, major_nation,
    minor_nation, slug, world_with_uk_active,
};
use fog_of_war::{FilteredDomainEvent, FowSession};
use scenario_schema::{DeclarativeEventDef, EventEffect};
use sim_core::{CampaignAction, ConditionExpr, DomainEvent, HexCoord, PlayableSide, TurnAction};

/// Verifies `annotate_campaign_events` wraps all 6 Cut 9 `DomainEvent` variants with empty
/// `EventAttribution` fields in order (`G-1`, `INV-2`).
#[test]
fn annotate_campaign_events_wraps_all_six_variants_with_empty_attribution() {
    let sample_events = vec![
        DomainEvent::WarEntered {
            nation: major_nation("usa"),
            side_id: slug("allies"),
        },
        DomainEvent::MinorAligned {
            minor_nation_id: slug("norway"),
            controlling_major_power: slug("germany"),
            command_node_id: slug("minor_theater_norway"),
        },
        DomainEvent::MinorSpawned {
            minor_nation_id: slug("poland"),
            controlling_major_power: slug("uk"),
            command_node_id: slug("minor_theater_poland"),
        },
        DomainEvent::HexCaptured {
            hex: HexCoord::new(11, 5),
            old_owner: None,
            new_owner: minor_nation("poland"),
            has_port: false,
            has_airfield: false,
        },
        DomainEvent::NationCapitulated {
            nation: minor_nation("belgium"),
            victor_side: PlayableSide::Axis,
        },
        DomainEvent::VictoryTriggered {
            winner: PlayableSide::Allies,
        },
    ];

    let annotated = annotate_campaign_events(&sample_events);
    assert_eq!(annotated.len(), sample_events.len());
    for (entry, expected_event) in annotated.iter().zip(&sample_events) {
        assert_eq!(&entry.event, expected_event);
        assert_eq!(entry.attribution.former_facility_owner_side, None);
        assert_eq!(entry.attribution.moving_entity_side, None);
        assert_eq!(entry.attribution.contacted_entity_side, None);
    }
}

/// Verifies `FowSession::execute_action` eagerly redacts `MinorAligned.command_node_id` for the
/// opposing side while exposing it to the controlling side (`G-1`, `INV-2`).
#[test]
fn fow_session_execute_action_redacts_minor_aligned_command_node_for_opposing_side() {
    let mut session = FowSession::new(campaign_sandbox_world(101));
    let validator = composite_with_campaign();
    let declare_action = CampaignAction::DeclareWar {
        target: minor_nation("norway"),
    };

    let apply_result = session
        .execute_action(
            &validator,
            &TurnAction::Campaign {
                action: declare_action.clone(),
            },
            |authoritative_world| {
                let outcome = execute_campaign_action(authoritative_world, &declare_action)?;
                Ok((annotate_campaign_events(&outcome.events), Vec::new()))
            },
        )
        .expect("FowSession::execute_action must accept DeclareWar on neutral Norway");

    assert!(apply_result.events.iter().any(|filtered| matches!(
        filtered,
        FilteredDomainEvent::MinorAligned {
            minor_nation_id,
            controlling_major_power,
            command_node_id: None,
        } if minor_nation_id == &slug("norway") && controlling_major_power == &slug("germany")
    )));

    let axis_log = session
        .turn_event_log(&slug("axis"))
        .expect("axis turn event log");
    assert!(axis_log.entries.iter().any(|entry| matches!(
        &entry.event,
        FilteredDomainEvent::MinorAligned {
            minor_nation_id,
            controlling_major_power,
            command_node_id: Some(node_id),
        } if minor_nation_id == &slug("norway")
            && controlling_major_power == &slug("germany")
            && node_id == &slug("minor_theater_norway")
    )));
}

/// Verifies `FowSession::mutate_world` eagerly redacts `MinorSpawned.command_node_id` for the
/// opposing side while exposing it to the controlling side (`G-1`, `INV-2`).
#[test]
fn fow_session_mutate_world_redacts_minor_spawned_command_node_for_opposing_side() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_spawn_poland"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::SpawnMinorNation {
                minor_nation: slug("poland"),
                controlling_major_power: slug("uk"),
            }],
        },
    );
    let mut session = FowSession::new(world_with_uk_active(bundle, 102));

    let events_report = session
        .mutate_world(|authoritative_world| {
            let report = evaluate_campaign_events(authoritative_world)?;
            let annotated_events = annotate_campaign_events(&report.events);
            Ok((report, annotated_events, Vec::new()))
        })
        .expect("FowSession::mutate_world must evaluate campaign events");
    assert_eq!(
        events_report.triggered_events,
        vec![slug("ev_spawn_poland")]
    );

    let allies_log = session
        .turn_event_log(&slug("allies"))
        .expect("allies turn event log");
    assert!(allies_log.entries.iter().any(|entry| matches!(
        &entry.event,
        FilteredDomainEvent::MinorSpawned {
            minor_nation_id,
            controlling_major_power,
            command_node_id: Some(node_id),
        } if minor_nation_id == &slug("poland")
            && controlling_major_power == &slug("uk")
            && node_id == &slug("minor_theater_poland")
    )));

    let axis_log = session
        .turn_event_log(&slug("axis"))
        .expect("axis turn event log");
    assert!(axis_log.entries.iter().any(|entry| matches!(
        &entry.event,
        FilteredDomainEvent::MinorSpawned {
            minor_nation_id,
            controlling_major_power,
            command_node_id: None,
        } if minor_nation_id == &slug("poland") && controlling_major_power == &slug("uk")
    )));
}

/// Verifies `FowSession::complete_turn` ingests annotated `VictoryTriggered` events into both
/// sides' turn event logs when victory triggers at turn completion (`G-1`, `INV-2`).
#[test]
fn fow_session_complete_turn_records_annotated_victory_triggered_event() {
    let mut world = campaign_sandbox_world(103);
    world
        .capitulate_nation(&major_nation("germany"))
        .expect("capitulate Germany so evaluate_victory triggers Allies victory");
    let mut session = FowSession::new(world);

    let end_turn_result = session
        .complete_turn(|authoritative_world| {
            authoritative_world
                .advance_turn(1, PlayableSide::Allies, slug("usa"))
                .expect("advance from uk to usa");
            let victory_outcome = evaluate_victory(authoritative_world, false)?;
            Ok((
                annotate_campaign_events(&victory_outcome.events),
                Vec::new(),
            ))
        })
        .expect("FowSession::complete_turn must succeed and record VictoryTriggered");

    assert_eq!(end_turn_result.completed_power, slug("uk"));
    assert!(end_turn_result.turn_event_log.entries.iter().any(|entry| {
        matches!(
            entry.event,
            FilteredDomainEvent::VictoryTriggered {
                winner: PlayableSide::Allies,
            }
        )
    }));
    let axis_log = session
        .turn_event_log(&slug("axis"))
        .expect("axis turn event log");
    assert!(axis_log.entries.iter().any(|entry| {
        matches!(
            entry.event,
            FilteredDomainEvent::VictoryTriggered {
                winner: PlayableSide::Allies,
            }
        )
    }));
}
