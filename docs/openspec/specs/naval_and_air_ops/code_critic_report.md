---
sdd_report_id: CCR-naval_and_air_ops
sdd_subsystem_id: naval_and_air_ops
sdd_status: OK
review_dispatch: "batch; peak 4/4; eligible 5; delivery (the first four returned together, then the fifth ran)"
sdd_code_verdict: APPROVED
active_agents: [sdd-egm-code-auditor-authenticity, sdd-egm-code-auditor-runtime-resilience, sdd-egm-code-auditor-general, sdd-egm-code-auditor-security, sdd-egm-code-auditor-contract-readability]
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: [crates/naval_and_air_ops/src/air_actions.rs, crates/naval_and_air_ops/src/air_wings.rs, crates/naval_and_air_ops/src/amphibious.rs, crates/naval_and_air_ops/src/convoy.rs, crates/naval_and_air_ops/src/convoy_mission.rs, crates/naval_and_air_ops/src/diplomacy.rs, crates/naval_and_air_ops/src/entry_points.rs, crates/naval_and_air_ops/src/error.rs, crates/naval_and_air_ops/src/evacuation.rs, crates/naval_and_air_ops/src/exchange.rs, crates/naval_and_air_ops/src/facts.rs, crates/naval_and_air_ops/src/facts_view.rs, crates/naval_and_air_ops/src/facts_world.rs, crates/naval_and_air_ops/src/fleet.rs, crates/naval_and_air_ops/src/fleet_losses.rs, crates/naval_and_air_ops/src/fuel.rs, crates/naval_and_air_ops/src/geometry.rs, crates/naval_and_air_ops/src/lib.rs, crates/naval_and_air_ops/src/reconcile.rs, crates/naval_and_air_ops/src/reports.rs, crates/naval_and_air_ops/src/resets.rs, crates/naval_and_air_ops/src/rules/air.rs, crates/naval_and_air_ops/src/rules/amphibious.rs, crates/naval_and_air_ops/src/rules/convoy.rs, crates/naval_and_air_ops/src/rules/mod.rs, crates/naval_and_air_ops/src/rules/naval.rs, crates/naval_and_air_ops/src/sea.rs, crates/naval_and_air_ops/src/sea_battle.rs, crates/naval_and_air_ops/src/sortie.rs, crates/naval_and_air_ops/src/support.rs, crates/naval_and_air_ops/src/task_force_actions.rs, crates/naval_and_air_ops/src/types.rs, crates/naval_and_air_ops/src/validator.rs, crates/naval_and_air_ops/src/weather.rs]
iteration: 1
---

# Code Critic Report: `naval_and_air_ops` (Iteration 1)

## 1. Executive Summary

**Verdict: APPROVED. 0 Blockers, 11 Majors, 6 Nits.** All active findings are first-round findings on code created in this cut. None is tagged `[EARLIER-ROUND MISS]` or `[PRE-EXISTING]`.

The most significant item is CODE-001. Three lenses (authenticity, general, security) reported it independently: an assault on a minor nation whose controlling power has capitulated spends fuel and support losses, then returns an error. Runtime resilience separately noted that a failed assault leaves combat support set. CODE-001 and the capitulated-unit half of CODE-002 need a capitulation state that the planned Cut 9 `evaluate_capitulations` avoids but `sim_core` allows.

**Lenses run:** authenticity, runtime resilience, general, security, contract and readability. Each read all 34 production files end to end. The heavy lenses (authenticity, general, security) were requested at `opus`, `medium` effort, and the host reported no rejection or substitution.

**Lenses pruned:**
* `sdd-egm-code-auditor-agentic-security`: 🟢 FAST_PASS: No prompts or GenAI SDK integrations detected.
* `sdd-egm-code-auditor-prompt-governance`: 🟢 FAST_PASS: No prompts or GenAI SDK integrations detected.

**Compaction:** `CompactedAgents` is empty and `UnknownCompactionAgents` is empty. `CleanFullAuditedFiles` lists all 34 production files.

**Limits of this audit:**
* The findings come from reading the code. No reviewer ran code or tests.
* Test tampering was not assessable because no test diff was supplied.
* The recorded parity file was not compared with a current run.
* The security lens found no advisory for the pinned dependency versions but did not reach a RustSec page for them, so `cargo audit` would be needed to confirm.

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| CODE-001 | 🟡 Major | authenticity / general / security / runtime_resilience | `amphibious.rs`, `rules/amphibious.rs` | Assault spends fuel and support losses, then fails on capitulated controller. |
| CODE-002 | 🟡 Major | general / security / runtime_resilience | `facts_world.rs` | Live facts list units the player view omits, so execution rejects. |
| CODE-003 | 🟡 Major | runtime_resilience | `convoy.rs`, `diplomacy.rs`, `reconcile.rs` | Lookup errors are silently read as absent or not allowed. |
| CODE-004 | 🟡 Major | authenticity | `task_force_actions.rs` | Move halted by hostiles skips neutral contact event and reveal. |
| CODE-005 | 🟡 Major | authenticity | `fleet_losses.rs` | No test covers a Task Force that only partly sinks. |
| CODE-006 | 🟡 Major | authenticity | `sortie.rs`, `support.rs`, `rules/naval.rs` | Reachable guards for CAS, unowned coast and command nodes are untested. |
| CODE-007 | 🟡 Major | contract_readability | `entry_points.rs` | Two public error docs omit codes the functions can return. |
| CODE-008 | 🟡 Major | contract_readability | `sea.rs` | Side-identifier lookups sit in the sea-contact module. |
| CODE-009 | 🟡 Major | contract_readability | `rules/naval.rs` | Naval rule-check doc comments only repeat the action name. |
| CODE-010 | 🟡 Major | contract_readability | `rules/amphibious.rs` | Amphibious rule-check doc comments only repeat the action name. |
| CODE-011 | 🟡 Major | contract_readability | `rules/air.rs` | Air rule-check doc comments only repeat the action name. |
| CODE-012 | 🟢 Nit | runtime_resilience | `task_force_actions.rs` | Assembly reads the fuel stockpile after already changing the world. |
| CODE-013 | 🟢 Nit | runtime_resilience | `convoy.rs` | Convoy resolution can still fail after its first write. |
| CODE-014 | 🟢 Nit | authenticity / contract_readability | `rules/convoy.rs` | Unreachable convoy checks and a doc comment repeating the name. |
| CODE-015 | 🟢 Nit | contract_readability | `reconcile.rs`, `fleet.rs`, `geometry.rs` | Three doc comments describe something the code does not do. |
| CODE-016 | 🟢 Nit | contract_readability | `fleet.rs` | Two small blocks in the fleet module are written twice. |
| CODE-017 | 🟢 Nit | contract_readability | `support.rs` | A variable named `ships` holds a bombardment. |

### [🟡 Major] CODE-001: An assault can fail after fuel and support losses are committed
* **Location**: `crates/naval_and_air_ops/src/amphibious.rs:91-105,147-163,207-208` (`shore_at`, `amphibious_assault`, `storm_shore`); missing gate in `crates/naval_and_air_ops/src/rules/amphibious.rs:111-150` (`check_assault`)
* **Contributing Lenses**: `authenticity / general / security / runtime_resilience`
* **Verbatim Evidence**:
  ```rust
  let mut outcome = support_ground_attack(world, target)?;
  let combat = resolve_ground_combat(world, &request).map_err(map_ground_error)?;
  ```
* **What's Wrong**:
  1. `resolve_ground_combat` requires the defender's controlling major power to be active (`resolve_active_controller`, `crates/ground_and_supply/src/combat.rs:660` and `diplomacy.rs:111-115`). `check_assault` and `shore_at` test only `is_hostile`, which looks at the owner nation's own status.
  2. Example: Germany has capitulated, its minor Finland has not, and a Finnish unit holds the target coast. A UK `AmphibiousAssault` validates, spends fuel, zeroes the Task Force's movement and commits support losses, then returns `Ground(PreconditionFailed)`. If the garrison is unseen, hidden state has caused an execution error. This breaks G-1, INV-3 and §2.3.1 rules 1 and 3.
  3. The early `?` also skips `world.clear_combat_support()`, so support can stay set. Design §2.3.1 treats this as a session-ending internal fault, and no caller is told to clear support for an assault.
  4. Reachability is limited. `sim_core::capitulate_nation` does not cascade to minors, and `tests/turn_resets.rs::world_after_german_capitulation` builds this diplomatic state. The Cut 9 design cascades capitulation and destroys the minor's units, so normal play should not leave it. The ground validator already rejects the equivalent `AttackHex` (`has_active_controller`, `crates/ground_and_supply/src/validator.rs:366`).
* **How to Fix**:
  1. Decide in design §2.6 what happens to such a defender, since the design does not say.
  2. In `check_assault`, reject a visible hostile occupant whose controlling power is missing or capitulated, for example with `RuleViolation` as the ground validator does.
  3. In `shore_at`, decide the unseen case before `spend_fuel`: return `Defended` only when the controller is active, otherwise use the existing `HeldByBystander` outcome.
  4. Hold the `storm_shore` result, call `clear_combat_support()`, then propagate any error.
* **Tests to Add**: Assault on a minor garrison with a capitulated controller, once visible and once unseen. Assert the outcome and that fuel, support and `WorldStateHash` are as designed.

### [🟡 Major] CODE-002: Live facts and the player's view disagree about who occupies a hex
* **Location**: `crates/naval_and_air_ops/src/facts_world.rs:166-179` (`WorldFacts::seen_ground_unit_owner_at`)
* **Contributing Lenses**: `general / security / runtime_resilience`
* **Verbatim Evidence**:
  ```rust
  if self.is_own_side(owner) {
      return Some(owner.clone());
  }
  let visibility = derive_side_visibility(self.world, self.active_side_id.as_ref()?).ok()?;
  visibility.is_visible(hex).then(|| owner.clone())
  ```
* **What's Wrong**:
  1. The view's `friendly_ground_unit_at` and `spotted_ground_unit_at` omit units of unspawned or capitulated nations (`crates/fog_of_war/src/validation.rs:604,628`). `WorldFacts` returns the owner of any unit on a visible hex. With such a unit on the target, the validator accepts an `AmphibiousAssault` or `DisembarkGroundUnit`, and `execute_naval_air_action` then returns `PreconditionFailed`. This breaks G-1, INV-2 and §2.3.1 rule 3. Nothing is mutated.
  2. This needs capitulation without the unit cleanup the Cut 9 design performs (`sim_core::capitulate_nation` does not remove units).
  3. A visibility error is discarded by `.ok()?` and reads as "no unit seen", so the occupancy check passes. Disembarking is then stopped by the `sim_core` mutator without a write, and assault re-reads the live hex. This is not reachable in a state that meets `sim_core`'s invariants.
* **How to Fix**:
  1. Return `None` when `!is_active_nation(self.world, owner)`, so both fact sources list the same units. Assault then falls through to the existing bystander outcome.
  2. Give disembarking a defined stay-aboard outcome for an occupant the view does not list, and add one line to §2.6 for it. Fixing only the filter would move the failure to `disembark_ground_unit`, which returns `HexOccupied`.
  3. Keep the fail-closed default only for checks that reject on `false` or `None`, and propagate the error on execution paths.
* **Tests to Add**: Run the validator and the executor on the same world, for both actions, with a capitulated nation's unit on the target.

### [🟡 Major] CODE-003: Failed lookups are silently turned into "not there" or "not allowed"
* **Location**: `crates/naval_and_air_ops/src/convoy.rs:61-62,74-77` (`route_forces`); `crates/naval_and_air_ops/src/diplomacy.rs:53,62` (`is_hostile`, `is_friendly`); `crates/naval_and_air_ops/src/reconcile.rs:101-103` (`Evacuation::record`)
* **Contributing Lenses**: `runtime_resilience`
* **Verbatim Evidence**:
  ```rust
  let is_in_place = &assignment.route_id == route_id
      && is_on_route(facts, route_id, task_force.sea_hex).unwrap_or(false);
  ```
  ```rust
  can_share_friendly_access(diplomacy, power, owner).unwrap_or(false)
  ```
* **What's Wrong**: None of these is reachable in a state that meets `sim_core`'s invariants, so they hide a broken state rather than crash today. The security lens read the `diplomacy.rs` defaults as failing closed for access checks; the concern here is the execution paths.
  1. In `route_forces`, a lookup error drops a raider, escort or patrol wing, and interdiction is stored without it while the call returns `Ok`.
  2. In `is_friendly`, an unknown nation reads as "not friendly". During reconciliation that evacuates a ship or wing with damage, or destroys it.
  3. In `record`, an unknown side means the ship or wing is still moved or removed but no event reports it.
  4. The matching discarded error in `seen_ground_unit_owner_at` is listed under CODE-002.
* **How to Fix**: Propagate these as `SimCoreError`. `route_forces` can return a `Result`, since its caller already does. Make reconciliation and convoy execution use the fallible `can_share_friendly_access` and side lookups directly.

### [🟡 Major] CODE-004: A move halted by hostiles drops the neutral contact behind it
* **Location**: `crates/naval_and_air_ops/src/task_force_actions.rs:211-228` (`move_task_force`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  let Some((contact_hex, hostile)) = voyage.contact else {
      return finish_voyage(world, task_force_id, &voyage, move_fuel);
  };
  ```
* **What's Wrong**: Design §2.4 says a move that ends in a hex with neutral Task Forces reveals the hex and emits `NonCombatSeaContact`. Only `finish_voyage` does this. On a path A, B, C with a neutral fleet in B and a hostile fleet in C, the move ends in B and returns only the combat report. The design does not address this combination, so this is the literal reading rather than a certain defect.
* **How to Fix**: If the literal reading is intended, apply the neutral-contact step in both branches when at least one step was sailed. Otherwise state the exception in §2.4.
* **Tests to Add**: A move along neutral-then-hostile hexes, asserting whichever behavior is chosen.

### [🟡 Major] CODE-005: Partial sinking of a Task Force is untested
* **Location**: `crates/naval_and_air_ops/src/fleet_losses.rs:81-104` (`sink_lost_ships`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  if sunk_ships.len() == squadron.ships.len() {
      let task_force_entry = CombatParticipantRef::TaskForce {
          id: task_force_id.clone(),
      };
  ```
* **What's Wrong**: Every test that asserts a sinking uses a one-ship Task Force. The case where some ships sink, the Task Force survives and only the embarked units that no longer fit are lost (§2.5, G-3) is never asserted. A regression that always listed the Task Force as destroyed would pass.
* **How to Fix**: Add the test below.
* **Tests to Add**: Two transports carrying three or four units, where one transport sinks. Assert the surviving ship and its HP, the remaining passengers, and a destroyed list holding the ship and excess units but not the Task Force.

### [🟡 Major] CODE-006: Several reachable guard branches have no test
* **Location**: `crates/naval_and_air_ops/src/sortie.rs:149-164` (`take_ground_fire`); `crates/naval_and_air_ops/src/support.rs:60-62` (`coastal_battery_total`); `crates/naval_and_air_ops/src/rules/naval.rs:110-116` (`require_operational_node`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  if !is_hostile(world, power, &owner) || !self.has_strike_survivors() {
      return Ok(());
  }
  ```
  ```rust
  rating_total = rating_total.saturating_add(attachment.aa_rating);
  ```
* **What's Wrong**:
  1. Only CAS can target a hex whose owner is not hostile, and every CAS test with batteries targets the German-owned beach. Without the `!is_hostile` guard, friendly batteries would fire on friendly wings and no test would fail.
  2. The no-owner exit of `coastal_battery_total` is never asserted, because the only unowned assaults are undefended or stopped by a bystander.
  3. The `major_power_id == active_power` check on command nodes is never what rejects, since the enemy node is already filtered out. No test uses an allied power's node or accepts a `FieldHq`.
  4. Minor, in `take_ground_fire`: the anti-aircraft total silently caps at 65,535, although §2.3.3 keeps sums in `u128`. It matters only with unrealistic ratings.
* **How to Fix**:
  1. Add the tests below.
  2. Sum `attachment_attack_weight(aa_rating)` for each battery in `u128`.
* **Tests to Add**: CAS over an own-side hex with a friendly battery and over the unowned island; an assault on a hostile unit on the island; `assemble_as("usa_theater", "uk")` in `invalid_assembly_is_rejected`; an accepted assembly under a `FieldHq`.

### [🟡 Major] CODE-007: Public `Errors` sections leave out codes the functions can return
* **Location**: `crates/naval_and_air_ops/src/entry_points.rs:197-223` (`expire_power_missions`, `expire_air_interdiction`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  /// Returns `PreconditionFailed` without mutation when `power` is not a major power of the
  /// scenario.
  ...
  /// Returns `SimCoreError` only on an internal fault.
  ```
* **What's Wrong**: `expire_power_missions` names only `PreconditionFailed`, but its callee also returns mapped `sim_core` errors when a mutator rejects a write. `expire_air_interdiction` names only `SimCoreError`, but `resets::expire_interdiction` can also return `IntegerOverflow` (`resets.rs:79`, and through `map_sim_error`).
* **How to Fix**: State each function's full error contract, using the "any other code is an internal fault" wording of the sibling entry points.

### [🟡 Major] CODE-008: Side-identifier lookups live in the sea-contact module
* **Location**: `crates/naval_and_air_ops/src/sea.rs:34-73` (`active_side_id`, `opposing_side_id`, `side_id_of_nation`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  //! What a power meets in a sea hex, and what it lets a side see.
  ...
  /// Returns the identifier of the side whose power is active.
  pub(crate) fn active_side_id(world: &WorldState) -> Result<SideId, NavalAirError> {
  ```
* **What's Wrong**: This is a second job in the file, against the `AGENTS.md` "one job per file" rule. `air_actions.rs`, `support.rs` and `convoy.rs` import these from `crate::sea` for air and convoy work, while the other side helpers are in `diplomacy.rs`.
* **How to Fix**: Move the three functions into `diplomacy.rs` or their own small module.

### [🟡 Major] CODE-009: Naval rule-check doc comments only repeat the name
* **Location**: `crates/naval_and_air_ops/src/rules/naval.rs:49,127,152,201` (`check_assembly`, `check_disbanding`, `check_move`, `check_attack`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  /// Checks `MoveTaskForce`.
  pub(super) fn check_move(
  ```
* **What's Wrong**: `AGENTS.md` says a comment that only repeats the name is not enough. These do not say what each check requires.
* **How to Fix**: Give each a line saying what the action must satisfy to pass.

### [🟡 Major] CODE-010: Amphibious rule-check doc comments only repeat the name
* **Location**: `crates/naval_and_air_ops/src/rules/amphibious.rs:15,87,110` (`check_embarkation`, `check_disembarkation`, `check_assault`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  /// Checks `EmbarkGroundUnit`.
  pub(super) fn check_embarkation(
  ```
* **What's Wrong**: The comments do not say what an embarkation or landing requires.
* **How to Fix**: Give each a line saying what the check requires. Include the controller gate from CODE-001 in the `check_assault` comment.

### [🟡 Major] CODE-011: Air rule-check doc comments only repeat the name
* **Location**: `crates/naval_and_air_ops/src/rules/air.rs:15,65` (`check_rebase`, `check_directive`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  /// Checks `RebaseAirWing`.
  pub(super) fn check_rebase(
  ```
* **What's Wrong**: The comments do not say what each check requires. For example, `check_directive` lets `StandDown` pass without an unspent wing, and its comment does not mention this.
* **How to Fix**: Give each a line saying what the check requires.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| CODE-012 | `crates/naval_and_air_ops/src/task_force_actions.rs:118-140` (`assemble_task_force`) | `fuel_of` can return `PreconditionFailed`, documented as "nothing was changed", after the Task Force is already assembled. It cannot happen today. | Read `fuel_of` before `allocate_task_force_id`, as `move_task_force` does. |
| CODE-013 | `crates/naval_and_air_ops/src/convoy.rs:215-225` (`resolve_routes`) | `interdiction_bps` can fail after battles are committed, leaving routes stale and contradicting the plan-before-write statement in `lib.rs`. No realistic trigger with `u16` stats. | Compute every route's interdiction during planning from `remaining_bps`, then commit. |
| CODE-014 | `crates/naval_and_air_ops/src/rules/convoy.rs:111-113,125,147-152` (`require_permitted_mission`, `check_convoy_mission`) | The sea-zone `InvalidTerrain` branch and the `Clear` arm cannot be reached with valid input. The `check_convoy_mission` doc comment only repeats the name and omits that `Clear` skips the route rules. | Keep the sea-zone check as a fail-closed guard with a short comment, pass only raid or escort to `require_permitted_mission`, and describe the checks for all three missions. |
| CODE-015 | `crates/naval_and_air_ops/src/reconcile.rs:91-100` (`Evacuation::record`); `fleet.rs:1-2`; `geometry.rs:1` | `record` is documented as returning a list but returns nothing. The `fleet.rs` module doc claims the loss commit, which is in `fleet_losses.rs`. The `geometry.rs` module doc claims neighbours, but `neighbors` is in `evacuation.rs:14`. | Rewrite the comments to match the code, or move `neighbors` into `geometry.rs`. |
| CODE-016 | `crates/naval_and_air_ops/src/fleet.rs:109-118,138-152,231-233,288-290` (`of_task_force`, `of_docked_ships`, `take_broadside`, `plan_air_strike`) | The draw-and-apply step and the `ShipInBattle::new` closure are each written twice. Both are borderline. | Add a `ShipInBattle` method that takes fire. The constructor closures can stay if sharing them is awkward. |
| CODE-017 | `crates/naval_and_air_ops/src/support.rs:191-192` (`support_ground_attack`) | `ships` holds a `Bombardment` (firing Task Force identifiers and a gun total), so `ships.gun_total` reads wrongly. | Rename it, for example to `shore_fire`. |

## 3. Recommended Action Plan

No finding blocks approval.

1. **CODE-001 and CODE-002 together.** Settle in design §2.6 what a landing does against a defender with a capitulated controller and against an occupant the view does not list. Then add the gates, match the two fact sources, clear combat support on the error path, and test both seen and unseen cases.
2. **CODE-004.** Decide whether §2.4 applies the neutral contact to a halted move, then change the code or the design and add the test.
3. **CODE-005 and CODE-006.** Add the missing tests.
4. **CODE-003, CODE-012 and CODE-013.** Propagate lookup errors and finish all fallible reads and arithmetic before the first write.
5. **CODE-007 to CODE-011 and CODE-014 to CODE-017.** Fix the doc comments, names and module layout in one cleanup pass.
