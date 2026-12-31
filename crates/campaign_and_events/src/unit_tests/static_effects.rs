//! Unit tests for crate-internal [`crate::validate_static_effects`] verifying Phase-1 static
//! `EventEffect` checks against immutable `StaticScenario` registries (`G-2`, `G-4`, `INV-3`).

use std::collections::BTreeMap;

use sim_core::{EventEffect, HexCoord, MobilizationUnitDef, NationId, PlayableSide};

use crate::{CampaignErrorCode, validate_static_effects};

use super::{minimal_static_scenario, parse_slug};

/// Verifies valid static effects—including a `SpawnUnit` referencing a runtime-removed
/// `command_node_id`—pass [`crate::validate_static_effects`], while malformed static effects fail
/// closed with `CampaignErrorCode::PreconditionFailed` (`G-2`, `G-4`, `INV-3`).
#[test]
fn validate_static_effects_accepts_valid_and_rejects_malformed_effects() {
    let scenario = minimal_static_scenario();

    let valid_effects = vec![
        EventEffect::SetBelligerent {
            nation: NationId::Major {
                id: parse_slug("uk"),
            },
            belligerent: true,
        },
        EventEffect::DeclareWar {
            aggressor: parse_slug("uk"),
            target: NationId::Minor {
                id: parse_slug("norway"),
            },
        },
        EventEffect::TransferHexes {
            hexes: vec![HexCoord::new(0, 0), HexCoord::new(1, 0)],
            new_owner: NationId::Major {
                id: parse_slug("uk"),
            },
        },
        EventEffect::SpawnUnit {
            unit: MobilizationUnitDef {
                unit_type_id: parse_slug("infantry_div"),
                hex: HexCoord::new(0, 0),
            },
            owner_nation: NationId::Major {
                id: parse_slug("uk"),
            },
            command_node_id: Some(parse_slug("removed_runtime_hq")),
        },
        EventEffect::SetDecisionFlag {
            flag: "valid_flag_key".to_owned(),
            value: true,
        },
        EventEffect::GrantResources {
            major_power: parse_slug("uk"),
            materials: BTreeMap::from([(parse_slug("steel"), 25)]),
            fuel: 10,
            manpower: 100,
        },
        EventEffect::TriggerVictory {
            winner: PlayableSide::Allies,
        },
    ];
    validate_static_effects(&scenario, &valid_effects)
        .expect("valid static effects including runtime command_node_id must pass");

    let invalid_cases: Vec<(&str, EventEffect)> = vec![
        (
            "SetBelligerent false violates one-way war entry",
            EventEffect::SetBelligerent {
                nation: NationId::Major {
                    id: parse_slug("uk"),
                },
                belligerent: false,
            },
        ),
        (
            "SetBelligerent unknown major power",
            EventEffect::SetBelligerent {
                nation: NationId::Major {
                    id: parse_slug("unknown_power"),
                },
                belligerent: true,
            },
        ),
        (
            "DeclareWar unknown aggressor",
            EventEffect::DeclareWar {
                aggressor: parse_slug("unknown_power"),
                target: NationId::Major {
                    id: parse_slug("germany"),
                },
            },
        ),
        (
            "DeclareWar unknown target minor",
            EventEffect::DeclareWar {
                aggressor: parse_slug("uk"),
                target: NationId::Minor {
                    id: parse_slug("unknown_minor"),
                },
            },
        ),
        (
            "AlignMinor unknown minor nation",
            EventEffect::AlignMinor {
                minor_nation: parse_slug("unknown_minor"),
                controlling_major_power: parse_slug("uk"),
            },
        ),
        (
            "AlignMinor unknown controlling major power",
            EventEffect::AlignMinor {
                minor_nation: parse_slug("norway"),
                controlling_major_power: parse_slug("unknown_power"),
            },
        ),
        (
            "SpawnMinorNation unknown minor nation",
            EventEffect::SpawnMinorNation {
                minor_nation: parse_slug("unknown_minor"),
                controlling_major_power: parse_slug("uk"),
            },
        ),
        (
            "TransferHexes unknown recipient nation",
            EventEffect::TransferHexes {
                hexes: vec![HexCoord::new(0, 0)],
                new_owner: NationId::Major {
                    id: parse_slug("unknown_power"),
                },
            },
        ),
        (
            "TransferHexes out-of-bounds hex",
            EventEffect::TransferHexes {
                hexes: vec![HexCoord::new(99, 99)],
                new_owner: NationId::Major {
                    id: parse_slug("uk"),
                },
            },
        ),
        (
            "TransferHexes sea hex",
            EventEffect::TransferHexes {
                hexes: vec![HexCoord::new(3, 1)],
                new_owner: NationId::Major {
                    id: parse_slug("uk"),
                },
            },
        ),
        (
            "SpawnUnit unknown unit_type_id",
            EventEffect::SpawnUnit {
                unit: MobilizationUnitDef {
                    unit_type_id: parse_slug("unknown_tank"),
                    hex: HexCoord::new(0, 0),
                },
                owner_nation: NationId::Major {
                    id: parse_slug("uk"),
                },
                command_node_id: None,
            },
        ),
        (
            "SpawnUnit out-of-bounds hex",
            EventEffect::SpawnUnit {
                unit: MobilizationUnitDef {
                    unit_type_id: parse_slug("infantry_div"),
                    hex: HexCoord::new(10, 10),
                },
                owner_nation: NationId::Major {
                    id: parse_slug("uk"),
                },
                command_node_id: None,
            },
        ),
        (
            "SpawnUnit sea hex",
            EventEffect::SpawnUnit {
                unit: MobilizationUnitDef {
                    unit_type_id: parse_slug("infantry_div"),
                    hex: HexCoord::new(3, 1),
                },
                owner_nation: NationId::Major {
                    id: parse_slug("uk"),
                },
                command_node_id: None,
            },
        ),
        (
            "SpawnUnit unknown owner nation",
            EventEffect::SpawnUnit {
                unit: MobilizationUnitDef {
                    unit_type_id: parse_slug("infantry_div"),
                    hex: HexCoord::new(0, 0),
                },
                owner_nation: NationId::Minor {
                    id: parse_slug("unknown_minor"),
                },
                command_node_id: None,
            },
        ),
        (
            "AdjustMorale unknown nation",
            EventEffect::AdjustMorale {
                nation: NationId::Major {
                    id: parse_slug("unknown_power"),
                },
                delta_bps: 500,
            },
        ),
        (
            "AdjustMobilization unknown nation",
            EventEffect::AdjustMobilization {
                nation: NationId::Minor {
                    id: parse_slug("unknown_minor"),
                },
                delta_bps: -500,
            },
        ),
        (
            "SetDecisionFlag empty key",
            EventEffect::SetDecisionFlag {
                flag: String::new(),
                value: true,
            },
        ),
        (
            "SetDecisionFlag Unicode Bidi override key",
            EventEffect::SetDecisionFlag {
                flag: "bad\u{202E}flag".to_owned(),
                value: true,
            },
        ),
        (
            "SetDecisionFlag control character key",
            EventEffect::SetDecisionFlag {
                flag: "bad\nflag".to_owned(),
                value: true,
            },
        ),
        (
            "GrantResources unknown major power",
            EventEffect::GrantResources {
                major_power: parse_slug("unknown_power"),
                materials: BTreeMap::new(),
                fuel: 10,
                manpower: 10,
            },
        ),
        (
            "GrantResources negative fuel",
            EventEffect::GrantResources {
                major_power: parse_slug("uk"),
                materials: BTreeMap::new(),
                fuel: -1,
                manpower: 10,
            },
        ),
        (
            "GrantResources negative manpower",
            EventEffect::GrantResources {
                major_power: parse_slug("uk"),
                materials: BTreeMap::new(),
                fuel: 10,
                manpower: -1,
            },
        ),
        (
            "GrantResources negative material quantity",
            EventEffect::GrantResources {
                major_power: parse_slug("uk"),
                materials: BTreeMap::from([(parse_slug("steel"), -5)]),
                fuel: 0,
                manpower: 0,
            },
        ),
    ];

    for (label, malformed_effect) in invalid_cases {
        let error = validate_static_effects(&scenario, &[malformed_effect]).expect_err(label);
        assert_eq!(error.code, CampaignErrorCode::PreconditionFailed, "{label}");
    }
}
