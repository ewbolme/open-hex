---
sdd_spec_id: SPEC-naval_and_air_ops
sdd_review_verdict: PASSED
sdd_iteration: 2
review_dispatch: "batch; peak 4/4; eligible 7; delivery (grouped results, so no individual refill)"
sdd_timestamp: '2026-12-31'
responsive_agents:
  - sdd-egm-gr-zoom-out
  - sdd-egm-gr-comprehension
  - sdd-egm-gr-boundary
  - sdd-egm-gr-codebase-details
  - sdd-egm-gr-hostile-critic
  - sdd-egm-gr-implementation-readiness
  - sdd-egm-gr-conciseness
dropped_agents: []
---

# Goldfish Review Swarm Report: Naval and Air Operations (`naval_and_air_ops`)

## Executive Summary

* **Verdict:** PASSED. No reviewer reported a Blocker. There are 28 Major and 25 Nit findings.
* **Main theme:** the architecture is sound, but several rules in Section 2 are missing, ambiguous or contradict each other. The reviewers' proposed fixes are edits to the design text and its planned tests. None requires a change to an existing crate.
* **Fix first:**
  * REV-001: the all-or-nothing guarantee cannot hold for supported attacks and landings (four reviewers).
  * REV-002, REV-003 and REV-004: which stats are used, who advances the action counter, and the loss formula. These affect every combat result.
  * REV-007: the convoy rule can make neutral fleets fight, which contradicts INV-5 and RSK-121.
  * REV-009: a stale owner can cause the wrong ships and wings to be evicted or destroyed.
* **Reviewer disagreement:** REV-018 is disputed. One reviewer calls it a Major and another examined the same case and rejected it.
* **Fast-Pass:** 🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module).
* **Blindness caveat:** the zoom-out, comprehension and boundary reviewers each disclosed opening `docs/openspec/decisions-machine2-naval_and_air_ops.md`, whose header says not to pass it to blind reviewers. Each said no finding relies on it. The codebase-details reviewer did not say whether it opened the file. The other three were told not to open it; hostile-critic, implementation-readiness and conciseness all confirmed they did not.
* **Settled decisions:** `architecture_triage_log.md` does not exist, so findings were checked against Sections 2 and 4 of `architecture_brief.md`.

## Executive Triage Table

### Table 1: Macro Architecture Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-001 | 🟡 Major | Zoom-Out, Boundary, Hostile Critic, Implementation Readiness | **§2.3.1, §2.2.3, §2.6, INV-3**: Air support losses must be saved before ground combat runs its own checks, so a late error breaks the all-or-nothing guarantee. | State the exception, check every public combat precondition before support commits, and treat any later error as an internal fault. | ACCEPTED | State one exception to plan-then-commit: supported ground attacks and amphibious assaults commit support losses before resolve_ground_combat runs its own checks. Before support commits, every public precondition of the combat and capture functions and the fuel cost is checked without mutation. A later error is an internal fault, not a rejected action, and support losses are not undone. In 2.2.3 require turn_engine to validate AttackHex first, then run prepare, attack and clear inside one FowSession::execute_action closure. INV-3 covers every rejection made before the first commit. Add to 4.3.1: a rejected assault with CAS assigned leaves the hash unchanged. |
| REV-002 | 🟡 Major | Zoom-Out, Boundary, Codebase Details | **§2.3.3, §2.4–§2.9**: The formulas never say whether stats include technology and refit upgrades, and `sim_core` offers two conflicting helpers. | Require effective stats at the entity's own `refit_tier` in both validator and executor. | ACCEPTED | Add a rule in 2.3: all stats, speed, fuel use and range come from StaticScenario::effective_naval_stats, effective_air_stats, effective_ground_stats and StaticScenario::is_hex_in_airfield_range at the entity's refit_tier, in validator and executor alike. The WorldState variants that use the power's unlocked tier are not used. amphibious_capacity has no tier effect. Add a test that a refitted ship deals more damage. |
| REV-003 | 🟡 Major | Codebase Details | **§2.2.2, §2.2.3, §2.3.3, INV-1**: Nobody is told to advance `action_seq`, so repeated actions in one turn can reuse the same random draws. | Make the caller advance `action_seq` once after each successful naval or air action, inside the same session closure. | ACCEPTED | In 2.2.3: the caller checks action_seq < u64::MAX before executing and calls world.advance_action_seq() exactly once after success, inside the same closure. Support draws for AttackHex use the value before that advance. Tests follow the same rule, and one test shows two successive engagements use different draws. |
| REV-004 | 🟡 Major | Comprehension | **§2.3.3**: The loss formula omits a division by `10_000`, so read literally an even fight gives the maximum loss of 80% instead of about 20%. | Write the full expression with the division and add one worked example. | ACCEPTED | Write the full expression: loss = floor(BASE_EXCHANGE_LOSS_BPS x attack x variance / (durability x 10_000)), then clamp. Add one worked example: attack equal to durability with variance 10_000 gives 2_000 bps. |
| REV-005 | 🟡 Major | Comprehension, Implementation Readiness | **§2.3.3, §2.7.2**: Anti-aircraft attachments have no strength or experience value, so their fire would be about 10^8 times too weak in the shared formula. | State that attachments fire at `10_000` bps strength with a `10_000` experience multiplier. | ACCEPTED | Fixed attachments fire as if at 10_000 bps with the 10_000 experience multiplier. They are never damaged by this cut. |
| REV-006 | 🟡 Major | Comprehension | **§2.7.2, §2.7.3**: It is unclear whether mud and rain weaken interception and patrol strikes, or only the mission yields. | State exactly which steps use the weather multiplier. | ACCEPTED | The weather multiplier applies only to step 4 effects, including the attack total of a patrol strike on ships. It does not change interception or anti-aircraft fire. |
| REV-007 | 🟡 Major | Comprehension | **§2.8, INV-5**: Raiders and escorts fight without a hostility check, so a neutral power's escort can be fired on, contrary to INV-5 and RSK-121. | Let only mutually hostile Task Forces exchange fire, and say whether a non-hostile escort still counts toward protection. | ACCEPTED (MODIFIED) | Define an active route: its sender and receiver are friendly to each other (this matches when economy_and_production ships goods). For two distinct powers this means both are belligerent on the same side, so every raider is hostile to every escort. An inactive route gets interdiction 0 and no engagement. SetConvoyMission raid or escort on an inactive route is rejected with BelligerentRequired. Add a test with a pre-war sender showing no engagement. |
| REV-008 | 🟡 Major | Comprehension | **§2.8**: A patrol wing can qualify as both raider and escort on one route, and no rule says which applies. | Add a precedence rule. | ACCEPTED (MODIFIED) | Resolved by the active-route rule: on an active route no wing can be both hostile to and friendly with the sender's side. State this in one sentence. |
| REV-009 | 🟡 Major | Boundary | **§2.2.3, §2.9**: Reconciliation trusts the `new_owner` argument, which may be stale when one pass transfers a port twice, and can destroy the wrong forces. | Decide from the live hex owner, and return an empty outcome when `new_owner` differs from it. | ACCEPTED | reconcile_captured_facility decides from the live hex owner. If new_owner differs from it, return an empty outcome with no mutation; the later event handles the hex. Add a test with two transfers of one port. |
| REV-010 | 🟡 Major | Boundary | **§2.2.2, §2.2.3**: Only `execute_naval_air_action` lists its rejections, so `turn_engine` cannot tell how the other functions treat bad or unusual input. | Add a "Preconditions and error" column for every hook. | ACCEPTED | Add preconditions and error for each hook to 2.2.2 or a small table: land hex and in bounds, active non-capitulated power, playable side, no victor where stated. Violations return PreconditionFailed with no mutation. clear_ground_attack_support is infallible. |
| REV-011 | 🟡 Major | Boundary, Hostile Critic | **§2.2.2, §2.9**: The design does not say whether cleanup still runs after victory, so a winning capture could leave ships in a hostile port. | State that `reconcile_captured_facility` and `clear_ground_attack_support` still work after a victor is declared. | ACCEPTED | reconcile_captured_facility, clear_ground_attack_support and the expiry functions still work after a victor is declared. execute_naval_air_action, prepare_ground_attack_support and resolve_convoy_operations return PreconditionFailed. |
| REV-012 | 🟡 Major | Codebase Details | **§2.1, §2.4**: "Controlled" does not exclude capitulated minors, so a player could create a Task Force that nobody can move, disband or attack. | Require the owner to be the active power or a spawned, non-capitulated minor it controls. | ACCEPTED | Controlled means the owner nation is the active power itself or a spawned, non-capitulated minor nation it controls. |
| REV-013 | 🟡 Major | Hostile Critic | **§2.4, §2.5**: Moving into a visible adjacent enemy fleet gives a full engagement for no fuel, which bypasses the `NavalAttack` cost. | Reject paths into visible hostile fleets, or charge the attack fuel for them. | ACCEPTED (MODIFIED) | The validator cannot look up Task Forces by hex, so it cannot reject such a path. Instead every meeting engagement also costs the moving Task Force's NavalAttack fuel, charged up to the fuel that remains, so hidden contact never causes a fuel rejection. |
| REV-014 | 🟡 Major | Comprehension, Hostile Critic, Implementation Readiness | **§2.4, §2.5, §2.3.1**: No outcome is defined when a Task Force is assembled in a sea hex that already holds a hostile or neutral fleet. | Define the seen and unseen cases and correct the explanation of how fleets come to share a hex. | ACCEPTED (MODIFIED) | Assembly always succeeds after validation. If the sea hex holds hostile Task Forces, seen or not, the new Task Force is formed there, the hex is revealed, and a meeting engagement is fought at distance 0; this is how a port blockade works. Friendly or neutral Task Forces there have no effect. Distance 0 arises from assembly and from a war declaration while sharing a hex; remove the wrong explanation. Add a test per case. |
| REV-015 | 🟡 Major | Comprehension | **§1.3 G-2, §2.4**: G-2 says any non-hostile contact halts the fleet, but the movement table lets it enter friendly hexes and pass through neutral ones. | Reword G-2 to match the movement table. | ACCEPTED | Reword G-2: a move into a hostile fleet halts before its hex and starts a meeting engagement; meeting a neutral fleet never causes combat. |
| REV-016 | 🟡 Major | Comprehension | **§2.4, §2.5**: The meeting engagement borrows the `NavalAttack` rules without saying who takes part, what fuel is charged, or which reveals and experience apply. | Add a short paragraph that fixes each of these points. | ACCEPTED | Add a meeting engagement paragraph: the moving or newly assembled Task Force alone is the attacker; every hostile Task Force in the contact hex defends; exchange, sinking and experience follow 2.5; each side's hex is revealed to the other; the attacker ends with 0 movement points and has_acted true; the report hex is the contact hex; fuel per the up-to-remaining rule. |
| REV-017 | 🟡 Major | Comprehension, Zoom-Out | **§2.4**: When a fleet halts too far from a hostile contact to fight, its final state and what the player is told are undefined. | Add a movement-table row with the final hex, movement points, readiness, reveals and event. | ACCEPTED (MODIFIED) | Removed as a case by the REV-030 resolution: a fleet is always adjacent to the hostile hex it halts before. Delete the walk-back text. |
| REV-018 | 🟡 Major | Hostile Critic | **§2.6, INV-2**: An unseen unit on a friendly landing hex would cause an execution error that reveals it (disputed by Implementation Readiness). | Reuse the assault's "stays aboard, hex revealed" outcome, or record why the case cannot occur. | ACCEPTED (MODIFIED) | Confirmed in fog_of_war: every land hex owned by an active nation of a side is persistently visible to that side, so an occupant of a friendly-owned hex is always seen and TargetOccupied always covers it. Add one sentence saying so. |
| REV-019 | 🟡 Major | Boundary, Hostile Critic | **§2.6**: The assault rules say only hidden state can put a neutral unit on the target, but a visible neutral or friendly unit can be there too. | Reject visible non-hostile occupants in the validator with a named code. | ACCEPTED | The assault validator rejects any visible non-hostile occupant with TargetOccupied. Outcome 3 covers only unseen non-hostile occupants, friendly or neutral. |
| REV-020 | 🟡 Major | Comprehension | **§2.7.2, §2.7.3**: "Strike wings" is undefined, and it is unclear who fires, who takes losses, and which role a newly set Air Superiority wing plays. | Define the strike, escort and interceptor roles and describe the Air Superiority sequence step by step. | ACCEPTED | Define roles in 2.7.2: strike wing (flying the mission), escort (friendly Air Superiority wing covering the target), interceptor (hostile one). When Air Superiority is set, the acting wing is the only strike wing and only step 2 runs; if it survives the directive is stored. With no interceptors nothing is exchanged. |
| REV-021 | 🟡 Major | Comprehension, Implementation Readiness | **§2.7.2, §2.7.3, G-5**: It is unclear which missions take anti-aircraft fire, and Patrol reveals before taking fire although the fixed order says otherwise. | Name the missions that take fire and state the Patrol order as an intended exception. | ACCEPTED | CAS, Interdiction and Strategic Bombing take fire from attachments on the target hex that are friendly to its owner, when that owner is hostile. Air Superiority takes none. Patrol takes none for its sweep and takes ship fire only when it strikes ships; its reveal therefore comes between steps 2 and 3, as a stated exception. Reword G-5 to match. |
| REV-022 | 🟡 Major | Implementation Readiness, Codebase Details, Hostile Critic | **§2.3.4**: Combat reports need a domain and a hex, but most engagement types specify neither, which can disclose hidden enemy wings. | Add a table of domain and report hex per engagement type, and list wings at their airfield. | ACCEPTED | Add a table to 2.3.4: naval attack, meeting engagement, convoy engagement use Naval; Strategic Bombing uses StrategicBombing; Air Superiority, Interdiction, Patrol and ground-attack support use Air. Report hex is the target or contact hex, and for convoys the hex of the first raiding Task Force. Wings are always listed at their airfield hex and Task Forces at the sea hex they held during the exchange. Assault combat is reported by resolve_ground_combat as Amphibious, separately from the support report. |
| REV-023 | 🟡 Major | Comprehension | **§2.2, §2.3.2, §2.4–§2.8**: The ten actions are never listed with their fields, and many rejection rules have no error code. | Add one table with fields, checks in order and the `ValidationErrorCode` for each action. | ACCEPTED | Add one table listing each action's fields, checks and rejection codes, and shorten the prose that would repeat it. |
| REV-024 | 🟡 Major | Comprehension, Codebase Details | **§2.2.1, §2.3.1**: The text rejects unpaid actions with `InsufficientResources`, but the crate's own error type has no such code. | Say the validator returns `InsufficientResources` and a direct call returns `PreconditionFailed`. | ACCEPTED | The validator returns InsufficientResources; a direct execute call returns PreconditionFailed. |
| REV-025 | 🟡 Major | Zoom-Out, Boundary | **§2.6, §3.2, §3.3**: An earlier design handed overseas supply and port blockade to Cut 10/11, and this design neither accepts nor defers it. | Add a deferral row with its consequences, or assign the work to a named cut. | ACCEPTED | Add a 3.3 row: sea-lane supply and blockade of overseas ports are deferred after v1. Consequence: a landed unit is out of supply at the next recompute until it takes a port, city or depot or links to a supplied area, and a blockaded port keeps its local supply. |
| REV-026 | 🟡 Major | Boundary | **§2.6–§2.8, §3.3**: The brief lists this cut as a reader of `hex.supply_level`, but the design never mentions it. | State whether supply affects ships and wings, and if not, record the deferral and its owner. | ACCEPTED | Add to the same 3.3 area: ships and wings ignore hex.supply_level in v1; fuel is their only logistics limit. |
| REV-027 | 🟡 Major | Boundary | **§2.3, §3.2**: The brief assigns this cut a check on supply sharing between powers, and the design does not cover it. | State that `ground_and_supply` enforces it, if that is the intent. | ACCEPTED | State in 3.2 that this cut shares no supply; ground_and_supply enforces cross-power supply sharing. |
| REV-028 | 🟡 Major | Zoom-Out | **§2.8, §3.3**: Convoy missions are paid for once and last indefinitely, although §3.3 rejects free standing air missions for that reason. | Expire convoy missions at the owner's next turn, or explain why naval missions differ. | ACCEPTED | [OVERRIDE_CONTRADICTION] Amends the saved resolution. SetConvoyMission clear is exempt from the AlreadyActed check, as StandDown is: it removes the mission, costs nothing, refunds nothing and leaves readiness unchanged. A mission ends only when it is cleared, when it expires at the start of the owner's next turn, or when the Task Force is destroyed. Remove the unreachable endings (replaced, leaves the zones, disbands) from 2.4 and 2.8. |
| REV-029 | 🟢 Nit | Zoom-Out | **§2.4, §2.5, §2.8, §3.3**: The brief says storms affect movement, combat and convoy detection, but here they do not affect sailing, close combat or raiding. | Record the omission in §3.3, or apply a storm multiplier to raiding. | ACCEPTED | Add a 3.3 row: storms do not slow sailing, close combat or raiding in v1; they stop flying, carrier strikes, bombardment and landings. |
| REV-030 | 🟢 Nit | Zoom-Out | **§2.4**: Forbidding a stop in a neutral-occupied hex forces a walk-back rule that is more complex than it needs to be. | Consider letting a fleet stop there with a reveal and `NonCombatSeaContact`, checked against RSK-121. | ACCEPTED | A Task Force may pass through or stop in a hex holding only neutral Task Forces. Stopping there ends the move normally, reveals the hex and emits NonCombatSeaContact with halted_hex and neutral_hex both set to that hex. Passing through emits nothing. Neutral contact never changes war status (RSK-121). Rewrite the movement table to two outcomes plus hostile contact; a fleet halts in the last hex it entered, or its start hex. |
| REV-031 | 🟢 Nit | Zoom-Out | **§2.8**: All fleets on a route fight at distance 1 even when far apart, which reads like an oversight. | Add a sentence saying a route is one engagement area. | ACCEPTED | One sentence: a whole route is one engagement area; ships on it need not share a hex. |
| REV-032 | 🟢 Nit | Boundary, Implementation Readiness | **§2.2.3**: Hook order relative to `run_land_turn_transition` is not stated, and that call changes both the turn number and the weather. | State which hooks run before that call. | ACCEPTED | State the order: resolve_convoy_operations, then resolve_convoy_routes, then expire_air_interdiction for a new side half, then run_land_turn_transition, then expire_power_missions for the new power. expire_air_interdiction must precede run_land_turn_transition because that call recomputes supply. |
| REV-033 | 🟢 Nit | Boundary | **§2.5, §2.8**: It is unclear which hexes a convoy engagement reveals to each side. | State the revealed hexes for each side. | ACCEPTED | Convoy engagements reveal no hexes; each side learns only what its filtered report shows. |
| REV-034 | 🟢 Nit | Boundary | **§2.9**: With no previous owner, no side receives the relocation details, and two designs disagree on who labels the event. | Fall back to the evacuees' side, and state that this crate returns the event already labelled. | ACCEPTED (MODIFIED) | [OVERRIDE_CONTRADICTION] Amends the saved resolution. Emit one FacilityReconciled event per side that had evacuees or losses, in ascending SideId order, each listing only that side's ships and wings, with former_facility_owner_side set to that side. No side ever receives another side's relocation list. old_owner is therefore unused: remove it, so the signature is reconcile_captured_facility(world, hex, new_owner). Update 2.2.2, 2.2.3, 2.9 and 4.1 as needed, and add a 4.3.1 test where a port changes hands twice before reconciliation and each side sees only its own forces. |
| REV-035 | 🟢 Nit | Boundary | **§2.4, INV-2**: Task Force identifiers come from a counter shared by both sides, so gaps in the numbers hint at hidden enemy production. | Record it in §3.3 as a known `sim_core` limitation. | ACCEPTED | Add a 3.3 row: Task Force numbers come from sim_core's shared counter and can hint at enemy production; changing that belongs to sim_core. |
| REV-036 | 🟢 Nit | Hostile Critic | **§2.2.3, §2.9**: If captures and reconciliation alternate during a mass transfer, one ship or wing can be evacuated and damaged repeatedly. | Require all ownership changes in a batch to be committed before the first reconciliation call. | ACCEPTED | In 2.2.3: when one step transfers several hexes, commit all ownership changes before the first reconcile call. |
| REV-037 | 🟢 Nit | Hostile Critic | **§2.9**: The "stays if friendly" rule and the "destroyed if its owner capitulated" rule can both apply to the same ship. | State which rule is checked first. | ACCEPTED | The capitulated-owner check comes first, then friendly-stays, then relocation. |
| REV-038 | 🟢 Nit | Hostile Critic | **§2.4**: A one-step move onto a visible neutral fleet costs nothing and can be repeated forever. | Reject paths that end on a visible neutral fleet, and keep the RSK-121 outcome for unseen ones. | ACCEPTED (MODIFIED) | Resolved by the REV-030 resolution: the move now costs normal movement points and fuel and ends in the hex, so there is nothing free to repeat. |
| REV-039 | 🟢 Nit | Hostile Critic | **§2.7.3, INV-7**: If damage starts above 100, the cap lowers it, although INV-7 says no call lowers damage. | Use the larger of the current value and the capped sum, or declare such input out of contract. | ACCEPTED | Capped additions never lower a value: the result is the larger of the existing value and the capped sum. |
| REV-040 | 🟢 Nit | Hostile Critic | **§2.6, §2.7.4**: Air support flies and can take losses even when the landing meets no enemy. | Prepare support only when a hostile unit is present, or state that the exposure is intended. | ACCEPTED | An assault prepares support only when a hostile unit is on the target hex. |
| REV-041 | 🟢 Nit | Hostile Critic | **§2.8**: One patrol wing counts at full strength on every route that shares its zone, and the design does not say if this is intended. | State whether its strength is shared or counted in full on each route. | ACCEPTED | State that a patrol wing counts at full strength on every active route whose zones contain its target. |
| REV-042 | 🟢 Nit | Comprehension | **§2.7.1, §2.3.2**: `StandDown` appears unable to cancel anything, because a wing with a current mission has already acted. | State whether it is exempt from the `AlreadyActed` check and whether it uses the wing's action. | ACCEPTED | StandDown is exempt from the AlreadyActed check, clears the directive, costs nothing and leaves has_acted unchanged. |
| REV-043 | 🟢 Nit | Implementation Readiness | **§2.7.1**: Two new rules make some existing `tactical_executor` air plans fail or stop halfway. | State that both outcomes are intended and already handled by the executor. | ACCEPTED | One sentence: tactical_executor plans with a larger radius, or a mission after a rebase in the same turn, are rejected or skipped by its existing handling, as intended. |
| REV-044 | 🟢 Nit | Implementation Readiness | **§2.2.4, §4.1**: The public constants have no Deliverable Status row. | Add a row, or fold them into an existing one. | ACCEPTED | Fold constants into one existing 4.1 row or add a short row for public constants. |

#### REV-001: Supported attacks and landings cannot be all-or-nothing

* **Scope**: §2.3.1 rule 1 (line 150), §2.2.3 `AttackHex` row (line 114), §2.6 (lines 220–226), §2.7.4, INV-3 (line 307), INV-9 (line 313).
* **What's Wrong**:
  * Rule 1 says every entry point finishes all checks and random draws before changing anything. `AmphibiousAssault` cannot do that.
  * `resolve_ground_combat` reads `combat_support` from the live world. Air support losses must therefore be saved before the combat runs its own checks and draws.
  * The read-only half, `prepare_ground_combat`, is `pub(crate)`, and INV-9 forbids changing that crate.
  * If combat then returns an error, aircraft stay damaged with no attack. `FowSession` does not roll back, and views may be stale.
  * The `AttackHex` sequence has the same gap. Clearing support on failure does not restore lost aircraft.
  * No reviewer found a hidden-state path that triggers this after successful validation. The problem is a guarantee that cannot be kept and a missing caller contract.
* **How to Fix**:
  * In §2.3.1 or §2.6, state the exception. Before support commits, check every public precondition of the combat and capture functions, plus fuel, without changing state.
  * Say that a later error is an internal fault, not a rejected action, and that support losses are not undone.
  * In §2.2.3, require `turn_engine` to validate `AttackHex` first, then run prepare, attack and clear inside one `FowSession::execute_action` closure.
  * Reword INV-3 to cover rejections made before the first commit.
  * Add a test that a rejected assault with air support assigned leaves the hash unchanged.

#### REV-002: Stats do not say whether they include technology and refit upgrades

* **Scope**: §2.3.3 (lines 161–168), §2.4 (line 184), §2.5 (line 201), §2.7 (lines 232–236), §2.8, §2.9 (line 297).
* **What's Wrong**:
  * The rules use bare names such as `surface_attack`, `max_hp`, `speed_knots`, `fuel_use` and `range_hexes`. The brief lists this cut as a reader of technology modifiers (line 176).
  * Using base values would make naval and air refits worthless in combat.
  * `is_hex_in_airfield_range` exists twice. The `WorldState` version uses the power's unlocked tier, and the `StaticScenario` version takes the tier from the caller.
  * A validator using one and an executor using the other can disagree on range or fuel, which breaks G-1. Using the unlocked tier would also grant upgrades without paying for the refit.
* **How to Fix**:
  * Add one rule to §2.3: all stats, speed, fuel use and range come from `StaticScenario::effective_naval_stats`, `effective_air_stats` and `effective_ground_stats`, and from `StaticScenario::is_hex_in_airfield_range`, at the entity's `refit_tier`. This applies to both validator and executor.
  * State that the `WorldState` versions are not used.
  * Add a test in which a refitted ship deals more damage than an unrefitted one.

#### REV-003: No caller is told to advance the action counter

* **Scope**: §2.2.2 (line 99), §2.2.3 (lines 107–117), §2.3.3 (line 170), INV-1 (line 305), §4.3.1 (line 396).
* **What's Wrong**:
  * `execute_naval_air_action` never advances `action_seq`, and each random draw is keyed on its current value.
  * Neither the call contract nor the test plan says who advances it. `FowSession::execute_action` does not, and the existing land engine does it itself.
  * If nobody does, two actions in one turn can give the same ship or wing the same variance. That breaks INV-1's "every draw comes from a key used once".
* **How to Fix**:
  * In §2.2.3, require the caller to check `action_seq < u64::MAX` before executing, then call `world.advance_action_seq()` exactly once after success, inside the same closure.
  * State that support draws for `AttackHex` use the value before the attack's own advance.
  * Require the §4.3.1 tests to follow the same rule, and add a test that two successive engagements use different draws.

#### REV-004: The loss formula is missing a division

* **Scope**: §2.3.3 (lines 166–168).
* **What's Wrong**: The formula multiplies by `variance`, which is in basis points, but never divides by `10_000`. Read literally, attack equal to durability gives about 20,000,000, which clamps to the 8,000 maximum. The intended result is about 2,000.
* **How to Fix**: Write the full expression including `÷ 10_000`, and add one worked numeric example.

#### REV-005: Anti-aircraft attachments do not fit the shared formula

* **Scope**: §2.3.3 (line 163), §2.7.2 step 3 (line 249).
* **What's Wrong**: Attack is `stat × current bps × experience multiplier`, but attachments have only `aa_rating`. Using the raw rating against a scaled durability makes their fire about 10^8 times too weak, so it would always fall to the minimum loss.
* **How to Fix**: State that attachments fire at `10_000` current bps with a `10_000` experience multiplier.

#### REV-006: It is unclear where the mud and rain penalty applies

* **Scope**: §2.7.2 (line 247), §2.7.3 (lines 256, 264).
* **What's Wrong**: The weather multiplier appears in the yield formula. The design does not say whether it also reduces attack in interception exchanges or in a patrol's strike on ships.
* **How to Fix**: List the steps that use the multiplier.

#### REV-007: Convoy rules can make neutral fleets fight

* **Scope**: §2.8 (lines 279–284), INV-5 (line 309). Related settled decision: RSK-121.
* **What's Wrong**:
  * Raiding and escorting Task Forces fight whenever both are present. Nothing checks that they are hostile to each other.
  * Example: a route runs from a pre-war neutral US to a belligerent UK. A German fleet may raid it because the receiver is hostile. A US fleet may escort it because its own power is friendly to itself. The rule then has them fight.
  * INV-5 says only hostile forces are fired on, and RSK-121 blocks attacks on pre-war neutral powers.
* **How to Fix**: Say that only mutually hostile raiders and escorts exchange fire. Say whether a non-hostile escort still counts in the `escort` total. Add this example as a test.

#### REV-008: A patrol wing can be both raider and escort

* **Scope**: §2.8 step 1 (line 283).
* **What's Wrong**: Wings are classified by the diplomatic rules alone. On a route with a friendly sender and a hostile receiver, a wing meets both, and no precedence is given.
* **How to Fix**: Add a precedence rule for a wing that qualifies as both.

#### REV-009: Reconciliation may act on an outdated owner

* **Scope**: §2.2.2 (line 105), §2.2.3 (line 115), §2.9 (line 292).
* **What's Wrong**:
  * Who may stay is decided from the `new_owner` argument.
  * The `campaign_and_events` design applies all triggered events in one pass and then returns the list of `HexCaptured` events.
  * If two events transfer the same port, the first names an owner that is no longer current. Acting on it could permanently evict or destroy forces that the final owner would let stay.
* **How to Fix**:
  * Decide from the live hex owner. If `new_owner` differs from it, return an empty outcome and let the later event handle the hex.
  * Add a test with two transfers of the same port in one pass.
  * Settle this together with REV-036. Committing a whole batch first makes outdated owner arguments more likely.

#### REV-010: The hooks have no stated preconditions or errors

* **Scope**: §2.2.2 (lines 97–105), §2.2.3 (lines 107–117).
* **What's Wrong**: Only `execute_naval_air_action` lists its rejections. The other functions say nothing about a finished match, an unknown `power`, a sea or out-of-bounds `target_hex`, or a `hex` with no facility.
* **How to Fix**: Add a "Preconditions and error" column to the §2.2.2 table for all six hooks. State that a hex without a port or airfield gives an empty outcome.

#### REV-011: Cleanup after victory is undefined

* **Scope**: §2.2.2, §2.9.
* **What's Wrong**: A capture or event can also decide the match, so reconciliation can run when a victor is already set. The design does not say whether it then runs or errors. An error would leave docked ships in a hostile port in the final state.
* **How to Fix**: State that `reconcile_captured_facility` and `clear_ground_attack_support` still work after a victor is declared.

#### REV-012: A Task Force can be given to a capitulated minor nation

* **Scope**: §2.1 "Controlled" (line 76), §2.4 `AssembleTaskForce` (line 180).
* **What's Wrong**:
  * "Controlled" only requires the owner to resolve to the active power, and `AssembleTaskForce` lets the player choose `owner_nation`.
  * The `sim_core` mutator does not reject a capitulated minor.
  * Friendly views omit capitulated nations' entities, so the fleet could never be moved or disbanded. It could not be attacked either, because "Hostile" requires both sides to be active.
* **How to Fix**: Redefine "Controlled" as the active power, or a spawned, non-capitulated minor whose `controlling_major_power` is the active power. Apply it to `owner_nation`, reject violations with `RuleViolation`, and add a test.

#### REV-013: Moving into a visible enemy fleet is a free attack

* **Scope**: §2.4 (lines 184, 191), §2.5 (line 201).
* **What's Wrong**: A move into any hostile fleet, seen or unseen, triggers a full engagement at distance 1. Fuel is charged only for steps sailed. A fleet next to a visible enemy can order a one-step move, sail 0 steps, pay nothing and still fight. The `NavalAttack` fuel cost therefore does not bind, except for long-range carrier strikes.
* **How to Fix**: Choose one.
  * (a) The validator rejects a path into a hex with a visible hostile Task Force and directs the player to `NavalAttack`. This reads visible state only, so it leaks nothing.
  * (b) A meeting engagement with a fleet that was visible when ordered also costs the `NavalAttack` fuel, and the validator requires both amounts.

#### REV-014: Assembling into an occupied sea hex has no outcome

* **Scope**: §2.4 (line 180), §2.3.1 rule 3 (line 152), §2.5 (line 201).
* **What's Wrong**:
  * The chosen sea hex may already hold a hostile or neutral Task Force, seen or unseen. No outcome is defined, although rule 3 promises one.
  * The `sim_core` mutator does not check for other Task Forces. As written, the new fleet lands on top of an enemy with no reveal, contact event or fight, and a port blockade has no effect.
  * Line 201 explains distance 0 partly by "a fleet sailed into an unseen one". Movement always halts before the contact hex, so that cannot happen by sailing.
* **How to Fix**:
  * Define the seen and unseen cases, and say whether the action is spent.
  * **Trade-off between reviewers:** the hostile critic would reject visible occupants and, for unseen ones, either keep the ships in port with a reveal or deploy them under a stated contact rule. The readiness reviewer suggests that assembly succeeds without combat and reveals the hex. Both rule out an error caused by an unseen fleet.
  * Correct the distance-0 explanation and add a test for each case.

#### REV-015: Goal G-2 contradicts the movement table

* **Scope**: §1.3 G-2 (line 35), §2.4 (lines 188–195).
* **What's Wrong**: G-2 says a move into an unseen fleet halts before its hex, and non-hostile contact becomes a halt. The table lets a fleet enter friendly hexes and pass through neutral ones unless they are the last step.
* **How to Fix**: Reword G-2. An unseen hostile fleet halts the mover before its hex. A neutral fleet is passed through, or halts the mover if it is on the last step.

#### REV-016: The meeting engagement is underspecified

* **Scope**: §2.4 (line 191), §2.5.
* **What's Wrong**: "Fight a meeting engagement at distance 1 (§2.5)" points to rules written for `NavalAttack`. It is unclear whether attack fuel is charged, whether friendly fleets stacked with the mover join in, which hex is the defender's, and whether the reveal and experience rules apply.
* **How to Fix**: Add a short paragraph listing participants on each side, fuel, report attacker, reveals, experience and final readiness. Settle the fuel point together with REV-013.

#### REV-017: A halt without a fight is unexplained

* **Scope**: §2.4 (line 195).
* **What's Wrong**: When a hostile fleet lies beyond a neutral-occupied hex, the mover can end up more than 1 hex away and no engagement is fought. The design does not say whether movement points and readiness are used up, whether the hex is revealed, or which event is sent. The player sees an unexplained stop.
* **How to Fix**: Add a table row for "hostile beyond a neutral hex" with the final hex, movement points, `has_acted`, reveals and event. Adopting REV-030 would remove this case.

#### REV-018: Disembarking onto an unseen unit may expose it (disputed)

* **Scope**: §2.6 `DisembarkGroundUnit` (line 217), §2.3.1 rule 3, INV-2 (line 306).
* **What's Wrong**:
  * The validator can check only visible units. The hostile critic says an unseen non-friendly unit on a friendly hex would pass validation and then cause a `HexOccupied` error. That would break rule 3 and reveal a hidden unit.
  * **Contradiction:** the readiness reviewer examined the same case and rejected it. It says `fog_of_war` makes every land hex owned by an active same-side nation visible, so `TargetOccupied` always covers it.
* **How to Fix**: Confirm which reading of `fog_of_war` is right. If the case can occur, reuse the assault's outcome: the unit stays aboard, the hex is revealed, the action is spent and the call succeeds. If it cannot, add one sentence saying why.

#### REV-019: Visible neutral or friendly units on an assault target are not covered

* **Scope**: §2.6 (lines 218–224).
* **What's Wrong**: Line 224 says only hidden state can cause a neutral unit on the target hex. A visible neutral unit, including a pre-war unit of the same side, can also be there. No validation code covers it. A friendly unit on a hostile or unowned hex is not covered at all.
* **How to Fix**: Have the validator reject a visible non-hostile occupant with a named code, such as `TargetOccupied`. Limit outcome 3 to unseen occupants, and include unseen friendly ones if they are possible.

#### REV-020: Air sortie roles are not defined

* **Scope**: §2.7.2 (lines 248–249), §2.7.3 (line 260).
* **What's Wrong**: "Strike wings" is never defined. "Both groups exchange once" does not say whether strike wings fight alongside escorts or fire back. "Contests its target hex when set" does not say which role the new Air Superiority wing plays.
* **How to Fix**: Define strike, escort and interceptor wings, and say which fire and which take losses. Describe setting Air Superiority step by step.

#### REV-021: Anti-aircraft fire and the Patrol order are unclear

* **Scope**: §1.3 G-5, §2.7.2 (lines 245–250), §2.7.3 (lines 260, 264).
* **What's Wrong**:
  * "Every sortie runs these steps" implies that an Air Superiority wing takes ground fire. The mission table describes interception only.
  * It is unclear whether Recon over land takes attachment fire.
  * Patrol reveals its sector before taking ship fire, but the fixed order puts fire before effect. A reader cannot tell whether a wing destroyed by that fire still reveals.
  * "Standing patrol" does not say whether anything besides convoy operations continues.
* **How to Fix**: Name the missions that take anti-aircraft fire. State that the Patrol reveal comes before ship fire as an intended exception, and that it survives the wing's loss if that is the intent. Say what a standing patrol does.

#### REV-022: Combat reports lack a domain and hex for most engagements

* **Scope**: §2.3.4 (lines 174–176), §2.4, §2.7.3, §2.7.4, §2.8.
* **What's Wrong**:
  * `RawCombatReport` requires one `domain` and one `hex`. The design gives a hex only for convoy engagements and a domain only for amphibious ground combat.
  * "The hex they fought from" could mean a wing's airfield or its target.
  * `fog_of_war` uses these values to decide what each side sees. Listing a wing at the target hex could disclose an enemy wing that its airfield hex would keep hidden (CINV-2).
* **How to Fix**:
  * Add a table to §2.3.4 with the domain and report hex for each kind: naval attack, meeting engagement, convoy engagement, interception, Interdiction, Strategic Bombing, Patrol and ground-attack support.
  * One reviewer suggests `Naval` for all fleet engagements, `StrategicBombing` for that mission, and `Air` for every other air mission and for support reports.
  * State that wings are listed at their airfield hex and Task Forces at the sea hex they occupied during the exchange.

#### REV-023: Action fields and many rejection codes are missing

* **Scope**: §2.2, §2.3.1, §2.3.2, §2.4–§2.8.
* **What's Wrong**:
  * G-1 covers all ten action variants, but the document never lists them with their fields.
  * Many preconditions have no rejection code. Examples are the assembly port, sea hex and ship list, the disband port, naval target terrain and range, and amphibious adjacency. Callers receive these codes, so implementers would have to invent them.
  * The document never says the code names belong to `ValidationErrorCode`.
* **How to Fix**: Add one table with a row per variant: fields, preconditions in check order, and the `ValidationErrorCode` for each.

#### REV-024: The insufficient-fuel error does not exist in the crate's error type

* **Scope**: §2.2.1 (line 92), §2.3.1 rules 2 and 4 (lines 151, 153).
* **What's Wrong**: Line 153 rejects a power that cannot pay with `InsufficientResources`. That code exists only in `fog_of_war::ValidationErrorCode`. `NavalAirErrorCode` cannot carry it, and line 151 implies `PreconditionFailed` instead.
* **How to Fix**: Say that the validator returns `ValidationErrorCode::InsufficientResources`, and a direct call returns `NavalAirErrorCode::PreconditionFailed` with no state change.

#### REV-025: Overseas supply is neither accepted nor deferred

* **Scope**: §2.6, §3.2, §3.3, G-4.
* **What's Wrong**:
  * The `ground_and_supply` design (line 404) defers sea-lane supply and blockade of overseas ports to "Cut 10/11". This design never mentions it, so it could be lost.
  * A unit landed on a coast with no port, city or depot gets no supply at the next recompute, which is a `-5_000` bps combat penalty.
  * A blockaded overseas port keeps full local supply.
* **How to Fix**: Add a §3.3 row that defers both, names the owner and states the consequence: a landing is out of supply until it captures a supply source or links to a supplied area. If that is unacceptable for v1, assign the work to a named cut now.

#### REV-026: The supply level is never used or deferred

* **Scope**: §2.6–§2.8, §3.3; brief line 177.
* **What's Wrong**: The brief lists this cut as a reader of `hex.supply_level`. The design does not use it or explain why.
* **How to Fix**: State whether supply affects ships and wings. If it does not in v1, add a §3.3 row that names the owner of the deferred work.

#### REV-027: Supply sharing between powers is not addressed

* **Scope**: §2.3, §3.2; brief line 463.
* **What's Wrong**: The brief gives this cut pair-wise checks on basing, attacks and supply sharing. The design covers the first two only.
* **How to Fix**: State that `ground_and_supply` enforces cross-power supply sharing, if that is the intent. This needs one sentence. It carries the severity of the bundled finding it was split from.

#### REV-028: Convoy missions are free standing orders

* **Scope**: §2.8 `SetConvoyMission` (line 279), §3.3 (lines 344, 349).
* **What's Wrong**:
  * §3.3 rejects repeating air missions because they would avoid fuel costs. §2.8 then lets a Task Force pay once and raid or escort every later round for nothing.
  * The same fleet can also make a `NavalAttack` each turn without giving up the mission.
  * §3.3 relies on fuel to limit naval reach when it defers ship range, and this weakens that limit.
* **How to Fix**: Choose one.
  * Expire convoy missions at the start of the owner's next turn, in the same hook as `expire_air_directives`. `resolve_convoy_operations` runs before that point, so each paid mission still counts once.
  * Keep them standing on purpose, and add a §3.3 row explaining why naval missions differ from air missions.

#### REV-029: Limited storm effects at sea are not recorded

* **Scope**: §2.4 (line 184), §2.5, §2.8, §3.3; brief line 35.
* **What's Wrong**: The brief lists storms as affecting movement, combat and convoy detection. Here sailing and close combat ignore weather, and raiders keep full effect while patrol wings are grounded. `economy_and_production` already lowers convoy throughput in storms, so the omission may be reasonable, but it is not recorded.
* **How to Fix**: Add a §3.3 row that defers these effects and cites the existing throughput penalty. Alternatively, apply one storm multiplier to `raid` in §2.8 step 3.

#### REV-030: The neutral-contact fallback could be simpler

* **Scope**: §2.4 (lines 188–195).
* **What's Wrong**: A fleet may cross neutral hexes but not stop in one. Execution must therefore walk back to an earlier hex while still charging for the hexes it leaves. This also creates the case in REV-017.
* **How to Fix**: Consider letting a fleet stop in a neutral-occupied hex with a reveal and `NonCombatSeaContact`. §2.5 already supports fleets sharing a hex. Check this against the "contact-reveal halt" wording in RSK-121. Keeping the current rule is also valid if REV-017 is fixed.

#### REV-031: The single convoy engagement area is implicit

* **Scope**: §2.8 step 2 (line 284).
* **What's Wrong**: All raiders and escorts on a route fight one engagement "at distance 1", even in sea zones far apart. This is a sound simplification, but it looks like a mistake next to the exact distances in §2.5.
* **How to Fix**: Add: "A route is treated as one engagement area regardless of the hexes the fleets occupy."

#### REV-032: Hook order around the land turn transition is not stated

* **Scope**: §2.2.3 (lines 111–113).
* **What's Wrong**: `run_land_turn_transition` advances the turn, refreshes readiness, rolls weather and recomputes supply in one call. "Before supply is recomputed" therefore means before the whole call. If convoy operations ran after it, they would use the next round's turn number and weather.
* **How to Fix**: State that `resolve_convoy_operations` and `expire_air_interdiction` run before `run_land_turn_transition`. Say whether `expire_air_directives` runs before or after it.

#### REV-033: What a convoy engagement reveals is unspecified

* **Scope**: §2.5 (line 208), §2.8 step 2 (line 284).
* **What's Wrong**: "As in §2.5 at distance 1" implies that the attacker's hex is revealed. Raiders may sit in several hexes, and the report hex is the first raider's position. It is unclear whether one hex, all hexes or none are revealed, which matters for CINV-2.
* **How to Fix**: State which hexes each side sees, and whether using the first raider's hex as the report location is intended.

#### REV-034: The relocation event can reach nobody

* **Scope**: §2.9 (line 299).
* **What's Wrong**: `fog_of_war` sends the full relocation lists only to `former_facility_owner_side`. With no old owner, no side gets them, including the side whose ships moved. The `campaign_and_events` design also says `turn_engine` labels this event, while this design has the crate do it.
* **How to Fix**: Fall back to the evacuees' side when `old_owner` is `None`. State that the event is returned already labelled and must not be labelled again.

#### REV-035: Task Force numbers hint at hidden enemy activity

* **Scope**: §2.4 (line 180), INV-2 (line 306).
* **What's Wrong**: New Task Forces are named from `next_entity_seq`, which also numbers units, ships and wings for every power. A player could assemble fleets and infer enemy production from gaps in the numbers. The leak starts in `sim_core`, which INV-9 forbids changing here.
* **How to Fix**: Record it in §3.3 as a known limitation owned by `sim_core`. Do not change the allocator in this cut.

#### REV-036: Mass transfers can evacuate the same unit repeatedly

* **Scope**: §2.2.3 (line 115), §2.9, G-7.
* **What's Wrong**: If `turn_engine` alternates "transfer one hex, reconcile one hex" during a capitulation, an evacuee can flee to a base that changes hands next. It loses `2_000` bps each time and may be destroyed. G-7 wants each entity settled exactly once. Current ground moves are safe.
* **How to Fix**: Require all ownership changes in a batch to be committed before the first `reconcile_captured_facility` call. Settle this together with REV-009.

#### REV-037: Two evacuation rules can conflict

* **Scope**: §2.9 (lines 292, 299).
* **What's Wrong**: An entity stays if its controlling power is friendly with the new owner, and is destroyed if its owner has capitulated. Both apply to a capitulated minor's ship under a still-active major power.
* **How to Fix**: State which rule is checked first.

#### REV-038: Moving onto a visible neutral fleet is free and repeatable

* **Scope**: §2.4 (line 193).
* **What's Wrong**: A one-step move onto an adjacent neutral fleet leaves position, movement points, fuel and readiness unchanged. The order stays valid, so an automated player could repeat it forever and grow the action log without progress.
* **How to Fix**: Reject a path whose last hex visibly holds a neutral Task Force. Keep the RSK-121 outcome for unseen ones. If REV-030 is adopted, revisit this rule.

#### REV-039: The damage cap can lower damage

* **Scope**: §2.7.3 (lines 262–263), INV-7 (line 311).
* **What's Wrong**: The `sim_core` setters accept values above 100. For such a hex, capping at `MAX_INFRA_DAMAGE` lowers the value, while INV-7 says no call lowers it.
* **How to Fix**: Define the result as the larger of the current value and the capped sum, or state that inputs above 100 are out of contract.

#### REV-040: Air support takes losses for landings with no battle

* **Scope**: §2.6 (lines 220–226), §2.7.4.
* **What's Wrong**: Support is prepared before the target's occupant is resolved. An empty or neutral-occupied hex still exposes supporting wings to interception and ground fire for no benefit.
* **How to Fix**: Prepare support only when a hostile unit is on the hex, or state that the exposure is deliberate.

#### REV-041: One patrol wing counts in full on several routes

* **Scope**: §2.8 (lines 283–285).
* **What's Wrong**: A wing counts at full strength on every route that shares its target's zone. The design does not say whether that is intended.
* **How to Fix**: State whether a wing's strength is shared across routes or counted in full on each.

#### REV-042: The stand-down order appears to do nothing

* **Scope**: §2.7.1 (line 234), §2.3.2 (line 157).
* **What's Wrong**: A mission set this turn leaves `has_acted == true`, so `StandDown` fails the common `AlreadyActed` check. Older missions have already expired at the start of the turn. It is also unclear whether `StandDown` sets `has_acted`.
* **How to Fix**: State whether `StandDown` is exempt from the `AlreadyActed` check and what it does to `has_acted`.

#### REV-043: Some existing air plans will no longer complete

* **Scope**: §2.7.1 (lines 232–236).
* **What's Wrong**:
  * `tactical_executor` does not check mission radius, so a plan with a radius above `5` passes its checks and is then rejected here.
  * It also checks a mission's range from the new airfield after a rebase. `RebaseAirWing` uses the wing's action, so the mission is never issued that turn.
* **How to Fix**: Add one sentence stating that both outcomes are intended and that the executor already handles them through its rejection and readiness checks.

#### REV-044: Public constants have no deliverable row

* **Scope**: §2.2.4 (lines 119–144), §4.1 (lines 356–367).
* **What's Wrong**: §2.2 presents the constants as public API, but no deliverable row covers them.
* **How to Fix**: Add a row such as "public constants (§2.2.4)", or fold them into an existing row.

### Table 2: Implementation Deferrals ([DEFERRED_TO_IMPLEMENTATION])

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-045 | 🟢 Nit | Codebase Details | **§2.4**: `NonCombatSeaContact` is hidden from every player unless its `moving_entity_side` field is set. | [DEFERRED_TO_IMPLEMENTATION] Emit it with `EventAttribution.moving_entity_side = Some(active side)` and test that the moving side receives it. | [DEFERRED_TO_IMPLEMENTATION] | Emit NonCombatSeaContact with moving_entity_side set to the active side; test it. |
| REV-046 | 🟢 Nit | Comprehension | **§2.9**: It is unclear whether the first sea hex next to the base counts toward the 24-hex evacuation limit. | [DEFERRED_TO_IMPLEMENTATION] Define the count, for example "the first adjacent sea hex counts as 1". | [DEFERRED_TO_IMPLEMENTATION] | The first adjacent sea hex counts as 1. |
| REV-047 | 🟢 Nit | Implementation Readiness | **§4.3.1 item 4, INV-9**: The "empty diff" check names no command or base revision and would also flag the new crate. | [DEFERRED_TO_IMPLEMENTATION] Use `git diff --exit-code <base>` over `crates/` and `packages/`, excluding `crates/naval_and_air_ops`, with a defined base. | [DEFERRED_TO_IMPLEMENTATION] | Base is the merge base with origin/goal-mode. |

#### REV-045: The neutral-contact event may reach no player

* **Scope**: §2.4 movement table (line 193).
* **What's Wrong**: `fog_of_war` drops this event for every side unless `moving_entity_side` matches the viewer. If the field is left as `None`, no player ever sees the contact.
* **How to Fix**: Set the field to the active side when emitting the event, and test that the moving side receives it.

#### REV-046: The evacuation distance count is ambiguous

* **Scope**: §2.9 (line 296), `MAX_SHIP_EVACUATION_SEA_HEXES`.
* **What's Wrong**: The search starts from the sea hexes next to the captured base. The text does not say whether that first hex counts as 0 or 1, so the limit could be off by one.
* **How to Fix**: Define the count and test a port exactly at the limit and one just beyond it.

#### REV-047: The upstream-preservation check is not runnable as written

* **Scope**: §4.3.1 item 4 (line 399), INV-9 (line 313).
* **What's Wrong**: "An empty diff for existing crates and `packages/`" gives no command or base revision. A plain diff of `crates/` also shows the new crate.
* **How to Fix**: Name the exact `git diff --exit-code <base>` command, exclude the new crate, and define the base.

### Table 3: Relitigation Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |

No finding asked to reverse a settled decision or a stated non-goal.

### Table 4: Minor Formatting & Mechanical Quality

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-048 | 🟢 Nit | Comprehension | **§2.1, §2.2.3**: Several terms are used without a definition, and "escort" has two meanings. | Add the terms to the table, plus a line on who refills readiness and where RSK and CINV identifiers live. | ACCEPTED | Extend the Terms table with readiness, sector, active route and convoy escort versus air escort; say turn_engine refills readiness through sim_core, and that RSK and CINV ids live in architecture_brief.md. |
| REV-049 | 🟢 Nit | Conciseness | **§2.1, §2.4, §2.7.4, §2.8**: "Fleet" is defined as all Task Forces of one side in an engagement but is also used for a single Task Force. | Write "Task Force" on lines 195, 197, 277 and 279. | ACCEPTED | Use Task Force where one Task Force is meant; keep fleet for its defined meaning. |
| REV-050 | 🟢 Nit | Conciseness | **§4.1, §4.2**: The verification tables have columns with the same value in every or nearly every row. | Replace them with one-line statements unless the SDD template requires the columns. | REJECTED | The design template requires these columns. |
| REV-051 | 🟢 Nit | Conciseness | **§1.3, §2.1, §2.10**: Some guarantees are stated two or three times. | Keep all IDs, and shorten the repeats to pointers. | ACCEPTED | Keep ids; shorten repeats to pointers without weakening any rule. |
| REV-052 | 🟢 Nit | Conciseness | **§1.2, §2.2.3, §2.3.3, §2.7.3, §2.11**: A few sentences and one table repeat nearby text. | Apply the five small cuts listed below. | ACCEPTED | Apply the five cuts from the report where the text still exists. |
| REV-053 | 🟢 Nit | Conciseness | **Brief only**: The brief says `route.current_interdiction_bps`, while the design and the code say `convoy_interdiction_bps`. | Leave the design as it is, and update the brief's name when it is next edited. | REJECTED | No design change. The brief is not edited on this branch; noted for its next revision. |

#### REV-048: Terms used without a definition

* **Scope**: §2.1 "Terms used below", §2.2.3, §2.7.2 (line 252).
* **What's Wrong**:
  * "Round", "half", "sortie", "readiness", "operational" command node and "bps" are not defined.
  * "Escort" means both an air escort, which costs no fuel, and a convoy escort, which does.
  * The design does not say that `refresh_power_turn_readiness` refills movement points and `has_acted`, or that a fleet's movement points equal its slowest ship's speed.
  * `resolve_convoy_routes` is not attributed to a crate.
  * RSK and CINV identifiers are cited without saying they are in `architecture_brief.md`.
* **How to Fix**: Add these to the Terms table, plus one line on who refills readiness and one pointing to the brief.

#### REV-049: "Fleet" is used against its own definition

* **Scope**: §2.1 (line 81); lines 195, 197, 277 and 279.
* **What's Wrong**: The defined meaning is a whole side's force in one engagement. These lines use it for one Task Force.
* **How to Fix**: Write "Task Force" on those lines and keep "fleet" for the engagement grouping.

#### REV-050: Verification tables have constant columns

* **Scope**: §4.1 (lines 358–367), §4.2 (lines 371–390).
* **What's Wrong**: "Test Tier" reads `unit, linter` in all 8 rows of §4.1. In §4.2, all 18 rows read "Deterministic Assertion" and 17 read `unit`.
* **How to Fix**: State each value once in a sentence. If the SDD template requires these columns, leave both tables as they are.

#### REV-051: Some guarantees are repeated

* **Scope**: §1.3, §2.1 (line 69), §2.3.1, §2.10, §4.3.1.
* **What's Wrong**: G-8 repeats INV-8, and G-9 repeats part of INV-1. The hidden-state rule appears in G-1, §2.3.1 rule 3 and INV-2. "No upstream change" appears in §2.1, INV-9 and §4.3.1.
* **How to Fix**: Keep all IDs, because §4.2 refers to them. Shorten G-8 and G-9 to the outcome plus a pointer. In §2.1, point to INV-9 and keep the workspace membership clause. Keep §2.3.1 rule 3 and §4.3.1 item 4.

#### REV-052: Small redundant passages

* **Scope**: lines 28, 117, 173, 260 and 317–322.
* **What's Wrong**: These passages repeat nearby text and add no rule.
* **How to Fix**:
  * Line 28: cut the paragraph, or reduce it to "Resolves RSK-014, RSK-042, RSK-011."
  * Line 117: delete the second sentence.
  * Line 173: delete "Neither side fires first."
  * Line 260: shorten the Air Superiority effect. Settle this together with REV-020.
  * Lines 317–322: replace the versions table with one sentence.

#### REV-053: The brief uses an outdated field name

* **Scope**: `architecture_brief.md`, shared-field table and cut entries.
* **What's Wrong**: The brief's name for the convoy interdiction field does not match the code. The design does.
* **How to Fix**: No design change is needed. Update the brief when it is next edited.

## Clean Architectural Passes

* 🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module).
* **Architecture and scope (Zoom-Out):** the design is feasible and adds no unnecessary layer. Leaving out a standalone `SimulationEngine` is the right call.
* **Boundaries (Boundary):** the archetype and dependencies match the brief, there are no cycles, and no wire types are added. There is no network, secret or AI-agent surface.
* **Codebase grounding (Codebase Details):** the named mutators, exports, error conversion, phase range, random-number domain, workspace dependencies and toolchain pin all exist.
* **Robustness (Hostile Critic):** no overflow was found in the exchange formula. Paths, radii and evacuation searches are bounded, and random-number keys are unique across phases and within an action. REV-003 covers the separate problem of keys repeating between actions.
* **Implementation readiness (Implementation Readiness):** all goals and invariants are mapped to tests. Native, WASM and lint commands are concrete, and `Eval Scope: None` is valid.
* **Conciseness (Conciseness):** no Blocker or Major defects. The design has no sample code or legalese.

## Iteration 2 Review Findings

### Executive Summary

* **Verdict:** PASSED. No reviewer reported a Blocker. There are 8 Major and 21 Nit findings (REV-054 to REV-082).
* **Main theme:** the iteration 1 fixes hold. Most Major findings are places where the text does not match existing code, or where a rule leaves out a case. All can be fixed by editing the design and its planned tests.
* **Fix first:**
  * REV-054: "active route" does not match when the economy ships goods. Four reviewers found this independently. It corrects a fact that REV-007 relied on.
  * REV-060: the listed assault rules accept a sea hex, so a validated action can fail when executed.
  * REV-056: reconciliation after a winning capture works only inside the session closure that made the capture.
  * REV-057: the convoy report shows a raider's position, although §2.8 says nothing is revealed.
* **Decisions needed:** REV-054, REV-055 and REV-059 each have more than one workable fix. The options are listed under each finding.
* **Settled decisions:** no finding asks to reverse one. REV-054, REV-056 and REV-057 report that the design or code does not meet a condition that REV-007, REV-011, and REV-022 with REV-033 rely on, so they are new findings.
* **Fast-Pass:** 🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module).
* **Blind review:** all seven reviewers were told not to open the four excluded decision and progress files. None reported opening one.
* **Context:** `architecture_triage_log.md` does not exist. Findings were checked against `architecture_brief.md` and `review_triage_log.md`.

### Table 1: Macro Architecture Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-054 | 🟡 Major | Zoom-Out, Boundary, Codebase Details, Implementation Readiness | **§2.1, §2.3.2, §2.8**: A route whose port has been captured ships nothing, but the design still calls it active and lets players pay and fight over it. | Add the economy's two port-access conditions to "active route", or remove the claim that the definitions match. | ACCEPTED | [OVERRIDE_CONTRADICTION] Extends the REV-007 rule. A route is active when all four hold: sender and receiver are distinct powers that have not capitulated; they are friendly to each other; the origin port's owner is friendly to the sender; the destination port's owner is friendly to the receiver. This is exactly when economy_and_production ships goods, and hex ownership is public. SetConvoyMission raid or escort on an inactive route is rejected: BelligerentRequired when the two powers are not friendly, otherwise InvalidTarget. Add a test where a captured port makes the route inactive. |
| REV-055 | 🟡 Major | Zoom-Out | **§2.2.2, §2.2.3, G-8, INV-8**: When a major power capitulates, missions held by its minor nations' forces never expire and keep working for free. | Clear that power's missions around its capitulation, and test it with a minor nation's wing and raider. | ACCEPTED (MODIFIED) | [OVERRIDE_CONTRADICTION] Extends REV-010 and REV-028. expire_power_missions accepts any existing major power, capitulated or not, and clears missions held by forces of that power and of every minor nation it controls, capitulated or not. turn_engine calls it at the power's turn start and also right after a NationCapitulated event for a major power. In addition, every rule in this cut that collects standing forces (interceptors, air escorts, CAS wings, bombarding Task Forces, raiders, convoy escorts, patrol wings) skips forces whose nation is unspawned or capitulated. Test it with a minor nation's wing and raider. |
| REV-056 | 🟡 Major | Boundary, Hostile Critic | **§2.2.2, §2.2.3, G-7**: The design does not say reconciliation must run in the same session closure as the capture, and after a victory no later closure is accepted. | Require reconciliation inside the closure that produced `HexCaptured`, and return its events from that closure. | ACCEPTED | In 2.2.3: turn_engine calls reconcile_captured_facility inside the same session closure that produced HexCaptured, after all ownership changes of that step, and returns its events from that closure. No later closure is accepted after a victory. |
| REV-057 | 🟡 Major | Hostile Critic | **§2.3.4, §2.8, INV-2**: The convoy report shows the escorting side the first raider's hex and identifier, although §2.8 says the engagement reveals no hexes. | Keep the report hex from REV-022, correct the claim in §2.8, and record the disclosure as accepted. | ACCEPTED (MODIFIED) | Keep the report hex. Correct 2.8: a convoy engagement adds no hex to either side's visibility, but its report tells both sides the hex and identifier of the first raiding Task Force. This is intended: escorts that were attacked know where. |
| REV-058 | 🟡 Major | Comprehension | **§2.7.4**: Shore bombardment points can go below zero, which would penalize the attacker, but only when air support is also present. | State that points never go below zero, or say that the penalty is intended and when it applies. | ACCEPTED | Bombardment points never go below 0. |
| REV-059 | 🟡 Major | Comprehension, Implementation Readiness | **§2.7.4, §2.8**: The convoy and bombardment formulas do not say where fractions are rounded, so two correct builds can give different results and hashes. | Write the divisor into both formulas and name one rounding point. | ACCEPTED | One rule for both formulas: keep all sums and products undivided in u128 and floor once at the end. Bombardment bonus = floor(BOMBARDMENT_ATTACK_BPS_PER_POINT x max(0, sum(surface_attack x hp_bps) - coastal_battery_total x 10_000) / 10_000), then the cap. With R = sum(stat x bps) for raiders and E likewise for convoy escorts, interdiction = floor(CONVOY_INTERDICTION_BPS_PER_POINT x R x R / ((R + E) x 10_000)), then the cap. Each defense penalty is the capped attack bonus halved and floored. |
| REV-060 | 🟡 Major | Codebase Details | **§2.3.2, §2.6, G-1**: The assault rules never require a land target, so a sea hex passes validation and then fails during execution. | Add a land check with `InvalidTerrain` to the assault and disembark rows, and a sea-target test. | ACCEPTED | AmphibiousAssault and DisembarkGroundUnit require a land target, otherwise InvalidTerrain. Add a sea-target test. |
| REV-061 | 🟡 Major | Codebase Details | **§2.6**: A dug-in unit keeps its entrenchment when it embarks and lands elsewhere, which gives it an unearned defense bonus. | State that embarking resets entrenchment to `0`, and add a test. | ACCEPTED | Embarking resets entrenchment to 0. Add a test. |
| REV-062 | 🟢 Nit | Boundary, Hostile Critic | **§3.2**: The design gives cleanup of a capitulated nation's Task Forces to `turn_engine`, but the `campaign_and_events` design already does it. | Name `campaign_and_events` (`evaluate_capitulations`) as the owner. | ACCEPTED | Name campaign_and_events (evaluate_capitulations) as the owner of removing a capitulated nation's forces. |
| REV-063 | 🟢 Nit | Boundary | **§2.2.2, §2.3.1**: `prepare_ground_attack_support` receives only a target hex, so it cannot make the attacker and fuel checks that rule 1 promises. | State that the caller must already have validated the same `AttackHex` action. | ACCEPTED | State that the caller has already validated the same AttackHex action; this function checks only its own preconditions. |
| REV-064 | 🟢 Nit | Boundary | **§2.2.1, §2.2.2**: The design does not say which functions take player input, or that `NavalAirOutcome` holds unfiltered hidden information. | Add two sentences on trusted callers and on filtering through `FowSession`. | ACCEPTED | Two sentences: only the validator takes untrusted player input, every other entry point is for trusted engine code; NavalAirOutcome holds unfiltered information and reaches players only through FowSession. |
| REV-065 | 🟢 Nit | Comprehension | **§2.2.3**: The `AttackHex` row does not say that the closure must return the support events and reports together with the attack's. | State that the closure returns both outcomes joined. | ACCEPTED | The AttackHex closure returns the support outcome's events and reports first, then the attack's. |
| REV-066 | 🟢 Nit | Hostile Critic | **§2.2.3, §2.3.1, INV-3**: Nothing tells the caller what to do after an internal fault has already committed losses, which leaves cached views out of date. | State that such an error ends the session, and the caller must stop or reload a checkpoint. | ACCEPTED | An internal fault after the first commit ends the session: the caller stops the match or reloads a checkpoint and does not continue. |
| REV-067 | 🟢 Nit | Zoom-Out, Hostile Critic | **§2.7.3, §3.3**: Interdiction slows every side that enters the hex, including the side that caused it. | Record this in §3.3 as an accepted v1 consequence. | ACCEPTED | Add a 3.3 row: air_interdiction has no owner, so it also slows the side that caused it. Accepted for v1. |
| REV-068 | 🟢 Nit | Zoom-Out | **§1.1, §2.5, §3.3**: AI commanders always close to distance 1 before attacking, so they never use the longer carrier strike range. | Add a §3.3 row that defers long-range carrier strikes through `tactical_executor`. | ACCEPTED | Add a 3.3 row: AI commanders do not use carrier range until tactical_executor plans for it; human players can. |
| REV-069 | 🟢 Nit | Zoom-Out | **§2.2.4**: `BASE_EXCHANGE_LOSS_BPS` has the same name and value as a public constant in `ground_and_supply`. | Reuse the existing constant, or rename this one if it should be tuned separately. | ACCEPTED (MODIFIED) | Rename this cut's constant to BASE_ENGAGEMENT_LOSS_BPS because it is tuned separately from ground combat. |
| REV-070 | 🟢 Nit | Hostile Critic | **§2.2.3, §2.8, §3.3**: Convoys resolve after the last power's turn, so Axis raiders count at once while Allied raiders must first survive an Axis half. | Record the asymmetry in §3.3 and correct the stated reason in §2.2.3. | ACCEPTED | Add a 3.3 row: convoys resolve once per round, so Axis missions count sooner after they are ordered than Allied ones. Correct the reason given in 2.2.3 to: every power has had one turn to set or contest missions. |
| REV-071 | 🟢 Nit | Hostile Critic | **§2.7.2, §2.7.4, §3.3**: An attacker can fly many cheap sorties to wear down defending fighters, which must fight every time and gain experience each time. | State in §3.3 that interceptions are uncapped in v1, and test several sorties against one interceptor. | ACCEPTED | Add a 3.3 row: interceptions per turn are not capped in v1. Add a test with several sorties against one interceptor. |
| REV-072 | 🟢 Nit | Comprehension | **§2.6 outcome 3**: The design does not say whether fuel is spent when an unseen neutral or friendly unit stops a landing. | Add one sentence that settles it. | ACCEPTED | The assault's fuel is spent in every outcome. |
| REV-073 | 🟢 Nit | Comprehension, Implementation Readiness | **§2.2.4, §2.7.2, §2.7.3**: It is unclear whether ships that survive a patrol strike gain experience. | Add one sentence that settles it. | ACCEPTED | Ships that survive a patrol strike gain ENGAGEMENT_XP_GAIN once, like the surviving wing. |
| REV-074 | 🟢 Nit | Comprehension | **§2.9**: The design does not say whether hostile Task Forces block a ship's escape route, which can decide whether the ship survives. | Add one sentence that settles it. | ACCEPTED | Hostile Task Forces do not block an evacuating ship in v1. |
| REV-075 | 🟢 Nit | Comprehension | **§2.2.2**: `prepare_ground_attack_support` sounds read-only but commits losses, while `prepare_*` in the neighboring crate means planning only. | Rename it, for example to `resolve_ground_attack_support`, or note in §2.2.2 that it commits losses. | ACCEPTED | Rename prepare_ground_attack_support to resolve_ground_attack_support everywhere, including 4.1. |

#### REV-054: "Active route" does not match when the economy ships goods

* **Scope**: §2.1 "Active route" (line 85), §2.3.2 `SetConvoyMission` (line 191), §2.8 (line 323). Related settled decision: REV-007.
* **What's Wrong**:
  * The design says a route is active when sender and receiver are friendly, "which is when `economy_and_production` ships goods". REV-007 accepted the definition on that basis.
  * The code asks for more. `check_convoy_route_eligibility` in `crates/economy_and_production/src/convoys.rs` also requires the origin port to be owned and accessible to the sender, and the destination port to be owned and accessible to the receiver.
  * Once either port is captured, the route ships nothing. This design still accepts paid raid and escort missions there, sinks ships in engagements and writes a non-zero interdiction value.
* **How to Fix**: Keep REV-007's rule that an inactive route gets no engagement and interdiction `0`. Then choose one:
  * (a) Add both port conditions to the definition, and use it in the validator and in `resolve_convoy_operations`. Three reviewers prefer this. Hex ownership is public in `ValidationView`, so it leaks nothing. The eligibility function is private, so restate the rule instead of adding a dependency. Record this as an amendment to REV-007.
  * (b) Keep the current definition, remove the claim that it matches the economy, and state the consequence in §3.3. The codebase-details reviewer prefers correcting the sentence unless an exact match was intended.
  * With either choice, add a captured-port route to the convoy tests in §4.3.1.

#### REV-055: Missions of a capitulated power's minor nations never end

* **Scope**: §2.2.2 `expire_power_missions` (lines 109 and 121), §2.2.3 (line 131), G-8, INV-8.
* **What's Wrong**:
  * `expire_power_missions` runs only at the start of a power's own turn and rejects a capitulated power. A capitulated power never gets another turn.
  * In `sim_core`, capitulation marks only the named nation. Minor nations it controls stay active and still count as hostile to the enemy.
  * Their fighters keep intercepting, their support wings keep helping allies, and their raiders and escorts keep working every round. They pay no fuel, and no call can clear them.
* **How to Fix**:
  * The reviewer proposes a new row in §2.2.3: `turn_engine` calls `expire_power_missions(power)` once, immediately before a major power's capitulation is committed. This keeps the precondition from REV-010.
  * **Check before choosing:** REV-062 says `campaign_and_events` processes capitulations inside `evaluate_capitulations`. If `turn_engine` cannot act before that function commits, let `expire_power_missions` accept a capitulated power and call it straight afterwards. That would amend REV-010.
  * Add a test in which a major power capitulates while a minor nation it controls has an Air Superiority wing and a raider assigned.

#### REV-056: Reconciliation must run in the same closure as the capture

* **Scope**: §2.2.2 post-victory table (line 123), §2.2.3 `HexCaptured` row (line 133), G-7. Related settled decision: REV-011.
* **What's Wrong**:
  * The `AttackHex` row requires one `FowSession` closure. The `HexCaptured` row says only "before invariant checks".
  * `mutate_world`, `execute_action` and `complete_turn` all refuse to run once a victor is set. If `turn_engine` reconciles in a later call, a winning capture still leaves ships in a hostile port. That is the outcome REV-011 was meant to prevent.
  * `mutate_world` also discards the active side's filtered output, so the acting player would not see `FacilityReconciled` in the action's result.
  * Between the two calls, views and hashes could be read while ships and wings sit in a hostile base.
* **How to Fix**:
  * In §2.2.3, require reconciliation inside the closure that produced the `HexCaptured` event. This applies to `MoveUnit`, `AttackHex`, `AmphibiousAssault` and campaign transfers. Its events are added to that closure's return value.
  * State that "Works" after a victor means later in the closure that declared the victor.
  * Add a test in which a capture and a victory happen in one closure.
* **Severity**: Boundary rated this Major and Hostile Critic rated it Nit. The higher rating applies.

#### REV-057: Convoy reports give away the first raider's position

* **Scope**: §2.3.4 report table (line 218), §2.8 step 2 (line 328), INV-2 (line 352). Related settled decisions: REV-022 and REV-033.
* **What's Wrong**:
  * §2.8 says the engagement reveals no hexes. §2.3.4 sets the report hex to the first raiding Task Force's position.
  * `filter_combat_report_for_side` in `crates/fog_of_war/src/events.rs` copies the report hex to both sides without a visibility check. It also keeps any enemy participant located at that hex.
  * The escorting side therefore always learns the exact position and identifier of one raider, even if it never spotted it. Raiders do not learn where unseen escorts are.
  * A test written from §2.8 would fail, or the leak would ship unnoticed.
* **How to Fix**:
  * Keep the hex chosen in REV-022. In §2.8, say that no transient reveal is written, but the report shows the escort side the first raider's hex and identifier.
  * Record this as an accepted disclosure in INV-2 or §3.3.
  * Add a test of what each side's filtered convoy report contains.

#### REV-058: Shore bombardment can turn into a penalty

* **Scope**: §2.7.4 (lines 315 and 317).
* **What's Wrong**:
  * Points are the ships' total "less the coastal battery total", with no lower limit. A strong battery gives a negative attack bonus.
  * `ground_and_supply` accepts values down to `-5_000`, so the attacker would really be penalized.
  * Support is set only "if either bonus is above zero". The penalty would therefore apply when air support is present and disappear when it is not.
  * With unsigned arithmetic, the same case could fail with `IntegerOverflow`.
* **How to Fix**: State `points = max(0, ship sum − battery total)`. If a penalty is intended, say so and say whether it applies without air support.

#### REV-059: Convoy and bombardment rounding is not defined

* **Scope**: §2.7.4 bombardment points (line 315), §2.8 steps 3 and 4 (lines 329–330).
* **What's Wrong**:
  * §2.3.3 and `yield` say exactly where rounding happens. These two formulas do not, and §2.8 does not show the division by `10_000`.
  * Convoy example: a lone raider with attack 3 at `6_000` bps gives `100` bps of interdiction if `raid` is rounded first, and `180` if it is not.
  * Bombardment example: two ships with attack 5 at `5_000` bps give 4 or 5 points.
* **How to Fix**: Show `hp_bps`, `strength_bps` and the divisor in both formulas, and name one rounding point.
  * **Trade-off between reviewers:** Comprehension suggests one rounding at the very end: `100 × raid_bps² ÷ ((raid_bps + escort_bps) × 10_000)`. Implementation Readiness suggests rounding once per total. The first keeps more precision for small forces.
* **Severity**: Comprehension rated this Major and Implementation Readiness rated it Nit. The higher rating applies.

#### REV-060: An assault on a sea hex passes validation

* **Scope**: §2.3.2 `DisembarkGroundUnit` and `AmphibiousAssault` rows (lines 189–190), §2.6 outcome 2 (line 268), G-1.
* **What's Wrong**:
  * The common checks say "terrain fits", but the assault row names no terrain. It accepts a target that is "hostile or unowned".
  * Sea hexes never have an owner, so an adjacent sea hex meets every listed rule.
  * §2.6 then treats it as an empty hex to capture. `disembark_ground_unit` and `capture_land_hex` both reject sea hexes, so a validated action fails. Anything already committed is not rolled back.
  * The disembark row rejects a sea hex only indirectly, through the owner check, and with the wrong code.
* **How to Fix**: Add "the target is land (`InvalidTerrain`)" to both rows. A direct call returns `PreconditionFailed`. Add a test with a sea target.

#### REV-061: Entrenchment travels across the sea

* **Scope**: §2.6 `EmbarkGroundUnit` and `DisembarkGroundUnit` (lines 259–260), outcome 2 (line 268).
* **What's Wrong**:
  * §2.6 resets only movement points and `has_acted`. The `sim_core` embark and disembark functions leave entrenchment unchanged.
  * `ground_and_supply` clears entrenchment when a unit moves or advances ashore after an assault.
  * A dug-in unit could therefore land on a friendly coast or an empty hostile hex still entrenched. That is worth `+1_000` bps of defense per level, up to 4 levels.
* **How to Fix**: State that embarking sets entrenchment to `0`. Add a test that an entrenched unit lands with entrenchment `0`. REV-076 covers the order of calls.

#### REV-062: The wrong cut is named for capitulation cleanup

* **Scope**: §3.2, second bullet (line 376).
* **What's Wrong**: The bullet assigns this work to `turn_engine` under RSK-133. Section 2.3.4 of the `campaign_and_events` design says `evaluate_capitulations` already destroys the nation's Task Forces, docked ships and air wings, and supersedes RSK-133 for Task Forces. A `turn_engine` author could build the cleanup twice.
* **How to Fix**: Name `campaign_and_events` as the owner, and say this cut only reconciles other nations' ships and wings at transferred bases. The capitulated-owner rule in §2.9 can stay as a safety net.

#### REV-063: The support function cannot check the attacker

* **Scope**: §2.2.2 precondition row (line 118), §2.3.1 rule 1 (line 172).
* **What's Wrong**: Rule 1 says every public combat precondition and the fuel cost are checked before support commits. For `AttackHex`, the function knows only `target_hex`. The guarantee depends on the caller validating first, and the precondition table does not say so.
* **How to Fix**: State who checks what. This crate checks `AmphibiousAssault`. For `AttackHex`, the caller must already have validated the same action. The signature does not change.

#### REV-064: Trusted callers and unfiltered output are not labelled

* **Scope**: §2.2.1 `NavalAirOutcome` (line 97), §2.2.2.
* **What's Wrong**: Only `NavalAirAction` comes from players and AI commanders, but the design does not say the other functions are for engine code only. It also does not say that `NavalAirOutcome` contains positions and identifiers of hidden forces. A later host could forward it to a player or an AI prompt.
* **How to Fix**: Add two sentences to §2.2. Only `execute_naval_air_action` takes player-supplied input. `NavalAirOutcome` is for the host only and reaches players only through `FowSession` filtering.

#### REV-065: Support results could be dropped

* **Scope**: §2.2.3 `AttackHex` row (line 132).
* **What's Wrong**: The row lists the order of calls but does not say that the closure must return the support events and reports as well as the attack's. A caller could return only the attack's result.
* **How to Fix**: State that the closure returns both outcomes joined, support first.

#### REV-066: No rule for a fault after losses are committed

* **Scope**: §2.2.3, §2.3.1 rule 1 (line 172), INV-3 (line 353). Related settled decision: REV-001.
* **What's Wrong**: REV-001 accepts that support losses are not undone after an internal fault. When the closure returns an error, `FowSession::execute_action` exits before it refreshes its caches. The world has changed, the views are out of date and the action counts as failed. A replay would no longer match.
* **How to Fix**: Keep REV-001 and add one sentence: an error after the first commit is fatal to the session, and the caller must stop or reload from a checkpoint.

#### REV-067: Interdiction slows the side that caused it

* **Scope**: §2.7.3 Interdiction (line 304), §2.2.3 (line 130), §3.3.
* **What's Wrong**: `ground_and_supply` adds 1 movement point for any side entering a hex with interdiction of `50` or more. A power that interdicts and then attacks the same area slows its own troops. AI commanders run air missions before ground moves, so this will happen to them.
* **How to Fix**: Add a §3.3 row accepting this for v1 and advising players to interdict behind the front. INV-9 rules out changing the upstream cost.

#### REV-068: AI commanders do not use the carrier range

* **Scope**: §1.1 (line 17), §2.2.4 `CARRIER_STRIKE_RANGE_HEXES` (line 155), §2.5 (line 248).
* **What's Wrong**: `tactical_executor` always sails to distance 1 before a naval strike. The 2 to 3 hex carrier rule therefore works only for directly issued actions.
* **How to Fix**: Keep the rule and add a §3.3 row that defers long-range carrier strikes through `tactical_executor`.

#### REV-069: Two public constants share a name

* **Scope**: §2.2.4 `BASE_EXCHANGE_LOSS_BPS` (line 151).
* **What's Wrong**: `ground_and_supply` already exports a constant with this name and value. `turn_engine` imports both crates, so the name is ambiguous there, and the two values can drift apart.
* **How to Fix**: Reuse the existing constant. If this one should be tuned separately, rename it, for example to `NAVAL_AIR_BASE_LOSS_BPS`.

#### REV-070: Convoy timing favors the side that moves second

* **Scope**: §2.2.3 (lines 129 and 131), §2.8, §3.3.
* **What's Wrong**: The Allies always move before the Axis, and convoys resolve after the last power's turn. Allied raiders and escorts face a full Axis half before they count. Axis raiders count at once, so the Allies can answer only with escorts placed in advance. The stated reason, "A mission lasts through the opponent's reply", does not hold for the convoy effect of an Axis raid.
* **How to Fix**: Record the asymmetry in §3.3 as an accepted v1 consequence so scenarios can allow for it, and narrow the reason given in §2.2.3.

#### REV-071: The attacker decides how often defending fighters fight

* **Scope**: §2.7.2 step 2 (line 288) and experience rule (line 294), §2.7.4, §3.3.
* **What's Wrong**:
  * Every sortie triggers a full exchange with all covering interceptors, which cannot decline. Friendly escorts also rejoin each time for free.
  * Many cheap sorties can wear down a defender in one half. Each interceptor loses at least `100` bps per exchange if the attackers have any `air_attack`.
  * Each survivor gains `250` experience per exchange, so eight exchanges raise a wing by one tier.
* **How to Fix**: State in §3.3 that interceptions per turn are uncapped in v1 and that this is intended. A cap would need new stored state, which INV-9 excludes. Add a test with several sorties against one interceptor.

#### REV-072: Fuel for a stopped landing is not stated

* **Scope**: §2.6 outcome 3 (line 269).
* **What's Wrong**: When an unseen non-hostile unit stops the landing, the text covers movement points, readiness and the reveal, but not fuel.
* **How to Fix**: Add one sentence saying whether the assault's fuel is still spent.

#### REV-073: Experience for ships struck by a patrol is unclear

* **Scope**: §2.2.4 `ENGAGEMENT_XP_GAIN` (line 154), §2.7.2 (line 294), §2.7.3 Patrol row (line 306).
* **What's Wrong**: §2.2.4 gives experience to every survivor of a two-sided engagement. §2.7.2 gives it to "survivors of steps 2 and 3". Ships fire in step 3 but take losses in step 4, so the text does not settle whether they gain it. The answer changes saved state.
* **How to Fix**: Add one sentence saying whether surviving ships in a patrol strike gain `ENGAGEMENT_XP_GAIN`.

#### REV-074: Blocked escape routes are not addressed

* **Scope**: §2.9 ship row (line 340).
* **What's Wrong**: "Reachable through the fewest sea hexes" does not say whether a hostile Task Force blocks the path. That can decide whether a ship is relocated or destroyed.
* **How to Fix**: Add one sentence saying whether hostile Task Forces block evacuation.

#### REV-075: A function name suggests it changes nothing

* **Scope**: §2.2.2 (line 106).
* **What's Wrong**: The function resolves air combat and commits damage. In `ground_and_supply`, `prepare_ground_combat` is the read-only planning step.
* **How to Fix**: Rename it, for example to `resolve_ground_attack_support`, or note in §2.2.2 that it commits losses. A rename also affects §2.2.3, §2.3.1, §2.7.4 and §4.1.

### Table 2: Implementation Deferrals ([DEFERRED_TO_IMPLEMENTATION])

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-076 | 🟢 Nit | Codebase Details | **§2.6**: `sim_core` refuses to change entrenchment on a unit that is already embarked, so the order of calls matters. | [DEFERRED_TO_IMPLEMENTATION] Call `entrench_ground_unit` with level `0` before `embark_ground_unit`. | [DEFERRED_TO_IMPLEMENTATION] | Set entrenchment to 0 before embarking. |

#### REV-076: Entrenchment must be cleared before embarking

* **Scope**: §2.6 `EmbarkGroundUnit` (line 259). Applies only if REV-061 is accepted.
* **What's Wrong**: The `sim_core` entrenchment function rejects embarked units. Calling it after `embark_ground_unit` would fail with part of the action already committed.
* **How to Fix**: Set entrenchment to `0` first, then embark the unit.

### Table 3: Relitigation Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |

No finding asked to reverse a settled decision or a stated non-goal.

### Table 4: Minor Formatting & Mechanical Quality

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-077 | 🟢 Nit | Comprehension | **§2.1, §2.2.2, §2.3.1, §2.3.2**: "Active" and "friendly" are each used with more than one meaning, and "active nation" is never defined. | Define "active nation" and reword the two unclear uses. | ACCEPTED | Define active nation (spawned and not capitulated) and reword the unclear uses. |
| REV-078 | 🟢 Nit | Comprehension | **§2.3.3, §2.4, §2.7.3**: `draw_bps`, two damage caps and a Task Force's full movement points are used without a definition. | Add one line for each. | ACCEPTED | One line each: draw_bps gives 0 to 9_999; MAX_AIR_INTERDICTION and MAX_INFRA_DAMAGE are 100 and come from ground_and_supply; full movement points equal the slowest ship's speed_knots. |
| REV-079 | 🟢 Nit | Comprehension | **§1.1, §2.3.2, §2.6**: Three sentences can be misread. | Apply the three rewordings listed below. | ACCEPTED | Apply the three rewordings from the report. |
| REV-080 | 🟢 Nit | Conciseness | **§2.3.2, §2.7.2, §2.7.3, §2.8**: The `clear` exemption and the rule for patrols taking ship fire are each stated twice. | Keep each rule in one place. | ACCEPTED | Keep each rule in one place. |
| REV-081 | 🟢 Nit | Conciseness | **§2.2.2, §2.3.1**: The precondition table and rule 2 repeat the victor and failure rules. | Shorten two table cells and rule 2 without dropping a rule. | ACCEPTED | Shorten without dropping a rule. |
| REV-082 | 🟢 Nit | Conciseness | **§4.3.1 item 1**: About a dozen test areas run together in one paragraph, so a missing case is hard to spot. | Keep every case and list them as sub-bullets. | ACCEPTED | List every test case as sub-bullets. |

#### REV-077: Two words carry several meanings

* **Scope**: §2.1 Terms (lines 75–79), §2.2.2 (line 110), §2.3.1 rule 2 (line 173), §2.3.2 (line 180).
* **What's Wrong**:
  * "Active" describes the power whose turn it is, a nation that has not capitulated, and a route that ships goods. Rule 2 even rejects "an inactive active power".
  * `expire_air_interdiction` depends on "active nation", which is not defined.
  * "Visible as friendly" in §2.3.2 seems to mean own-side visibility, not the defined term "Friendly".
* **How to Fix**: Define "active nation" as spawned and not capitulated. Change rule 2 to "a capitulated or unspawned active power". Say what "visible as friendly" means. Edit rule 2 together with REV-081.

#### REV-078: Some values are used without a definition

* **Scope**: §2.3.3 (line 204), §2.4 (line 228), §2.7.3 (lines 304–305).
* **What's Wrong**: `draw_bps` is not explained. `MAX_AIR_INTERDICTION` and `MAX_INFRA_DAMAGE` have no named owner. The text never says that full movement points equal the slowest ship's speed.
* **How to Fix**: Add one line each. `draw_bps` is the stream's uniform draw in `0..10_000`. The two caps come from `ground_and_supply` and are `100`. Full movement points equal the slowest effective `speed_knots`.

#### REV-079: Three sentences can be misread

* **Scope**: §1.1 item 4 (line 22), §2.3.2 `SetConvoyMission` (line 191), §2.6 (line 265).
* **What's Wrong**:
  * §1.1 reads as if a wing can rebase and fly in the same turn, which §2.7.1 rules out.
  * The convoy row splits one condition around two error codes.
  * "With the assaulting Task Force counted as a bombarding one" suggests a special rule, although that Task Force already qualifies.
* **How to Fix**:
  * §1.1: "rebase it, or give it one mission".
  * Convoy row: "in a hex that has a sea zone (`InvalidTerrain`), and that zone is on the route (`InvalidTarget`)".
  * §2.6: remove the clause, or say what it changes.

#### REV-080: Two rules are stated twice

* **Scope**: §2.3.2 (line 180), §2.7.2 step 3 (line 289), §2.7.3 Patrol row (line 306), §2.8 (line 321).
* **What's Wrong**: §2.8 repeats the `AlreadyActed` exemption from §2.3.2. The rule for when a patrol takes ship fire appears in both §2.7.2 and §2.7.3.
* **How to Fix**: In §2.8, write "`clear` removes the mission, costs nothing, refunds nothing and leaves readiness unchanged." In step 3, remove "and none for its sweep", and keep the `anti_air` source and the ordering exception.

#### REV-081: The precondition table repeats nearby rules

* **Scope**: §2.2.2 (lines 113–123), §2.3.1 rule 2 (line 173).
* **What's Wrong**: The `resolve_convoy_operations` row states the victor rule twice. Rule 2 repeats the finished-match rejection and the "`PreconditionFailed` with no mutation" sentence. The `expire_air_interdiction` row uses a sentence to say there is no check.
* **How to Fix**: Use "None beyond the victor column" and "None (type-guaranteed)" in the two cells. Shorten rule 2 to the capitulated or unspawned power and the validator's non-hidden rules.

#### REV-082: The test list is hard to scan

* **Scope**: §4.3.1 item 1 (line 443).
* **What's Wrong**: Coverage areas and specific cases are packed into a few long sentences.
* **How to Fix**: Change the formatting only. List the coverage areas and the specific cases as sub-bullets, and keep every case.

### Clean Architectural Passes

* 🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module).
* **Architecture and scope (Zoom-Out):** the design is feasible, and no layer is worth removing. It uses no external API or service. The reviewer found no reason to change the pinned toolchain.
* **Boundaries (Boundary):** archetype and dependencies match the brief, with no cycles. Every capability the brief gives this cut is covered or deferred. There are no secrets, prompts or agents.
* **Codebase grounding (Codebase Details):** no missing symbols or broken signatures among those checked. The `action_seq` contract does not advance the counter twice.
* **Robustness (Hostile Critic):** no repeated random-number keys and no division by zero. Owner checks leak nothing, splitting a move saves no fuel, and repeated reconciliation is harmless.
* **Implementation readiness (Implementation Readiness):** every deliverable has a row, all goals and invariants map to a test tier, and the offline commands are concrete. `Eval Scope: None` is correct.
* **Comprehension (Comprehension):** no contradiction with a settled decision. The crate shows no messages to people directly.
* **Conciseness (Conciseness):** no Blocker or Major defects, and no sample code.
