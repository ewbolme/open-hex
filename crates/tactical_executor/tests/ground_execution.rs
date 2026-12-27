//! Live ground execution tests for `DeterministicTacticalExecutor` over `GroundSliceEngine`:
//! stage/victor guards, mid-execution victory short-circuit, partial-commit `TacticalHaltError`,
//! Phase C postures, idle assignment & non-hijack rules, `AdvanceAxis` active waypoint, combined-arms
//! ordering, attack ranking & `attack_fuel_cost`, post-move follow-up and stationary `EntrenchUnit`,
//! live FoW adaptation, `AiRngKey` equal-score tie-breaking, `UnreachableTarget`/probe-suppression,
//! Phase D `FieldHq` rules, and mixed Infantry+Armor cache-invalidation parity (`G-3`, `INV-1`,
//! `INV-2`, `INV-3`, `INV-4`).

mod common;

use std::collections::BTreeSet;
use std::sync::Arc;

use common::{
    major_nation, minor_nation, sandbox_bundle, sandbox_hex_id, sandbox_world, slug,
    spawn_land_unit, uk_west_request,
};
use fog_of_war::{
    ApplyActionError, ApplyActionResult, CombatReportLog, EndTurnResult, FilteredDomainEvent,
    FowError, FowErrorCode, FowView, ObserverView, RenderSlice, SimulationEngine,
    Stage2ValidationView, TheaterFowSlice, TurnEventLog, TurnExecutionStage, ValidationError,
    ValidationErrorCode,
};
use ground_and_supply::{GroundSliceEngine, attack_fuel_cost};
use scenario_schema::CanonicalHexOverride;
use sim_core::{
    AiRngKey, GroundAction, HexCoord, HexRect, MajorPowerId, PlayableSide, RoleTopology, SideId,
    StaticScenario, TerrainType, TurnAction, WorldState, WorldStateHash, hex_distance,
};
use tactical_executor::{
    DegradedObjectiveNote, DegradedObjectiveReason, DeterministicTacticalExecutor,
    FallbackPolicyMode, GroundObjective, OperationalPlan, OperationalPosture, TacticalDomain,
    TacticalErrorCode, TacticalExecutor, TacticalHaltCode, TacticalHaltError, TheaterPlanBundle,
    find_bounded_land_path,
};

/// Minimal test wrapper delegating to `GroundSliceEngine` while injecting a scripted mid-execution
/// `ApplyActionError` or mid-execution campaign victory (keeping `victor()` and `active_fow_view().victor`
/// in strict parity).
struct ScriptedFaultEngine {
    inner: GroundSliceEngine,
    commits_seen: usize,
    trigger_after_commits: usize,
    injected_error: Option<ApplyActionError>,
    declare_victor_after_commit: Option<PlayableSide>,
    synthetic_victor: Option<PlayableSide>,
    patched_victor_view: Option<FowView>,
}

impl ScriptedFaultEngine {
    /// Wraps `inner` to inject `injected_error` on the next `apply_action` after `trigger_after_commits`.
    fn with_fault(
        inner: GroundSliceEngine,
        trigger_after_commits: usize,
        injected_error: ApplyActionError,
    ) -> Self {
        Self {
            inner,
            commits_seen: 0,
            trigger_after_commits,
            injected_error: Some(injected_error),
            declare_victor_after_commit: None,
            synthetic_victor: None,
            patched_victor_view: None,
        }
    }

    /// Wraps `inner` to flip `victor()` and projected FoW views to `Some(winner)` after `trigger_after_commits`.
    fn with_mid_run_victor(
        inner: GroundSliceEngine,
        trigger_after_commits: usize,
        winner: PlayableSide,
    ) -> Self {
        Self {
            inner,
            commits_seen: 0,
            trigger_after_commits,
            injected_error: None,
            declare_victor_after_commit: Some(winner),
            synthetic_victor: None,
            patched_victor_view: None,
        }
    }
}

impl SimulationEngine for ScriptedFaultEngine {
    fn static_scenario(&self) -> &Arc<StaticScenario> {
        self.inner.static_scenario()
    }
    fn role_topology(&self) -> &RoleTopology {
        self.inner.role_topology()
    }
    fn turn(&self) -> u32 {
        self.inner.turn()
    }
    fn active_side(&self) -> PlayableSide {
        self.inner.active_side()
    }
    fn active_side_id(&self) -> &SideId {
        self.inner.active_side_id()
    }
    fn active_power(&self) -> &MajorPowerId {
        self.inner.active_power()
    }
    fn victor(&self) -> Option<PlayableSide> {
        self.synthetic_victor.or_else(|| self.inner.victor())
    }
    fn stage(&self) -> TurnExecutionStage {
        self.inner.stage()
    }
    fn state_hash(&self) -> WorldStateHash {
        self.inner.state_hash()
    }
    fn active_fow_view(&self) -> Result<&FowView, FowError> {
        if let Some(view) = self.patched_victor_view.as_ref() {
            Ok(view)
        } else {
            self.inner.active_fow_view()
        }
    }
    fn fow_view(&self, side: &SideId) -> Result<FowView, FowError> {
        let mut view = self.inner.fow_view(side)?;
        if let Some(winner) = self.synthetic_victor {
            view.victor = Some(winner);
        }
        Ok(view)
    }
    fn theater_fow_slice(
        &self,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &sim_core::CommandNodeId,
        ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError> {
        self.inner
            .theater_fow_slice(side, major_power_id, theater_node_id, ao_margin_hexes)
    }
    fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.inner.render_slice(side, viewport)
    }
    fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError> {
        self.inner.stage2_validation_view()
    }
    fn observer_view(&self) -> Result<ObserverView, FowError> {
        self.inner.observer_view()
    }
    fn observer_render_slice(&self, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.inner.observer_render_slice(viewport)
    }
    fn turn_event_log(&self, side: &SideId) -> Result<TurnEventLog, FowError> {
        self.inner.turn_event_log(side)
    }
    fn combat_reports(&self, side: &SideId) -> Result<CombatReportLog, FowError> {
        self.inner.combat_reports(side)
    }
    fn begin_stage2(&mut self) -> Result<(), FowError> {
        self.inner.begin_stage2()
    }
    fn finish_stage2(&mut self) -> Result<FowView, FowError> {
        self.inner.finish_stage2()
    }
    fn validate_action(&self, action: &TurnAction) -> Result<(), ValidationError> {
        self.inner.validate_action(action)
    }
    fn apply_action(&mut self, action: &TurnAction) -> Result<ApplyActionResult, ApplyActionError> {
        if self.commits_seen >= self.trigger_after_commits
            && let Some(fault) = self.injected_error.take()
        {
            return Err(fault);
        }
        let outcome = self.inner.apply_action(action)?;
        self.commits_seen += 1;
        if self.commits_seen >= self.trigger_after_commits
            && let Some(winner) = self.declare_victor_after_commit
        {
            self.synthetic_victor = Some(winner);
            let mut patched = self
                .inner
                .active_fow_view()
                .map_err(ApplyActionError::Engine)?
                .clone();
            patched.victor = Some(winner);
            self.patched_victor_view = Some(patched);
        }
        Ok(outcome)
    }
    fn end_turn(&mut self) -> Result<EndTurnResult, FowError> {
        self.inner.end_turn()
    }
}

/// Builds a UK `uk_theater_west` operational plan with the requested posture and objectives.
fn uk_operational_plan(
    posture: OperationalPosture,
    objectives: Vec<GroundObjective>,
) -> TheaterPlanBundle {
    TheaterPlanBundle {
        operational: Some(OperationalPlan {
            major_power_id: slug("uk"),
            theater_command_id: slug("uk_theater_west"),
            role_id: slug("uk_theater_west_role"),
            turn: 1,
            posture,
            objectives,
            notes: None,
        }),
        air: None,
        naval: None,
    }
}

/// Extracts the committed `MoveUnit` path for `unit_name` from `applied_actions`.
fn move_unit_path(applied_actions: &[TurnAction], unit_name: &str) -> Option<Vec<HexCoord>> {
    applied_actions.iter().find_map(|action| match action {
        TurnAction::Ground {
            action: GroundAction::MoveUnit { unit_id, path },
        } if unit_id.as_str() == unit_name => Some(path.clone()),
        _ => None,
    })
}

/// Extracts the committed `AttackHex` target coordinate for `unit_name` from `applied_actions`.
fn attack_target_hex(applied_actions: &[TurnAction], unit_name: &str) -> Option<HexCoord> {
    applied_actions.iter().find_map(|action| match action {
        TurnAction::Ground {
            action:
                GroundAction::AttackHex {
                    attacker_id,
                    target_hex,
                },
        } if attacker_id.as_str() == unit_name => Some(*target_hex),
        _ => None,
    })
}

/// Extracts all committed `MoveFieldHq` target hexes for `command_node_name`.
fn move_field_hq_targets(applied_actions: &[TurnAction], command_node_name: &str) -> Vec<HexCoord> {
    applied_actions
        .iter()
        .filter_map(|action| match action {
            TurnAction::Ground {
                action:
                    GroundAction::MoveFieldHq {
                        command_node_id,
                        target_hex,
                    },
            } if command_node_id.as_str() == command_node_name => Some(*target_hex),
            _ => None,
        })
        .collect()
}

/// Verifies zero-mutation pre-execution guards (`Stage2Strategic` -> `StageViolation`; pre-existing
/// victor -> `MatchEnded`) (`G-3`, `INV-3`).
#[test]
fn executor_rejects_stage2_and_already_ended_matches_with_zero_mutation() {
    let executor = DeterministicTacticalExecutor;
    let request = uk_west_request(801, None, FallbackPolicyMode::Hold, None);

    let mut stage2_engine =
        GroundSliceEngine::from_scenario(sandbox_bundle(), 801).expect("engine");
    stage2_engine.begin_stage2().expect("enter Stage 2");
    let before_stage2_hash = stage2_engine.state_hash();
    let stage_error = executor
        .execute_theater_plan(&mut stage2_engine, &request)
        .expect_err("Stage2Strategic must return StageViolation");
    assert_eq!(stage_error.code, TacticalErrorCode::StageViolation);
    assert_eq!(stage2_engine.state_hash(), before_stage2_hash);

    let mut ended_world = sandbox_world(801);
    ended_world
        .set_victor(PlayableSide::Allies)
        .expect("declare victor");
    let mut ended_engine = GroundSliceEngine::new(ended_world).expect("ended engine");
    let before_ended_hash = ended_engine.state_hash();
    let ended_error = executor
        .execute_theater_plan(&mut ended_engine, &request)
        .expect_err("pre-existing victor must return MatchEnded");
    assert_eq!(ended_error.code, TacticalErrorCode::MatchEnded);
    assert_eq!(ended_engine.state_hash(), before_ended_hash);
}

/// Verifies mid-execution `victor().is_some()` short-circuits cleanly with `halted_error: None` (`G-3`, `INV-3`).
#[test]
fn executor_short_circuits_cleanly_on_mid_run_victor() {
    let executor = DeterministicTacticalExecutor;
    let hold_request = uk_west_request(802, None, FallbackPolicyMode::Hold, None);
    let mut victor_engine = ScriptedFaultEngine::with_mid_run_victor(
        GroundSliceEngine::from_scenario(sandbox_bundle(), 802).expect("engine"),
        1,
        PlayableSide::Allies,
    );
    let victor_response = executor
        .execute_theater_plan(&mut victor_engine, &hold_request)
        .expect("mid-run victor must return Ok");
    assert_eq!(victor_response.applied_actions.len(), 1);
    assert_eq!(victor_response.halted_error, None);
    assert_eq!(
        victor_response.final_state_hash.to_hex(),
        victor_engine.state_hash().to_hex()
    );
    assert_eq!(
        victor_engine
            .active_fow_view()
            .expect("patched view")
            .victor,
        Some(PlayableSide::Allies)
    );
}

/// Verifies partial-commit `TacticalHaltError` retention on mid-run `FowError` and
/// `ApplyActionError::Validation` (`UnexpectedValidationFailure`) (`G-3`, `INV-3`).
#[test]
fn executor_preserves_partial_commits_on_fow_and_unexpected_validation_halts() {
    let executor = DeterministicTacticalExecutor;
    let hold_request = uk_west_request(802, None, FallbackPolicyMode::Hold, None);

    let mut fow_fault_engine = ScriptedFaultEngine::with_fault(
        GroundSliceEngine::from_scenario(sandbox_bundle(), 802).expect("engine"),
        1,
        ApplyActionError::Engine(FowError {
            code: FowErrorCode::IntegerOverflow,
            message: "synthetic overflow",
        }),
    );
    let fow_halt_response = executor
        .execute_theater_plan(&mut fow_fault_engine, &hold_request)
        .expect("mid-run FowError must preserve partial commits in Ok response");
    assert_eq!(fow_halt_response.applied_actions.len(), 1);
    assert_eq!(
        fow_halt_response.halted_error,
        Some(TacticalHaltError {
            code: TacticalHaltCode::FowError,
            fow_error_code: Some(FowErrorCode::IntegerOverflow),
        })
    );
    assert_eq!(
        fow_halt_response.final_state_hash.to_hex(),
        fow_fault_engine.state_hash().to_hex()
    );

    let mut validation_fault_engine = ScriptedFaultEngine::with_fault(
        GroundSliceEngine::from_scenario(sandbox_bundle(), 802).expect("engine"),
        1,
        ApplyActionError::Validation(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "unexpected race failure",
        )),
    );
    let validation_halt_response = executor
        .execute_theater_plan(&mut validation_fault_engine, &hold_request)
        .expect("mid-run ApplyActionError::Validation must halt cleanly");
    assert_eq!(validation_halt_response.applied_actions.len(), 1);
    assert_eq!(
        validation_halt_response.halted_error,
        Some(TacticalHaltError {
            code: TacticalHaltCode::UnexpectedValidationFailure,
            fow_error_code: None,
        })
    );
    assert_eq!(
        validation_halt_response.final_state_hash.to_hex(),
        validation_fault_engine.state_hash().to_hex()
    );
}

/// Verifies `FallbackPolicy::Hold`, explicit `OperationalPosture::Hold`, and `Defensive` with
/// zero unit-compatible objectives (`RelocateFieldHq`-only) all entrench subtree land units in
/// ascending `UnitId` order (`G-3`, `INV-3`).
#[test]
fn executor_entrenches_subtree_units_under_hold_fallback_explicit_hold_and_hq_only_defensive() {
    let executor = DeterministicTacticalExecutor;
    let expected_entrench_order = vec![
        TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("canada_infantry_1"),
            },
        },
        TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("uk_armor_1"),
            },
        },
        TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("uk_infantry_1"),
            },
        },
    ];

    let hold_modes = [
        (
            "FallbackPolicy::Hold",
            uk_west_request(803, None, FallbackPolicyMode::Hold, None),
            true,
        ),
        (
            "explicit OperationalPosture::Hold",
            uk_west_request(
                803,
                Some(uk_operational_plan(
                    OperationalPosture::Hold,
                    vec![GroundObjective::CaptureHex {
                        target_hex: HexCoord::new(4, 1),
                        priority: 8,
                        assigned_units: vec![slug("uk_infantry_1")],
                    }],
                )),
                FallbackPolicyMode::Hold,
                None,
            ),
            false,
        ),
        (
            "Defensive with RelocateFieldHq-only",
            uk_west_request(
                803,
                Some(uk_operational_plan(
                    OperationalPosture::Defensive,
                    vec![GroundObjective::RelocateFieldHq {
                        command_node_id: slug("uk_hq_west"),
                        target_hex: HexCoord::new(1, 1),
                    }],
                )),
                FallbackPolicyMode::Hold,
                None,
            ),
            false,
        ),
    ];

    for (case_label, request, expect_fallback) in hold_modes {
        let mut engine = GroundSliceEngine::from_scenario(sandbox_bundle(), 803).expect("engine");
        let response = executor
            .execute_theater_plan(&mut engine, &request)
            .unwrap_or_else(|error| panic!("{case_label} failed: {error}"));
        assert_eq!(response.fallback_used, expect_fallback, "{case_label}");
        assert_eq!(
            response.applied_actions, expected_entrench_order,
            "{case_label}"
        );
        assert!(response.degraded_objectives.is_empty(), "{case_label}");
    }
}

/// Verifies `Defensive` posture attacks occupying or strictly closer blocking enemies while
/// refraining from flank attacks, and honors `HoldHex { entrench: false }` (`G-3`).
#[test]
fn executor_enforces_defensive_blocking_attacks_flank_restraint_and_hold_entrench_flag() {
    let executor = DeterministicTacticalExecutor;

    // 1. Defensive HoldHex at (2, 1) with flank enemy at (3, 0): must NOT attack, must entrench.
    let mut flank_world = sandbox_world(804);
    flank_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 0), 4, false)
        .expect("place flank enemy at (3, 0)");
    let mut flank_engine = GroundSliceEngine::new(flank_world).expect("flank engine");
    let flank_plan = uk_operational_plan(
        OperationalPosture::Defensive,
        vec![GroundObjective::HoldHex {
            target_hex: HexCoord::new(2, 1),
            priority: 8,
            entrench: true,
            assigned_units: vec![slug("uk_infantry_1")],
        }],
    );
    let flank_response = executor
        .execute_theater_plan(
            &mut flank_engine,
            &uk_west_request(804, Some(flank_plan), FallbackPolicyMode::Hold, None),
        )
        .expect("defensive flank run");
    assert_eq!(
        attack_target_hex(&flank_response.applied_actions, "uk_infantry_1"),
        None
    );
    assert!(
        flank_response
            .applied_actions
            .contains(&TurnAction::Ground {
                action: GroundAction::EntrenchUnit {
                    unit_id: slug("uk_infantry_1"),
                },
            })
    );

    // 2. Defensive CaptureHex occupied by enemy at (3, 0) -> MUST attack (3, 0).
    let mut occupied_world = sandbox_world(804);
    occupied_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 0), 4, false)
        .expect("place occupying enemy at (3, 0)");
    let mut occupied_engine = GroundSliceEngine::new(occupied_world).expect("occupied engine");
    let occupied_plan = uk_operational_plan(
        OperationalPosture::Defensive,
        vec![GroundObjective::CaptureHex {
            target_hex: HexCoord::new(3, 0),
            priority: 8,
            assigned_units: vec![slug("uk_infantry_1")],
        }],
    );
    let occupied_response = executor
        .execute_theater_plan(
            &mut occupied_engine,
            &uk_west_request(804, Some(occupied_plan), FallbackPolicyMode::Hold, None),
        )
        .expect("defensive occupied run");
    assert_eq!(
        attack_target_hex(&occupied_response.applied_actions, "uk_infantry_1"),
        Some(HexCoord::new(3, 0))
    );

    // 3. Defensive CaptureHex at (4, 1) with strictly closer blocker at (3, 0) (dist 1 < dist 2) -> MUST attack (3, 0).
    let mut blocker_world = sandbox_world(804);
    blocker_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 0), 4, false)
        .expect("place blocking enemy at (3, 0)");
    let mut blocker_engine = GroundSliceEngine::new(blocker_world).expect("blocker engine");
    let blocker_plan = uk_operational_plan(
        OperationalPosture::Defensive,
        vec![GroundObjective::CaptureHex {
            target_hex: HexCoord::new(4, 1),
            priority: 8,
            assigned_units: vec![slug("uk_infantry_1")],
        }],
    );
    let blocker_response = executor
        .execute_theater_plan(
            &mut blocker_engine,
            &uk_west_request(804, Some(blocker_plan), FallbackPolicyMode::Hold, None),
        )
        .expect("defensive blocker run");
    assert_eq!(
        attack_target_hex(&blocker_response.applied_actions, "uk_infantry_1"),
        Some(HexCoord::new(3, 0))
    );

    // 4. Defensive CaptureHex at (4, 1) (dist 2) with equal-distance flank enemy at (2, 0)
    //    (hex_distance((2, 0), (4, 1)) == 2, NOT strictly closer) -> must NOT attack (2, 0).
    assert_eq!(hex_distance(HexCoord::new(2, 1), HexCoord::new(4, 1)), 2);
    assert_eq!(hex_distance(HexCoord::new(2, 0), HexCoord::new(4, 1)), 2);
    assert_eq!(hex_distance(HexCoord::new(2, 1), HexCoord::new(2, 0)), 1);
    let mut equal_distance_world = sandbox_world(804);
    equal_distance_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(2, 0), 4, false)
        .expect("place equal-distance flank enemy at (2, 0)");
    let mut equal_distance_engine =
        GroundSliceEngine::new(equal_distance_world).expect("equal distance engine");
    let equal_distance_plan = uk_operational_plan(
        OperationalPosture::Defensive,
        vec![GroundObjective::CaptureHex {
            target_hex: HexCoord::new(4, 1),
            priority: 8,
            assigned_units: vec![slug("uk_infantry_1")],
        }],
    );
    let equal_distance_response = executor
        .execute_theater_plan(
            &mut equal_distance_engine,
            &uk_west_request(
                804,
                Some(equal_distance_plan),
                FallbackPolicyMode::Hold,
                None,
            ),
        )
        .expect("defensive equal-distance flank run");
    assert_eq!(
        attack_target_hex(&equal_distance_response.applied_actions, "uk_infantry_1"),
        None
    );

    // 5. Balanced HoldHex { entrench: false } when already at (2, 1) -> must NOT emit EntrenchUnit.
    let mut no_entrench_engine =
        GroundSliceEngine::from_scenario(sandbox_bundle(), 804).expect("no-entrench engine");
    let no_entrench_plan = uk_operational_plan(
        OperationalPosture::Balanced,
        vec![GroundObjective::HoldHex {
            target_hex: HexCoord::new(2, 1),
            priority: 8,
            entrench: false,
            assigned_units: vec![slug("uk_infantry_1")],
        }],
    );
    let no_entrench_response = executor
        .execute_theater_plan(
            &mut no_entrench_engine,
            &uk_west_request(804, Some(no_entrench_plan), FallbackPolicyMode::Hold, None),
        )
        .expect("no-entrench run");
    assert!(
        !no_entrench_response
            .applied_actions
            .contains(&TurnAction::Ground {
                action: GroundAction::EntrenchUnit {
                    unit_id: slug("uk_infantry_1"),
                },
            })
    );
}

/// Verifies `AdvanceAxis` skips already friendly-controlled waypoints to the first non-friendly
/// waypoint, and targets the final waypoint when all waypoints are already friendly-owned (`G-3`).
#[test]
fn executor_advances_to_first_non_friendly_waypoint_or_final_waypoint_when_all_friendly() {
    let executor = DeterministicTacticalExecutor;

    let mut axis_engine =
        GroundSliceEngine::from_scenario(sandbox_bundle(), 805).expect("axis engine");
    let axis_plan = uk_operational_plan(
        OperationalPosture::Offensive,
        vec![GroundObjective::AdvanceAxis {
            waypoints: vec![HexCoord::new(3, 1), HexCoord::new(5, 1)],
            priority: 9,
            assigned_units: vec![slug("uk_infantry_1")],
        }],
    );
    let axis_response = executor
        .execute_theater_plan(
            &mut axis_engine,
            &uk_west_request(805, Some(axis_plan), FallbackPolicyMode::Hold, None),
        )
        .expect("AdvanceAxis succeeds");
    assert_eq!(
        move_unit_path(&axis_response.applied_actions, "uk_infantry_1")
            .and_then(|path| path.last().copied()),
        Some(HexCoord::new(5, 1)),
        "must skip UK-owned (3, 1) and advance directly to first non-friendly waypoint (5, 1)"
    );

    let mut friendly_axis_engine =
        GroundSliceEngine::from_scenario(sandbox_bundle(), 805).expect("friendly axis engine");
    let all_friendly_plan = uk_operational_plan(
        OperationalPosture::Offensive,
        vec![GroundObjective::AdvanceAxis {
            waypoints: vec![HexCoord::new(2, 0), HexCoord::new(3, 0)],
            priority: 9,
            assigned_units: vec![slug("uk_infantry_1")],
        }],
    );
    let friendly_response = executor
        .execute_theater_plan(
            &mut friendly_axis_engine,
            &uk_west_request(805, Some(all_friendly_plan), FallbackPolicyMode::Hold, None),
        )
        .expect("all-friendly AdvanceAxis succeeds");
    assert_eq!(
        move_unit_path(&friendly_response.applied_actions, "uk_infantry_1")
            .and_then(|path| path.last().copied()),
        Some(HexCoord::new(3, 0)),
        "when all waypoints are friendly-owned, AdvanceAxis must target the final waypoint"
    );
}

/// Verifies combined-arms execution runs already-adjacent attackers (`uk_infantry_1` at dist 1)
/// before rear movers (`uk_armor_1` at dist 2) even when the rear mover sorts earlier (`G-3`, `INV-1`).
#[test]
fn executor_executes_adjacent_attackers_before_rear_movers() {
    let executor = DeterministicTacticalExecutor;
    let mut world = sandbox_world(806);
    // In odd-q coords, `(3, 0)` is distance 1 from `uk_infantry_1` at `(2, 1)` and distance 2 from `uk_armor_1` at `(2, 2)`.
    assert_eq!(hex_distance(HexCoord::new(2, 1), HexCoord::new(3, 0)), 1);
    assert_eq!(hex_distance(HexCoord::new(2, 2), HexCoord::new(3, 0)), 2);
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 0), 4, false)
        .expect("place enemy at (3, 0)");

    let mut engine = GroundSliceEngine::new(world).expect("engine");
    let plan = uk_operational_plan(
        OperationalPosture::Offensive,
        vec![GroundObjective::CaptureHex {
            target_hex: HexCoord::new(3, 0),
            priority: 9,
            assigned_units: vec![slug("uk_armor_1"), slug("uk_infantry_1")],
        }],
    );
    let response = executor
        .execute_theater_plan(
            &mut engine,
            &uk_west_request(806, Some(plan), FallbackPolicyMode::Hold, None),
        )
        .expect("combined-arms execution succeeds");
    assert_eq!(
        response.applied_actions.first(),
        Some(&TurnAction::Ground {
            action: GroundAction::AttackHex {
                attacker_id: slug("uk_infantry_1"),
                target_hex: HexCoord::new(3, 0),
            },
        }),
        "already-adjacent uk_infantry_1 must attack before rear mover uk_armor_1 moves"
    );
}

/// Verifies Phase C idle subtree units NEVER hijack non-empty `assigned_units` objectives—holding
/// in reserve under `Balanced` and entrenching if eligible under `Defensive` (`G-3`, amended §2.3.3).
#[test]
fn executor_idle_units_never_hijack_explicit_assigned_objectives() {
    let executor = DeterministicTacticalExecutor;

    let mut balanced_engine =
        GroundSliceEngine::from_scenario(sandbox_bundle(), 807).expect("balanced engine");
    let explicit_only_balanced = uk_operational_plan(
        OperationalPosture::Balanced,
        vec![GroundObjective::HoldHex {
            target_hex: HexCoord::new(2, 1),
            priority: 10,
            entrench: false,
            assigned_units: vec![slug("uk_infantry_1")],
        }],
    );
    let balanced_response = executor
        .execute_theater_plan(
            &mut balanced_engine,
            &uk_west_request(
                807,
                Some(explicit_only_balanced),
                FallbackPolicyMode::Hold,
                None,
            ),
        )
        .expect("balanced explicit-only run");
    assert!(
        balanced_response.applied_actions.is_empty(),
        "idle units must not hijack non-empty assigned_units objective under Balanced: {:?}",
        balanced_response.applied_actions
    );

    let mut defensive_engine =
        GroundSliceEngine::from_scenario(sandbox_bundle(), 807).expect("defensive engine");
    let explicit_only_defensive = uk_operational_plan(
        OperationalPosture::Defensive,
        vec![GroundObjective::HoldHex {
            target_hex: HexCoord::new(2, 1),
            priority: 10,
            entrench: false,
            assigned_units: vec![slug("uk_infantry_1")],
        }],
    );
    let defensive_response = executor
        .execute_theater_plan(
            &mut defensive_engine,
            &uk_west_request(
                807,
                Some(explicit_only_defensive),
                FallbackPolicyMode::Hold,
                None,
            ),
        )
        .expect("defensive explicit-only run");
    assert_eq!(defensive_response.applied_actions.len(), 3);
    let entrenched_units: Vec<sim_core::UnitId> = defensive_response
        .applied_actions
        .iter()
        .map(|action| match action {
            TurnAction::Ground {
                action: GroundAction::EntrenchUnit { unit_id },
            } => unit_id.clone(),
            other => panic!("expected EntrenchUnit under Defensive explicit-only, got {other:?}"),
        })
        .collect();
    let expected_entrenched_set: BTreeSet<sim_core::UnitId> = BTreeSet::from([
        slug("canada_infantry_1"),
        slug("uk_armor_1"),
        slug("uk_infantry_1"),
    ]);
    assert_eq!(
        entrenched_units.iter().cloned().collect::<BTreeSet<_>>(),
        expected_entrenched_set
    );
    let canada_position = entrenched_units
        .iter()
        .position(|unit_id| unit_id.as_str() == "canada_infantry_1")
        .expect("canada entrenched");
    let armor_position = entrenched_units
        .iter()
        .position(|unit_id| unit_id.as_str() == "uk_armor_1")
        .expect("armor entrenched");
    assert!(
        canada_position < armor_position,
        "idle defensive entrenchment must order canada_infantry_1 before uk_armor_1"
    );
}

/// Verifies idle subtree units select strictly among empty-`assigned_units` objectives minimizing
/// `(Reverse(priority), hex_distance, objective_index)` (`G-3`, `INV-1`, amended §2.3.3).
#[test]
fn executor_assigns_idle_units_by_priority_distance_and_objective_index() {
    let executor = DeterministicTacticalExecutor;
    let mut tie_world = sandbox_world(807);
    tie_world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(2, 3), 5, false)
        .expect("place uk_armor_1 at (2, 3)");
    assert_eq!(hex_distance(HexCoord::new(0, 2), HexCoord::new(1, 1)), 1);
    assert_eq!(hex_distance(HexCoord::new(0, 2), HexCoord::new(1, 2)), 1);
    assert_eq!(hex_distance(HexCoord::new(2, 3), HexCoord::new(1, 2)), 1);
    assert_eq!(hex_distance(HexCoord::new(2, 3), HexCoord::new(1, 1)), 2);

    let mut tie_engine = GroundSliceEngine::new(tie_world).expect("tie engine");
    let multi_objective_plan = uk_operational_plan(
        OperationalPosture::Offensive,
        vec![
            GroundObjective::HoldHex {
                target_hex: HexCoord::new(2, 1),
                priority: 10,
                entrench: false,
                assigned_units: vec![slug("uk_infantry_1")],
            },
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(1, 1),
                priority: 6,
                assigned_units: Vec::new(),
            },
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(1, 2),
                priority: 6,
                assigned_units: Vec::new(),
            },
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(3, 3),
                priority: 4,
                assigned_units: Vec::new(),
            },
        ],
    );
    let tie_response = executor
        .execute_theater_plan(
            &mut tie_engine,
            &uk_west_request(
                807,
                Some(multi_objective_plan),
                FallbackPolicyMode::Hold,
                None,
            ),
        )
        .expect("multi-objective idle run");
    assert_eq!(
        move_unit_path(&tie_response.applied_actions, "canada_infantry_1"),
        Some(vec![HexCoord::new(1, 1)]),
        "equal priority and distance must pick lower objective_index (1, 1)"
    );
    assert_eq!(
        move_unit_path(&tie_response.applied_actions, "uk_armor_1"),
        Some(vec![HexCoord::new(1, 2)]),
        "equal priority must pick closer objective (1, 2) over (1, 1)"
    );

    // Higher priority (8) beats a closer, lower-index priority-6 empty objective.
    assert_eq!(hex_distance(HexCoord::new(0, 2), HexCoord::new(1, 1)), 1);
    assert_eq!(hex_distance(HexCoord::new(0, 2), HexCoord::new(3, 1)), 3);
    let mut priority_engine =
        GroundSliceEngine::from_scenario(sandbox_bundle(), 807).expect("priority engine");
    let priority_plan = uk_operational_plan(
        OperationalPosture::Offensive,
        vec![
            GroundObjective::HoldHex {
                target_hex: HexCoord::new(2, 1),
                priority: 10,
                entrench: false,
                assigned_units: vec![slug("uk_infantry_1")],
            },
            GroundObjective::HoldHex {
                target_hex: HexCoord::new(2, 2),
                priority: 10,
                entrench: false,
                assigned_units: vec![slug("uk_armor_1")],
            },
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(1, 1),
                priority: 6,
                assigned_units: Vec::new(),
            },
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(3, 1),
                priority: 8,
                assigned_units: Vec::new(),
            },
        ],
    );
    let priority_response = executor
        .execute_theater_plan(
            &mut priority_engine,
            &uk_west_request(807, Some(priority_plan), FallbackPolicyMode::Hold, None),
        )
        .expect("priority override run");
    assert_eq!(
        move_unit_path(&priority_response.applied_actions, "canada_infantry_1")
            .and_then(|path| path.last().copied()),
        Some(HexCoord::new(3, 1)),
        "higher priority (8) must beat closer, lower-index priority (6) empty objective"
    );
}

/// Verifies all three Phase C attack ranking keys (`is_objective_target DESC`, `strength_bps ASC`,
/// `entrenchment ASC`) override lower `HexId`, and mechanized attacks respect `attack_fuel_cost` (`G-3`).
#[test]
fn executor_ranks_adjacent_attacks_by_objective_strength_entrenchment_and_gates_attack_fuel() {
    let executor = DeterministicTacticalExecutor;

    // Helper building a world with `uk_infantry_1` at `(2, 1)` facing two adjacent enemies at `(3, 0)` (HexId 3)
    // and `(3, 1)` (HexId 15), where `(3, 1)` must beat `(3, 0)` strictly via the tested ranking key.
    let run_ranking_case = |target_hex: HexCoord,
                            north_strength: u16,
                            south_strength: u16,
                            north_entrench: u8,
                            south_entrench: u8| {
        let mut world = sandbox_world(808);
        spawn_land_unit(
            &mut world,
            "germany_north_rank",
            "infantry_div",
            major_nation("germany"),
            "germany_theater_west",
            HexCoord::new(3, 0),
            north_strength,
            north_entrench,
        );
        spawn_land_unit(
            &mut world,
            "germany_south_rank",
            "infantry_div",
            major_nation("germany"),
            "germany_theater_west",
            HexCoord::new(3, 1),
            south_strength,
            south_entrench,
        );
        let mut engine = GroundSliceEngine::new(world).expect("rank engine");
        let plan = uk_operational_plan(
            OperationalPosture::Offensive,
            vec![GroundObjective::CaptureHex {
                target_hex,
                priority: 9,
                assigned_units: vec![slug("uk_infantry_1")],
            }],
        );
        let response = executor
            .execute_theater_plan(
                &mut engine,
                &uk_west_request(808, Some(plan), FallbackPolicyMode::Hold, None),
            )
            .expect("ranking run");
        attack_target_hex(&response.applied_actions, "uk_infantry_1")
    };

    assert_eq!(
        run_ranking_case(HexCoord::new(3, 1), 10_000, 10_000, 0, 0),
        Some(HexCoord::new(3, 1)),
        "is_objective_target DESC must prefer (3, 1) over lower HexId (3, 0)"
    );
    assert_eq!(
        run_ranking_case(HexCoord::new(6, 1), 10_000, 6_000, 0, 0),
        Some(HexCoord::new(3, 1)),
        "defender.strength_bps ASC must prefer weaker (3, 1) over lower HexId (3, 0)"
    );
    assert_eq!(
        run_ranking_case(HexCoord::new(6, 1), 10_000, 10_000, 2, 0),
        Some(HexCoord::new(3, 1)),
        "defender.entrenchment ASC must prefer less-entrenched (3, 1) over lower HexId (3, 0)"
    );

    // Mechanized attack_fuel_cost gate: `armor_div` (`fuel_use = 4`) requires `attack_fuel_cost(4) == 2`.
    let required_fuel = attack_fuel_cost(4);
    assert_eq!(required_fuel, 2);
    for (available_fuel, expect_attack) in [(required_fuel - 1, false), (required_fuel, true)] {
        let mut world = sandbox_world(808);
        world
            .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 1), 4, false)
            .expect("place enemy adjacent to uk_armor_1 at (2, 2)");
        let mut uk_economy = world.economy().stockpiles["uk"].clone();
        uk_economy.fuel = available_fuel;
        world
            .set_power_economy(&slug("uk"), uk_economy)
            .expect("set UK fuel");
        let mut engine = GroundSliceEngine::new(world).expect("fuel engine");
        let plan = uk_operational_plan(
            OperationalPosture::Offensive,
            vec![GroundObjective::CaptureHex {
                target_hex: HexCoord::new(3, 1),
                priority: 9,
                assigned_units: vec![slug("uk_armor_1")],
            }],
        );
        let response = executor
            .execute_theater_plan(
                &mut engine,
                &uk_west_request(808, Some(plan), FallbackPolicyMode::Hold, None),
            )
            .expect("fuel gate run");
        assert_eq!(
            attack_target_hex(&response.applied_actions, "uk_armor_1").is_some(),
            expect_attack,
            "armor attack with fuel={available_fuel} (required={required_fuel})"
        );
    }
}

/// Verifies `UnreachableTarget` is emitted once for blocked explicitly assigned objectives with
/// preserved original `objective_index`, and never emitted for idle units or candidate probes (`G-3`).
#[test]
fn executor_scopes_unreachable_target_to_assigned_objectives_with_original_index_and_zero_probe_noise()
 {
    let executor = DeterministicTacticalExecutor;
    let mut walled_bundle = sandbox_bundle();
    for row in [0_u16, 1, 2, 3] {
        walled_bundle.map.hex_overrides.insert(
            sandbox_hex_id(4, row),
            CanonicalHexOverride {
                initial_owner: Some(minor_nation("norway")),
                ..CanonicalHexOverride::default()
            },
        );
    }
    let mut walled_world = WorldState::from_scenario(walled_bundle, 809).expect("walled world");
    walled_world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(3, 1), 4, false)
        .expect("place uk_infantry_1 against neutral wall");
    // Place idle `uk_armor_1` directly against the column-4 neutral wall at `(3, 2)` so its
    // `find_bounded_land_path` toward `(5, 2)` returns `None`, proving idle units never emit UnreachableTarget.
    walled_world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(3, 2), 5, false)
        .expect("place idle uk_armor_1 against neutral wall");
    let mut walled_engine = GroundSliceEngine::new(walled_world).expect("walled engine");
    // Index 0 degrades at validation (OOB); Index 1 is assigned to `uk_infantry_1` (must preserve index 1);
    // Index 2 is empty-assigned for idle units (must NOT emit UnreachableTarget).
    let walled_plan = uk_operational_plan(
        OperationalPosture::Offensive,
        vec![
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(99, 99),
                priority: 9,
                assigned_units: Vec::new(),
            },
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(5, 1),
                priority: 8,
                assigned_units: vec![slug("uk_infantry_1")],
            },
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(5, 2),
                priority: 7,
                assigned_units: Vec::new(),
            },
        ],
    );
    let walled_response = executor
        .execute_theater_plan(
            &mut walled_engine,
            &uk_west_request(809, Some(walled_plan), FallbackPolicyMode::Hold, None),
        )
        .expect("walled run succeeds");

    assert_eq!(
        move_unit_path(&walled_response.applied_actions, "uk_armor_1"),
        None,
        "idle uk_armor_1 against the neutral wall must have no progress path"
    );
    let unreachable_notes: Vec<&DegradedObjectiveNote> = walled_response
        .degraded_objectives
        .iter()
        .filter(|note| note.reason == DegradedObjectiveReason::UnreachableTarget)
        .collect();
    assert_eq!(
        unreachable_notes,
        vec![&DegradedObjectiveNote {
            domain: TacticalDomain::Ground,
            objective_index: Some(1),
            reason: DegradedObjectiveReason::UnreachableTarget,
            from_prior_plan: false,
        }]
    );
}

/// Verifies unconditional post-`MoveUnit` `!has_acted` follow-up `EntrenchUnit` on `HoldHex` (`G-3`).
#[test]
fn executor_performs_post_move_entrench_followup_when_unit_still_ready() {
    let executor = DeterministicTacticalExecutor;
    let mut followup_engine =
        GroundSliceEngine::from_scenario(sandbox_bundle(), 810).expect("followup engine");
    let followup_plan = uk_operational_plan(
        OperationalPosture::Balanced,
        vec![GroundObjective::HoldHex {
            target_hex: HexCoord::new(3, 1),
            priority: 10,
            entrench: true,
            assigned_units: vec![slug("uk_infantry_1")],
        }],
    );
    let followup_response = executor
        .execute_theater_plan(
            &mut followup_engine,
            &uk_west_request(810, Some(followup_plan), FallbackPolicyMode::Hold, None),
        )
        .expect("post-move entrench succeeds");

    let infantry_actions: Vec<&GroundAction> = followup_response
        .applied_actions
        .iter()
        .filter_map(|action| match action {
            TurnAction::Ground { action } => Some(action),
            _ => None,
        })
        .filter(|action| match action {
            GroundAction::MoveUnit { unit_id, .. } | GroundAction::EntrenchUnit { unit_id } => {
                unit_id.as_str() == "uk_infantry_1"
            }
            _ => false,
        })
        .collect();
    assert_eq!(
        infantry_actions,
        vec![
            &GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(3, 1)],
            },
            &GroundAction::EntrenchUnit {
                unit_id: slug("uk_infantry_1"),
            },
        ]
    );
}

/// Verifies zero-rollback `SurpriseEncounter`/`ZocContact` halts the first unit cleanly while the
/// next unit re-reads live FoW and adapts to the newly spotted enemy (`G-3`, `INV-2`).
#[test]
fn executor_adapts_live_without_rollback_after_unseen_fow_contact() {
    let executor = DeterministicTacticalExecutor;
    let mut ambush_world = sandbox_world(811);
    ambush_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(5, 1), 4, false)
        .expect("place unseen enemy at (5, 1)");
    let mut ambush_engine = GroundSliceEngine::new(ambush_world).expect("ambush engine");
    assert!(
        !ambush_engine
            .active_fow_view()
            .expect("initial view")
            .spotted_ground_units
            .contains_key("germany_infantry_1")
    );

    // `uk_armor_1` (`"uk_armor_1" < "uk_infantry_1"`) advances first toward `(6, 1)`, hits unseen
    // enemy at `(5, 1)` (SurpriseEncounter/ZocContact), and `uk_infantry_1` then sees `(5, 1)` live.
    let ambush_plan = uk_operational_plan(
        OperationalPosture::Offensive,
        vec![GroundObjective::CaptureHex {
            target_hex: HexCoord::new(6, 1),
            priority: 9,
            assigned_units: vec![slug("uk_armor_1"), slug("uk_infantry_1")],
        }],
    );
    let ambush_response = executor
        .execute_theater_plan(
            &mut ambush_engine,
            &uk_west_request(811, Some(ambush_plan), FallbackPolicyMode::Hold, None),
        )
        .expect("live FoW adaptation must succeed without rollback");
    assert_eq!(ambush_response.halted_error, None);
    assert!(ambush_response.visibility_expanded);
    assert!(ambush_response.events.iter().any(|event| matches!(
        event,
        FilteredDomainEvent::SurpriseEncounter { .. } | FilteredDomainEvent::ZocContact { .. }
    )));
    assert!(
        ambush_engine
            .active_fow_view()
            .expect("post-ambush view")
            .spotted_ground_units
            .contains_key("germany_infantry_1")
    );
    let infantry_path = move_unit_path(&ambush_response.applied_actions, "uk_infantry_1")
        .expect("second unit uk_infantry_1 must still act after first unit's FoW contact");
    assert!(!infantry_path.contains(&HexCoord::new(5, 1)));
}

/// Computes the canonical `AiRngKey` bounded index draw in `0..2` for `uk_theater_west` on turn 1.
fn predict_uk_west_binary_draw(match_seed: u64, ai_step_seq: u64) -> usize {
    let mut draw_index = 0_u32;
    AiRngKey {
        match_seed,
        turn: 1,
        major_power_id: slug("uk"),
        role_id: slug("uk_theater_west_role"),
        ai_step_seq,
    }
    .draw_bounded_u64(2, &mut draw_index)
    .expect("bounded draw") as usize
}

/// Builds a world with `uk_infantry_1` at `(2, 1)` facing two identical German defenders at `(3, 0)` and `(3, 1)`.
fn build_equal_score_tie_world(match_seed: u64) -> WorldState {
    let mut world = sandbox_world(match_seed);
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 0), 4, false)
        .expect("enemy at (3, 0)");
    spawn_land_unit(
        &mut world,
        "germany_infantry_tie",
        "infantry_div",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(3, 1),
        10_000,
        0,
    );
    world
}

/// Verifies equal-score Phase C `AttackHex` ties use isolated `AiRngKey::draw_bounded_u64`
/// selecting both index `0` and index `1` across distinct seeds, invariant to `action_seq` (`G-3`, `INV-1`).
#[test]
fn executor_breaks_equal_score_attack_ties_across_seeds_invariant_to_action_seq() {
    let executor = DeterministicTacticalExecutor;
    let seed_picking_zero = (1_u64..1_000)
        .find(|&candidate_seed| predict_uk_west_binary_draw(candidate_seed, 0) == 0)
        .expect("seed choosing 0");
    let seed_picking_one = (1_u64..1_000)
        .find(|&candidate_seed| predict_uk_west_binary_draw(candidate_seed, 0) == 1)
        .expect("seed choosing 1");

    let single_tie_plan = uk_operational_plan(
        OperationalPosture::Offensive,
        vec![GroundObjective::CaptureHex {
            target_hex: HexCoord::new(6, 1),
            priority: 9,
            assigned_units: vec![slug("uk_infantry_1")],
        }],
    );
    let tied_targets = [HexCoord::new(3, 0), HexCoord::new(3, 1)];
    for (match_seed, expected_index) in [(seed_picking_zero, 0_usize), (seed_picking_one, 1_usize)]
    {
        let mut engine_seq_zero =
            GroundSliceEngine::new(build_equal_score_tie_world(match_seed)).expect("seq 0 engine");
        let mut engine_seq_shifted =
            GroundSliceEngine::new(build_equal_score_tie_world(match_seed))
                .expect("seq shifted engine");
        engine_seq_shifted
            .apply_action(&TurnAction::Ground {
                action: GroundAction::EntrenchUnit {
                    unit_id: slug("uk_reserve_1"),
                },
            })
            .expect("bump action_seq without touching uk_theater_west");

        let response_zero = executor
            .execute_theater_plan(
                &mut engine_seq_zero,
                &uk_west_request(
                    match_seed,
                    Some(single_tie_plan.clone()),
                    FallbackPolicyMode::Hold,
                    None,
                ),
            )
            .expect("tie execution seq 0");
        let response_shifted = executor
            .execute_theater_plan(
                &mut engine_seq_shifted,
                &uk_west_request(
                    match_seed,
                    Some(single_tie_plan.clone()),
                    FallbackPolicyMode::Hold,
                    None,
                ),
            )
            .expect("tie execution seq shifted");
        assert_eq!(response_zero.ai_steps_executed, 1);
        assert_eq!(response_shifted.ai_steps_executed, 1);
        assert_eq!(
            attack_target_hex(&response_zero.applied_actions, "uk_infantry_1"),
            Some(tied_targets[expected_index])
        );
        assert_eq!(
            attack_target_hex(&response_shifted.applied_actions, "uk_infantry_1"),
            Some(tied_targets[expected_index])
        );
    }
}

/// Verifies two independent equal-score attack ties in one turn advance `ai_step_seq` (`0 -> 1`)
/// and report `ai_steps_executed == 2` (`G-3`, `INV-1`).
#[test]
fn executor_increments_ai_step_seq_across_multiple_attack_ties_in_one_turn() {
    let executor = DeterministicTacticalExecutor;
    let match_seed = (1_u64..1_000)
        .find(|&seed| predict_uk_west_binary_draw(seed, 0) != predict_uk_west_binary_draw(seed, 1))
        .expect("seed with distinct draws across ai_step_seq 0 and 1");
    let mut double_tie_world = build_equal_score_tie_world(match_seed);
    double_tie_world
        .move_ground_unit(&slug("canada_infantry_1"), sandbox_hex_id(6, 1), 4, false)
        .expect("place canada_infantry_1 at (6, 1)");
    spawn_land_unit(
        &mut double_tie_world,
        "germany_east_north",
        "infantry_div",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(7, 0),
        10_000,
        0,
    );
    spawn_land_unit(
        &mut double_tie_world,
        "germany_east_south",
        "infantry_div",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(7, 1),
        10_000,
        0,
    );
    let mut double_engine = GroundSliceEngine::new(double_tie_world).expect("double tie engine");
    let double_plan = uk_operational_plan(
        OperationalPosture::Offensive,
        vec![GroundObjective::CaptureHex {
            target_hex: HexCoord::new(10, 1),
            priority: 9,
            assigned_units: vec![slug("canada_infantry_1"), slug("uk_infantry_1")],
        }],
    );
    let double_response = executor
        .execute_theater_plan(
            &mut double_engine,
            &uk_west_request(
                match_seed,
                Some(double_plan),
                FallbackPolicyMode::Hold,
                None,
            ),
        )
        .expect("double tie execution");
    assert_eq!(double_response.ai_steps_executed, 2);
    let east_targets = [HexCoord::new(7, 0), HexCoord::new(7, 1)];
    let west_targets = [HexCoord::new(3, 0), HexCoord::new(3, 1)];
    assert_eq!(
        attack_target_hex(&double_response.applied_actions, "canada_infantry_1"),
        Some(east_targets[predict_uk_west_binary_draw(match_seed, 0)])
    );
    assert_eq!(
        attack_target_hex(&double_response.applied_actions, "uk_infantry_1"),
        Some(west_targets[predict_uk_west_binary_draw(match_seed, 1)])
    );
}

/// Verifies Phase D `FieldHq` honors explicit `target == current` stay precedence over automatic
/// centroid relocation and excludes `Embarked` units from centroid calculations (`G-3`).
#[test]
fn executor_phase_d_honors_explicit_stay_precedence_and_excludes_embarked_units_from_centroid() {
    let executor = DeterministicTacticalExecutor;

    // 1. Explicit `target_hex == current_hex` prevents automatic centroid move even when commanded unit is 7 hexes away.
    let mut stay_world = sandbox_world(812);
    stay_world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(8, 1), 4, false)
        .expect("place uk_infantry_1 far east at (8, 1)");
    let mut stay_engine = GroundSliceEngine::new(stay_world).expect("stay engine");
    let stay_plan = uk_operational_plan(
        OperationalPosture::Hold,
        vec![GroundObjective::RelocateFieldHq {
            command_node_id: slug("uk_hq_west"),
            target_hex: HexCoord::new(1, 1),
        }],
    );
    let stay_response = executor
        .execute_theater_plan(
            &mut stay_engine,
            &uk_west_request(812, Some(stay_plan), FallbackPolicyMode::Hold, None),
        )
        .expect("stay HQ succeeds");
    assert!(move_field_hq_targets(&stay_response.applied_actions, "uk_hq_west").is_empty());

    // 2. Embarked commanded unit is excluded from centroid (0 land units commanded -> no MoveFieldHq).
    let mut embarked_world = sandbox_world(812);
    embarked_world
        .assemble_task_force(
            slug("uk_tf_carry"),
            major_nation("uk"),
            slug("uk_theater_west"),
            sandbox_hex_id(4, 5),
            &[slug("uk_transport_1")],
        )
        .expect("assemble transport task force");
    embarked_world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(3, 5), 4, false)
        .expect("move uk_infantry_1 to port");
    embarked_world
        .embark_ground_unit(&slug("uk_infantry_1"), &slug("uk_tf_carry"))
        .expect("embark uk_infantry_1");
    embarked_world
        .move_task_force(&slug("uk_tf_carry"), sandbox_hex_id(8, 5), 6, false)
        .expect("sail carrier 7 hexes away from uk_hq_west");
    let mut embarked_engine = GroundSliceEngine::new(embarked_world).expect("embarked engine");
    let embarked_response = executor
        .execute_theater_plan(
            &mut embarked_engine,
            &uk_west_request(812, None, FallbackPolicyMode::Hold, None),
        )
        .expect("embarked HQ exclusion succeeds");
    assert!(move_field_hq_targets(&embarked_response.applied_actions, "uk_hq_west").is_empty());
}

/// Verifies Phase D automatic centroid relocation triggers when commanded land-unit centroid
/// distance exceeds `FIELD_HQ_COMMAND_RANGE_HEXES` (`6 > 5`) and skips at exact threshold (`5 == 5`) (`G-3`).
#[test]
fn executor_phase_d_auto_relocates_field_hq_above_command_range_and_skips_at_exact_threshold() {
    let executor = DeterministicTacticalExecutor;
    let mut uk_corridor_bundle = sandbox_bundle();
    for column in 0..=7_u16 {
        uk_corridor_bundle.map.hex_overrides.insert(
            sandbox_hex_id(column, 1),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                weather_zone_id: (column >= 6).then(|| slug("continental")),
                ..CanonicalHexOverride::default()
            },
        );
    }

    // 1. Exact threshold `distance == 5 == FIELD_HQ_COMMAND_RANGE_HEXES`: uk_hq_west at (1, 1),
    //    commanded uk_infantry_1 at (6, 1) -> zero MoveFieldHq.
    assert_eq!(hex_distance(HexCoord::new(1, 1), HexCoord::new(6, 1)), 5);
    let mut threshold_world =
        WorldState::from_scenario(uk_corridor_bundle.clone(), 813).expect("threshold world");
    threshold_world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(6, 1), 4, false)
        .expect("place uk_infantry_1 at distance 5");
    let mut threshold_engine = GroundSliceEngine::new(threshold_world).expect("threshold engine");
    let hold_at_six = uk_operational_plan(
        OperationalPosture::Balanced,
        vec![GroundObjective::HoldHex {
            target_hex: HexCoord::new(6, 1),
            priority: 8,
            entrench: false,
            assigned_units: vec![slug("uk_infantry_1")],
        }],
    );
    let threshold_response = executor
        .execute_theater_plan(
            &mut threshold_engine,
            &uk_west_request(813, Some(hold_at_six), FallbackPolicyMode::Hold, None),
        )
        .expect("threshold centroid run");
    assert!(move_field_hq_targets(&threshold_response.applied_actions, "uk_hq_west").is_empty());

    // 2. Above threshold `distance == 6 > 5`: commanded uk_infantry_1 at (7, 1) -> relocates to (7, 1).
    assert_eq!(hex_distance(HexCoord::new(1, 1), HexCoord::new(7, 1)), 6);
    let mut far_world = WorldState::from_scenario(uk_corridor_bundle, 813).expect("far world");
    far_world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(7, 1), 4, false)
        .expect("place uk_infantry_1 at distance 6");
    let mut far_engine = GroundSliceEngine::new(far_world).expect("far engine");
    let hold_at_seven = uk_operational_plan(
        OperationalPosture::Balanced,
        vec![GroundObjective::HoldHex {
            target_hex: HexCoord::new(7, 1),
            priority: 8,
            entrench: false,
            assigned_units: vec![slug("uk_infantry_1")],
        }],
    );
    let far_response = executor
        .execute_theater_plan(
            &mut far_engine,
            &uk_west_request(813, Some(hold_at_seven), FallbackPolicyMode::Hold, None),
        )
        .expect("positive centroid relocation run");
    assert_eq!(
        move_field_hq_targets(&far_response.applied_actions, "uk_hq_west"),
        vec![HexCoord::new(7, 1)]
    );
}

/// Verifies Phase D `RelocateFieldHq` clamps to radius `FIELD_HQ_MOVE_RANGE_HEXES` (`6`) and
/// breaks candidate ties strictly by `(dist_target, dist_current, hex_id)` (`G-3`, `INV-1`).
#[test]
fn executor_phase_d_clamps_relocation_to_radius_six_and_breaks_candidate_ties_canonically() {
    let executor = DeterministicTacticalExecutor;

    // 1. Radius-6 clamp + `hex_id` tie-break: HQ at (0, 1) targeting (7, 1) (distance 7 > 6).
    //    Both UK-owned `(6, 1)` (HexId 18) and `(6, 2)` (HexId 30) tie on `(dist_target=1, dist_current=6)`.
    let mut clamp_bundle = sandbox_bundle();
    for coordinate in [HexCoord::new(6, 1), HexCoord::new(6, 2)] {
        clamp_bundle.map.hex_overrides.insert(
            sandbox_hex_id(coordinate.x, coordinate.y),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                weather_zone_id: Some(slug("continental")),
                ..CanonicalHexOverride::default()
            },
        );
    }
    let mut clamp_world = WorldState::from_scenario(clamp_bundle, 814).expect("clamp world");
    clamp_world
        .move_field_hq(&slug("uk_hq_west"), sandbox_hex_id(0, 1))
        .expect("place HQ at (0, 1)");
    assert_eq!(hex_distance(HexCoord::new(0, 1), HexCoord::new(6, 1)), 6);
    assert_eq!(hex_distance(HexCoord::new(0, 1), HexCoord::new(6, 2)), 6);
    assert_eq!(hex_distance(HexCoord::new(6, 1), HexCoord::new(7, 1)), 1);
    assert_eq!(hex_distance(HexCoord::new(6, 2), HexCoord::new(7, 1)), 1);

    let mut clamp_engine = GroundSliceEngine::new(clamp_world).expect("clamp engine");
    let clamp_plan = uk_operational_plan(
        OperationalPosture::Balanced,
        vec![GroundObjective::RelocateFieldHq {
            command_node_id: slug("uk_hq_west"),
            target_hex: HexCoord::new(7, 1),
        }],
    );
    let clamp_response = executor
        .execute_theater_plan(
            &mut clamp_engine,
            &uk_west_request(814, Some(clamp_plan), FallbackPolicyMode::Hold, None),
        )
        .expect("clamped HQ run");
    assert_eq!(
        move_field_hq_targets(&clamp_response.applied_actions, "uk_hq_west"),
        vec![HexCoord::new(6, 1)],
        "equidistant candidates (6, 1) and (6, 2) must break tie by lower HexId -> (6, 1)"
    );

    // 2. `dist_current` tie-break before `hex_id`: HQ at (1, 1) targeting neutral-blocked (3, 1).
    //    `(2, 1)` has `(dist_target=1, dist_current=1, HexId=14)` vs `(3, 0)` `(dist_target=1, dist_current=2, HexId=3)`.
    let mut dist_current_bundle = sandbox_bundle();
    dist_current_bundle.map.hex_overrides.insert(
        sandbox_hex_id(3, 1),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("norway")),
            ..CanonicalHexOverride::default()
        },
    );
    let mut dist_current_engine =
        GroundSliceEngine::from_scenario(dist_current_bundle, 814).expect("dist_current engine");
    let dist_current_plan = uk_operational_plan(
        OperationalPosture::Balanced,
        vec![GroundObjective::RelocateFieldHq {
            command_node_id: slug("uk_hq_west"),
            target_hex: HexCoord::new(3, 1),
        }],
    );
    let dist_current_response = executor
        .execute_theater_plan(
            &mut dist_current_engine,
            &uk_west_request(814, Some(dist_current_plan), FallbackPolicyMode::Hold, None),
        )
        .expect("dist_current tie-break run");
    assert_eq!(
        move_field_hq_targets(&dist_current_response.applied_actions, "uk_hq_west"),
        vec![HexCoord::new(2, 1)],
        "smaller dist_current (2, 1) must beat lower HexId (3, 0) when dist_target ties"
    );
}

/// Verifies explicit `RelocateFieldHq` emits exactly one `DegradedObjectiveNote` when zero legal
/// strict-progress safe candidates exist (`G-3`).
#[test]
fn executor_phase_d_emits_exact_degraded_note_when_explicit_hq_relocation_has_zero_safe_candidates()
{
    let executor = DeterministicTacticalExecutor;
    let mut blocked_bundle = sandbox_bundle();
    // Clear UK ownership on eastern ports `(6, 3)` and `(7, 3)` so every UK/Canada hex has `x <= 3`
    // and distance >= 7 from `(10, 1)`, leaving zero strict-progress candidates from `(3, 1)`.
    for column in [6_u16, 7] {
        blocked_bundle.map.hex_overrides.insert(
            sandbox_hex_id(column, 3),
            CanonicalHexOverride {
                weather_zone_id: Some(slug("continental")),
                initial_owner: Some(minor_nation("norway")),
                port_level: 2,
                ..CanonicalHexOverride::default()
            },
        );
    }
    let mut blocked_hq_world =
        WorldState::from_scenario(blocked_bundle, 815).expect("blocked HQ world");
    blocked_hq_world
        .move_field_hq(&slug("uk_hq_west"), sandbox_hex_id(3, 1))
        .expect("place HQ at (3, 1) on UK eastern border");
    let mut blocked_hq_engine =
        GroundSliceEngine::new(blocked_hq_world).expect("blocked HQ engine");
    let blocked_hq_plan = uk_operational_plan(
        OperationalPosture::Balanced,
        vec![GroundObjective::RelocateFieldHq {
            command_node_id: slug("uk_hq_west"),
            target_hex: HexCoord::new(10, 1),
        }],
    );
    let blocked_hq_response = executor
        .execute_theater_plan(
            &mut blocked_hq_engine,
            &uk_west_request(815, Some(blocked_hq_plan), FallbackPolicyMode::Hold, None),
        )
        .expect("blocked HQ run completes cleanly");
    assert!(move_field_hq_targets(&blocked_hq_response.applied_actions, "uk_hq_west").is_empty());
    assert_eq!(blocked_hq_response.degraded_objectives.len(), 1);
    assert_eq!(
        blocked_hq_response.degraded_objectives[0].domain,
        TacticalDomain::Ground
    );
    assert_eq!(
        blocked_hq_response.degraded_objectives[0].objective_index,
        Some(0)
    );
    assert!(!blocked_hq_response.degraded_objectives[0].from_prior_plan);
    assert!(matches!(
        blocked_hq_response.degraded_objectives[0].reason,
        DegradedObjectiveReason::UnreachableTarget | DegradedObjectiveReason::ValidationRejected
    ));
}

/// Verifies Phase D re-reads `active_fow_view()` between sequential `FieldHq` relocations so an
/// enemy revealed by the first HQ prevents the second HQ from moving into freshly spotted ZOC (`G-3`, `INV-2`).
#[test]
fn executor_phase_d_refreshes_fow_between_sequential_field_hqs() {
    let executor = DeterministicTacticalExecutor;
    let mut two_hq_bundle = sandbox_bundle();
    for coordinate in [HexCoord::new(4, 0), HexCoord::new(4, 1)] {
        two_hq_bundle.map.hex_overrides.insert(
            sandbox_hex_id(coordinate.x, coordinate.y),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                ..CanonicalHexOverride::default()
            },
        );
    }
    let mut two_hq_world = WorldState::from_scenario(two_hq_bundle, 816).expect("two HQ world");
    two_hq_world
        .add_field_hq(
            slug("uk_hq_alpha"),
            slug("uk"),
            slug("uk_theater_west"),
            sandbox_hex_id(1, 0),
        )
        .expect("add uk_hq_alpha");
    // Place unseen enemy at `(5, 0)`: odd-q neighbors include BOTH `(4, 1)` and `(4, 0)`.
    assert_eq!(hex_distance(HexCoord::new(5, 0), HexCoord::new(4, 1)), 1);
    assert_eq!(hex_distance(HexCoord::new(5, 0), HexCoord::new(4, 0)), 1);
    two_hq_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(5, 0), 4, false)
        .expect("place unseen enemy at (5, 0)");

    let mut two_hq_engine = GroundSliceEngine::new(two_hq_world).expect("two HQ engine");
    assert!(
        !two_hq_engine
            .active_fow_view()
            .expect("initial view")
            .spotted_ground_units
            .contains_key("germany_infantry_1"),
        "enemy at (5, 0) must start unspotted"
    );

    // Ascending CommandNodeId order: `uk_hq_alpha` moves to `(4, 1)` first (revealing `(5, 0)`),
    // placing `(4, 0)` in spotted ZOC so `uk_hq_west` must redirect to unique non-ZOC neighbor `(3, 0)`.
    let two_hq_plan = uk_operational_plan(
        OperationalPosture::Hold,
        vec![
            GroundObjective::RelocateFieldHq {
                command_node_id: slug("uk_hq_alpha"),
                target_hex: HexCoord::new(4, 1),
            },
            GroundObjective::RelocateFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(4, 0),
            },
        ],
    );
    let two_hq_response = executor
        .execute_theater_plan(
            &mut two_hq_engine,
            &uk_west_request(816, Some(two_hq_plan), FallbackPolicyMode::Hold, None),
        )
        .expect("two HQ run succeeds");
    assert!(two_hq_response.visibility_expanded);
    assert_eq!(
        move_field_hq_targets(&two_hq_response.applied_actions, "uk_hq_alpha"),
        vec![HexCoord::new(4, 1)]
    );
    assert_eq!(
        move_field_hq_targets(&two_hq_response.applied_actions, "uk_hq_west"),
        vec![HexCoord::new(3, 0)],
        "second HQ must re-read FoW after uk_hq_alpha reveals (5, 0) and redirect from ZOC (4, 0) to (3, 0)"
    );
}

/// Verifies `DeterministicTacticalExecutor` backward Dijkstra cache keyed by `(goal, unit_type_id,
/// refit_tier)` matches stateless `find_bounded_land_path` identically for mixed Infantry + Armor
/// targeting a goal beyond both units' MP ranges (`G-3`, `INV-1`).
#[test]
fn executor_mixed_infantry_and_armor_backward_dijkstra_paths_match_stateless_astar() {
    let executor = DeterministicTacticalExecutor;
    let mut bundle = sandbox_bundle();
    for column in [4_u16, 5, 6] {
        bundle.map.hex_overrides.insert(
            sandbox_hex_id(column, 1),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Forest),
                weather_zone_id: (column >= 6).then(|| slug("continental")),
                ..CanonicalHexOverride::default()
            },
        );
    }
    // Goal `(9, 1)` is distance 7 from `uk_infantry_1` (4 MP) and distance 7 from `uk_armor_1` (5 MP),
    // forcing BOTH unit types to consult the land backward Dijkstra cache.
    let shared_goal = HexCoord::new(9, 1);
    let mut engine = GroundSliceEngine::from_scenario(bundle, 817).expect("mixed unit engine");
    let expected_armor_path = find_bounded_land_path(
        engine.active_fow_view().expect("initial view"),
        engine.static_scenario(),
        &slug("uk_armor_1"),
        shared_goal,
    )
    .expect("stateless armor backward Dijkstra path");

    let mixed_plan = uk_operational_plan(
        OperationalPosture::Offensive,
        vec![GroundObjective::CaptureHex {
            target_hex: shared_goal,
            priority: 9,
            assigned_units: vec![slug("uk_armor_1"), slug("uk_infantry_1")],
        }],
    );
    let response = executor
        .execute_theater_plan(
            &mut engine,
            &uk_west_request(817, Some(mixed_plan), FallbackPolicyMode::Hold, None),
        )
        .expect("mixed infantry+armor execution succeeds");

    // Verify `uk_armor_1` (executed first) matched stateless `find_bounded_land_path`, and replay
    // `uk_armor_1`'s move on a shadow engine to verify `uk_infantry_1`'s post-move path matches too.
    let mut shadow_engine = GroundSliceEngine::from_scenario(
        {
            let mut shadow_bundle = sandbox_bundle();
            for column in [4_u16, 5, 6] {
                shadow_bundle.map.hex_overrides.insert(
                    sandbox_hex_id(column, 1),
                    CanonicalHexOverride {
                        terrain: Some(TerrainType::Forest),
                        weather_zone_id: (column >= 6).then(|| slug("continental")),
                        ..CanonicalHexOverride::default()
                    },
                );
            }
            shadow_bundle
        },
        817,
    )
    .expect("shadow engine");
    shadow_engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_armor_1"),
                path: expected_armor_path.clone(),
            },
        })
        .expect("replay armor move");
    let expected_infantry_path = find_bounded_land_path(
        shadow_engine.active_fow_view().expect("post-armor view"),
        shadow_engine.static_scenario(),
        &slug("uk_infantry_1"),
        shared_goal,
    )
    .expect("stateless infantry backward Dijkstra path");

    assert_eq!(
        move_unit_path(&response.applied_actions, "uk_armor_1"),
        Some(expected_armor_path)
    );
    assert_eq!(
        move_unit_path(&response.applied_actions, "uk_infantry_1"),
        Some(expected_infantry_path)
    );
}

/// Extracts all committed ground actions executed by `unit_name` in application order.
fn ground_actions_for_unit<'a>(
    applied_actions: &'a [TurnAction],
    unit_name: &str,
) -> Vec<&'a GroundAction> {
    applied_actions
        .iter()
        .filter_map(|action| match action {
            TurnAction::Ground { action } => Some(action),
            _ => None,
        })
        .filter(|action| match action {
            GroundAction::MoveUnit { unit_id, .. }
            | GroundAction::AttackHex {
                attacker_id: unit_id,
                ..
            }
            | GroundAction::EntrenchUnit { unit_id } => unit_id.as_str() == unit_name,
            _ => false,
        })
        .collect()
}

/// Executes one post-`MoveUnit` follow-up `AttackHex` scenario with `uk_infantry_1` starting at distance 2 from a spotted enemy at `(4, 1)`.
fn assert_post_move_attack_followup_case(
    case_label: &str,
    posture: OperationalPosture,
    objective: GroundObjective,
    movement_points: u8,
    expected_attack: Option<HexCoord>,
) {
    let executor = DeterministicTacticalExecutor;
    let enemy_coordinate = HexCoord::new(4, 1);
    let mut world = sandbox_world(818);
    world
        .move_ground_unit(
            &slug("germany_infantry_1"),
            sandbox_hex_id(enemy_coordinate.x, enemy_coordinate.y),
            4,
            false,
        )
        .expect("place spotted enemy at (4, 1)");
    world
        .move_ground_unit(
            &slug("uk_infantry_1"),
            sandbox_hex_id(2, 1),
            movement_points,
            false,
        )
        .expect("configure uk_infantry_1 movement points");
    let mut engine = GroundSliceEngine::new(world).expect("post-move attack engine");
    assert!(
        engine
            .active_fow_view()
            .expect("initial ground view")
            .spotted_ground_units
            .contains_key("germany_infantry_1"),
        "{case_label}: enemy at (4, 1) must be spotted before movement"
    );

    let response = executor
        .execute_theater_plan(
            &mut engine,
            &uk_west_request(
                818,
                Some(uk_operational_plan(posture, vec![objective])),
                FallbackPolicyMode::Hold,
                None,
            ),
        )
        .expect("post-move attack execution succeeds");

    let infantry_actions = ground_actions_for_unit(&response.applied_actions, "uk_infantry_1");
    let moved_terminal = match infantry_actions.first() {
        Some(GroundAction::MoveUnit { path, .. }) => {
            *path.last().expect("MoveUnit path must be non-empty")
        }
        other => panic!("{case_label}: expected MoveUnit first, got {other:?}"),
    };
    assert_eq!(
        hex_distance(moved_terminal, enemy_coordinate),
        1,
        "{case_label}: MoveUnit must land adjacent to spotted enemy at (4, 1)"
    );

    match expected_attack {
        Some(target_coordinate) => {
            assert_eq!(
                infantry_actions.len(),
                2,
                "{case_label}: expected MoveUnit followed by AttackHex, got {infantry_actions:?}"
            );
            assert_eq!(
                infantry_actions[1],
                &GroundAction::AttackHex {
                    attacker_id: slug("uk_infantry_1"),
                    target_hex: target_coordinate,
                },
                "{case_label}"
            );
            assert_eq!(response.combat_reports.len(), 1, "{case_label}");
        }
        None => {
            assert_eq!(
                infantry_actions.len(),
                1,
                "{case_label}: Defensive flank enemy must not trigger follow-up AttackHex: {infantry_actions:?}"
            );
            assert!(response.combat_reports.is_empty(), "{case_label}");
        }
    }
}

/// Verifies Phase C commits post-`MoveUnit` follow-up `AttackHex` across `Offensive`, `Balanced`, and `Defensive` blocking vs flank postures (`G-3`, `INV-3`).
#[test]
fn executor_performs_post_move_attack_followup_across_postures() {
    let enemy_coordinate = HexCoord::new(4, 1);
    assert_eq!(hex_distance(HexCoord::new(2, 1), enemy_coordinate), 2);

    let followup_cases = [
        (
            "Offensive follow-up on occupied target",
            OperationalPosture::Offensive,
            GroundObjective::CaptureHex {
                target_hex: enemy_coordinate,
                priority: 9,
                assigned_units: vec![slug("uk_infantry_1")],
            },
            4_u8,
            Some(enemy_coordinate),
        ),
        (
            "Balanced follow-up on occupied target",
            OperationalPosture::Balanced,
            GroundObjective::CaptureHex {
                target_hex: enemy_coordinate,
                priority: 9,
                assigned_units: vec![slug("uk_infantry_1")],
            },
            4_u8,
            Some(enemy_coordinate),
        ),
        (
            "Defensive follow-up on strictly closer blocking enemy",
            OperationalPosture::Defensive,
            GroundObjective::CaptureHex {
                target_hex: HexCoord::new(5, 1),
                priority: 9,
                assigned_units: vec![slug("uk_infantry_1")],
            },
            1_u8,
            Some(enemy_coordinate),
        ),
        (
            "Defensive flank restraint after moving onto HoldHex",
            OperationalPosture::Defensive,
            GroundObjective::HoldHex {
                target_hex: HexCoord::new(3, 1),
                priority: 9,
                entrench: false,
                assigned_units: vec![slug("uk_infantry_1")],
            },
            4_u8,
            None,
        ),
    ];

    for (case_label, posture, objective, movement_points, expected_attack) in followup_cases {
        assert_post_move_attack_followup_case(
            case_label,
            posture,
            objective,
            movement_points,
            expected_attack,
        );
    }
}
