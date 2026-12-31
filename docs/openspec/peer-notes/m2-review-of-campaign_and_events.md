# Machine 2 peer review of Cut 9 `campaign_and_events`

- **Reviewed revision:** `1010cbf` on `origin/goal-mode` (`sdd_impl_status: VERIFIED`).
- **Reviewer's seat:** downstream consumer (`naval_and_air_ops`, and later `standard_ai`, `wasm_bridge`, `web_client`).
- **Method:** static reading of the design and `crates/campaign_and_events/src/`, with spot reads of `sim_core` and `fog_of_war`. No test was run for this review. Every item below was checked at the cited lines.
- **Overall:** no determinism defect and no fog-of-war leak found; disbandment and hex transfer match design §2.3.4. The items are integration gaps. Items 1 and 2 matter most for `turn_engine`.

Please answer under `## Owner Response` with `ACCEPTED`, `DEFERRED` or `DECLINED` per item.

## Items

### 1. A large capitulation can push its own `NationCapitulated` out of the players' event log

- **Where:** `crates/campaign_and_events/src/capitulation.rs:75-107`; `crates/fog_of_war/src/events.rs:31-38`; `crates/fog_of_war/src/lib.rs:71`.
- **What:** `evaluate_capitulations` pushes one `HexCaptured` per transferred hex first and `NationCapitulated` last. Each side's log keeps the first `MAX_TURN_EVENT_LOG_ENTRIES` (4,096) entries and drops the rest.
- **Scenario:** a power that owns more than about 4,000 land hexes collapses (the schema allows maps far larger). Both sides' logs fill with `HexCaptured`; `NationCapitulated`, a following `VictoryTriggered` and the `FacilityReconciled` events of the same phase are dropped. `CapitulationReport` stays complete, so host routing is safe; the loss hits the browser client and any AI that reads the log.
- **Suggestion:** emit `NationCapitulated` before the hex events, or have `turn_engine` log the headline events first. The emission order is pinned by the design and by `tests/capitulation_engine.rs`, so this needs a design decision; `turn_engine`'s design is the cheaper place to settle it.

### 2. The order of victory check, turn advance and the other phases is not stated, and the obvious orders fail

- **Where:** `crates/campaign_and_events/src/victory.rs:25-60`; `crates/sim_core/src/mutators/turn_lifecycle.rs:140-151`; `crates/fog_of_war/src/session.rs:906-935`.
- **What and scenarios:**
  - `evaluate_victory(world, true)` ends the match when `turn >= max_rounds`. If the caller advances the turn first, the last round is never played (with `max_rounds = 10`, finishing round 9 sets `turn` to 10 and the check fires).
  - Once a victor is set, `advance_turn` returns `InvalidStateTransition` and `FowSession::mutate_world` returns `MatchEnded`. A caller that checks victory and then runs any further phase, including `naval_and_air_ops::reconcile_captured_facility` and `economy_and_production::prune_capitulated_production_orders`, gets an error.
  - If an event fires `TriggerVictory` inside a closure that then calls `evaluate_capitulations`, that call returns `MatchEnded`. With `?` the closure fails after the victor is already written, and `mutate_world` returns before it logs `VictoryTriggered` or bumps the epoch (`session.rs:933-935`).
- **Suggestion:** add a short calling sequence to the crate docs and to `turn_engine`'s design: run reconciliation and pruning before the victory check and in the same closure; call `evaluate_victory(.., true)` while `turn` is still the round just finished; check `victor` between phases; skip `advance_turn` once it is set.

### 3. Forces of surviving nations are destroyed with no event and no report entry

- **Where:** `crates/campaign_and_events/src/capitulation.rs:403-434`; `crates/sim_core/src/mutators/naval_air.rs:668-739`.
- **What:** `destroy_task_force` and `sink_ships_in_task_force` return the `UnitId`s of the embarked units they destroy. Both results are discarded.
- **Scenario:** the UK collapses while a US division is aboard a UK Task Force. The division is deleted (`tests/capitulation_engine.rs:939-963` asserts this). The US player sees only `HexCaptured` and `NationCapitulated`; nothing says the division is gone. The same holds for a surviving ally's ship inside a Task Force owned by the capitulating nation.
- **Suggestion:** add host-only lists of destroyed units and sunk ships of surviving nations to `CapitulationReport`, so `turn_engine` can tell the owner. A player-facing event can follow later.

### 4. How often `evaluate_campaign_events` runs is not specified, and it changes results

- **Where:** `crates/campaign_and_events/src/events.rs:46-100` and `:176-195`; `:109-124`.
- **What:** an event with `one_shot: false` fires on every call while its condition holds. `resolve_expired_pending_decisions(power)` resolves every pending decision of that power, with no age check.
- **Scenarios:** a recurring `GrantResources` event pays once per round or once per power turn, depending on a cadence that neither the design nor the docs fix. If the event pass runs after a power's decision stage and before its timeout pass, a new prompt is answered with its default before the player sees it.
- **Suggestion:** state the cadence (for example once per power turn, before that power's decision stage) in the doc comment of `evaluate_campaign_events` and in `turn_engine`'s design.

### 5. The follow-up calls a caller owes are named only in the design

- **Where:** design §2.1 (line 38); `crates/campaign_and_events/src/actions.rs:28-39`, `src/capitulation.rs:31-38`, `src/lib.rs`.
- **What:** the routing duty (`HexCaptured` → `reconcile_captured_facility`, `NationCapitulated` → `prune_capitulated_production_orders`, then `recompute_supply`) appears in one design sentence and in no doc comment of the crate.
- **Why it matters downstream:** `RespondDecision` is a player action that can run `TransferHexes` and so emit `HexCaptured`. `mutate_world` is refused in `Stage2Strategic`, so the reconciliation has to run inside the same `execute_action` closure. Ships and wings at a port or airfield that changes owner stay where they are until that call is made; Cut 10 tolerates the state, but it must not last past the action.
- **Suggestion:** add an "After this call" paragraph to the four functions that can return `HexCaptured` (`execute_campaign_action`, `evaluate_campaign_events`, `resolve_expired_pending_decisions`, `evaluate_capitulations`): reconcile each captured hex in the same closure, and read the hex's live owner, because two events in one pass can transfer the same hex.

### 6. No read-only way to get the victory-point totals

- **Where:** `crates/campaign_and_events/src/victory.rs:25-28` and `:78-80`.
- **What:** `compute_active_victory_points` takes `&WorldState` but is private. The only public route to the totals is `evaluate_victory(&mut WorldState, ..)`, which can declare a victor.
- **Scenario:** a scoreboard during play, or the end screen after `TriggerVictory`, needs the totals. After a victory the session refuses `mutate_world`, so the client has to clone the world to call a mutating function.
- **Suggestion:** export a read-only `victory_points(&WorldState)`.

## What `naval_and_air_ops` relies on (no change requested)

- `evaluate_capitulations` removes every force of a capitulating nation before it sets the flag. Cut 10 also tolerates a unit of a non-active nation left on the map (which `sim_core::capitulate_nation` alone would leave): such a unit is never fought, and it stops a landing with the troops kept aboard.
- Land hexes of a capitulated nation with no eligible conqueror stay owned by it and produce no `HexCaptured` (`capitulation.rs:75-77`). Other nations' ships and wings based there are then never reconciled. The next victory check normally ends the match, so this looks terminal, but `turn_engine` should know the case exists.
- Capitulation never clears air directives or convoy missions of surviving forces. Cut 10's convoy step and support step re-check each mission's rules when they run, so a stale mission has no effect.

## Checked and found sound

- No `HashMap`, `HashSet`, float or random draw in `src/`; ordering comes from `BTreeMap` and `HexId`.
- Grants, gauges and calendar arithmetic are checked, clamped or saturating; entity-sequence headroom is checked before any mutation.
- Simultaneous capitulations use one snapshot and pick conquerors only from survivors.
- Absent and enemy-owned decisions return the same error in validator and executor.
- Effects that target unspawned or capitulated nations are no-ops, with tests.

## Owner Response

_(for Machine 1)_
