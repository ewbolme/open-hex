//! Unit tests for crate-internal [`crate::resolve_spawn_command_node`] verifying the execution-time
//! `SpawnUnit` command-node fallback hierarchy and zero-operational-node graceful skip (`G-4`,
//! `INV-4`).

use std::collections::BTreeMap;

use sim_core::{CommandNodeId, CommandNodeKind, CommandNodeState, HexCoord, MajorPowerId};

use crate::resolve_spawn_command_node;

use super::parse_slug;

/// Table-driven test row for [`crate::resolve_spawn_command_node`].
struct ResolveNodeCase<'a> {
    /// Human-readable assertion label describing the fallback branch.
    label: &'a str,
    /// Command hierarchy map supplied to `resolve_spawn_command_node`.
    command_nodes: &'a BTreeMap<CommandNodeId, CommandNodeState>,
    /// Optional explicitly requested command node slug.
    requested_slug: Option<&'a str>,
    /// Optional owner default command node slug.
    owner_default_slug: Option<&'a str>,
    /// Expected resolved operational command node slug, or `None`.
    expected_slug: Option<&'a str>,
}

/// Builds a [`CommandNodeState`] owned by `owner_slug` with optional `parent_slug` and `kind`.
fn command_node(
    owner_slug: &str,
    parent_slug: Option<&str>,
    kind: CommandNodeKind,
) -> CommandNodeState {
    CommandNodeState {
        major_power_id: parse_slug(owner_slug),
        parent: parent_slug.map(parse_slug),
        kind,
    }
}

/// Builds a full UK + foreign command tree containing high command, two theaters, and one `FieldHq`.
fn build_full_command_tree() -> BTreeMap<CommandNodeId, CommandNodeState> {
    BTreeMap::from([
        (
            parse_slug("uk_high_command"),
            command_node("uk", None, CommandNodeKind::NationalHighCommand),
        ),
        (
            parse_slug("uk_theater_beta"),
            command_node(
                "uk",
                Some("uk_high_command"),
                CommandNodeKind::TheaterBranchCommand,
            ),
        ),
        (
            parse_slug("uk_theater_alpha"),
            command_node(
                "uk",
                Some("uk_high_command"),
                CommandNodeKind::TheaterBranchCommand,
            ),
        ),
        (
            parse_slug("uk_hq_front"),
            command_node(
                "uk",
                Some("uk_theater_beta"),
                CommandNodeKind::FieldHq {
                    hex: HexCoord::new(1, 0),
                },
            ),
        ),
        (
            parse_slug("germany_theater_a"),
            command_node(
                "germany",
                Some("germany_high_command"),
                CommandNodeKind::TheaterBranchCommand,
            ),
        ),
    ])
}

/// Builds a command tree with zero UK theaters, two UK `FieldHq`s, and a lexicographically earlier
/// foreign `FieldHq`.
fn build_field_hq_only_tree() -> BTreeMap<CommandNodeId, CommandNodeState> {
    BTreeMap::from([
        (
            parse_slug("uk_high_command"),
            command_node("uk", None, CommandNodeKind::NationalHighCommand),
        ),
        (
            parse_slug("germany_hq_00"),
            command_node(
                "germany",
                Some("germany_theater_a"),
                CommandNodeKind::FieldHq {
                    hex: HexCoord::new(3, 0),
                },
            ),
        ),
        (
            parse_slug("uk_hq_zulu"),
            command_node(
                "uk",
                Some("uk_theater_missing"),
                CommandNodeKind::FieldHq {
                    hex: HexCoord::new(0, 0),
                },
            ),
        ),
        (
            parse_slug("uk_hq_alpha"),
            command_node(
                "uk",
                Some("uk_theater_missing"),
                CommandNodeKind::FieldHq {
                    hex: HexCoord::new(1, 0),
                },
            ),
        ),
        (
            parse_slug("germany_theater_a"),
            command_node(
                "germany",
                Some("germany_high_command"),
                CommandNodeKind::TheaterBranchCommand,
            ),
        ),
    ])
}

/// Verifies the full §2.3.3 #6 `resolve_spawn_command_node` priority chain across requested
/// `FieldHq`/`TheaterBranchCommand`, `owner_default` `TheaterBranchCommand`/`FieldHq`,
/// `NationalHighCommand` rejection, foreign node filtering, lowest theater/HQ fallbacks, and
/// `None` when zero operational nodes exist (`G-4`, `INV-4`).
#[test]
fn resolve_spawn_command_node_follows_exact_fallback_priority_chain() {
    let uk_power: MajorPowerId = parse_slug("uk");
    let full_tree = build_full_command_tree();
    let field_hq_only_tree = build_field_hq_only_tree();
    let high_command_only_tree = BTreeMap::from([
        (
            parse_slug("uk_high_command"),
            command_node("uk", None, CommandNodeKind::NationalHighCommand),
        ),
        (
            parse_slug("germany_theater_a"),
            command_node(
                "germany",
                Some("germany_high_command"),
                CommandNodeKind::TheaterBranchCommand,
            ),
        ),
    ]);
    let empty_tree: BTreeMap<CommandNodeId, CommandNodeState> = BTreeMap::new();

    let cases = [
        ResolveNodeCase {
            label: "requested operational FieldHq wins over owner default and lower theaters",
            command_nodes: &full_tree,
            requested_slug: Some("uk_hq_front"),
            owner_default_slug: Some("uk_theater_beta"),
            expected_slug: Some("uk_hq_front"),
        },
        ResolveNodeCase {
            label: "requested operational TheaterBranchCommand wins over lower theater",
            command_nodes: &full_tree,
            requested_slug: Some("uk_theater_beta"),
            owner_default_slug: Some("uk_theater_alpha"),
            expected_slug: Some("uk_theater_beta"),
        },
        ResolveNodeCase {
            label: "removed requested FieldHq falls back to operational owner_default theater",
            command_nodes: &full_tree,
            requested_slug: Some("uk_hq_removed"),
            owner_default_slug: Some("uk_theater_beta"),
            expected_slug: Some("uk_theater_beta"),
        },
        ResolveNodeCase {
            label: "absent requested node selects operational owner_default FieldHq",
            command_nodes: &full_tree,
            requested_slug: None,
            owner_default_slug: Some("uk_hq_front"),
            expected_slug: Some("uk_hq_front"),
        },
        ResolveNodeCase {
            label: "foreign requested node falls back to operational owner_default",
            command_nodes: &full_tree,
            requested_slug: Some("germany_theater_a"),
            owner_default_slug: Some("uk_theater_beta"),
            expected_slug: Some("uk_theater_beta"),
        },
        ResolveNodeCase {
            label: "NationalHighCommand owner_default is skipped in favor of lowest TheaterBranchCommand",
            command_nodes: &full_tree,
            requested_slug: None,
            owner_default_slug: Some("uk_high_command"),
            expected_slug: Some("uk_theater_alpha"),
        },
        ResolveNodeCase {
            label: "NationalHighCommand requested and removed owner_default fall back to lowest theater",
            command_nodes: &full_tree,
            requested_slug: Some("uk_high_command"),
            owner_default_slug: Some("uk_hq_removed"),
            expected_slug: Some("uk_theater_alpha"),
        },
        ResolveNodeCase {
            label: "absent requested and owner_default select lowest TheaterBranchCommand",
            command_nodes: &full_tree,
            requested_slug: None,
            owner_default_slug: None,
            expected_slug: Some("uk_theater_alpha"),
        },
        ResolveNodeCase {
            label: "no TheaterBranchCommand selects lowest UK FieldHq ignoring earlier foreign FieldHq",
            command_nodes: &field_hq_only_tree,
            requested_slug: None,
            owner_default_slug: None,
            expected_slug: Some("uk_hq_alpha"),
        },
        ResolveNodeCase {
            label: "NationalHighCommand and foreign theaters are ignored returning None",
            command_nodes: &high_command_only_tree,
            requested_slug: Some("uk_high_command"),
            owner_default_slug: Some("germany_theater_a"),
            expected_slug: None,
        },
        ResolveNodeCase {
            label: "empty command_nodes map returns None",
            command_nodes: &empty_tree,
            requested_slug: None,
            owner_default_slug: None,
            expected_slug: None,
        },
    ];

    for case in cases {
        let requested_id: Option<CommandNodeId> = case.requested_slug.map(parse_slug);
        let owner_default_id: Option<CommandNodeId> = case.owner_default_slug.map(parse_slug);
        let expected_id: Option<CommandNodeId> = case.expected_slug.map(parse_slug);

        let resolved = resolve_spawn_command_node(
            case.command_nodes,
            &uk_power,
            requested_id.as_ref(),
            owner_default_id.as_ref(),
        );
        assert_eq!(resolved, expected_id, "{}", case.label);
    }
}
