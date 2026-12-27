#![cfg(not(target_arch = "wasm32"))]

//! Cross-language wire DTO JSON contract tests (all 28 `TurnAction` sub-variants, `DomainEvent`,
//! `RoleTopology`, unit-only `snake_case` enums) and `MemoryEnvelope` seal/verify/ownership/
//! nesting tests (`INV-3`, `INV-6`, `G-5`).

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{fresh_world_state, major_nation, slug};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sim_core::{
    AirDirectiveKind, CampaignAction, CommandNodeSummary, CommandableEntityRef, ConvoyMissionKind,
    DiplomaticStatusView, DomainEvent, EconomyAction, GroundAction, HexCoord, MAX_JS_SAFE_INT,
    MAX_MEMORY_PAYLOAD_BYTES, MEMORY_SCHEMA_VERSION, MemoryBankKind, MemoryEnvelope,
    NationDiplomaticStatus, NationId, NavalAirAction, PlayableSide, PowerRoleTopology,
    RefitEntityRef, RoleArchetype, RoleBindingDef, RoleCommandNodeKind, RoleTopology, SafeI64,
    SimErrorCode, StaffStageDef, StaffStagePhase, TurnAction,
};

/// Minimal read-only [`DiplomaticStatusView`] double populated with both `"uk"` and `"usa"` for
/// `MemoryEnvelope::verify_for_owner` tests (`TEST-006`).
struct MultiPowerDiplomacy(BTreeMap<NationId, NationDiplomaticStatus>);

impl DiplomaticStatusView for MultiPowerDiplomacy {
    fn nation_diplomatic_status(&self, nation: &NationId) -> Option<NationDiplomaticStatus> {
        self.0.get(nation).cloned()
    }
}

/// Nested container verifying custom `Deserialize` on `MemoryEnvelope` rejects invalid payloads
/// inside parent structs (`INV-6`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EnvelopeContainer {
    envelope: MemoryEnvelope,
}

/// Verifies all 28 `TurnAction` sub-variants plus every `CommandableEntityRef` (4) and
/// `RefitEntityRef` (3) variant round-trip with exact `"domain"` and `"kind"` wire tags (`INV-6`).
#[test]
fn turn_action_round_trips_all_twenty_eight_variants_and_supporting_refs() {
    let spend = SafeI64::new(50).expect("valid SafeI64");
    let action_cases: Vec<(&str, &str, TurnAction)> = vec![
        // GroundAction (5 variants + all 4 CommandableEntityRef variants)
        (
            "ground",
            "move_unit",
            TurnAction::Ground {
                action: GroundAction::MoveUnit {
                    unit_id: slug("uk_infantry_1"),
                    path: vec![HexCoord::new(1, 1), HexCoord::new(0, 1)],
                },
            },
        ),
        (
            "ground",
            "attack_hex",
            TurnAction::Ground {
                action: GroundAction::AttackHex {
                    attacker_id: slug("uk_infantry_1"),
                    target_hex: HexCoord::new(4, 1),
                },
            },
        ),
        (
            "ground",
            "entrench_unit",
            TurnAction::Ground {
                action: GroundAction::EntrenchUnit {
                    unit_id: slug("uk_infantry_1"),
                },
            },
        ),
        (
            "ground",
            "move_field_hq",
            TurnAction::Ground {
                action: GroundAction::MoveFieldHq {
                    command_node_id: slug("uk_hq_london"),
                    target_hex: HexCoord::new(0, 1),
                },
            },
        ),
        (
            "ground",
            "reassign_command",
            TurnAction::Ground {
                action: GroundAction::ReassignCommand {
                    target: CommandableEntityRef::GroundUnit {
                        id: slug("uk_infantry_1"),
                    },
                    new_command_node_id: slug("uk_theater_west"),
                },
            },
        ),
        (
            "ground",
            "reassign_command",
            TurnAction::Ground {
                action: GroundAction::ReassignCommand {
                    target: CommandableEntityRef::PortShip {
                        id: slug("uk_destroyer_1"),
                    },
                    new_command_node_id: slug("uk_theater_west"),
                },
            },
        ),
        (
            "ground",
            "reassign_command",
            TurnAction::Ground {
                action: GroundAction::ReassignCommand {
                    target: CommandableEntityRef::TaskForce {
                        id: slug("germany_task_force_1"),
                    },
                    new_command_node_id: slug("germany_theater_west"),
                },
            },
        ),
        (
            "ground",
            "reassign_command",
            TurnAction::Ground {
                action: GroundAction::ReassignCommand {
                    target: CommandableEntityRef::AirWing {
                        id: slug("uk_air_wing_1"),
                    },
                    new_command_node_id: slug("uk_theater_west"),
                },
            },
        ),
        // EconomyAction (10 variants + all 3 RefitEntityRef variants)
        (
            "economy",
            "convert_civilian_factory",
            TurnAction::Economy {
                action: EconomyAction::ConvertCivilianFactory {
                    hex: HexCoord::new(0, 1),
                    count: 1,
                },
            },
        ),
        (
            "economy",
            "build_military_factory",
            TurnAction::Economy {
                action: EconomyAction::BuildMilitaryFactory {
                    hex: HexCoord::new(0, 1),
                    count: 2,
                },
            },
        ),
        (
            "economy",
            "develop_mine",
            TurnAction::Economy {
                action: EconomyAction::DevelopMine {
                    hex: HexCoord::new(5, 2),
                },
            },
        ),
        (
            "economy",
            "repair_infra",
            TurnAction::Economy {
                action: EconomyAction::RepairInfra {
                    hex: HexCoord::new(1, 1),
                    ic_spend: spend,
                },
            },
        ),
        (
            "economy",
            "invest_research",
            TurnAction::Economy {
                action: EconomyAction::InvestResearch {
                    tech_track_id: slug("armor"),
                    ic_spend: spend,
                },
            },
        ),
        (
            "economy",
            "queue_production",
            TurnAction::Economy {
                action: EconomyAction::QueueProduction {
                    unit_type_id: slug("infantry_div"),
                    target_hex: HexCoord::new(0, 1),
                    command_node_id: slug("uk_theater_west"),
                    owner_nation: major_nation("uk"),
                },
            },
        ),
        (
            "economy",
            "reinforce_ground_unit",
            TurnAction::Economy {
                action: EconomyAction::ReinforceGroundUnit {
                    unit_id: slug("uk_infantry_1"),
                },
            },
        ),
        (
            "economy",
            "repair_port_ship",
            TurnAction::Economy {
                action: EconomyAction::RepairPortShip {
                    ship_id: slug("uk_destroyer_1"),
                },
            },
        ),
        (
            "economy",
            "reinforce_air_wing",
            TurnAction::Economy {
                action: EconomyAction::ReinforceAirWing {
                    air_wing_id: slug("uk_air_wing_1"),
                },
            },
        ),
        (
            "economy",
            "refit_entity",
            TurnAction::Economy {
                action: EconomyAction::RefitEntity {
                    target: RefitEntityRef::GroundUnit {
                        id: slug("germany_armor_1"),
                    },
                },
            },
        ),
        (
            "economy",
            "refit_entity",
            TurnAction::Economy {
                action: EconomyAction::RefitEntity {
                    target: RefitEntityRef::PortShip {
                        id: slug("uk_destroyer_1"),
                    },
                },
            },
        ),
        (
            "economy",
            "refit_entity",
            TurnAction::Economy {
                action: EconomyAction::RefitEntity {
                    target: RefitEntityRef::AirWing {
                        id: slug("uk_air_wing_1"),
                    },
                },
            },
        ),
        // CampaignAction (3 variants)
        (
            "campaign",
            "declare_war",
            TurnAction::Campaign {
                action: CampaignAction::DeclareWar {
                    target: major_nation("germany"),
                },
            },
        ),
        (
            "campaign",
            "influence_minor",
            TurnAction::Campaign {
                action: CampaignAction::InfluenceMinor {
                    minor_nation_id: slug("norway"),
                    ic_spend: spend,
                },
            },
        ),
        (
            "campaign",
            "respond_decision",
            TurnAction::Campaign {
                action: CampaignAction::RespondDecision {
                    event_id: slug("event_usa_entry"),
                    option_id: slug("option_join"),
                },
            },
        ),
        // NavalAirAction (10 variants)
        (
            "naval_air",
            "assemble_task_force",
            TurnAction::NavalAir {
                action: NavalAirAction::AssembleTaskForce {
                    port_hex: HexCoord::new(1, 2),
                    ship_ids: vec![slug("uk_destroyer_1")],
                    sea_hex: HexCoord::new(2, 2),
                    command_node_id: slug("uk_theater_west"),
                    owner_nation: major_nation("uk"),
                },
            },
        ),
        (
            "naval_air",
            "disband_task_force",
            TurnAction::NavalAir {
                action: NavalAirAction::DisbandTaskForce {
                    task_force_id: slug("germany_task_force_1"),
                    port_hex: HexCoord::new(4, 0),
                },
            },
        ),
        (
            "naval_air",
            "move_task_force",
            TurnAction::NavalAir {
                action: NavalAirAction::MoveTaskForce {
                    task_force_id: slug("germany_task_force_1"),
                    path: vec![HexCoord::new(3, 1)],
                },
            },
        ),
        (
            "naval_air",
            "naval_attack",
            TurnAction::NavalAir {
                action: NavalAirAction::NavalAttack {
                    attacker_task_force_id: slug("germany_task_force_1"),
                    target_hex: HexCoord::new(2, 2),
                },
            },
        ),
        (
            "naval_air",
            "embark_ground_unit",
            TurnAction::NavalAir {
                action: NavalAirAction::EmbarkGroundUnit {
                    unit_id: slug("uk_infantry_1"),
                    task_force_id: slug("uk_task_force_1"),
                },
            },
        ),
        (
            "naval_air",
            "disembark_ground_unit",
            TurnAction::NavalAir {
                action: NavalAirAction::DisembarkGroundUnit {
                    task_force_id: slug("uk_task_force_1"),
                    unit_id: slug("uk_infantry_1"),
                    target_hex: HexCoord::new(0, 1),
                },
            },
        ),
        (
            "naval_air",
            "amphibious_assault",
            TurnAction::NavalAir {
                action: NavalAirAction::AmphibiousAssault {
                    task_force_id: slug("uk_task_force_1"),
                    unit_id: slug("uk_infantry_1"),
                    target_hex: HexCoord::new(4, 0),
                },
            },
        ),
        (
            "naval_air",
            "set_convoy_mission",
            TurnAction::NavalAir {
                action: NavalAirAction::SetConvoyMission {
                    task_force_id: slug("germany_task_force_1"),
                    route_id: slug("atlantic_lend_lease"),
                    mission: ConvoyMissionKind::Escort,
                },
            },
        ),
        (
            "naval_air",
            "rebase_air_wing",
            TurnAction::NavalAir {
                action: NavalAirAction::RebaseAirWing {
                    air_wing_id: slug("uk_air_wing_1"),
                    target_airfield_hex: HexCoord::new(1, 1),
                },
            },
        ),
        (
            "naval_air",
            "set_air_directive",
            TurnAction::NavalAir {
                action: NavalAirAction::SetAirDirective {
                    air_wing_id: slug("uk_air_wing_1"),
                    directive: AirDirectiveKind::StandDown,
                    target_hex: HexCoord::new(4, 0),
                    radius_hexes: 2,
                },
            },
        ),
    ];

    for (expected_domain, expected_kind, action) in action_cases {
        let encoded = serde_json::to_string(&action).expect("serialize TurnAction");
        let parsed_value: Value = serde_json::from_str(&encoded).expect("parse JSON value");
        assert_eq!(
            parsed_value.get("domain").and_then(Value::as_str),
            Some(expected_domain)
        );
        assert_eq!(
            parsed_value
                .get("action")
                .and_then(|inner| inner.get("kind"))
                .and_then(Value::as_str),
            Some(expected_kind)
        );
        assert_eq!(
            TurnAction::from_json_str(&encoded).expect("deserialize TurnAction"),
            action
        );
    }
}

/// Verifies `TurnAction::from_json_str` rejects `EndTurn`, top-level and nested unknown fields,
/// excluded `"field_hq"` command targets, unsafe integers, and never reflects canary secrets (`INV-6`).
#[test]
fn turn_action_rejects_excluded_variants_unknown_fields_and_unsafe_integers() {
    let canary = "sk_live_turn_action_canary_444";
    let invalid_payloads = [
        ("EndTurn excluded", r#"{"domain":"end_turn"}"#.to_owned()),
        (
            "unknown top-level field",
            format!(
                r#"{{"domain":"ground","action":{{"kind":"entrench_unit","unit_id":"uk_infantry_1"}},"{canary}":1}}"#
            ),
        ),
        (
            "unknown nested action field",
            format!(
                r#"{{"domain":"ground","action":{{"kind":"entrench_unit","unit_id":"uk_infantry_1","{canary}":1}}}}"#
            ),
        ),
        (
            "excluded field_hq target in CommandableEntityRef",
            r#"{"domain":"ground","action":{"kind":"reassign_command","target":{"kind":"field_hq","id":"uk_hq_london"},"new_command_node_id":"uk_theater_west"}}"#
                .to_owned(),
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

/// Verifies `DomainEvent`, `RoleTopology`, and unit-only wire enums enforce exact `snake_case`
/// schemas and fail closed without reflecting canary secrets (`INV-6`).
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
            moving_unit_id: slug("uk_infantry_1"),
            halting_hex: HexCoord::new(1, 1),
            spotted_enemy_hex: HexCoord::new(4, 1),
            spotted_enemy_unit_id: slug("germany_armor_1"),
        },
        DomainEvent::ZocContact {
            moving_unit_id: slug("uk_infantry_1"),
            halted_hex: HexCoord::new(1, 1),
            contact_hexes: vec![HexCoord::new(4, 1)],
        },
        DomainEvent::NonCombatSeaContact {
            task_force_id: slug("germany_task_force_1"),
            halted_hex: HexCoord::new(3, 0),
            neutral_hex: HexCoord::new(2, 0),
        },
        DomainEvent::WarEntered {
            nation: major_nation("usa"),
            side_id: slug("allies"),
        },
        DomainEvent::MinorAligned {
            minor_nation_id: slug("norway"),
            controlling_major_power: slug("uk"),
            command_node_id: slug("uk_theater_west"),
        },
        DomainEvent::MinorSpawned {
            minor_nation_id: slug("poland"),
            controlling_major_power: slug("uk"),
            command_node_id: slug("uk_theater_west"),
        },
        DomainEvent::FacilityReconciled {
            hex: HexCoord::new(4, 0),
            relocated_ships: vec![slug("uk_destroyer_1")],
            destroyed_ships: Vec::new(),
            relocated_air_wings: Vec::new(),
            destroyed_air_wings: vec![slug("germany_air_wing_1")],
        },
        DomainEvent::VictoryTriggered {
            winner: PlayableSide::Allies,
        },
    ];

    for event in valid_events {
        let encoded = serde_json::to_string(&event).expect("serialize DomainEvent");
        assert_eq!(
            DomainEvent::from_json_str(&encoded).expect("deserialize DomainEvent"),
            event
        );
    }

    let canary = "sk_live_event_topology_canary_888";
    let event_error = DomainEvent::from_json_str(&format!(
        r#"{{"kind":"major_power_side_switched","{canary}":true}}"#
    ))
    .expect_err("excluded DomainEvent rejected");
    assert_eq!(event_error.code, SimErrorCode::SerializationError);
    assert!(!event_error.to_string().contains(canary));

    let topology = RoleTopology {
        staff_cycle: vec![StaffStageDef {
            stage_id: slug("stage_report"),
            phase: StaffStagePhase::Report,
            roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
        }],
        major_powers: BTreeMap::from([(
            slug("uk"),
            PowerRoleTopology {
                side_id: slug("allies"),
                national_high_command: slug("uk_high_command"),
                command_tree: BTreeMap::from([
                    (
                        slug("uk_high_command"),
                        CommandNodeSummary {
                            kind: RoleCommandNodeKind::NationalHighCommand,
                            parent: None,
                            children: BTreeSet::from([slug("uk_theater_west")]),
                        },
                    ),
                    (
                        slug("uk_theater_west"),
                        CommandNodeSummary {
                            kind: RoleCommandNodeKind::TheaterBranchCommand,
                            parent: Some(slug("uk_high_command")),
                            children: BTreeSet::new(),
                        },
                    ),
                ]),
                roles: BTreeMap::from([(
                    slug("uk_theater_role"),
                    RoleBindingDef {
                        archetype: RoleArchetype::TheaterBranchCommander,
                        command_node_id: slug("uk_theater_west"),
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
    let topology_error = RoleTopology::from_json_str(&format!(
        r#"{{"staff_cycle":[],"major_powers":{{}},"{canary}":1}}"#
    ))
    .expect_err("unknown field in RoleTopology rejected");
    assert_eq!(topology_error.code, SimErrorCode::SerializationError);
    assert!(!topology_error.to_string().contains(canary));

    assert_eq!(
        serde_json::to_string(&ConvoyMissionKind::Clear).expect("ser"),
        "\"clear\""
    );
    assert_eq!(
        serde_json::to_string(&AirDirectiveKind::ReconNavalPatrol).expect("ser"),
        "\"recon_naval_patrol\""
    );
    assert_eq!(
        serde_json::to_string(&MemoryBankKind::Strategic).expect("ser"),
        "\"strategic\""
    );
    assert_eq!(
        serde_json::to_string(&RoleCommandNodeKind::TheaterBranchCommand).expect("ser"),
        "\"theater_branch_command\""
    );
    assert!(serde_json::from_str::<RoleCommandNodeKind>("\"field_hq\"").is_err());
}

/// Verifies `MemoryEnvelope` SHA-256 digest oracle, same-length tamper detection, 4 MiB payload
/// cap across `seal`/`verify`/`from_verified_json`, version checks, uppercase hex rejection,
/// nested container validation, and canary non-reflection (`INV-3`, `INV-6`).
#[test]
fn memory_envelope_seal_verify_and_json_round_trip_enforce_digest_and_size_caps() {
    let payload_text = "Theater assessment: western front supply line intact.".to_owned();
    let expected_digest = MemoryEnvelope::compute_payload_digest(&payload_text);
    assert_eq!(
        expected_digest.0.as_slice(),
        Sha256::digest(payload_text.as_bytes()).as_slice()
    );

    let sealed = MemoryEnvelope::seal(
        slug("allies"),
        slug("uk"),
        1,
        MemoryBankKind::Strategic,
        payload_text,
    )
    .expect("seal valid envelope");
    assert_eq!(sealed.memory_schema_version, MEMORY_SCHEMA_VERSION);
    assert_eq!(sealed.payload_digest, expected_digest);
    sealed.verify().expect("sealed envelope verifies");

    let encoded = serde_json::to_string(&sealed).expect("serialize envelope");
    assert_eq!(
        MemoryEnvelope::from_verified_json(&encoded).expect("from_verified_json"),
        sealed
    );

    // Exact 4 MiB succeeds; 4 MiB + 1 byte fails across seal, verify, and from_verified_json with valid digest.
    let exact_max_payload = "a".repeat(MAX_MEMORY_PAYLOAD_BYTES as usize);
    let max_envelope = MemoryEnvelope::seal(
        slug("allies"),
        slug("uk"),
        1,
        MemoryBankKind::Intel,
        exact_max_payload,
    )
    .expect("exact 4 MiB succeeds");
    max_envelope.verify().expect("exact 4 MiB verifies");

    let oversized_payload = "a".repeat(MAX_MEMORY_PAYLOAD_BYTES as usize + 1);
    assert_eq!(
        MemoryEnvelope::seal(
            slug("allies"),
            slug("uk"),
            1,
            MemoryBankKind::Intel,
            oversized_payload.clone(),
        )
        .expect_err("oversized seal fails")
        .code,
        SimErrorCode::PayloadTooLarge
    );
    let oversized_envelope = MemoryEnvelope {
        memory_schema_version: MEMORY_SCHEMA_VERSION.to_owned(),
        side_id: slug("allies"),
        major_power_id: slug("uk"),
        turn_updated: 1,
        bank_kind: MemoryBankKind::Intel,
        payload_digest: MemoryEnvelope::compute_payload_digest(&oversized_payload),
        payload_utf8: oversized_payload,
    };
    assert_eq!(
        oversized_envelope
            .verify()
            .expect_err("oversized verify fails")
            .code,
        SimErrorCode::PayloadTooLarge
    );
    let oversized_json = serde_json::to_string(&oversized_envelope).expect("serialize oversized");
    assert_eq!(
        MemoryEnvelope::from_verified_json(&oversized_json)
            .expect_err("oversized from_verified_json fails with matching digest")
            .code,
        SimErrorCode::PayloadTooLarge
    );

    // Same-length 1-byte tamper -> DigestMismatch; bad version -> VersionMismatch; uppercase digest -> SerializationError.
    let mut same_len_tamper = sealed.clone();
    same_len_tamper.payload_utf8 = same_len_tamper.payload_utf8.replacen('T', "t", 1);
    assert_eq!(
        same_len_tamper.payload_utf8.len(),
        sealed.payload_utf8.len()
    );
    let tampered_json = serde_json::to_string(&same_len_tamper).expect("serialize tampered");
    assert_eq!(
        MemoryEnvelope::from_verified_json(&tampered_json)
            .expect_err("same-length 1-byte tamper fails")
            .code,
        SimErrorCode::DigestMismatch
    );
    let nested_ok: EnvelopeContainer =
        serde_json::from_str(&format!(r#"{{"envelope":{encoded}}}"#))
            .expect("nested container Deserialize accepts valid MemoryEnvelope");
    assert_eq!(nested_ok.envelope, sealed);
    assert!(
        serde_json::from_str::<EnvelopeContainer>(&format!(r#"{{"envelope":{tampered_json}}}"#))
            .is_err(),
        "nested container Deserialize must reject tampered MemoryEnvelope"
    );

    let mut bad_version = sealed.clone();
    bad_version.memory_schema_version = "2.0".to_owned();
    assert_eq!(
        MemoryEnvelope::from_verified_json(&serde_json::to_string(&bad_version).expect("ser"))
            .expect_err("version mismatch")
            .code,
        SimErrorCode::VersionMismatch
    );

    let mut upper_value = serde_json::to_value(&sealed).expect("to_value");
    upper_value["payload_digest"] = Value::String(expected_digest.to_hex().to_uppercase());
    assert_eq!(
        MemoryEnvelope::from_verified_json(&serde_json::to_string(&upper_value).expect("ser"))
            .expect_err("uppercase digest rejected")
            .code,
        SimErrorCode::SerializationError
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
}

/// Verifies `MemoryEnvelope::verify_for_owner` and `verify_for_world` enforce power, bank,
/// immutable side, digest re-check, unknown power, and tight `turn_updated <= current_turn` bounds (`INV-6`).
#[test]
fn memory_envelope_owner_and_world_verification_enforce_bindings_and_turn_bounds() {
    let sealed = MemoryEnvelope::seal(
        slug("allies"),
        slug("uk"),
        1,
        MemoryBankKind::Strategic,
        "Verified strategic note.".to_owned(),
    )
    .expect("seal valid envelope");

    // Populate both "uk" and "usa" so wrong-power check deterministically returns InvalidStateTransition.
    let diplomacy_view = MultiPowerDiplomacy(BTreeMap::from([
        (
            major_nation("uk"),
            NationDiplomaticStatus {
                side_id: slug("allies"),
                belligerent: true,
                capitulated: false,
                spawned: true,
                controlling_major_power: Some(slug("uk")),
            },
        ),
        (
            major_nation("usa"),
            NationDiplomaticStatus {
                side_id: slug("allies"),
                belligerent: false,
                capitulated: false,
                spawned: true,
                controlling_major_power: Some(slug("usa")),
            },
        ),
    ]));

    sealed
        .verify_for_owner(&diplomacy_view, &slug("uk"), MemoryBankKind::Strategic)
        .expect("matching power, side, and bank succeeds");
    assert_eq!(
        sealed
            .verify_for_owner(&diplomacy_view, &slug("uk"), MemoryBankKind::Intel)
            .expect_err("wrong bank kind fails")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        sealed
            .verify_for_owner(&diplomacy_view, &slug("usa"), MemoryBankKind::Strategic)
            .expect_err("wrong major power fails")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        MemoryEnvelope::seal(
            slug("allies"),
            slug("unknown_power"),
            1,
            MemoryBankKind::Strategic,
            "absent power".to_owned(),
        )
        .expect("seal")
        .verify_for_owner(
            &diplomacy_view,
            &slug("unknown_power"),
            MemoryBankKind::Strategic,
        )
        .expect_err("absent power fails with UnknownEntity")
        .code,
        SimErrorCode::UnknownEntity
    );

    let wrong_side_envelope = MemoryEnvelope::seal(
        slug("axis"),
        slug("uk"),
        1,
        MemoryBankKind::Strategic,
        "Spoofed side".to_owned(),
    )
    .expect("seal");
    assert_eq!(
        wrong_side_envelope
            .verify_for_owner(&diplomacy_view, &slug("uk"), MemoryBankKind::Strategic)
            .expect_err("mismatched immutable side fails")
            .code,
        SimErrorCode::ImmutableSideViolation
    );

    // verify_for_owner re-invokes verify() and rejects tampered digest.
    let mut tampered = sealed.clone();
    tampered.payload_utf8.push('!');
    assert_eq!(
        tampered
            .verify_for_owner(&diplomacy_view, &slug("uk"), MemoryBankKind::Strategic)
            .expect_err("tampered envelope rejected by verify_for_owner")
            .code,
        SimErrorCode::DigestMismatch
    );

    // Tight turn_updated boundary on verify_for_world (turn 1 accepts 1, rejects 2).
    let world = fresh_world_state(55);
    sealed
        .verify_for_world(&world, &slug("uk"), MemoryBankKind::Strategic)
        .expect("turn_updated == current turn succeeds");
    let next_turn_envelope = MemoryEnvelope::seal(
        slug("allies"),
        slug("uk"),
        2,
        MemoryBankKind::Strategic,
        "Turn 2 future note".to_owned(),
    )
    .expect("seal turn 2 envelope");
    assert_eq!(
        next_turn_envelope
            .verify_for_world(&world, &slug("uk"), MemoryBankKind::Strategic)
            .expect_err("turn_updated = 2 at turn = 1 must fail")
            .code,
        SimErrorCode::InvalidStateTransition
    );
}
