//! Unit tests for crate-internal [`crate::validate_static_effects`] verifying Phase-1 static
//! `EventEffect` checks against immutable `StaticScenario` registries (`G-2`, `G-4`, `INV-3`).

use std::collections::BTreeMap;

use sim_core::{EventEffect, HexCoord, MobilizationUnitDef, NationId, PlayableSide};

use crate::{CampaignErrorCode, validate_static_effects};

use super::{minimal_static_scenario, parse_slug};

/// Builds a `NationId::Major` from a static slug.
fn major(power_slug: &str) -> NationId {
    NationId::Major {
        id: parse_slug(power_slug),
    }
}

/// Builds a `NationId::Minor` from a static slug.
fn minor(minor_slug: &str) -> NationId {
    NationId::Minor {
        id: parse_slug(minor_slug),
    }
}

/// Builds a [`EventEffect::SpawnUnit`] targeting `owner_nation` at `coordinate`.
fn spawn_effect(
    unit_type_slug: &str,
    coordinate: HexCoord,
    owner_nation: NationId,
    command_node_slug: Option<&str>,
) -> EventEffect {
    EventEffect::SpawnUnit {
        unit: MobilizationUnitDef {
            unit_type_id: parse_slug(unit_type_slug),
            hex: coordinate,
        },
        owner_nation,
        command_node_id: command_node_slug.map(parse_slug),
    }
}

/// Verifies valid static effects—including runtime-removed `command_node_id`, neutral/spawnable
/// `SetBelligerent`, duplicate land `TransferHexes`, and zero-quantity `GrantResources`—pass
/// [`crate::validate_static_effects`] (`G-2`, `G-4`, `INV-3`).
#[test]
fn validate_static_effects_accepts_valid_effects_and_runtime_deferred_fields() {
    let scenario = minimal_static_scenario();
    let valid_effects = vec![
        EventEffect::SetBelligerent {
            nation: major("uk"),
            belligerent: true,
        },
        EventEffect::SetBelligerent {
            nation: minor("norway"),
            belligerent: true,
        },
        EventEffect::SetBelligerent {
            nation: minor("poland"),
            belligerent: true,
        },
        EventEffect::DeclareWar {
            aggressor: parse_slug("uk"),
            target: minor("norway"),
        },
        EventEffect::TransferHexes {
            hexes: vec![
                HexCoord::new(0, 0),
                HexCoord::new(0, 0),
                HexCoord::new(1, 0),
            ],
            new_owner: major("uk"),
        },
        spawn_effect(
            "infantry_div",
            HexCoord::new(0, 0),
            major("uk"),
            Some("removed_runtime_hq"),
        ),
        EventEffect::SetDecisionFlag {
            flag: "valid_flag_key".to_owned(),
            value: true,
        },
        EventEffect::GrantResources {
            major_power: parse_slug("uk"),
            materials: BTreeMap::from([(parse_slug("steel"), 0), (parse_slug("aluminum"), 25)]),
            fuel: 10,
            manpower: 100,
        },
        EventEffect::TriggerVictory {
            winner: PlayableSide::Allies,
        },
    ];
    validate_static_effects(&scenario, &valid_effects)
        .expect("valid static effects including runtime command_node_id must pass");
}

/// Builds the table of malformed static [`EventEffect`] variants expected to fail Phase-1 checks.
fn malformed_static_effect_cases() -> Vec<(&'static str, EventEffect)> {
    vec![
        (
            "SetBelligerent false violates one-way war entry",
            EventEffect::SetBelligerent {
                nation: major("uk"),
                belligerent: false,
            },
        ),
        (
            "SetBelligerent unknown major power",
            EventEffect::SetBelligerent {
                nation: major("unknown_power"),
                belligerent: true,
            },
        ),
        (
            "DeclareWar unknown aggressor",
            EventEffect::DeclareWar {
                aggressor: parse_slug("unknown_power"),
                target: major("germany"),
            },
        ),
        (
            "DeclareWar unknown target minor",
            EventEffect::DeclareWar {
                aggressor: parse_slug("uk"),
                target: minor("unknown_minor"),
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
            "SpawnMinorNation unknown controlling major power",
            EventEffect::SpawnMinorNation {
                minor_nation: parse_slug("poland"),
                controlling_major_power: parse_slug("unknown_power"),
            },
        ),
        (
            "TransferHexes unknown recipient nation",
            EventEffect::TransferHexes {
                hexes: vec![HexCoord::new(0, 0)],
                new_owner: major("unknown_power"),
            },
        ),
        (
            "TransferHexes out-of-bounds hex",
            EventEffect::TransferHexes {
                hexes: vec![HexCoord::new(99, 99)],
                new_owner: major("uk"),
            },
        ),
        (
            "TransferHexes sea hex",
            EventEffect::TransferHexes {
                hexes: vec![HexCoord::new(3, 1)],
                new_owner: major("uk"),
            },
        ),
        (
            "SpawnUnit unknown unit_type_id",
            spawn_effect("unknown_tank", HexCoord::new(0, 0), major("uk"), None),
        ),
        (
            "SpawnUnit out-of-bounds hex",
            spawn_effect("infantry_div", HexCoord::new(10, 10), major("uk"), None),
        ),
        (
            "SpawnUnit sea hex",
            spawn_effect("infantry_div", HexCoord::new(3, 1), major("uk"), None),
        ),
        (
            "SpawnUnit unknown owner nation",
            spawn_effect(
                "infantry_div",
                HexCoord::new(0, 0),
                minor("unknown_minor"),
                None,
            ),
        ),
        (
            "AdjustMorale unknown nation",
            EventEffect::AdjustMorale {
                nation: major("unknown_power"),
                delta_bps: 500,
            },
        ),
        (
            "AdjustMobilization unknown nation",
            EventEffect::AdjustMobilization {
                nation: minor("unknown_minor"),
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
    ]
}

/// Verifies every malformed static [`EventEffect`] variant fails [`crate::validate_static_effects`]
/// with `CampaignErrorCode::PreconditionFailed` (`G-2`, `G-4`, `INV-3`).
#[test]
fn validate_static_effects_rejects_malformed_effects_with_precondition_failed() {
    let scenario = minimal_static_scenario();
    validate_static_effects(&scenario, &[]).expect("empty effect slice baseline must pass");

    for (label, malformed_effect) in malformed_static_effect_cases() {
        let error = validate_static_effects(&scenario, &[malformed_effect]).expect_err(label);
        assert_eq!(error.code, CampaignErrorCode::PreconditionFailed, "{label}");
    }
}
