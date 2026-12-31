---
sdd_cut_archetype: module
sdd_spec_id: SPEC-naval_and_air_ops
sdd_level: COMPONENT
sdd_implements: naval_and_air_ops
sdd_impl_status: NOT_STARTED
---

# `naval_and_air_ops` Technical Design Specification

## 1. Overview, Problem Statement & Measurable Goals

### 1.1 Overview

`naval_and_air_ops` is the rules crate for everything that sails or flies in Open-Hex. It validates and executes the ten `NavalAirAction` variants, supplies the air and naval support used by ground attacks, and exposes the between-turn functions that `turn_engine` (Cut 11) calls at named points.

A player or AI commander can:

1. sail docked ships out as a Task Force, move it, fight with it, and dock it again;
2. load a ground unit onto transports, carry it, and land it on a friendly or hostile coast;
3. assign a Task Force to raid or escort a convoy route;
4. move an air wing to another airfield and give it one mission per turn: Air Superiority, Close Air Support (CAS), Interdiction, Strategic Bombing, or Recon/Naval Patrol.

### 1.2 Problem Statement

`sim_core` can store ships, Task Forces, air wings and convoy missions, `fog_of_war` can filter their reports, and `economy_and_production` reads convoy interdiction. Nothing yet decides what those forces may do or what happens when they fight. `fog_of_war::testkit::ReferenceEngine` moves counters without combat, fuel or weather, and it is test support only.

Three questions were left to this cut: how opposing sea and air forces resolve when both sides have a claim on the same sector, what happens when a fleet blunders into an unseen one, and what happens to ships and aircraft when their base is captured.

### 1.3 Measurable Goals

| ID | Goal |
| :--- | :--- |
| **G-1** | All ten `NavalAirAction` variants validate from `ValidationView` and `StaticScenario` only, and every action that passes validation executes without an error caused by hidden state. |
| **G-2** | Task Forces assemble, sail, stack with friendly Task Forces, spend fuel and movement points, and disband. A move into an unseen fleet halts before that fleet's hex: hostile contact becomes a meeting engagement and non-hostile contact becomes a non-combat halt. |
| **G-3** | Surface, submarine and carrier combat resolves simultaneously and deterministically, including ship losses, loss of embarked ground units, experience and per-side combat reports. |
| **G-4** | Ground units embark, disembark and assault from the sea under capacity, weather and access rules, reusing `ground_and_supply`'s combat and capture functions. |
| **G-5** | Each air mission resolves in one fixed order (weather, interception, ground or ship fire, effect) and produces its effect from the strength that survives. |
| **G-6** | Convoy raiders, escorts and patrols produce `convoy_interdiction_bps` for every route, with losses where raiders and escorts meet. |
| **G-7** | When a port or airfield changes hands, every docked ship and stationed air wing that can no longer stay is relocated or destroyed exactly once. |
| **G-8** | CAS, shore bombardment, air interdiction, air missions and convoy interdiction each have one reset point, and none outlives it. |
| **G-9** | Native and `wasm32-unknown-unknown` builds produce identical state hashes for the same naval and air scenario. |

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

The crate depends on `sim_core`, `fog_of_war`, `ground_and_supply` and `thiserror`. It changes no other crate, adds no wire type, and is added to the root `Cargo.toml` `members` and `default-members`. It uses the same panic-free lint header as `ground_and_supply`.

**Terms used below**

| Term | Meaning |
| :--- | :--- |
| Active power | `world.active_power()`, the Major Power whose turn it is. |
| Controlled | The entity's owner nation resolves to the active power as its controlling Major Power. |
| Hostile | `can_attack_or_raid(power, owner)` is `true`: both belligerent, both active, on different sides. |
| Friendly | `can_share_friendly_access(power, owner)` is `true`. |
| Neutral | Neither hostile nor friendly. This includes a pre-war power on the same side. |
| Storm | The hex's weather zone is `RoughSeasStorm` or `SnowBlizzard`. |
| Fleet | All Task Forces of one side taking part in one engagement. |
| Full strength | `hp_bps` or `strength_bps` of `10_000`. |

### 2.2 Public Rust API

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
| `execute_naval_air_action(world: &mut WorldState, action: &NavalAirAction) -> Result<NavalAirOutcome, NavalAirError>` | Executes one action for the active power (§2.4–§2.7). Never advances `action_seq`. |
| `prepare_ground_attack_support(world: &mut WorldState, target_hex: HexId) -> Result<NavalAirOutcome, NavalAirError>` | Resolves CAS sorties and shore bombardment for the active power's deliberate attack on `target_hex`, then sets or clears `combat_support` (§2.7.4). |
| `clear_ground_attack_support(world: &mut WorldState)` | Sets `combat_support` to `None`. |
| `resolve_convoy_operations(world: &mut WorldState) -> Result<NavalAirOutcome, NavalAirError>` | Fights raider/escort engagements and overwrites interdiction on every route (§2.8). |
| `expire_air_directives(world: &mut WorldState, power: &MajorPowerId) -> Result<(), NavalAirError>` | Clears every directive held by wings controlled by `power`; leaves `has_acted` unchanged. |
| `expire_air_interdiction(world: &mut WorldState, starting_side: PlayableSide) -> Result<(), NavalAirError>` | Sets `air_interdiction` to `0` on every land hex not owned by an active nation of `starting_side`. |
| `reconcile_captured_facility(world: &mut WorldState, hex: HexId, old_owner: Option<&NationId>, new_owner: &NationId) -> Result<NavalAirOutcome, NavalAirError>` | Relocates or destroys ships and wings that may not stay at `hex` (§2.9). |

#### 2.2.3 `turn_engine` call contract

| Point in the turn | Call | Why there |
| :--- | :--- | :--- |
| Once per round, after the last power's turn and before `resolve_convoy_routes` | `resolve_convoy_operations` | Both sides' missions from the round are still set. |
| Start of each side's half, before supply is recomputed | `expire_air_interdiction(starting_side)` | Ends the interdiction this side inflicted last half and keeps what the enemy inflicted on it. |
| Start of each power's turn | `expire_air_directives(power)` | A mission lasts through the opponent's reply and then ends. |
| Around every validated `GroundAction::AttackHex` | `prepare_ground_attack_support`, then the attack, then `clear_ground_attack_support` on success or failure | Deliberate attacks only; `SurpriseEncounter` gets no support (RSK-120). |
| On every `HexCaptured` event | `reconcile_captured_facility` | Before invariant checks (RSK-011). A repeated call changes nothing. |

`AmphibiousAssault` does its own support setup and clearing. Its `HexCaptured` events are routed by `turn_engine` like any other.

#### 2.2.4 Constants

| Constant | Value | Role |
| :--- | :--- | :--- |
| `PHASE_NAVAL_COMBAT` | `SimPhaseId(400)` | Naval attacks and meeting engagements. |
| `PHASE_CONVOY_OPERATIONS` | `SimPhaseId(410)` | Raider/escort engagements. |
| `PHASE_AIR_COMBAT` | `SimPhaseId(420)` | Interception. |
| `PHASE_AIR_DEFENSE_FIRE` | `SimPhaseId(430)` | Ground and ship anti-aircraft fire. |
| `PHASE_ANTI_SHIP_STRIKE` | `SimPhaseId(440)` | Patrol strikes on ships. |
| `PHASE_AMPHIBIOUS_COMBAT` | `SimPhaseId(450)` | Passed to `resolve_ground_combat`. |
| `BASE_EXCHANGE_LOSS_BPS` | `2_000` | Loss when attack equals durability. |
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

### 2.3 Shared Rules

#### 2.3.1 Execution contract

1. **Plan, then commit.** `FowSession` does not roll back a failed action, so every entry point performs all checks, arithmetic and random draws against read-only state first. It then commits through `sim_core` mutators in an order that satisfies their documented preconditions.
2. **Direct calls are checked.** `execute_naval_air_action` rejects a finished match, an inactive active power, and any breach of the validator's non-hidden rules with `PreconditionFailed` and no mutation.
3. **Hidden state never causes an error.** If the live world differs from what the player could see, the action still succeeds with one of the outcomes defined below.
4. **Fuel** comes from the active power's stockpile in one checked deduction that leaves every other stockpile field unchanged. A power that cannot pay is rejected with `InsufficientResources`.

#### 2.3.2 Common validation

Checks run in this order: the entity is visible as friendly (`UnknownVisibleEntity`); it is controlled (`NotOwnedByActivePower`); it has `has_acted == false` (`AlreadyActed`); coordinates are in bounds (`OutOfBounds`); terrain fits (`InvalidTerrain`); then the action's own rules. All actions are allowed in `TurnStart` and `LiveExecution`; `fog_of_war` already excludes them from `Stage2Strategic`.

#### 2.3.3 Exchange kernel

Every engagement in this cut uses one formula. A firing group has an **attack** total and a target group has a **durability** total:

* attack = sum of `stat × current bps × experience multiplier`;
* durability = sum of `max(1, armor or defense) × max_hp or max_strength ÷ REFERENCE_DURABILITY × current bps × experience multiplier`;
* experience multiplier = `10_000`, `10_500`, `11_000`, `11_500`, `12_000` bps for `Green`, `Regular`, `Seasoned`, `Veteran`, `Elite`;
* loss for one target = `BASE_EXCHANGE_LOSS_BPS × attack ÷ durability × variance`, clamped to `[MIN_EXCHANGE_LOSS_BPS, MAX_EXCHANGE_LOSS_BPS]`.

The numerator and denominator are kept as undivided `u128` products, so the only rounding is one final floor division. A firing group with zero attack causes zero loss. `variance = 8_500 + draw_bps × 3_000 ÷ 10_000`, in basis points.

Each target draws once from its own stream: `SimRngKey { match_seed, turn, phase_id, domain_id: NavalAir, entity_key: Ship(id) or AirWing(id), action_seq }`, where `action_seq` is the world's current value during an action and `0` in `resolve_convoy_operations`. Loss is subtracted from current bps; a target at `0` is destroyed.

**Simultaneous resolution (RSK-014).** Both groups' losses are computed from their strength before the exchange. Neither side fires first. Across a turn, engagements happen in action order, because powers act one at a time.

#### 2.3.4 Combat reports

One engagement, mission or support call yields at most one `RawCombatReport`. It is emitted when either side took part in an exchange or infrastructure was damaged. Losses are the sums of bps lost by each side. Participants are Task Forces, air wings and fixed attachments with the hex they fought from; destroyed lists hold Task Forces, ships, embarked ground units and air wings. `attacker_side` is the acting side. `defender_side` is the owner's side for damage to a hex, otherwise the other playable side. In convoy engagements the raiders are the attacker.

### 2.4 Task Force Assembly, Disbanding & Movement

**`AssembleTaskForce`** needs a friendly land port with `port_level > 0`, a sea hex adjacent to it, a non-empty list of distinct controlled ships docked there, a controlled `owner_nation`, and an operational command node of the active power (`InvalidCommandNode`). The new Task Force takes the next allocated identifier and starts with `0` movement points and `has_acted == true`, so docking and sailing again cannot refill movement in one turn.

**`DisbandTaskForce`** needs an adjacent friendly land port and no embarked units (`RuleViolation`). It needs no movement points.

**`MoveTaskForce`** takes a non-empty path without repeats, each step an adjacent sea hex, at `1` movement point per step whatever the weather (`InsufficientMovementPoints` if too long). Fuel is the sum over ships of `ground_and_supply::move_fuel_cost(fuel_use, steps, full speed)`, where full speed is the slowest ship's `speed_knots`. The validator requires fuel for the whole path; execution charges only the steps sailed.

Execution walks the path and checks each hex before entering it (RSK-042):

| Task Forces in the next hex | Result |
| :--- | :--- |
| None, or friendly only | Enter. Any number of friendly Task Forces may share a hex. |
| Any hostile, seen or unseen | Halt in the current hex with `0` movement points and `has_acted == true`, reveal the contact hex to the moving side, and fight a meeting engagement at distance 1 (§2.5). |
| Neutral only, and this is not the last step | Pass through. No state changes for the neutral Task Force. |
| Neutral only, and this is the last step | Halt in the last hex entered that holds no neutral Task Force, or the start hex. Keep unspent movement points and `has_acted == false`, reveal the contact hex and emit `NonCombatSeaContact`. War status does not change (RSK-121). |

When a hostile fleet lies beyond a neutral-occupied hex, the moving fleet also halts in the last hex entered without a neutral Task Force. If that leaves it more than 1 hex from the contact, no engagement is fought. Fuel and movement are charged for every hex entered, including any it falls back from.

A completed move leaves `has_acted == false`, so a fleet can sail and then attack, embark, land or take a convoy mission. A move that ends outside the assigned route's sea zones clears the convoy mission.

### 2.5 Naval Combat

**`NavalAttack`** needs a sea target hex at distance `0` or `1`, or up to `CARRIER_STRIKE_RANGE_HEXES` when the Task Force has a carrier. Distance `0` covers fleets that share a hex because war was declared or a fleet sailed into an unseen one. Fuel is the sum of `attack_fuel_cost(fuel_use)` over all its ships. The Task Force ends with `0` movement points and `has_acted == true`.

* The defender is every hostile Task Force in the target hex, fighting as one fleet.
* If there is none, the attack is a search: the target hex is revealed, fuel and the action are spent, and there is no report. The validator cannot detect this case and does not try.
* At distance `0` or `1` every ship fires. At longer range only carriers on both sides fire. A strike beyond distance `1` is rejected with `RuleViolation` when either hex is in a storm; weather is public.
* Each fleet has two target groups. Non-submarines are hit by the sum of enemy `surface_attack`. Submarines are hit by the sum of enemy `asw`. Each group uses its own durability total.

After losses are committed, ships at `0` are sunk through `sink_ships_in_task_force`, which also removes embarked units that no longer fit. Surviving ships on both sides gain `ENGAGEMENT_XP_GAIN`. At distance `0` or `1` the attacker's hex is revealed to the defending side, so a fleet can see who fired on it. Defenders keep their readiness and no fleet retreats.

### 2.6 Amphibious Operations

All three actions need the Task Force adjacent to the land hex, both the Task Force and unit controlled and not yet acted, and no storm at either hex (`RuleViolation`). Each sets the Task Force's movement points to `0` but leaves `has_acted == false`, so one Task Force can load or land several units in a turn.

| Action | Extra rules | Result |
| :--- | :--- | :--- |
| `EmbarkGroundUnit` | Unit on land; spare `amphibious_capacity` (`RuleViolation`). No port is needed. | Unit is embarked with `0` movement points and `has_acted == true`, so it can land next turn at the earliest. |
| `DisembarkGroundUnit` | Unit embarked in this Task Force; target owned by a friendly nation and unoccupied (`TargetOccupied`). | Unit is ashore, `0` movement points, `has_acted == true`. |
| `AmphibiousAssault` | Unit embarked in this Task Force; target owner hostile or unowned (`BelligerentRequired` for a neutral owner, `InvalidTarget` for a friendly one); fuel `attack_fuel_cost(fuel_use)` of the unit. | See below. |

**Assault resolution.** Support is prepared as in §2.7.4, and the assaulting Task Force counts as a bombarding fleet.

1. A hostile unit on the hex is fought through `resolve_ground_combat` with `CombatDomain::Amphibious`, `PHASE_AMPHIBIOUS_COMBAT`, support, retreat and advance allowed, `extra_attacker_bps = AMPHIBIOUS_ASSAULT_PENALTY_BPS`, and `extra_defender_bps = min(MAX_COASTAL_DEFENSE_BPS, COASTAL_DEFENSE_BPS_PER_POINT × coastal_battery total)`. That function handles weather, retreat, advance and capture. A repulsed unit stays aboard.
2. An empty hex is taken without combat: the unit disembarks and `capture_land_hex` runs.
3. A neutral unit on the hex, which only hidden state can cause, stops the landing. The unit stays aboard with `0` movement points and `has_acted == true`, and the hex is revealed.

Support is cleared in every case. The coastal battery total counts attachments on the target hex that are friendly to its owner.

### 2.7 Air Operations

#### 2.7.1 Rebasing and assigning missions

**`RebaseAirWing`** needs a different friendly land hex with `airfield_level > 0` within `FERRY_RANGE_MULTIPLIER × range_hexes` (`InvalidTarget`), and `attack_fuel_cost(fuel_use)` fuel. It clears the directive and sets `has_acted == true`.

**`SetAirDirective`** sets `has_acted == true`. `StandDown` clears the directive at no cost and skips the checks below. Every other mission costs `fuel_use` once and needs:

* a target within range of the wing's airfield (`is_hex_in_airfield_range`) and `radius_hexes ≤ MAX_AIR_DIRECTIVE_RADIUS_HEXES` (`InvalidTarget`);
* no storm at the airfield or target (`RuleViolation`);
* for CAS, Interdiction and Strategic Bombing, a land target (`InvalidTerrain`);
* for Interdiction and Strategic Bombing, a target hex with a hostile owner (`BelligerentRequired`).

A mission's **sector** is every hex within `radius_hexes` of its target. The directive stays set until the wing's power starts its next turn, the wing rebases, or the wing is destroyed.

#### 2.7.2 Fixed mission order

Every sortie runs these steps on the same working copy of strengths (RSK-014, RSK-034):

1. **Weather.** The yield multiplier is `10_000` in `Clear` and `MUD_RAIN_SORTIE_BPS` in `MudRain`, using the worse of airfield and target. A wing grounded by a storm does not fly.
2. **Interception.** Hostile wings with an Air Superiority sector covering the target hex, whose own airfield is not in a storm, meet the sortie. Friendly Air Superiority wings under the same conditions escort it. Both groups exchange once, using `air_attack` against `defense`.
3. **Anti-aircraft fire.** Surviving strike wings, but not escorts, take fire from the target's defenders: total `aa_rating` of hostile attachments on a land target, or total `anti_air` of the hostile fleet for a strike on ships.
4. **Effect**, scaled by surviving strength and the weather multiplier.

Survivors of steps 2 and 3 gain `ENGAGEMENT_XP_GAIN` once if they were in an exchange. Intercepting and escorting cost no fuel and no action.

#### 2.7.3 Mission effects

`yield(stat)` is the sum over surviving strike wings of `stat × strength_bps × weather multiplier ÷ 10_000²`, floored once.

| Mission | When it acts | Effect |
| :--- | :--- | :--- |
| Air Superiority | Interception once when set, then standing cover | Contests its target hex when set; afterwards intercepts and escorts within its sector. |
| CAS | Each supported ground attack in its sector | §2.7.4. Setting it has no immediate effect. |
| Interdiction | When set | Every hostile-owned land hex in the sector gains `yield(ground_attack) ÷ (radius_hexes + 1)` `air_interdiction`, capped at `MAX_AIR_INTERDICTION`. |
| Strategic Bombing | When set | The target hex gains `yield(strategic_bombing) × STRATEGIC_BOMBING_YIELD_BPS ÷ 10_000` `infra_damage`, capped at `MAX_INFRA_DAMAGE`. Radius has no effect. |
| Recon/Naval Patrol | When set, then standing patrol | Surviving wings reveal the sector through `apply_recon_sweep_radius`. If the target is a sea hex holding hostile Task Forces, the wing then takes their anti-aircraft fire and strikes them as one fleet with `naval_attack` against all ships. It also counts toward convoy operations (§2.8). |

If every strike wing is destroyed, there is no effect.

#### 2.7.4 Support for ground attacks

`prepare_ground_attack_support` gathers two contributions for the active power's side:

* **CAS.** All friendly CAS wings whose sector covers the target fly one joint sortie through §2.7.2. The attack bonus is `min(MAX_CAS_ATTACK_BPS, CAS_ATTACK_BPS_PER_POINT × yield(ground_attack))`.
* **Shore bombardment.** All friendly Task Forces adjacent to the target, unless they or the target are in a storm, fire together. Points are the sum of `surface_attack × hp_bps ÷ 10_000` for `Surface`, `Capital` and `Carrier` ships, less the coastal battery total. The attack bonus is `min(MAX_BOMBARDMENT_ATTACK_BPS, BOMBARDMENT_ATTACK_BPS_PER_POINT × points)`.

Each defense penalty is half its attack bonus. Task Forces do not spend fuel, movement or their action to bombard. If either bonus is above zero, the function sets `CombatSupportInput` with the surviving contributors; otherwise it clears it. A wing or fleet may support several attacks in one turn, and CAS wings face interception and fire each time.

### 2.8 Convoy Operations

**`SetConvoyMission`** with `raid` or `escort` needs the Task Force in one of the route's sea zones (`InvalidTarget`) and fuel equal to its `NavalAttack` cost. `raid` needs the route's sender or receiver to be hostile, and `escort` needs the sender to be friendly (`BelligerentRequired`). Both set `has_acted == true` and movement points to `0`. The mission lasts until it is cleared, replaced, the fleet leaves the route's zones, or the fleet disbands. `clear` costs nothing and leaves readiness unchanged.

`resolve_convoy_operations` handles routes in ascending `ConvoyRouteId` order:

1. Collect raiders and escorts that still satisfy the assignment rules, plus patrol wings whose target hex is in the route's zones and whose airfield is not in a storm. A patrol wing is a raider or an escort by the same diplomatic rules.
2. If both raiding and escorting Task Forces are present, they fight one naval engagement as in §2.5 at distance 1. Its report hex is the hex of the first raiding Task Force by identifier. Patrol wings take no losses.
3. From the survivors, `raid = sum(surface_attack × hp) + sum(naval_attack × strength)` over raiders, and `escort = sum(max(surface_attack, asw) × hp) + sum(naval_attack × strength)` over escorts, in full-strength points.
4. Interdiction is `0` when `raid` is `0`; otherwise `min(MAX_CONVOY_INTERDICTION_BPS, CONVOY_INTERDICTION_BPS_PER_POINT × raid² ÷ (raid + escort))`.

Every route is written on every call, so no old value survives.

### 2.9 Captured Port and Airfield Reconciliation

The function examines ships docked and wings stationed at `hex`, in ascending identifier order, ships first. An entity stays if its controlling power is friendly with `new_owner`. Every other entity must leave:

| Entity | Destination | Otherwise |
| :--- | :--- | :--- |
| Ship | The friendly port reachable through the fewest sea hexes, up to `MAX_SHIP_EVACUATION_SEA_HEXES`, starting from the sea hexes adjacent to `hex`. Ties go to the lowest `HexId`. | Destroyed |
| Air wing | The nearest friendly airfield within the wing's `range_hexes`. Ties go to the lowest `HexId`. | Destroyed |

An evacuee loses `FACILITY_EVACUATION_LOSS_BPS`; if that would leave it at `0`, it is destroyed. An entity whose owner has capitulated is destroyed. Relocated wings lose their directive and keep their readiness. Ships are never captured. If anything moved or was destroyed, the function emits one `FacilityReconciled` event with `former_facility_owner_side` set from `old_owner`; otherwise it returns an empty outcome.

### 2.10 System Invariants

| ID | Invariant |
| :--- | :--- |
| **INV-1** | **Determinism (CINV-1).** Identical state and inputs give identical state, events and reports on native and `wasm32`. All arithmetic is integer, all iteration is in identifier order, and every draw comes from a key used once. |
| **INV-2** | **No hidden-state oracle (CINV-2).** Validation reads only `ValidationView` and `StaticScenario`. Two worlds that look the same to the active side give the same validation result, and no execution error reveals a hidden entity. |
| **INV-3** | **All or nothing (CINV-4).** A rejected action or failed call leaves `WorldStateHash` unchanged. |
| **INV-4** | **Ship and unit conservation (CINV-6).** After every entry point `verify_cinv6` passes, each surviving ship is in exactly one port or Task Force, and each embarked unit is in exactly one Task Force. |
| **INV-5** | **War gating.** Only hostile forces are fired on, raided or bombed, and only friendly bases and coasts are used. Contact with neutral ships never causes combat or changes war status. |
| **INV-6** | **Simultaneous exchange.** Swapping which side is listed first in an engagement does not change either side's losses. |
| **INV-7** | **Bounded effects.** `air_interdiction` and `infra_damage` stay in `0..=100`, `convoy_interdiction_bps` stays in `0..=8_000`, and no call lowers `infra_damage`. |
| **INV-8** | **Clean resets.** After its reset point in §2.2.3, no CAS, bombardment, directive, interdiction or convoy value from the earlier period remains. |
| **INV-9** | **Upstream preservation.** No existing crate or generated type changes. |

### 2.11 External Versions

| Dependency | Version | Source |
| :--- | :--- | :--- |
| Rust toolchain | Pinned by `rust-toolchain.toml` | Repository |
| `thiserror`, `wasm-bindgen`, `wasm-bindgen-test` | Workspace versions already used by `ground_and_supply` | Repository |

There are no external APIs, services or models.

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope

The ten `NavalAirAction` variants, the functions in §2.2.2, and their tests.

### 3.2 Non-Goals

* Ship and wing construction, repair and refit (`economy_and_production`).
* Turn order, calling the reset functions, and cleaning up Task Forces of a capitulated nation (`turn_engine`, RSK-133).
* A standalone naval/air `SimulationEngine`; tests drive `FowSession` directly and `turn_engine` supplies the full engine.
* Scenario ship and aircraft values (`europe_atlantic_scenario` and later scenarios).

### 3.3 Deferred Options

| Option | Decision | Reason |
| :--- | :--- | :--- |
| Attacks on ships docked in port | Deferred after v1 | Needs a port-strike target type; capture already threatens docked ships. |
| Ship `range_hexes` as an operating limit from port | Deferred after v1 | Fuel and movement points already limit reach; a radius rule would need home-port tracking. |
| Airfield and port capacity limits | Deferred after v1 | No capacity value is defined for the existing levels. |
| Submarine stealth and separate torpedo rules | Deferred after v1 | `fog_of_war` has no per-class detection. Submarines already form their own target group. |
| Defensive CAS | Deferred after v1 | `CombatSupportInput` supports the attacker only. Air Superiority is the defender's air reaction. |
| Coastal batteries damaging ships | Deferred after v1 | Batteries already strengthen the defender and weaken bombardment. |
| Directives that repeat every turn | Rejected | Free standing missions would avoid fuel costs. A client may reissue last turn's orders. |
| Validator warning for an attack on an empty sea hex | Deferred after v1 | `ValidationView` has no lookup of Task Forces by hex. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [ ] | `Cargo.toml` workspace membership for `crates/naval_and_air_ops` | unit, linter |
| [ ] | `NavalAirActionValidator` | unit, linter |
| [ ] | `execute_naval_air_action` | unit, linter |
| [ ] | `prepare_ground_attack_support` and `clear_ground_attack_support` | unit, linter |
| [ ] | `resolve_convoy_operations` | unit, linter |
| [ ] | `expire_air_directives` and `expire_air_interdiction` | unit, linter |
| [ ] | `reconcile_captured_facility` | unit, linter |
| [ ] | `NavalAirError` and `NavalAirOutcome` | unit, linter |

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

1. **Native tests:** `cargo test -p naval_and_air_ops`. Tests run real `FowSession` actions over small scenario bundles with two hostile powers, a pre-war power on one side, both ports and airfields, a convoy route and weather zones. They cover each action's accept and reject rules, contact outcomes, exchange results against hand-computed values, mission order, support setup, convoy formulas, reconciliation, resets, paired worlds that differ only in hidden forces (INV-2), and hash equality after rejection (INV-3).
2. **WASM parity:** `cargo test --target wasm32-unknown-unknown -p naval_and_air_ops` compares a multi-turn naval and air scenario with recorded native hashes.
3. **Lint and format:** `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo clippy --target wasm32-unknown-unknown -p naval_and_air_ops --lib -- -D warnings`.
4. **Upstream preservation:** `cargo test`, `cargo run -p xtask -- check`, and an empty diff for existing crates and `packages/`.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
