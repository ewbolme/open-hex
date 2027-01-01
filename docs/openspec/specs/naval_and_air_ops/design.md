---
sdd_cut_archetype: module
sdd_spec_id: SPEC-naval_and_air_ops
sdd_level: COMPONENT
sdd_implements: naval_and_air_ops
sdd_impl_status: VERIFIED
---

# `naval_and_air_ops` Technical Design Specification

## 1. Overview, Problem Statement & Measurable Goals

### 1.1 Overview

`naval_and_air_ops` is the rules crate for everything that sails or flies in Open-Hex. It validates and executes the ten `NavalAirAction` variants, supplies the air and naval support used by ground attacks, and exposes the between-turn functions that `turn_engine` (Cut 11) calls at named points.

A player or AI commander can:

1. sail docked ships out as a Task Force, move it, fight with it, and dock it again;
2. load a ground unit onto transports, carry it, and land it on a friendly or hostile coast;
3. assign a Task Force to raid or escort a convoy route;
4. each turn, rebase an air wing to another airfield, or give it one mission: Air Superiority, Close Air Support (CAS), Interdiction, Strategic Bombing, or Recon/Naval Patrol.

### 1.2 Problem Statement

`sim_core` can store ships, Task Forces, air wings and convoy missions, `fog_of_war` can filter their reports, and `economy_and_production` reads convoy interdiction. Nothing yet decides what those forces may do or what happens when they fight. `fog_of_war::testkit::ReferenceEngine` moves counters without combat, fuel or weather, and it is test support only.

Resolves RSK-014, RSK-042, RSK-011.

### 1.3 Measurable Goals

| ID | Goal |
| :--- | :--- |
| **G-1** | All ten `NavalAirAction` variants validate from `ValidationView` and `StaticScenario` only, and every action that passes validation executes without an error caused by hidden state. |
| **G-2** | Task Forces assemble, sail, stack with friendly Task Forces, spend fuel and movement points, and disband. A move into a hex holding hostile Task Forces halts before it and starts a meeting engagement; meeting a neutral Task Force never causes combat. |
| **G-3** | Surface, submarine and carrier combat resolves simultaneously and deterministically, including ship losses, loss of embarked ground units, experience and per-side combat reports. |
| **G-4** | Ground units embark, disembark and assault from the sea under capacity, weather and access rules, reusing `ground_and_supply`'s combat and capture functions. |
| **G-5** | Each air mission resolves in one fixed order (weather, interception, ground or ship fire, effect), skipping steps that do not apply, and produces its effect from the strength that survives. The one exception is that a patrol reveals its sector before taking ship fire. |
| **G-6** | Convoy raiders, escorts and patrols produce `convoy_interdiction_bps` for every route, with losses where raiders and escorts meet. |
| **G-7** | When a port or airfield changes hands, every docked ship and stationed air wing that can no longer stay is relocated or destroyed exactly once. |
| **G-8** | No temporary naval or air value, including air and convoy missions, outlives its reset point (INV-8). |
| **G-9** | Native and `wasm32-unknown-unknown` builds produce identical state hashes (INV-1). |

---

## 2. Architecture, Interfaces, Rules & Invariants

### 2.1 High-Level Architecture

```mermaid
flowchart TD
    ACT[NavalAirAction] --> VAL[NavalAirActionValidator]
    VAL --> EXE[execute_naval_air_action]
    EXE --> NAV[Naval movement and combat]
    EXE --> AMP[Embark, disembark, assault]
    EXE --> AIR[Air missions]
    NAV --> KER[Shared exchange kernel]
    AIR --> KER
    AMP --> GAS[ground_and_supply combat and capture]
    TE[turn_engine] --> SUP[Ground attack support]
    TE --> CON[Convoy operations]
    TE --> REC[Facility reconciliation]
    TE --> RES[Turn resets]
    SUP --> AIR
    CON --> KER
    AMP --> SUP
```

The crate depends on `sim_core`, `fog_of_war`, `ground_and_supply` and `thiserror`. It adds no wire type, is added to the root `Cargo.toml` `members` and `default-members`, and otherwise leaves upstream untouched (INV-9). It uses the same panic-free lint header as `ground_and_supply`.

**Terms used below**

| Term | Meaning |
| :--- | :--- |
| Active power | `world.active_power()`, the Major Power whose turn it is. |
| Active nation | A nation that is spawned and not capitulated. |
| Controlled | The entity's owner nation is the active power itself or an active minor nation it controls. |
| Hostile | `can_attack_or_raid(power, owner)` is `true`: both are belligerent active nations on different sides. |
| Friendly | `can_share_friendly_access(power, owner)` is `true`. |
| Neutral | Neither hostile nor friendly. This includes a pre-war power on the same side. |
| Storm | The hex's weather zone is `RoughSeasStorm` or `SnowBlizzard`. |
| Fleet | All Task Forces of one side taking part in one engagement. |
| Full strength | `hp_bps` or `strength_bps` of `10_000`. |
| Readiness | A force's movement points and `has_acted`. `turn_engine` refills it through `sim_core`; a Task Force's full movement points equal its slowest ship's `speed_knots`. |
| Sector | Every hex within `radius_hexes` of an air mission's target. |
| Active route | A convoy route whose sender and receiver are distinct powers that have not capitulated and are friendly to each other, whose origin port's owner is friendly to the sender and whose destination port's owner is friendly to the receiver. This is exactly when `economy_and_production` ships goods. |
| Escort | A convoy escort is a Task Force or patrol wing protecting a route and pays fuel for its mission. An air escort is an Air Superiority wing covering a sortie and pays nothing. |

RSK and CINV identifiers are defined in `architecture_brief.md`.

### 2.2 Public Rust API

Only the validator takes untrusted player input; every other entry point is for trusted engine code. `NavalAirOutcome` holds unfiltered information and reaches players only through `FowSession`.

#### 2.2.1 Types

| Type | Shape and meaning |
| :--- | :--- |
| `NavalAirActionValidator` | Unit struct implementing `fog_of_war::DomainActionValidator`; mounted with `CompositeActionValidator::with_naval_air`. Returns `DomainNotSupported` for any other action domain. |
| `NavalAirOutcome` | `events: Vec<AnnotatedDomainEvent>`, `combat_reports: Vec<RawCombatReport>`; the pair `FowSession::execute_action` accepts. |
| `NavalAirErrorCode` | `PreconditionFailed`, `IntegerOverflow`, `SimCoreError`, `Fow(FowErrorCode)`, `Ground(GroundErrorCode)`. |
| `NavalAirError` | `code: NavalAirErrorCode`, `message: &'static str`. Messages are fixed text and never contain identifiers or coordinates. Converts to `FowError`: `IntegerOverflow` and `Fow(code)` keep their code, `Ground` uses `ground_and_supply`'s own conversion, and the rest become `SimCoreError`. |

#### 2.2.2 Entry points

| Function | Purpose and state changed |
| :--- | :--- |
| `execute_naval_air_action(world: &mut WorldState, action: &NavalAirAction) -> Result<NavalAirOutcome, NavalAirError>` | Executes one action for the active power (§2.4–§2.8). Never advances `action_seq`. |
| `resolve_ground_attack_support(world: &mut WorldState, target_hex: HexId) -> Result<NavalAirOutcome, NavalAirError>` | Resolves CAS sorties and shore bombardment for the active power's deliberate attack on `target_hex`, then sets or clears `combat_support` (§2.7.4). |
| `clear_ground_attack_support(world: &mut WorldState)` | Sets `combat_support` to `None`. |
| `resolve_convoy_operations(world: &mut WorldState) -> Result<NavalAirOutcome, NavalAirError>` | Fights raider/escort engagements and overwrites interdiction on every route (§2.8). |
| `expire_power_missions(world: &mut WorldState, power: &MajorPowerId) -> Result<(), NavalAirError>` | Clears every air directive and convoy mission held by forces of `power` and of every minor nation it controls, capitulated or not; leaves readiness unchanged. |
| `expire_air_interdiction(world: &mut WorldState, starting_side: PlayableSide) -> Result<(), NavalAirError>` | Sets `air_interdiction` to `0` on every land hex not owned by an active nation of `starting_side`. |
| `reconcile_captured_facility(world: &mut WorldState, hex: HexId, new_owner: &NationId) -> Result<NavalAirOutcome, NavalAirError>` | Relocates or destroys ships and wings that may not stay at `hex` (§2.9). |

A breached precondition, including a victor where the table below says Rejected, returns `PreconditionFailed` with no mutation.

| Function | Preconditions | After a victor is declared |
| :--- | :--- | :--- |
| `execute_naval_air_action` | §2.3.1 rule 2. | Rejected |
| `resolve_ground_attack_support` | `target_hex` is in bounds and land; the active power is not capitulated and is on a playable side. | Rejected |
| `clear_ground_attack_support` | None; it is infallible. | Works |
| `resolve_convoy_operations` | None beyond the victor column. | Rejected |
| `expire_power_missions` | `power` is an existing major power, capitulated or not. | Works |
| `expire_air_interdiction` | None (type-guaranteed). | Works |
| `reconcile_captured_facility` | `hex` is in bounds and land. | Works |

#### 2.2.3 `turn_engine` call contract

| Point in the turn | Call | Why there |
| :--- | :--- | :--- |
| Once per round, after the last power's turn and before `resolve_convoy_routes` | `resolve_convoy_operations` | Both sides' missions from the round are still set. |
| Start of each side's half, before supply is recomputed | `expire_air_interdiction(starting_side)` | Ends the interdiction this side inflicted last half and keeps what the enemy inflicted on it. |
| Start of each power's turn | `expire_power_missions(power)` | By then every power has had one turn to set or contest missions. |
| Right after a major power's `NationCapitulated` event, in the same closure | `expire_power_missions(power)` | A capitulated power gets no later turn. |
| Around every `GroundAction::AttackHex`, inside one `FowSession::execute_action` closure, after the attack has validated | `resolve_ground_attack_support`, then the attack, then `clear_ground_attack_support` on success or failure | Deliberate attacks only; `SurpriseEncounter` gets no support (RSK-120). |
| On every `HexCaptured` event | `reconcile_captured_facility` | Before invariant checks (RSK-011). A repeated call changes nothing. |

* **Order between turns:** `resolve_convoy_operations`, then `resolve_convoy_routes` (`economy_and_production`), then `expire_air_interdiction` for a new side half, then `run_land_turn_transition` (`ground_and_supply`), then `expire_power_missions` for the new power. `expire_air_interdiction` must precede `run_land_turn_transition` because that call recomputes supply.
* **`action_seq`:** for every `execute_naval_air_action` call, and around `AttackHex`, the caller checks `action_seq < u64::MAX` before executing and calls `world.advance_action_seq()` exactly once after success, inside the same closure. Support draws for `AttackHex` use the value before that advance. Tests follow the same rule.
* **Attack results:** the `AttackHex` closure returns the support outcome's events and reports first, then the attack's.
* **Captures:** `turn_engine` calls `reconcile_captured_facility` inside the same session closure that produced `HexCaptured`, after all ownership changes of that step, and returns its events from that closure. No later closure is accepted after a victory.

`AmphibiousAssault` does its own support setup and clearing.

#### 2.2.4 Constants

| Constant | Value | Role |
| :--- | :--- | :--- |
| `PHASE_NAVAL_COMBAT` | `SimPhaseId(400)` | Naval attacks and meeting engagements. |
| `PHASE_CONVOY_OPERATIONS` | `SimPhaseId(410)` | Raider/escort engagements. |
| `PHASE_AIR_COMBAT` | `SimPhaseId(420)` | Interception. |
| `PHASE_AIR_DEFENSE_FIRE` | `SimPhaseId(430)` | Ground and ship anti-aircraft fire. |
| `PHASE_ANTI_SHIP_STRIKE` | `SimPhaseId(440)` | Patrol strikes on ships. |
| `PHASE_AMPHIBIOUS_COMBAT` | `SimPhaseId(450)` | Passed to `resolve_ground_combat`. |
| `BASE_ENGAGEMENT_LOSS_BPS` | `2_000` | Loss when attack equals durability; tuned separately from ground combat. |
| `MIN_EXCHANGE_LOSS_BPS` / `MAX_EXCHANGE_LOSS_BPS` | `100` / `8_000` | Loss limits when the attacker has any attack value. |
| `REFERENCE_DURABILITY` | `100` | `max_hp` or `max_strength` at which armor or defense counts at face value. |
| `ENGAGEMENT_XP_GAIN` | `250` | Experience for each survivor of a two-sided engagement. |
| `CARRIER_STRIKE_RANGE_HEXES` | `3` | Furthest target for a carrier strike. |
| `MAX_AIR_DIRECTIVE_RADIUS_HEXES` | `5` | Largest accepted mission radius. |
| `FERRY_RANGE_MULTIPLIER` | `3` | Rebase distance limit as a multiple of `range_hexes`. |
| `MUD_RAIN_SORTIE_BPS` | `6_000` | Mission yield in `MudRain`. |
| `CAS_ATTACK_BPS_PER_POINT` / `MAX_CAS_ATTACK_BPS` | `100` / `5_000` | CAS attack bonus. |
| `BOMBARDMENT_ATTACK_BPS_PER_POINT` / `MAX_BOMBARDMENT_ATTACK_BPS` | `50` / `4_000` | Shore bombardment attack bonus. |
| `STRATEGIC_BOMBING_YIELD_BPS` | `5_000` | Infrastructure damage per point of `strategic_bombing`. |
| `CONVOY_INTERDICTION_BPS_PER_POINT` / `MAX_CONVOY_INTERDICTION_BPS` | `100` / `8_000` | Route interdiction. |
| `AMPHIBIOUS_ASSAULT_PENALTY_BPS` | `-3_000` | Attacker modifier for a contested landing. |
| `COASTAL_DEFENSE_BPS_PER_POINT` / `MAX_COASTAL_DEFENSE_BPS` | `100` / `4_000` | Defender modifier from coastal batteries. |
| `FACILITY_EVACUATION_LOSS_BPS` | `2_000` | Damage taken when fleeing a captured base. |
| `MAX_SHIP_EVACUATION_SEA_HEXES` | `24` | Longest escape by sea. |

`MAX_AIR_INTERDICTION` and `MAX_INFRA_DAMAGE` are `100` and come from `ground_and_supply`.

### 2.3 Shared Rules

#### 2.3.1 Execution contract

1. **Plan, then commit.** `FowSession` does not roll back a failed action, so every entry point performs all checks, arithmetic and random draws against read-only state first. It then commits through `sim_core` mutators in an order that satisfies their documented preconditions. One exception: a supported ground attack or amphibious assault commits support losses before `resolve_ground_combat` runs its own checks. Before support commits, every public precondition of the combat and capture functions and the fuel cost is checked without mutation. For `AttackHex` the caller has already validated the same action, and `resolve_ground_attack_support` checks only its own preconditions (§2.2.2). A later error is an internal fault, not a rejected action, and support losses are not undone. An internal fault after the first commit ends the session: the caller stops the match or reloads a checkpoint and does not continue.
2. **Direct calls are checked.** `execute_naval_air_action` rejects a capitulated or unspawned active power and any breach of the validator's non-hidden rules (§2.2.2).
3. **Hidden state never causes an error.** If the live world differs from what the player could see, the action still succeeds with one of the outcomes defined below.
4. **Fuel** comes from the active power's stockpile in one checked deduction that leaves every other stockpile field unchanged. When the power cannot pay, the validator returns `InsufficientResources` and a direct call returns `PreconditionFailed`. Meeting-engagement fuel is never a reason to reject (§2.4).
5. **Effective stats.** All stats, speed, fuel use and range come from `StaticScenario::effective_naval_stats`, `effective_air_stats`, `effective_ground_stats` and `StaticScenario::is_hex_in_airfield_range` at the entity's `refit_tier`, in validator and executor alike. The `WorldState` variants that use the power's unlocked tier are not used. `amphibious_capacity` has no tier effect.
6. **Standing forces.** Every rule that collects them (interceptors, air escorts, CAS wings, bombarding Task Forces, raiders, convoy escorts, patrol wings) skips forces whose nation is not an active nation.

#### 2.3.2 Validation

Checks run in this order: the view lists the entity among the active side's own forces (`UnknownVisibleEntity`); it is controlled (`NotOwnedByActivePower`); it has `has_acted == false` (`AlreadyActed`; `StandDown` and `SetConvoyMission` `clear` are exempt); coordinates are in bounds (`OutOfBounds`); terrain fits (`InvalidTerrain`); then the action's own rules. All actions are allowed in `TurnStart` and `LiveExecution`; `fog_of_war` already excludes them from `Stage2Strategic`. Codes are `fog_of_war::ValidationErrorCode`.

| Action and fields | Checks after the common ones |
| :--- | :--- |
| `AssembleTaskForce` (`port_hex`, `ship_ids`, `sea_hex`, `command_node_id`, `owner_nation`) | The port is land with `port_level > 0` and `sea_hex` is sea (`InvalidTerrain`); `ship_ids` is non-empty (`InvalidTarget`) and distinct (`RuleViolation`); each ship is controlled (`NotOwnedByActivePower`) and docked at the port (`InvalidTarget`); `owner_nation` is controlled (`NotOwnedByActivePower`); the port is friendly (`RuleViolation`); `sea_hex` is adjacent to it (`InvalidTarget`); the command node is an operational node of the active power (`InvalidCommandNode`). |
| `DisbandTaskForce` (`task_force_id`, `port_hex`) | The port is land with `port_level > 0` (`InvalidTerrain`), friendly (`RuleViolation`) and adjacent to the Task Force (`InvalidTarget`); no embarked units (`RuleViolation`). No movement points are needed. |
| `MoveTaskForce` (`task_force_id`, `path`) | The path is non-empty (`InvalidTarget`) and no longer than the movement points left (`InsufficientMovementPoints`); each step is adjacent and not repeated (`InvalidTarget`) and is sea (`InvalidTerrain`); fuel for the whole path (`InsufficientResources`). |
| `NavalAttack` (`attacker_task_force_id`, `target_hex`) | The target is sea (`InvalidTerrain`) at distance `0` or `1`, or up to `CARRIER_STRIKE_RANGE_HEXES` with a carrier (`InvalidTarget`); beyond distance `1`, no storm at either hex (`RuleViolation`); fuel (`InsufficientResources`). |
| `EmbarkGroundUnit` (`unit_id`, `task_force_id`) | The unit is on a land hex adjacent to the Task Force (`InvalidTarget`); no storm at either hex (`RuleViolation`); spare `amphibious_capacity` (`RuleViolation`). No port is needed. |
| `DisembarkGroundUnit` (`task_force_id`, `unit_id`, `target_hex`) | The target is land (`InvalidTerrain`); the unit is embarked in this Task Force and the target is adjacent to it (`InvalidTarget`); no storm at either hex (`RuleViolation`); the target owner is friendly (`InvalidTarget`); the target is unoccupied (`TargetOccupied`). |
| `AmphibiousAssault` (`task_force_id`, `unit_id`, `target_hex`) | The target is land (`InvalidTerrain`); embarkation, adjacency and storm as for disembarking; the target owner is hostile or unowned (`BelligerentRequired` for a neutral owner, `InvalidTarget` for a friendly one); no visible unit on the target that stops the landing, which is a non-hostile unit or a hostile unit whose controlling power is not active (`TargetOccupied`); fuel (`InsufficientResources`). |
| `SetConvoyMission` (`task_force_id`, `route_id`, `mission`) | The route exists (`InvalidTarget`). `clear` needs nothing more. `raid` and `escort` need an active route (`BelligerentRequired` when the two powers are not friendly, otherwise `InvalidTarget`); the Task Force in a hex that has a sea zone (`InvalidTerrain`), and that zone is on the route (`InvalidTarget`); for `raid` a hostile sender or receiver, for `escort` a friendly sender (`BelligerentRequired`); and fuel (`InsufficientResources`). |
| `RebaseAirWing` (`air_wing_id`, `target_airfield_hex`) | A different friendly land hex with `airfield_level > 0` within `FERRY_RANGE_MULTIPLIER × range_hexes` (`InvalidTarget`); fuel (`InsufficientResources`). |
| `SetAirDirective` (`air_wing_id`, `directive`, `target_hex`, `radius_hexes`) | `StandDown` needs nothing more. Otherwise: the target is within range of the wing's airfield (`is_hex_in_airfield_range`) and `radius_hexes ≤ MAX_AIR_DIRECTIVE_RADIUS_HEXES` (`InvalidTarget`); no storm at the airfield or target (`RuleViolation`); a land target for CAS, Interdiction and Strategic Bombing (`InvalidTerrain`), with a hostile owner for the last two (`BelligerentRequired`); fuel (`InsufficientResources`). |

#### 2.3.3 Exchange kernel

Every engagement in this cut uses one formula. A firing group has an **attack** total and a target group has a **durability** total:

* attack = sum of `stat × current bps × experience multiplier`;
* durability = sum of `max(1, armor or defense) × max_hp or max_strength ÷ REFERENCE_DURABILITY × current bps × experience multiplier`;
* experience multiplier = `10_000`, `10_500`, `11_000`, `11_500`, `12_000` bps for `Green`, `Regular`, `Seasoned`, `Veteran`, `Elite`;
* loss for one target = `floor(BASE_ENGAGEMENT_LOSS_BPS × attack × variance ÷ (durability × 10_000))`, then clamped to `[MIN_EXCHANGE_LOSS_BPS, MAX_EXCHANGE_LOSS_BPS]`. For example, attack equal to durability with variance `10_000` gives `2_000` bps.

The numerator and denominator are kept as undivided `u128` products, so the only rounding is one final floor division. The bombardment (§2.7.4) and convoy (§2.8) formulas round the same way: sums and products stay undivided in `u128` and are floored once at the end. A firing group with zero attack causes zero loss. `variance = 8_500 + draw_bps × 3_000 ÷ 10_000`, in basis points, where `draw_bps` is the stream's draw from `0` to `9_999`. Fixed attachments fire as if at `10_000` bps with the `10_000` experience multiplier; this cut never damages them.

Each target draws once from its own stream: `SimRngKey { match_seed, turn, phase_id, domain_id: NavalAir, entity_key: Ship(id) or AirWing(id), action_seq }`, where `action_seq` is the world's current value during an action and `0` in `resolve_convoy_operations`. Loss is subtracted from current bps; a target at `0` is destroyed.

**Simultaneous resolution (RSK-014).** Both groups' losses are computed from their strength before the exchange. Across a turn, engagements happen in action order, because powers act one at a time.

#### 2.3.4 Combat reports

One engagement, mission or support call yields at most one `RawCombatReport`. It is emitted when either side took part in an exchange or infrastructure was damaged. Losses are the sums of bps lost by each side. Participants are Task Forces, air wings and fixed attachments; wings are always listed at their airfield hex and Task Forces at the sea hex they held during the exchange. Destroyed lists hold Task Forces, ships, embarked ground units and air wings. `attacker_side` is the acting side. `defender_side` is the owner's side for damage to a hex, otherwise the other playable side. In convoy engagements the raiders are the attacker.

| Engagement | `domain` | Report `hex` |
| :--- | :--- | :--- |
| Naval attack | `Naval` | Target hex |
| Meeting engagement | `Naval` | Contact hex |
| Convoy engagement | `Naval` | Hex of the first raiding Task Force by identifier |
| Strategic Bombing | `StrategicBombing` | Target hex |
| Air Superiority, Interdiction, Recon/Naval Patrol, ground-attack support | `Air` | Target hex |

Assault combat is reported by `resolve_ground_combat` as `Amphibious`, separately from the support report.

### 2.4 Task Force Assembly, Disbanding & Movement

**`AssembleTaskForce`** forms a Task Force in `sea_hex` with the next allocated identifier, `0` movement points and `has_acted == true`, so docking and sailing again cannot refill movement in one turn. Assembly always succeeds once validated. If `sea_hex` holds hostile Task Forces, seen or not, the new Task Force is formed there, the hex is revealed and a meeting engagement is fought at distance `0`, so a Task Force waiting off a port blockades it. Friendly and neutral Task Forces there have no effect.

**`MoveTaskForce`** costs `1` movement point per step whatever the weather. Fuel is the sum over ships of `ground_and_supply::move_fuel_cost(fuel_use, steps, full speed)`, where full speed is the slowest ship's `speed_knots`. Execution charges only the steps sailed.

Execution walks the path and checks each hex before entering it (RSK-042):

| Task Forces in the next hex | Result |
| :--- | :--- |
| None, or friendly only | Enter. Any number of friendly Task Forces may share a hex. |
| Neutral, and none hostile | Enter. Passing through changes and emits nothing. A move that ends here reveals the hex and emits `NonCombatSeaContact` with `halted_hex` and `neutral_hex` both set to it. War status does not change (RSK-121). |
| Any hostile, seen or unseen | Halt in the last hex entered, or the start hex, and fight a meeting engagement. |

**Meeting engagement.** The moving or newly assembled Task Force alone is the attacker, and every hostile Task Force in the contact hex defends. The distance is `1` after a move and `0` after assembly. Exchange, sinking and experience follow §2.5. Each side's hex is revealed to the other. The attacker ends with `0` movement points and `has_acted == true`, and the report hex is the contact hex. The attacker also pays its `NavalAttack` fuel, charged up to the fuel that remains, so hidden contact never causes a fuel rejection.

A move without hostile contact leaves `has_acted == false`, so a Task Force can sail and then attack, embark, land or take a convoy mission.

### 2.5 Naval Combat

**`NavalAttack`** costs the sum of `attack_fuel_cost(fuel_use)` over all the Task Force's ships, and the Task Force ends with `0` movement points and `has_acted == true`. Distance `0` covers Task Forces that share a hex after an assembly or after war was declared.

* The defender is every hostile Task Force in the target hex, fighting as one fleet.
* If there is none, the attack is a search: the target hex is revealed, fuel and the action are spent, and there is no report. The validator cannot detect this case and does not try.
* At distance `0` or `1` every ship fires. At longer range only carriers on both sides fire.
* Each fleet has two target groups. Non-submarines are hit by the sum of enemy `surface_attack`. Submarines are hit by the sum of enemy `asw`. Each group uses its own durability total.

After losses are committed, ships at `0` are sunk through `sink_ships_in_task_force`, which also removes embarked units that no longer fit. Surviving ships on both sides gain `ENGAGEMENT_XP_GAIN`. At distance `0` or `1` the attacker's hex is revealed to the defending side, so it can see who fired on it; at longer range the target hex is revealed to the attacking side instead, and the attacker's hex stays hidden. Defenders keep their readiness and no Task Force retreats.

### 2.6 Amphibious Operations

All three actions need both the Task Force and the unit to pass the common checks (§2.3.2). Each sets the Task Force's movement points to `0` but leaves `has_acted == false`, so one Task Force can load or land several units in a turn.

| Action | Result |
| :--- | :--- |
| `EmbarkGroundUnit` | Unit is embarked with `0` movement points, `0` entrenchment and `has_acted == true`, so it can land next turn at the earliest. |
| `DisembarkGroundUnit` | Unit is ashore, `0` movement points, `has_acted == true`. |
| `AmphibiousAssault` | Costs `attack_fuel_cost(fuel_use)` of the unit. See below. |

`fog_of_war` keeps every land hex owned by an active nation of a side visible to that side, so an occupant of a friendly-owned hex is seen and `TargetOccupied` covers it. The one exception is a unit of a non-active nation, which no view lists. It stops a disembarkation as rule 3 below stops an assault: the unit stays aboard with `0` movement points and `has_acted == true`, and the Task Force ends its movement.

**Assault resolution.** Only when rule 1 applies is support resolved as in §2.7.4.

1. A hostile unit on the hex whose controlling power is active is fought through `resolve_ground_combat` with `CombatDomain::Amphibious`, `PHASE_AMPHIBIOUS_COMBAT`, support, retreat and advance allowed, `extra_attacker_bps = AMPHIBIOUS_ASSAULT_PENALTY_BPS`, and `extra_defender_bps = min(MAX_COASTAL_DEFENSE_BPS, COASTAL_DEFENSE_BPS_PER_POINT × coastal_battery total)`. That function handles weather, retreat, advance and capture. A repulsed unit stays aboard.
2. An empty hex is taken without combat: the unit disembarks and `capture_land_hex` runs.
3. A unit on the hex that is not fought and that the active side's view does not show stops the landing: an unseen non-hostile unit, friendly or neutral; a unit of a non-active nation, which no view lists; or an unseen hostile unit whose controlling power is not active, which `ground_and_supply` does not fight. The unit stays aboard with `0` movement points and `has_acted == true`, and the hex is revealed.

Every outcome spends the assault's fuel and clears support. The coastal battery total counts attachments on the target hex that are friendly to its owner.

### 2.7 Air Operations

#### 2.7.1 Rebasing and assigning missions

**`RebaseAirWing`** costs `attack_fuel_cost(fuel_use)`, clears the directive and sets `has_acted == true`.

**`SetAirDirective`:** every mission but `StandDown` costs `fuel_use` once and sets `has_acted == true`. `StandDown` clears the directive, costs nothing and leaves `has_acted` unchanged.

The directive stays set until `expire_power_missions` clears it (§2.2.3), or the wing stands down, rebases, is relocated (§2.9) or is destroyed. A `tactical_executor` plan with a radius above `MAX_AIR_DIRECTIVE_RADIUS_HEXES`, or with a mission after a rebase in the same turn, is rejected or skipped by its existing handling, as intended.

#### 2.7.2 Fixed mission order

Every sortie runs these steps on the same working copy of strengths (RSK-014, RSK-034). A **strike wing** flies the mission. An **escort** is a friendly Air Superiority wing, and an **interceptor** a hostile one, whose sector covers the target hex and whose own airfield is not in a storm.

1. **Weather.** The yield multiplier is `10_000` in `Clear` and `MUD_RAIN_SORTIE_BPS` in `MudRain`, using the worse of airfield and target. It applies only to step 4 effects, including the attack total of a patrol strike on ships, not to interception or anti-aircraft fire. A wing grounded by a storm does not fly.
2. **Interception.** Strike wings and escorts exchange once with the interceptors, using `air_attack` against `defense`. With no interceptors nothing is exchanged.
3. **Anti-aircraft fire.** Surviving strike wings, but not escorts, take fire. For CAS, Interdiction and Strategic Bombing it is the total `aa_rating` of attachments on the target hex that are friendly to its owner, when that owner is hostile. A patrol takes fire only from the Task Forces it strikes (§2.7.3), at their total `anti_air`, so its reveal comes between steps 2 and 3 as the one exception to this order.
4. **Effect**, scaled by surviving strength and the weather multiplier.

When Air Superiority is set, the acting wing is the only strike wing and only step 2 runs; if it survives, the directive is stored.

Wings that survive an exchange in step 2 or 3, and ships that survive a patrol strike, gain `ENGAGEMENT_XP_GAIN` once. Intercepting and escorting cost no fuel and no action.

#### 2.7.3 Mission effects

`yield(stat)` is the sum over surviving strike wings of `stat × strength_bps × weather multiplier ÷ 10_000²`, floored once.

| Mission | When it acts | Effect |
| :--- | :--- | :--- |
| Air Superiority | Interception once when set, then standing cover | Intercepts and escorts (§2.7.2). |
| CAS | Each supported ground attack in its sector | §2.7.4. Setting it has no immediate effect. |
| Interdiction | When set | Every hostile-owned land hex in the sector gains `yield(ground_attack) ÷ (radius_hexes + 1)` `air_interdiction`, capped at `MAX_AIR_INTERDICTION`. |
| Strategic Bombing | When set | The target hex gains `yield(strategic_bombing) × STRATEGIC_BOMBING_YIELD_BPS ÷ 10_000` `infra_damage`, capped at `MAX_INFRA_DAMAGE`. Radius has no effect. |
| Recon/Naval Patrol | When set, then standing patrol | Surviving wings reveal the sector through `apply_recon_sweep_radius`. If the target is a sea hex holding hostile Task Forces, the wing then takes their anti-aircraft fire and strikes them as one fleet with `naval_attack` against all ships. It also counts toward convoy operations (§2.8). |

A capped addition never lowers a value: the result is the larger of the existing value and the capped sum. If every strike wing is destroyed, there is no further effect.

#### 2.7.4 Support for ground attacks

`resolve_ground_attack_support` gathers two contributions for the active power's side:

* **CAS.** All friendly CAS wings whose sector covers the target fly one joint sortie through §2.7.2. The attack bonus is `min(MAX_CAS_ATTACK_BPS, CAS_ATTACK_BPS_PER_POINT × yield(ground_attack))`.
* **Shore bombardment.** All friendly Task Forces adjacent to the target, unless they or the target are in a storm, fire together with their `Surface`, `Capital` and `Carrier` ships. The attack bonus is `min(MAX_BOMBARDMENT_ATTACK_BPS, floor(BOMBARDMENT_ATTACK_BPS_PER_POINT × max(0, sum(surface_attack × hp_bps) − coastal_battery_total × 10_000) ÷ 10_000))`.

Each defense penalty is its capped attack bonus halved and floored. Task Forces do not spend fuel, movement or their action to bombard. If either bonus is above zero, the function sets `CombatSupportInput` with the surviving contributors; otherwise it clears it. A wing or Task Force may support several attacks in one turn, and CAS wings face interception and fire each time.

### 2.8 Convoy Operations

**`SetConvoyMission`** `raid` or `escort` costs fuel equal to the Task Force's `NavalAttack` cost and sets `has_acted == true` and movement points to `0`. The mission ends only when it is cleared, when `expire_power_missions` expires it (§2.2.3), or when the Task Force is destroyed. `clear` removes the mission, costs nothing, refunds nothing and leaves readiness unchanged.

An inactive route gets interdiction `0` and no engagement. On an active route both ends are belligerents on one side, so every raider is hostile to every escort and no wing can be both hostile to and friendly with the sender's side.

`resolve_convoy_operations` handles routes in ascending `ConvoyRouteId` order. A whole route is one engagement area; ships on it need not share a hex.

1. Collect raiders and escorts that still meet the route, position and diplomatic rules of their mission (§2.3.2), plus patrol wings whose target hex is in the route's zones and whose airfield is not in a storm. A patrol wing is a raider or an escort by the same diplomatic rules, and counts with its whole strength on every active route whose zones contain its target.
2. If both raiding and escorting Task Forces are present, they fight one naval engagement as in §2.5 at distance 1. Patrol wings take no losses. The engagement adds no hex to either side's visibility, but its report tells both sides the hex and identifier of the first raiding Task Force. This is intended: escorts that were attacked know where.
3. From the survivors, `R = sum(surface_attack × hp_bps) + sum(naval_attack × strength_bps)` over raiders, and `E = sum(max(surface_attack, asw) × hp_bps) + sum(naval_attack × strength_bps)` over escorts.
4. Interdiction is `0` when `R` is `0`; otherwise `min(MAX_CONVOY_INTERDICTION_BPS, floor(CONVOY_INTERDICTION_BPS_PER_POINT × R² ÷ ((R + E) × 10_000)))`.

Every route is written on every call, so no old value survives.

### 2.9 Captured Port and Airfield Reconciliation

The live hex owner decides. If `new_owner` differs from it, the call returns an empty outcome and changes nothing; the later event handles the hex. Otherwise the function examines ships docked and wings stationed at `hex`, in ascending identifier order, ships first. For each, in this order: an entity whose owner has capitulated is destroyed; one whose controlling power is friendly with `new_owner` stays; every other entity must leave:

| Entity | Destination | Otherwise |
| :--- | :--- | :--- |
| Ship | The friendly port reachable through the fewest sea hexes, up to `MAX_SHIP_EVACUATION_SEA_HEXES`, starting from the sea hexes adjacent to `hex`. Hostile Task Forces do not block the way in v1. Ties go to the lowest `HexId`. | Destroyed |
| Air wing | The nearest friendly airfield within the wing's `range_hexes`. Ties go to the lowest `HexId`. | Destroyed |

An evacuee loses `FACILITY_EVACUATION_LOSS_BPS`; if that would leave it at `0`, it is destroyed. Relocated wings lose their directive and keep their readiness. Ships are never captured.

The function emits one `FacilityReconciled` event for each side that had a ship or wing relocated or destroyed, in ascending `SideId` order. Each event lists only that side's ships and wings and sets `former_facility_owner_side` to that side, so no side receives another side's relocation list. Events are returned already attributed and must not be attributed again. If nothing moved or was destroyed, the outcome is empty.

### 2.10 System Invariants

| ID | Invariant |
| :--- | :--- |
| **INV-1** | **Determinism (CINV-1).** Identical state and inputs give identical state, events and reports on native and `wasm32`. All arithmetic is integer, all iteration is in identifier order, and every draw comes from a key used once. |
| **INV-2** | **No hidden-state oracle (CINV-2).** Validation reads only `ValidationView` and `StaticScenario`. Two worlds that look the same to the active side give the same validation result, and no execution error reveals a hidden entity. |
| **INV-3** | **All or nothing (CINV-4).** Every rejection made before the first commit leaves `WorldStateHash` unchanged. §2.3.1 rule 1 names the one exception, an internal fault after support losses commit. |
| **INV-4** | **Ship and unit conservation (CINV-6).** After every entry point `verify_cinv6` passes, each surviving ship is in exactly one port or Task Force, and each embarked unit is in exactly one Task Force. |
| **INV-5** | **War gating.** Only hostile forces are fired on, raided or bombed, and only friendly bases and coasts are used. Contact with neutral ships never causes combat or changes war status. |
| **INV-6** | **Simultaneous exchange.** Swapping which side is listed first in an engagement does not change either side's losses. |
| **INV-7** | **Bounded effects.** No call raises `air_interdiction` or `infra_damage` above `100` (a value already higher is kept), `convoy_interdiction_bps` stays in `0..=8_000`, and no call lowers `infra_damage`. |
| **INV-8** | **Clean resets.** After its reset point in §2.2.3, no CAS, bombardment, air directive, convoy mission, air interdiction or convoy interdiction value from the earlier period remains. |
| **INV-9** | **Upstream preservation.** No existing crate or generated type changes. |

### 2.11 External Versions

The Rust toolchain is pinned by `rust-toolchain.toml`; `thiserror`, `wasm-bindgen` and `wasm-bindgen-test` use the workspace versions already used by `ground_and_supply`; there are no external APIs, services or models.

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope

The ten `NavalAirAction` variants, the functions in §2.2.2, and their tests.

### 3.2 Non-Goals

* Ship and wing construction, repair and refit (`economy_and_production`).
* Turn order and calling the reset functions (`turn_engine`).
* Removing a capitulated nation's forces (`campaign_and_events`, `evaluate_capitulations`).
* A standalone naval/air `SimulationEngine`; tests drive `FowSession` directly and `turn_engine` supplies the full engine.
* Scenario ship and aircraft values (`europe_atlantic_scenario` and later scenarios).
* Supply sharing. This cut shares no supply; `ground_and_supply` enforces cross-power supply sharing.

### 3.3 Deferred Options

| Option | Decision | Reason |
| :--- | :--- | :--- |
| Attacks on ships docked in port | Deferred after v1 | Needs a port-strike target type; capture already threatens docked ships. |
| Ship `range_hexes` as an operating limit from port | Deferred after v1 | Fuel and movement points already limit reach; a radius rule would need home-port tracking. |
| Airfield and port capacity limits | Deferred after v1 | No capacity value is defined for the existing levels. |
| Submarine stealth and separate torpedo rules | Deferred after v1 | `fog_of_war` has no per-class detection. Submarines already form their own target group. |
| Defensive CAS | Deferred after v1 | `CombatSupportInput` supports the attacker only. Air Superiority is the defender's air reaction. |
| Coastal batteries damaging ships | Deferred after v1 | Batteries already strengthen the defender and weaken bombardment. |
| Directives or convoy missions that repeat every turn | Rejected | Free standing missions would avoid fuel costs. A client may reissue last turn's orders. |
| Validator warning for an attack on an empty sea hex | Deferred after v1 | `ValidationView` has no lookup of Task Forces by hex. |
| Sea-lane supply, and cutting an overseas port's supply by blockade | Deferred after v1 | Consequence: a landed unit is out of supply at the next recompute until it takes a port, city or depot or links to a supplied area, and a blockaded port keeps its local supply. |
| Supply effects on ships and wings | Deferred after v1 | They ignore `hex.supply_level` in v1; fuel is their only logistics limit. |
| Storm effects on sailing, close combat and raiding | Deferred after v1 | Storms do not slow them in v1; they stop flying, carrier strikes, bombardment and landings. |
| Task Force numbers that reveal nothing about enemy production | Not in this cut | Numbers come from `sim_core`'s shared counter and can hint at enemy production; changing that belongs to `sim_core`. |
| Interdiction that slows only the enemy | Deferred after v1 | `air_interdiction` has no owner, so it also slows the side that caused it. Accepted for v1. |
| AI carrier strikes beyond distance `1` | Deferred after v1 | AI commanders do not use carrier range until `tactical_executor` plans for it; human players can. |
| Equal convoy timing for both sides | Deferred after v1 | Convoys resolve once per round, so Axis missions count sooner after they are ordered than Allied ones. |
| A cap on interceptions per turn | Deferred after v1 | Interceptions per turn are not capped in v1. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [x] | `Cargo.toml` workspace membership for `crates/naval_and_air_ops` | unit, linter |
| [x] | `NavalAirActionValidator` | unit, linter |
| [x] | `execute_naval_air_action` | unit, linter |
| [x] | `resolve_ground_attack_support` and `clear_ground_attack_support` | unit, linter |
| [x] | `resolve_convoy_operations` | unit, linter |
| [x] | `expire_power_missions` and `expire_air_interdiction` | unit, linter |
| [x] | `reconcile_captured_facility` | unit, linter |
| [x] | `NavalAirError` and `NavalAirOutcome` | unit, linter |
| [x] | Public constants (§2.2.4) | unit, linter |

### 4.2 Invariant & Requirement Coverage Table

| ID | Primary Verification Tier | Grading / Verification Policy |
| :--- | :--- | :--- |
| **G-1** | `unit` | Deterministic Assertion |
| **G-2** | `unit` | Deterministic Assertion |
| **G-3** | `unit` | Deterministic Assertion |
| **G-4** | `unit` | Deterministic Assertion |
| **G-5** | `unit` | Deterministic Assertion |
| **G-6** | `unit` | Deterministic Assertion |
| **G-7** | `unit` | Deterministic Assertion |
| **G-8** | `unit` | Deterministic Assertion |
| **G-9** | `unit` | Deterministic Assertion |
| **INV-1** | `unit` | Deterministic Assertion |
| **INV-2** | `unit` | Deterministic Assertion |
| **INV-3** | `unit` | Deterministic Assertion |
| **INV-4** | `unit` | Deterministic Assertion |
| **INV-5** | `unit` | Deterministic Assertion |
| **INV-6** | `unit` | Deterministic Assertion |
| **INV-7** | `unit` | Deterministic Assertion |
| **INV-8** | `unit` | Deterministic Assertion |
| **INV-9** | `linter` | Deterministic Assertion |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

1. **Native tests:** `cargo test -p naval_and_air_ops`. Tests run real `FowSession` actions over small scenario bundles with two hostile powers, a pre-war power on one side, both ports and airfields, a convoy route and weather zones. They cover:
   * each action's accept and reject rules;
   * contact outcomes;
   * exchange results against hand-computed values;
   * mission order;
   * support setup;
   * convoy formulas;
   * reconciliation;
   * resets;
   * paired worlds that differ only in hidden forces (INV-2);
   * hash equality after rejection (INV-3).

   They also show that:
   * a rejected assault with CAS assigned leaves the hash unchanged;
   * a refitted ship deals more damage;
   * two successive engagements use different draws;
   * a route with a pre-war sender has no engagement;
   * a captured port makes its route inactive;
   * after a major power capitulates, a minor nation's wing and raider take no part and lose their missions;
   * a sea target is rejected for disembarking and for assault;
   * embarking resets an entrenched unit to entrenchment `0`;
   * several sorties against one interceptor each fight it;
   * a port that changes hands twice before reconciliation reconciles correctly, with each side seeing only its own relocated forces;
   * each assembly case in §2.4 (hostile, friendly or neutral Task Forces in the sea hex) behaves as stated.
2. **WASM parity:** `cargo test --target wasm32-unknown-unknown -p naval_and_air_ops` compares a multi-turn naval and air scenario with recorded native hashes.
3. **Lint and format:** `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo clippy --target wasm32-unknown-unknown -p naval_and_air_ops --lib -- -D warnings`.
4. **Upstream preservation:** `cargo test`, `cargo run -p xtask -- check`, and an empty diff for existing crates and `packages/`.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
