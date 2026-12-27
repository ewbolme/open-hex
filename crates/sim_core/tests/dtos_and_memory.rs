#![cfg(not(target_arch = "wasm32"))]

//! Cross-language wire DTO JSON contract tests (`TurnAction`, `DomainEvent`, `RoleTopology`,
//! unit-only `snake_case` enums) and `MemoryEnvelope` seal/verify/ownership/nesting tests
//! (`INV-3`, `INV-6`, `G-5`).

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{
    air_wing_id, command_node_id, convoy_route_id, decision_option_id, event_id, fresh_world_state,
    major_nation, major_power_id, minor_nation_id, role_id, ship_id, side_id, stage_id,
    task_force_id, tech_track_id, unit_id, unit_type_id,
};
use serde::Deserialize;
use sim_core::{
    AirDirectiveKind, CampaignAction, CommandNodeSummary, CommandableEntityRef, ConvoyMissionKind,
    DigestHex, DiplomaticStatusView, DomainEvent, EconomyAction, GroundAction, HexCoord,
    MAX_JS_SAFE_INT, MAX_MEMORY_PAYLOAD_BYTES, MEMORY_SCHEMA_VERSION, MemoryBankKind,
    MemoryEnvelope, NationDiplomaticStatus, NationId, NavalAirAction, PlayableSide,
    PowerRoleTopology, RefitEntityRef, RoleArchetype, RoleBindingDef, RoleCommandNodeKind,
    RoleTopology, SafeI64, SimErrorCode, StaffStageDef, StaffStagePhase, TurnAction,
};

/// Minimal read-only [`DiplomaticStatusView`] double for `MemoryEnvelope::verify_for_owner`.
struct SinglePowerDiplomacy(BTreeMap<NationId, NationDiplomaticStatus>);

impl DiplomaticStatusView for SinglePowerDiplomacy {
    fn nation_diplomatic_status(&self, nation: &NationId) -> Option<NationDiplomaticStatus> {
        self.0.get(nation).cloned()
    }
}

/// Nested container verifying custom `Deserialize` on `MemoryEnvelope` rejects invalid payloads
/// inside parent structs (`INV-6`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EnvelopeContainer {
    #[allow(dead_code)]
    envelope: MemoryEnvelope,
}

/// Verifies `TurnAction` round-trips all four domains, enforces `domain`/`kind` tags, excludes
/// `EndTurn`, rejects unknown fields and unsafe integers, and never reflects secrets (`INV-6`).
#[test]
fn turn_action_json_contract_enforces_four_domains_and_fail_closed_deserialization() {
    let valid_actions = [
        TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: unit_id("uk_inf_1"),
                path: vec![HexCoord::new(1, 1), HexCoord::new(0, 1)],
            },
        },
        TurnAction::Ground {
            action: GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: unit_id("uk_inf_1"),
                },
                new_command_node_id: command_node_id("uk_theater_west"),
            },
        },
        TurnAction::Economy {
            action: EconomyAction::InvestResearch {
                tech_track_id: tech_track_id("armor"),
                ic_spend: SafeI64::new(50).expect("valid safe i64"),
            },
        },
        TurnAction::Economy {
            action: EconomyAction::RefitEntity {
                target: RefitEntityRef::PortShip {
                    id: ship_id("uk_dd_1"),
                },
            },
        },
        TurnAction::Campaign {
            action: CampaignAction::RespondDecision {
                event_id: event_id("ev_usa_entry"),
                option_id: decision_option_id("opt_join"),
            },
        },
        TurnAction::NavalAir {
            action: NavalAirAction::SetConvoyMission {
                task_force_id: task_force_id("ger_tf_1"),
                route_id: convoy_route_id("atlantic_lend_lease"),
                mission: ConvoyMissionKind::Escort,
            },
        },
        TurnAction::NavalAir {
            action: NavalAirAction::SetAirDirective {
                air_wing_id: air_wing_id("uk_air_1"),
                directive: AirDirectiveKind::StandDown,
                target_hex: HexCoord::new(4, 0),
                radius_hexes: 2,
            },
        },
    ];

    for action in valid_actions {
        let encoded = serde_json::to_string(&action).expect("serialize TurnAction");
        let parsed = TurnAction::from_json_str(&encoded).expect("deserialize TurnAction");
        assert_eq!(parsed, action);
    }

    let canary = "sk_live_turn_action_canary_444";
    let invalid_payloads = [
        (
            "EndTurn excluded from TurnAction",
            r#"{"domain":"end_turn"}"#.to_owned(),
        ),
        (
            "unknown top-level field with canary",
            format!(
                r#"{{"domain":"ground","action":{{"kind":"entrench_unit","unit_id":"uk_inf_1"}},"{canary}":1}}"#
            ),
        ),
        (
            "unsafe i64 exceeding MAX_JS_SAFE_INT",
            format!(
                r#"{{"domain":"economy","action":{{"kind":"invest_research","tech_track_id":"armor","ic_spend":{}}}}}"#,
                MAX_JS_SAFE_INT + 1
            ),
        ),
        ("malformed JSON with canary", format!("{{ invalid {canary}")),
    ];

    for (case_label, raw_json) in invalid_payloads {
        let error = TurnAction::from_json_str(&raw_json)
            .expect_err("invalid TurnAction JSON must fail closed");
        assert_eq!(
            error.code,
            SimErrorCode::SerializationError,
            "case `{case_label}` must return SerializationError"
        );
        assert!(
            !error.to_string().contains(canary),
            "case `{case_label}` must not reflect canary secret"
        );
    }
}

/// Verifies `DomainEvent`, `RoleTopology`, and all unit-only wire enums enforce exact `snake_case`
/// wire schemas and fail closed on unknown or excluded variants (`INV-6`).
#[test]
fn domain_event_role_topology_and_unit_enums_enforce_closed_wire_schemas() {
    let valid_events = [
        DomainEvent::HexCaptured {
            hex: HexCoord::new(4, 1),
            old_owner: Some(major_nation("germany")),
            new_owner: major_nation("uk"),
            has_port: false,
            has_airfield: false,
        },
        DomainEvent::NationCapitulated {
            nation: major_nation("germany"),
            victor_side: PlayableSide::Allies,
        },
        DomainEvent::SurpriseEncounter {
            moving_unit_id: unit_id("uk_inf_1"),
            halting_hex: HexCoord::new(1, 1),
            spotted_enemy_hex: HexCoord::new(4, 1),
            spotted_enemy_unit_id: unit_id("ger_arm_1"),
        },
        DomainEvent::ZocContact {
            moving_unit_id: unit_id("uk_inf_1"),
            halted_hex: HexCoord::new(1, 1),
            contact_hexes: vec![HexCoord::new(4, 1)],
        },
        DomainEvent::NonCombatSeaContact {
            task_force_id: task_force_id("ger_tf_1"),
            halted_hex: HexCoord::new(3, 0),
            neutral_hex: HexCoord::new(2, 0),
        },
        DomainEvent::WarEntered {
            nation: major_nation("usa"),
            side_id: side_id("allies"),
        },
        DomainEvent::MinorAligned {
            minor_nation_id: minor_nation_id("norway"),
            controlling_major_power: major_power_id("uk"),
            command_node_id: command_node_id("uk_theater_west"),
        },
        DomainEvent::MinorSpawned {
            minor_nation_id: minor_nation_id("poland"),
            controlling_major_power: major_power_id("uk"),
            command_node_id: command_node_id("uk_theater_west"),
        },
        DomainEvent::FacilityReconciled {
            hex: HexCoord::new(4, 0),
            relocated_ships: vec![ship_id("uk_dd_1")],
            destroyed_ships: Vec::new(),
            relocated_air_wings: Vec::new(),
            destroyed_air_wings: vec![air_wing_id("ger_air_1")],
        },
        DomainEvent::VictoryTriggered {
            winner: PlayableSide::Allies,
        },
    ];

    for event in valid_events {
        let encoded = serde_json::to_string(&event).expect("serialize DomainEvent");
        let parsed = DomainEvent::from_json_str(&encoded).expect("deserialize DomainEvent");
        assert_eq!(parsed, event);
    }

    // MajorPowerSideSwitched is excluded in v1 (`RSK-040`).
    assert_eq!(
        DomainEvent::from_json_str(r#"{"kind":"major_power_side_switched"}"#)
            .expect_err("MajorPowerSideSwitched must be rejected")
            .code,
        SimErrorCode::SerializationError
    );

    // RoleTopology JSON round-trip and strict rejection of FieldHq kind or unknown fields.
    let topology = RoleTopology {
        staff_cycle: vec![StaffStageDef {
            stage_id: stage_id("stage_report"),
            phase: StaffStagePhase::Report,
            roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
        }],
        major_powers: BTreeMap::from([(
            major_power_id("uk"),
            PowerRoleTopology {
                side_id: side_id("allies"),
                national_high_command: command_node_id("uk_nhc"),
                command_tree: BTreeMap::from([
                    (
                        command_node_id("uk_nhc"),
                        CommandNodeSummary {
                            kind: RoleCommandNodeKind::NationalHighCommand,
                            parent: None,
                            children: BTreeSet::from([command_node_id("uk_theater_west")]),
                        },
                    ),
                    (
                        command_node_id("uk_theater_west"),
                        CommandNodeSummary {
                            kind: RoleCommandNodeKind::TheaterBranchCommand,
                            parent: Some(command_node_id("uk_nhc")),
                            children: BTreeSet::new(),
                        },
                    ),
                ]),
                roles: BTreeMap::from([(
                    role_id("uk_theater_role"),
                    RoleBindingDef {
                        archetype: RoleArchetype::TheaterBranchCommander,
                        command_node_id: command_node_id("uk_theater_west"),
                    },
                )]),
            },
        )]),
    };
    let encoded_topology = serde_json::to_string(&topology).expect("serialize RoleTopology");
    assert_eq!(
        RoleTopology::from_json_str(&encoded_topology).expect("deserialize RoleTopology"),
        topology
    );
    assert_eq!(
        RoleTopology::from_json_str(r#"{"staff_cycle":[],"major_powers":{},"extra":1}"#)
            .expect_err("unknown field in RoleTopology rejected")
            .code,
        SimErrorCode::SerializationError
    );

    // Unit-only wire enums serialize strictly as snake_case strings.
    assert_eq!(
        serde_json::to_string(&ConvoyMissionKind::Clear).expect("serialize"),
        "\"clear\""
    );
    assert_eq!(
        serde_json::to_string(&AirDirectiveKind::ReconNavalPatrol).expect("serialize"),
        "\"recon_naval_patrol\""
    );
    assert_eq!(
        serde_json::to_string(&MemoryBankKind::Strategic).expect("serialize"),
        "\"strategic\""
    );
    assert_eq!(
        serde_json::to_string(&RoleCommandNodeKind::TheaterBranchCommand).expect("serialize"),
        "\"theater_branch_command\""
    );
    assert!(serde_json::from_str::<RoleCommandNodeKind>("\"field_hq\"").is_err());
    let _ = unit_type_id("infantry_div");
}

/// Verifies `MemoryEnvelope` seal/verify, 4 MiB payload cap, exact version & digest error code
/// propagation, nested struct validation, and `verify_for_owner`/`verify_for_world` bindings
/// (`INV-3`, `INV-6`, `G-5`).
#[test]
fn memory_envelope_enforces_version_size_digest_nested_serde_and_owner_bindings() {
    let payload_text = "Theater assessment: western front supply line intact.".to_owned();
    let expected_digest = MemoryEnvelope::compute_payload_digest(&payload_text);
    assert_ne!(expected_digest, DigestHex([0u8; 32]));
    assert_eq!(expected_digest.to_hex().len(), 64);

    let sealed = MemoryEnvelope::seal(
        side_id("allies"),
        major_power_id("uk"),
        1,
        MemoryBankKind::Strategic,
        payload_text,
    )
    .expect("seal valid memory envelope");
    assert_eq!(sealed.memory_schema_version, MEMORY_SCHEMA_VERSION);
    assert_eq!(sealed.payload_digest, expected_digest);
    sealed.verify().expect("sealed envelope verifies");

    let encoded = serde_json::to_string(&sealed).expect("serialize MemoryEnvelope");
    let verified = MemoryEnvelope::from_verified_json(&encoded).expect("from_verified_json");
    assert_eq!(verified, sealed);

    // Exact 4 MiB boundary succeeds; 4 MiB + 1 byte fails closed with PayloadTooLarge.
    let exact_max_payload = "a".repeat(MAX_MEMORY_PAYLOAD_BYTES as usize);
    let max_envelope = MemoryEnvelope::seal(
        side_id("allies"),
        major_power_id("uk"),
        1,
        MemoryBankKind::Intel,
        exact_max_payload,
    )
    .expect("exact 4 MiB payload succeeds");
    max_envelope.verify().expect("exact 4 MiB verifies");

    let oversized_payload = "a".repeat(MAX_MEMORY_PAYLOAD_BYTES as usize + 1);
    assert_eq!(
        MemoryEnvelope::seal(
            side_id("allies"),
            major_power_id("uk"),
            1,
            MemoryBankKind::Intel,
            oversized_payload,
        )
        .expect_err("payload > 4 MiB fails")
        .code,
        SimErrorCode::PayloadTooLarge
    );

    // Tampered version -> VersionMismatch; tampered payload -> DigestMismatch; unknown field -> SerializationError.
    let mut bad_version = sealed.clone();
    bad_version.memory_schema_version = "2.0".to_owned();
    let bad_version_json = serde_json::to_string(&bad_version).expect("serialize");
    assert_eq!(
        MemoryEnvelope::from_verified_json(&bad_version_json)
            .expect_err("version mismatch")
            .code,
        SimErrorCode::VersionMismatch
    );

    let mut tampered_payload = sealed.clone();
    tampered_payload.payload_utf8.push('!');
    let tampered_json = serde_json::to_string(&tampered_payload).expect("serialize");
    assert_eq!(
        MemoryEnvelope::from_verified_json(&tampered_json)
            .expect_err("tampered payload digest mismatch")
            .code,
        SimErrorCode::DigestMismatch
    );

    // Custom validating Deserialize protects nested structs against tampered envelopes.
    let nested_tampered = format!(r#"{{"envelope":{tampered_json}}}"#);
    assert!(
        serde_json::from_str::<EnvelopeContainer>(&nested_tampered).is_err(),
        "nested container Deserialize must reject tampered MemoryEnvelope"
    );

    // Unknown field with canary secret returns SerializationError without reflection.
    let canary = "sk_live_memory_canary_777";
    let mut raw_value = serde_json::to_value(&sealed).expect("to_value");
    raw_value
        .as_object_mut()
        .expect("object")
        .insert(canary.to_owned(), serde_json::json!(true));
    let unknown_error =
        MemoryEnvelope::from_verified_json(&serde_json::to_string(&raw_value).expect("encode"))
            .expect_err("unknown field fails");
    assert_eq!(unknown_error.code, SimErrorCode::SerializationError);
    assert!(!unknown_error.to_string().contains(canary));

    // Ownership verification against DiplomaticStatusView and WorldState.
    let diplomacy_view = SinglePowerDiplomacy(BTreeMap::from([(
        major_nation("uk"),
        NationDiplomaticStatus {
            side_id: side_id("allies"),
            belligerent: true,
            capitulated: false,
            spawned: true,
            controlling_major_power: Some(major_power_id("uk")),
        },
    )]));
    sealed
        .verify_for_owner(
            &diplomacy_view,
            &major_power_id("uk"),
            MemoryBankKind::Strategic,
        )
        .expect("verify_for_owner succeeds for matching power, side, and bank");
    assert_eq!(
        sealed
            .verify_for_owner(
                &diplomacy_view,
                &major_power_id("uk"),
                MemoryBankKind::Intel
            )
            .expect_err("wrong bank kind fails")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        sealed
            .verify_for_owner(
                &diplomacy_view,
                &major_power_id("usa"),
                MemoryBankKind::Strategic
            )
            .expect_err("wrong major power fails")
            .code,
        SimErrorCode::InvalidStateTransition
    );

    let wrong_side_envelope = MemoryEnvelope::seal(
        side_id("axis"),
        major_power_id("uk"),
        1,
        MemoryBankKind::Strategic,
        "Spoofed side".to_owned(),
    )
    .expect("seal");
    assert_eq!(
        wrong_side_envelope
            .verify_for_owner(
                &diplomacy_view,
                &major_power_id("uk"),
                MemoryBankKind::Strategic
            )
            .expect_err("mismatched immutable side fails")
            .code,
        SimErrorCode::ImmutableSideViolation
    );

    let world = fresh_world_state(55);
    sealed
        .verify_for_world(&world, &major_power_id("uk"), MemoryBankKind::Strategic)
        .expect("verify_for_world accepts turn_updated <= current turn");

    let future_envelope = MemoryEnvelope::seal(
        side_id("allies"),
        major_power_id("uk"),
        99,
        MemoryBankKind::Strategic,
        "Future turn note".to_owned(),
    )
    .expect("seal future envelope");
    assert_eq!(
        future_envelope
            .verify_for_world(&world, &major_power_id("uk"), MemoryBankKind::Strategic)
            .expect_err("future turn_updated must fail")
            .code,
        SimErrorCode::InvalidStateTransition
    );
}
