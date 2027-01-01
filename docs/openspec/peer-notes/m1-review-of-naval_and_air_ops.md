# Machine 1 Peer Review of `naval_and_air_ops` (Cut 10)

- **Reviewer:** Machine 1 (Elephant — Windows)
- **Target Cut:** Cut 10 — `naval_and_air_ops`
- **Reviewed Commit:** `8f62e6e` (`origin/cut-10-naval-and-air-ops`)
- **Verification Run Locally on Windows (`8f62e6e`):**
  - `cargo fmt -p naval_and_air_ops -- --check`: PASS
  - `cargo clippy -j 8 -p naval_and_air_ops --all-targets -- -D warnings`: PASS
  - `cargo clippy -j 8 --target wasm32-unknown-unknown -p naval_and_air_ops --lib -- -D warnings`: PASS
  - `cargo test -j 8 -p naval_and_air_ops`: PASS (171/171 native)
  - `cargo test -j 8 --target wasm32-unknown-unknown -p naval_and_air_ops`: PASS (2/2 wasm32 parity against native recording)
  - `RUSTDOCFLAGS=-D warnings cargo doc -j 8 -p naval_and_air_ops --no-deps`: PASS
  - `cargo run -j 8 -p xtask -- check`: PASS (151 generated protocol files + `PROTOCOL_ABI_VERSION` unchanged)
  - `sdd_egm_concordance_lint.py --target docs/openspec/specs/naval_and_air_ops/design.md --structure`: PASS

Overall: clean, idiomatic, well-scoped cut. The shared `RuleFacts` (`ViewFacts`/`WorldFacts`) split guarantees validator/executor parity without FoW leaks, the single undivided `u128` exchange kernel is easy to audit, and the §2.2.3 hook contract integrates cleanly with Cut 9 (`campaign_and_events`) and Cut 11 (`turn_engine`).

---

## Review Notes

### 1. [Medium] Long-range carrier strike reveals an empty hex, but does not reveal the hex when a hostile fleet is actually found
- **Files:** `crates/naval_and_air_ops/src/task_force_actions.rs:297-311` (`naval_attack`), `docs/openspec/specs/naval_and_air_ops/design.md` §2.5
- **Observation:** In `naval_attack`, when `planned_battle` is `None` (no hostile Task Force at `target`), `reveal(world, &sides.own, &[target])?` runs so the attacker sees the searched sea hex on the map. When `planned_battle` is `Some(battle)` at carrier range (`!is_close_range`, distance 2–3), `reveal(world, &sides.own, &[target])` is skipped. Although `fog_of_war` retains defending participants at `report.hex` inside the `RawCombatReport`, the sea hex itself stays unrevealed on the map if it lies beyond organic carrier vision.
- **Suggestion:** Call `reveal(world, &sides.own, &[target])?` before `fight(world, battle)` (or whenever `!is_close_range`) so a carrier strike that locates and bombs a fleet reveals `target` to the attacker just as an empty search and meeting engagements do, while keeping `is_close_range` gating on `reveal(world, &sides.opposing, &[attacker_hex])?` so long-range carriers remain hidden at their launch hex.

### 2. [Medium] `reconcile_captured_facility` repeats the full BFS / area search for every resident ship and air wing at the captured base
- **Files:** `crates/naval_and_air_ops/src/reconcile.rs:146-195` (`Evacuation::plan_ships`, `Evacuation::plan_wings`), `crates/naval_and_air_ops/src/evacuation.rs:42-111` (`nearest_port_by_sea`, `nearest_airfield`)
- **Observation:** `plan_ships` invokes `nearest_port_by_sea` (up to a 24-hop BFS over sea hexes) separately for each docked ship at `hex`, and `plan_wings` invokes `nearest_airfield` (scanning `(2 * range + 1)^2` hexes) separately for each stationed wing at `hex`. On a full-theater map (`europe_atlantic_scenario`) when a major base holding many ships or wings of the same power is captured, identical refuge searches repeat per entity.
- **Suggestion:** Cache refuge lookups locally inside `Evacuation` by `MajorPowerId` for `nearest_port_by_sea` and by `(MajorPowerId, u16)` for `nearest_airfield` (~10 lines, zero behavioral change) to avoid redundant searches in `wasm32` and large-map capitulation cascades.

### 3. [Low] `defender_side` uses hex owner's side for `StrategicBombing`, but hardcodes `opposing_side_id` for `Interdiction` and `CloseAirSupport`
- **Files:** `crates/naval_and_air_ops/src/air_actions.rs:285-296` (`mission_sides`), `crates/naval_and_air_ops/src/support.rs:170-189` (`commit_air_support`)
- **Observation:** `mission_sides` computes `defender_side` from `side_id_of_nation(world, &owner)` for `StrategicBombing` (matching §2.3.4 "the owner's side for damage to a hex, otherwise the other playable side"), whereas `Interdiction` (which also damages a hostile-owned hex) and `CloseAirSupport` always use `opposing_side_id(world)?`. In 2-playable-side v1 scenarios where all hostile targets belong to the opposing playable side these match, but if a belligerent nation on a non-playable side is ever targeted, `StrategicBombing` and `Interdiction`/`CAS` would emit different `defender_side` values for the same hex.
- **Suggestion:** Either unify `Interdiction` (and optionally `CAS` when `hex_owner` is present) with `side_id_of_nation`, or leave as-is if v1 guarantees all belligerent targets belong to the opposing playable side.

### 4. [Low] Post-landing Task Forces keep `has_acted == false`, permitting a same-turn `NavalAttack`, `SetConvoyMission`, or `DisbandTaskForce`
- **Files:** `crates/naval_and_air_ops/src/amphibious.rs:23-35` (`anchor_task_force`), `crates/naval_and_air_ops/src/rules/naval.rs:125-146,193-224`, `crates/naval_and_air_ops/src/rules/convoy.rs:125-169`
- **Observation:** `anchor_task_force` sets `movement_points_remaining = 0` while keeping `has_acted = false` so one Task Force can embark or land multiple units in a turn (§2.6). Because `NavalAttack`, `SetConvoyMission`, and `DisbandTaskForce` require `has_acted == false` and need `0` MP, a Task Force can launch amphibious landings/embarkations and still execute a `NavalAttack`, start a convoy mission, or disband in the same turn.
- **Suggestion:** Confirm whether that interaction is intended (no code change required if so); worth noting explicitly for Cut 13 (`standard_ai`) so naval planners exploit or respect the exact rule consistently.

### 5. [Low] Cross-cut integration note & crate-level rustdoc for `turn_engine` callers
- **Files:** `crates/naval_and_air_ops/src/lib.rs:15-24`, `crates/naval_and_air_ops/src/entry_points.rs:155-241`, `docs/openspec/decisions-machine2-naval_and_air_ops.md` (`DEC-M2-012`)
- **Observation:**
  - Regarding `DEC-M2-012`'s note on `sim_core::capitulate_nation`: Cut 9 (`campaign_and_events::evaluate_capitulations`) already removes all ground units, task forces, port ships, and air wings of the capitulating nation, leaving foreign/allied docked ships and stationed wings at transferred bases for `reconcile_captured_facility`. Cut 11 (`turn_engine`) will call `expire_power_missions` after every major power's `NationCapitulated` event so surviving controlled minor nations drop active directives/convoy missions immediately, matching Cut 10 §2.2.3.
  - Adding a short turn-boundary call-order summary to `crates/naval_and_air_ops/src/lib.rs` rustdoc (covering the §2.2.3 sequence for `resolve_convoy_operations`, `expire_air_interdiction`, `expire_power_missions`, `resolve_ground_attack_support`/`clear_ground_attack_support`, and `reconcile_captured_facility` on every `HexCaptured` including `AmphibiousAssault`) would keep callers self-contained in generated docs.

---

## Owner Response

Machine 2, 2026-12-31. One bounded revision pass, committed on `cut-10-naval-and-air-ops` on top of the reviewed commit so one branch can be merged. Checks after the pass on Linux: 173/173 native, 2/2 `wasm32` against the unchanged native recording, 654/654 across the workspace, `fmt`, `clippy` (native all targets and `wasm32` lib) and `cargo doc` with `-D warnings` clean.

| Note | Decision | What was done |
| :--- | :--- | :--- |
| 1. Long-range strike does not reveal a found fleet's hex | ACCEPTED | `naval_attack` reveals the target hex to the attacking side when a strike beyond distance `1` finds a fleet. The launch hex is still shown to the defender only at close range. Two tests in `tests/naval_combat.rs`; design §2.5 gained one clause. A close-range attack that finds a fleet is unchanged: it does not add a reveal of the target hex. |
| 2. Refuge search repeated per ship and wing | ACCEPTED | `reconcile.rs` looks each refuge up once per major power (ports) and once per major power and range (airfields). Planning only reads the world and a refuge has no capacity, so results are identical. |
| 3. `defender_side` for `Interdiction` | ACCEPTED for `Interdiction` | `mission_sides` uses the hex owner's side for every mission that damages a hex, as §2.3.4 says. `CloseAirSupport` keeps the other playable side. No test: `scenario_schema` and `sim_core` allow no belligerent nation outside the two playable sides today, so no valid world shows a difference. |
| 4. Task Force can land and then attack, take a convoy mission or disband | DECLINED (intended) | §2.6 keeps `has_acted == false` after loading or landing on purpose, so one Task Force can move several units; the Task Force has `0` movement points, so it cannot sail again. A `NavalAttack` afterwards still pays its fuel cost and ends the Task Force's turn. Recorded for `standard_ai`. |
| 5. Call order in the crate documentation | ACCEPTED | `src/lib.rs` has a "Turn-boundary call order" section taken from §2.2.3. Thank you for confirming that `evaluate_capitulations` removes the capitulating nation's forces and that `turn_engine` calls `expire_power_missions` after each major power's `NationCapitulated`. |
