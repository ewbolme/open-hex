//! Integration tests for `evaluate_victory` covering active VP counting, partial vs total
//! opposing major-power capitulation, double-extinction awarding Allies directly, end-of-round
//! `turn >= max_rounds` (including `max_rounds + 1`) victory-point comparison (Allies win, Axis
//! win, exact tie -> Allies), non-end-of-round non-triggering, idempotency once `victor` is set,
//! and `DomainEvent::VictoryTriggered` emission (`G-6`, `INV-6`).

mod common;

use campaign_and_events::{evaluate_victory, victory_points};
use common::{
    add_axis_italy, campaign_sandbox_bundle, campaign_sandbox_world, major_nation, minor_nation,
    sandbox_hex_id, slug, world_with_uk_active,
};
use sim_core::{DomainEvent, PlayableSide};

/// Verifies active mid-campaign evaluation computes exact controlled land-hex VP across spawned
/// active nations only (excluding neutral and capitulated nations) with zero mutation (`G-6`).
#[test]
fn evaluate_victory_returns_none_mid_campaign_with_exact_active_vp_and_zero_mutation() {
    let mut world = campaign_sandbox_world(601);
    world
        .capitulate_nation(&minor_nation("belgium"))
        .expect("capitulate Belgium so Brussels(3) is excluded");
    let hash_before = world.compute_hash();

    let outcome = evaluate_victory(&mut world, false).expect("mid-campaign victory check");
    assert_eq!(outcome.winner, None);
    assert_eq!(outcome.allies_vp, 22);
    assert_eq!(outcome.axis_vp, 12);
    assert!(outcome.events.is_empty());
    assert_eq!(world.turn_meta().victor, None);
    assert_eq!(world.compute_hash(), hash_before);
}

/// Verifies partial major-power capitulation on either side does NOT declare victory while at
/// least one major power remains active on both sides (`G-6`, `INV-6`).
#[test]
fn evaluate_victory_returns_none_on_partial_side_capitulation() {
    // 1. Allies UK capitulated while USA remains active.
    let mut allies_partial = campaign_sandbox_world(602);
    allies_partial
        .capitulate_nation(&major_nation("uk"))
        .expect("capitulate UK while USA remains active");
    let allies_hash = allies_partial.compute_hash();
    let allies_outcome =
        evaluate_victory(&mut allies_partial, false).expect("partial Allies check");
    assert_eq!(allies_outcome.winner, None);
    assert!(allies_outcome.events.is_empty());
    assert_eq!(allies_partial.compute_hash(), allies_hash);

    // 2. Axis Germany capitulated while Italy remains active.
    let mut axis_bundle = campaign_sandbox_bundle();
    add_axis_italy(&mut axis_bundle, true);
    let mut axis_partial = world_with_uk_active(axis_bundle, 603);
    axis_partial
        .capitulate_nation(&major_nation("germany"))
        .expect("capitulate Germany while Italy remains active");
    let axis_hash = axis_partial.compute_hash();
    let axis_outcome = evaluate_victory(&mut axis_partial, false).expect("partial Axis check");
    assert_eq!(axis_outcome.winner, None);
    assert!(axis_outcome.events.is_empty());
    assert_eq!(axis_partial.compute_hash(), axis_hash);
}

/// Verifies Rule 1 (total opposing major-power capitulation) and double-extinction awarding
/// `PlayableSide::Allies` directly, emitting `DomainEvent::VictoryTriggered` (`G-6`, `INV-6`).
#[test]
fn evaluate_victory_declares_winner_on_total_side_capitulation_and_double_extinction() {
    let cases = [
        (
            "all Axis major powers capitulated awards Allies",
            &["germany"][..],
            PlayableSide::Allies,
            25,
            0,
        ),
        (
            "all Allies major powers capitulated awards Axis",
            &["uk", "usa"][..],
            PlayableSide::Axis,
            5,
            12,
        ),
        (
            "double extinction awards Allies directly as defending coalition",
            &["uk", "usa", "germany"][..],
            PlayableSide::Allies,
            0,
            0,
        ),
    ];

    for (label, capitulated_majors, expected_winner, expected_allies_vp, expected_axis_vp) in cases
    {
        let mut world = campaign_sandbox_world(604);
        if capitulated_majors.len() == 3 {
            world
                .capitulate_nation(&minor_nation("canada"))
                .expect("capitulate Canada");
            world
                .capitulate_nation(&minor_nation("belgium"))
                .expect("capitulate Belgium");
        }
        for power in capitulated_majors {
            world
                .capitulate_nation(&major_nation(power))
                .expect("capitulate major power");
        }

        let outcome = evaluate_victory(&mut world, false).expect(label);
        assert_eq!(outcome.winner, Some(expected_winner), "{label}");
        assert_eq!(outcome.allies_vp, expected_allies_vp, "{label}");
        assert_eq!(outcome.axis_vp, expected_axis_vp, "{label}");
        assert_eq!(
            outcome.events,
            vec![DomainEvent::VictoryTriggered {
                winner: expected_winner,
            }],
            "{label}"
        );
        assert_eq!(world.turn_meta().victor, Some(expected_winner), "{label}");
    }
}

/// Verifies Rule 2 (`max_rounds` time-limit) does not trigger before `max_rounds` or when
/// `is_end_of_round` is `false`, leaving `WorldState` strictly unmodified (`G-6`, `INV-6`).
#[test]
fn evaluate_victory_does_not_trigger_before_max_rounds_or_outside_end_of_round() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.meta.calendar.max_rounds = 2;

    let mut round_one_world = world_with_uk_active(bundle.clone(), 605);
    let round_one_hash = round_one_world.compute_hash();
    let round_one_outcome =
        evaluate_victory(&mut round_one_world, true).expect("round 1 end-of-round");
    assert_eq!(round_one_outcome.winner, None);
    assert!(round_one_outcome.events.is_empty());
    assert_eq!(round_one_world.compute_hash(), round_one_hash);

    let mut mid_round_two_world = world_with_uk_active(bundle, 606);
    mid_round_two_world
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("advance to Turn 2");
    let mid_round_hash = mid_round_two_world.compute_hash();
    let mid_outcome =
        evaluate_victory(&mut mid_round_two_world, false).expect("non-end-of-round max_rounds");
    assert_eq!(mid_outcome.winner, None);
    assert!(mid_outcome.events.is_empty());
    assert_eq!(mid_round_two_world.compute_hash(), mid_round_hash);
}

/// Verifies Rule 2 at end-of-round `turn >= max_rounds` (both `==` and `max_rounds + 1`) awards
/// Allies on Allies lead or exact VP tie, and Axis strictly when `axis_vp > allies_vp` (`G-6`,
/// `INV-6`).
#[test]
fn evaluate_victory_resolves_max_rounds_end_of_round_vp_and_allies_tiebreak() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.meta.calendar.max_rounds = 2;

    // 1. Exact turn == max_rounds: Allies lead (25 vs 12) -> Allies.
    let mut allies_lead_world = world_with_uk_active(bundle.clone(), 607);
    allies_lead_world
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("advance to Turn 2");
    let allies_win = evaluate_victory(&mut allies_lead_world, true).expect("Allies VP win");
    assert_eq!(allies_win.winner, Some(PlayableSide::Allies));
    assert_eq!(allies_win.allies_vp, 25);
    assert_eq!(allies_win.axis_vp, 12);
    assert_eq!(
        allies_win.events,
        vec![DomainEvent::VictoryTriggered {
            winner: PlayableSide::Allies,
        }]
    );

    // 2. Strictly greater turn == max_rounds + 1 (3 > 2): Allies lead -> Allies.
    let mut beyond_max_world = world_with_uk_active(bundle.clone(), 608);
    beyond_max_world
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("advance to Turn 2");
    beyond_max_world
        .advance_turn(3, PlayableSide::Allies, slug("uk"))
        .expect("advance to Turn 3 (max_rounds + 1)");
    let beyond_outcome =
        evaluate_victory(&mut beyond_max_world, true).expect("turn > max_rounds triggers victory");
    assert_eq!(beyond_outcome.winner, Some(PlayableSide::Allies));
    assert_eq!(
        beyond_outcome.events,
        vec![DomainEvent::VictoryTriggered {
            winner: PlayableSide::Allies,
        }]
    );

    // 3. Axis lead (London 10 + Berlin 12 = 22 vs Allies 15) -> Axis.
    let mut axis_lead_world = world_with_uk_active(bundle.clone(), 609);
    axis_lead_world
        .set_hex_owner(sandbox_hex_id(0, 0), Some(major_nation("germany")))
        .expect("Germany holds London");
    axis_lead_world
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("advance to Turn 2");
    let axis_win = evaluate_victory(&mut axis_lead_world, true).expect("Axis VP win");
    assert_eq!(axis_win.winner, Some(PlayableSide::Axis));
    assert_eq!(axis_win.allies_vp, 15);
    assert_eq!(axis_win.axis_vp, 22);
    assert_eq!(
        axis_win.events,
        vec![DomainEvent::VictoryTriggered {
            winner: PlayableSide::Axis,
        }]
    );

    // 4. Exact VP tie (London 10 + Ottawa 2 = 12 vs Berlin 12) -> Allies defending-coalition tiebreak.
    let mut tie_world = world_with_uk_active(bundle, 610);
    tie_world
        .set_hex_owner(sandbox_hex_id(0, 5), Some(minor_nation("norway")))
        .expect("transfer Washington(10) to neutral Norway");
    tie_world
        .set_hex_owner(sandbox_hex_id(1, 2), Some(minor_nation("norway")))
        .expect("transfer Brussels(3) to neutral Norway");
    tie_world
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("advance to Turn 2");
    let tie_outcome = evaluate_victory(&mut tie_world, true).expect("exact VP tie awards Allies");
    assert_eq!(tie_outcome.allies_vp, 12);
    assert_eq!(tie_outcome.axis_vp, 12);
    assert_eq!(tie_outcome.winner, Some(PlayableSide::Allies));
    assert_eq!(
        tie_outcome.events,
        vec![DomainEvent::VictoryTriggered {
            winner: PlayableSide::Allies,
        }]
    );
}

/// Verifies `evaluate_victory` is strictly idempotent once `victor` is already set, returning
/// `Some(existing)` with empty `events` and zero mutation (`G-6`, `INV-6`).
#[test]
fn evaluate_victory_is_idempotent_once_victor_is_declared() {
    let mut world = campaign_sandbox_world(611);
    world
        .set_victor(PlayableSide::Axis)
        .expect("pre-set Axis victor");
    world
        .capitulate_nation(&major_nation("germany"))
        .expect("capitulate Germany post-victory");
    let hash_before = world.compute_hash();

    let outcome = evaluate_victory(&mut world, true).expect("idempotent post-victory check");
    assert_eq!(outcome.winner, Some(PlayableSide::Axis));
    assert_eq!(outcome.allies_vp, 25);
    assert_eq!(outcome.axis_vp, 0);
    assert!(outcome.events.is_empty());
    assert_eq!(world.compute_hash(), hash_before);
}

/// Verifies read-only [`victory_points`] returns exact active Allies and Axis victory-point
/// totals both mid-campaign and after a victor is declared without mutating `WorldState` (`G-6`,
/// `INV-6`).
#[test]
fn victory_points_reads_active_side_totals_without_mutating_before_and_after_victory() {
    let mut world = campaign_sandbox_world(612);
    let initial_hash = world.compute_hash();

    let (allies_vp_initial, axis_vp_initial) =
        victory_points(&world).expect("read-only VP query mid-campaign");
    assert_eq!((allies_vp_initial, axis_vp_initial), (25, 12));
    assert_eq!(world.compute_hash(), initial_hash);

    world
        .capitulate_nation(&major_nation("germany"))
        .expect("capitulate Germany");
    world
        .set_victor(PlayableSide::Allies)
        .expect("set permanent Allies victor");
    let post_victory_hash = world.compute_hash();

    let (allies_vp_final, axis_vp_final) =
        victory_points(&world).expect("read-only VP query after victory");
    assert_eq!((allies_vp_final, axis_vp_final), (25, 0));
    assert_eq!(world.compute_hash(), post_victory_hash);
}
