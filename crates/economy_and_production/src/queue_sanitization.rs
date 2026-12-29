//! Shared defensive production-queue sanitization, command-node fallback reparenting, and
//! `prune_capitulated_production_orders` cleanup (`G-6`, `INV-3`, `RSK-133`).

use std::collections::BTreeMap;

use sim_core::{
    CommandNodeId, CommandNodeKind, CommandNodeState, MajorPowerId, NationId, ProductionQueueItem,
    WorldState,
};

use crate::diplomacy::{ensure_match_active, is_nation_capitulated, nation_default_command_node};
use crate::error::{EconomyError, EconomyErrorCode, map_sim_error};

/// Pre-commit result of sanitizing one major power's production queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SanitizedQueuePlan {
    /// Surviving production queue items in original FIFO order with operational command nodes.
    pub(crate) items: Vec<ProductionQueueItem>,
    /// Deduplicated count of capitulated items removed from the queue.
    pub(crate) pruned_capitulated_count: usize,
}

/// Returns `true` iff `command_node_id` exists in `command_nodes`, belongs to `power`, and is an
/// operational node (`TheaterBranchCommand` or `FieldHq`, never `NationalHighCommand`).
pub(crate) fn is_operational_command_node(
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeState>,
    command_node_id: &CommandNodeId,
    power: &MajorPowerId,
) -> bool {
    command_nodes.get(command_node_id).is_some_and(|node| {
        &node.major_power_id == power && !matches!(node.kind, CommandNodeKind::NationalHighCommand)
    })
}

/// Resolves the deterministic fallback operational command node for a surviving queue item under
/// priority `(a) default_command_node_id -> (b) lowest TheaterBranchCommand -> (c) lowest FieldHq`.
fn select_fallback_command_node(
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeState>,
    power: &MajorPowerId,
    default_command_node: Option<&CommandNodeId>,
) -> Result<CommandNodeId, EconomyError> {
    if let Some(default_node_id) = default_command_node
        && is_operational_command_node(command_nodes, default_node_id, power)
    {
        return Ok(default_node_id.clone());
    }

    if let Some((theater_node_id, _)) = command_nodes.iter().find(|(_, node)| {
        &node.major_power_id == power && matches!(node.kind, CommandNodeKind::TheaterBranchCommand)
    }) {
        return Ok(theater_node_id.clone());
    }

    if let Some((field_hq_node_id, _)) = command_nodes.iter().find(|(_, node)| {
        &node.major_power_id == power && matches!(node.kind, CommandNodeKind::FieldHq { .. })
    }) {
        return Ok(field_hq_node_id.clone());
    }

    Err(EconomyError::new(
        EconomyErrorCode::PreconditionFailed,
        "no active operational command node available for surviving production queue item",
    ))
}

/// Sanitizes `raw_queue` against `command_nodes`, dropping capitulated orders and defensively
/// reparenting any surviving item whose `command_node_id` is non-operational for `power`.
pub(crate) fn sanitize_queue_items_with_nodes<'a>(
    power: &MajorPowerId,
    power_capitulated: bool,
    raw_queue: &[ProductionQueueItem],
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeState>,
    is_owner_capitulated: impl Fn(&NationId) -> bool,
    default_node_for_owner: impl Fn(&NationId) -> Option<&'a CommandNodeId>,
) -> Result<SanitizedQueuePlan, EconomyError> {
    if power_capitulated {
        return Ok(SanitizedQueuePlan {
            items: Vec::new(),
            pruned_capitulated_count: raw_queue.len(),
        });
    }

    let mut sanitized_items = Vec::with_capacity(raw_queue.len());
    let mut pruned_capitulated_count: usize = 0;

    for queued_item in raw_queue {
        if is_owner_capitulated(&queued_item.owner_nation) {
            pruned_capitulated_count += 1;
            continue;
        }

        let mut retained_item = queued_item.clone();
        if !is_operational_command_node(command_nodes, &retained_item.command_node_id, power) {
            let fallback_node_id = select_fallback_command_node(
                command_nodes,
                power,
                default_node_for_owner(&retained_item.owner_nation),
            )?;
            retained_item.command_node_id = fallback_node_id;
        }
        sanitized_items.push(retained_item);
    }

    Ok(SanitizedQueuePlan {
        items: sanitized_items,
        pruned_capitulated_count,
    })
}

/// Counts how many entries in `power`'s current production queue belong to capitulated nations
/// (or returns the full queue length when `power` itself has capitulated).
pub(crate) fn count_capitulated_queue_items(world: &WorldState, power: &MajorPowerId) -> usize {
    let raw_queue = world
        .economy()
        .production_queue
        .get(power)
        .map_or(&[][..], Vec::as_slice);
    let power_capitulated = world
        .diplomacy_weather()
        .major_powers
        .get(power)
        .is_some_and(|power_state| power_state.capitulated);
    if power_capitulated {
        return raw_queue.len();
    }
    raw_queue
        .iter()
        .filter(|queued_item| is_nation_capitulated(world, &queued_item.owner_nation))
        .count()
}

/// Runs the shared queue-sanitization rule for `power` against `world` without mutating state.
pub(crate) fn sanitize_power_production_queue(
    world: &WorldState,
    power: &MajorPowerId,
) -> Result<SanitizedQueuePlan, EconomyError> {
    let power_state = world
        .diplomacy_weather()
        .major_powers
        .get(power)
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::PreconditionFailed,
                "major power missing from diplomacy state",
            )
        })?;
    let raw_queue = world
        .economy()
        .production_queue
        .get(power)
        .map_or(&[][..], Vec::as_slice);

    sanitize_queue_items_with_nodes(
        power,
        power_state.capitulated,
        raw_queue,
        &world.entities().command_nodes,
        |owner_nation| is_nation_capitulated(world, owner_nation),
        |owner_nation| nation_default_command_node(world, owner_nation),
    )
}

/// Prunes production orders belonging to capitulated `nation` (and any co-capitulated nations in
/// the enclosing major power's queue), returning the deduplicated count of removed entries.
///
/// Capitulated unaligned minor nations return `Ok(0)` with zero mutation. When zero items are
/// removed from the enclosing major power's queue, `set_production_queue` is skipped cleanly.
/// Upfront manpower and material costs paid during `QueueProduction` are forfeited.
///
/// # Errors
///
/// Returns [`EconomyErrorCode::MatchEnded`] if a victor has been declared,
/// [`EconomyErrorCode::PreconditionFailed`] if `nation` is unknown, unspawned, or not yet
/// capitulated (or if surviving items have zero operational command nodes), or
/// [`EconomyErrorCode::SimCoreError`] if the underlying `sim_core` queue write fails.
pub fn prune_capitulated_production_orders(
    world: &mut WorldState,
    nation: &NationId,
) -> Result<usize, EconomyError> {
    ensure_match_active(world)?;

    let enclosing_power = match nation {
        NationId::Major { id } => {
            let power_state = world
                .diplomacy_weather()
                .major_powers
                .get(id)
                .ok_or_else(|| {
                    EconomyError::new(
                        EconomyErrorCode::PreconditionFailed,
                        "major power does not exist in world state",
                    )
                })?;
            if !power_state.capitulated {
                return Err(EconomyError::new(
                    EconomyErrorCode::PreconditionFailed,
                    "cannot prune production orders for a non-capitulated major power",
                ));
            }
            id.clone()
        }
        NationId::Minor { id } => {
            let minor_state = world
                .diplomacy_weather()
                .minor_nations
                .get(id)
                .ok_or_else(|| {
                    EconomyError::new(
                        EconomyErrorCode::PreconditionFailed,
                        "minor nation does not exist in world state",
                    )
                })?;
            if !minor_state.spawned || !minor_state.capitulated {
                return Err(EconomyError::new(
                    EconomyErrorCode::PreconditionFailed,
                    "cannot prune production orders for an unspawned or active minor nation",
                ));
            }
            let Some(controller) = minor_state.controlling_major_power.as_ref() else {
                return Ok(0);
            };
            controller.clone()
        }
    };

    let sanitized = sanitize_power_production_queue(world, &enclosing_power)?;
    if sanitized.pruned_capitulated_count == 0 {
        return Ok(0);
    }

    world
        .set_production_queue(&enclosing_power, sanitized.items)
        .map_err(map_sim_error)?;
    Ok(sanitized.pruned_capitulated_count)
}

#[cfg(test)]
mod tests {
    //! Crate-internal pure unit tests covering defensive command-node fallback sanitization
    //! priorities `(a) -> (b) -> (c)`, already-operational node preservation, and zero-node
    //! `PreconditionFailed` abort over synthetic command-node maps (`G-6`, `INV-3`).

    use std::collections::BTreeMap;
    use std::str::FromStr;

    use sim_core::{
        CommandNodeId, CommandNodeKind, CommandNodeState, HexCoord, HexId, MajorPowerId,
        MinorNationId, NationId, ProductionQueueItem, UnitTypeId,
    };

    use super::sanitize_queue_items_with_nodes;
    use crate::error::EconomyErrorCode;

    /// Parses a validated identifier newtype from a static test slug.
    fn parse_identifier<T>(raw_slug: &str) -> T
    where
        T: FromStr,
        T::Err: std::fmt::Debug,
    {
        raw_slug.parse().expect("valid static test slug")
    }

    /// Constructs a synthetic [`ProductionQueueItem`] referencing `command_node_slug`.
    fn synthetic_queue_item(
        owner_nation: NationId,
        command_node_slug: &str,
    ) -> ProductionQueueItem {
        ProductionQueueItem {
            unit_type_id: parse_identifier::<UnitTypeId>("infantry_div"),
            target_hex: HexId(0),
            command_node_id: parse_identifier::<CommandNodeId>(command_node_slug),
            owner_nation,
            remaining_ic: 20,
            total_ic: 40,
        }
    }

    /// Inserts a synthetic command node into `command_nodes`.
    fn insert_node(
        command_nodes: &mut BTreeMap<CommandNodeId, CommandNodeState>,
        node_slug: &str,
        power_slug: &str,
        parent_slug: Option<&str>,
        kind: CommandNodeKind,
    ) {
        command_nodes.insert(
            parse_identifier(node_slug),
            CommandNodeState {
                major_power_id: parse_identifier(power_slug),
                parent: parent_slug.map(parse_identifier),
                kind,
            },
        );
    }

    /// Verifies priority `(a)` reparents an aligned minor's invalid-node item to its operational
    /// `default_command_node_id` ahead of a lexicographically lower `TheaterBranchCommand` (`G-6`).
    #[test]
    fn sanitize_queue_reparents_invalid_minor_order_to_priority_a_default_node() {
        let power_uk: MajorPowerId = parse_identifier("uk");
        let canada_nation = NationId::Minor {
            id: parse_identifier::<MinorNationId>("canada"),
        };
        let canada_default_node: CommandNodeId = parse_identifier("uk_theater_zeta");
        let mut command_nodes = BTreeMap::new();
        insert_node(
            &mut command_nodes,
            "uk_high_command",
            "uk",
            None,
            CommandNodeKind::NationalHighCommand,
        );
        insert_node(
            &mut command_nodes,
            "uk_theater_alpha",
            "uk",
            Some("uk_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        );
        insert_node(
            &mut command_nodes,
            "uk_theater_zeta",
            "uk",
            Some("uk_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        );

        let raw_queue = vec![synthetic_queue_item(canada_nation.clone(), "removed_hq")];
        let sanitized = sanitize_queue_items_with_nodes(
            &power_uk,
            false,
            &raw_queue,
            &command_nodes,
            |_| false,
            |owner| (owner == &canada_nation).then_some(&canada_default_node),
        )
        .expect("priority (a) fallback must succeed");

        assert_eq!(sanitized.pruned_capitulated_count, 0);
        assert_eq!(sanitized.items.len(), 1);
        assert_eq!(sanitized.items[0].command_node_id, canada_default_node);
    }

    /// Verifies priority `(b)` selects the lowest-`CommandNodeId` active `TheaterBranchCommand`
    /// owned by `power` over foreign theaters, higher theaters, and lower-ID `FieldHq`s (`G-6`).
    #[test]
    fn sanitize_queue_reparents_invalid_order_to_priority_b_lowest_theater_command() {
        let power_uk: MajorPowerId = parse_identifier("uk");
        let uk_nation = NationId::Major {
            id: power_uk.clone(),
        };
        let mut command_nodes = BTreeMap::new();
        insert_node(
            &mut command_nodes,
            "aa_foreign_theater",
            "france",
            Some("france_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        );
        insert_node(
            &mut command_nodes,
            "ab_uk_field_hq",
            "uk",
            Some("uk_theater_beta"),
            CommandNodeKind::FieldHq {
                hex: HexCoord::new(1, 0),
            },
        );
        insert_node(
            &mut command_nodes,
            "uk_high_command",
            "uk",
            None,
            CommandNodeKind::NationalHighCommand,
        );
        insert_node(
            &mut command_nodes,
            "uk_theater_beta",
            "uk",
            Some("uk_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        );
        insert_node(
            &mut command_nodes,
            "uk_theater_gamma",
            "uk",
            Some("uk_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        );

        let raw_queue = vec![synthetic_queue_item(uk_nation, "uk_high_command")];
        let sanitized = sanitize_queue_items_with_nodes(
            &power_uk,
            false,
            &raw_queue,
            &command_nodes,
            |_| false,
            |_| None,
        )
        .expect("priority (b) fallback must succeed");

        assert_eq!(
            sanitized.items[0].command_node_id,
            parse_identifier::<CommandNodeId>("uk_theater_beta")
        );
    }

    /// Verifies priority `(c)` selects the lowest-`CommandNodeId` active `FieldHq` owned by
    /// `power` when no `TheaterBranchCommand` exists in the synthetic command-node map (`G-6`).
    #[test]
    fn sanitize_queue_reparents_invalid_order_to_priority_c_lowest_field_hq() {
        let power_uk: MajorPowerId = parse_identifier("uk");
        let canada_nation = NationId::Minor {
            id: parse_identifier::<MinorNationId>("canada"),
        };
        let foreign_default: CommandNodeId = parse_identifier("aa_foreign_hq");
        let mut command_nodes = BTreeMap::new();
        insert_node(
            &mut command_nodes,
            "aa_foreign_hq",
            "france",
            Some("france_theater"),
            CommandNodeKind::FieldHq {
                hex: HexCoord::new(4, 3),
            },
        );
        insert_node(
            &mut command_nodes,
            "uk_high_command",
            "uk",
            None,
            CommandNodeKind::NationalHighCommand,
        );
        insert_node(
            &mut command_nodes,
            "uk_hq_alpha",
            "uk",
            None,
            CommandNodeKind::FieldHq {
                hex: HexCoord::new(1, 0),
            },
        );
        insert_node(
            &mut command_nodes,
            "uk_hq_zeta",
            "uk",
            None,
            CommandNodeKind::FieldHq {
                hex: HexCoord::new(2, 0),
            },
        );

        let raw_queue = vec![synthetic_queue_item(canada_nation.clone(), "missing_node")];
        let sanitized = sanitize_queue_items_with_nodes(
            &power_uk,
            false,
            &raw_queue,
            &command_nodes,
            |_| false,
            |owner| (owner == &canada_nation).then_some(&foreign_default),
        )
        .expect("priority (c) fallback must succeed when default is foreign and no theater exists");

        assert_eq!(
            sanitized.items[0].command_node_id,
            parse_identifier::<CommandNodeId>("uk_hq_alpha")
        );
    }

    /// Verifies an item whose `command_node_id` is already operational for `power` keeps its
    /// existing node unchanged even when a lower-ID theater or default node exists (`G-6`).
    #[test]
    fn sanitize_queue_preserves_already_operational_command_node_unchanged() {
        let power_uk: MajorPowerId = parse_identifier("uk");
        let canada_nation = NationId::Minor {
            id: parse_identifier::<MinorNationId>("canada"),
        };
        let canada_default_node: CommandNodeId = parse_identifier("uk_theater_alpha");
        let mut command_nodes = BTreeMap::new();
        insert_node(
            &mut command_nodes,
            "uk_high_command",
            "uk",
            None,
            CommandNodeKind::NationalHighCommand,
        );
        insert_node(
            &mut command_nodes,
            "uk_theater_alpha",
            "uk",
            Some("uk_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        );
        insert_node(
            &mut command_nodes,
            "uk_hq_zeta",
            "uk",
            Some("uk_theater_alpha"),
            CommandNodeKind::FieldHq {
                hex: HexCoord::new(1, 0),
            },
        );

        let raw_queue = vec![synthetic_queue_item(canada_nation.clone(), "uk_hq_zeta")];
        let sanitized = sanitize_queue_items_with_nodes(
            &power_uk,
            false,
            &raw_queue,
            &command_nodes,
            |_| false,
            |owner| (owner == &canada_nation).then_some(&canada_default_node),
        )
        .expect("already-operational node must succeed");

        assert_eq!(
            sanitized.items[0].command_node_id,
            parse_identifier::<CommandNodeId>("uk_hq_zeta")
        );
    }

    /// Verifies sanitization fails closed with `PreconditionFailed` when a surviving item needs
    /// reparenting and zero operational command nodes exist for `power` (`G-6`, `INV-3`).
    #[test]
    fn sanitize_queue_aborts_with_precondition_failed_when_zero_operational_nodes_exist() {
        let power_uk: MajorPowerId = parse_identifier("uk");
        let uk_nation = NationId::Major {
            id: power_uk.clone(),
        };
        let mut command_nodes = BTreeMap::new();
        insert_node(
            &mut command_nodes,
            "uk_high_command",
            "uk",
            None,
            CommandNodeKind::NationalHighCommand,
        );
        insert_node(
            &mut command_nodes,
            "france_theater_home",
            "france",
            Some("france_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        );

        let raw_queue = vec![synthetic_queue_item(uk_nation, "destroyed_hq")];
        let error = sanitize_queue_items_with_nodes(
            &power_uk,
            false,
            &raw_queue,
            &command_nodes,
            |_| false,
            |_| None,
        )
        .expect_err("zero operational nodes for power must fail closed");

        assert_eq!(error.code, EconomyErrorCode::PreconditionFailed);
    }
}
