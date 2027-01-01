# Machine 2 Progress

| Cut | Branch | Status |
| :--- | :--- | :--- |
| 10 `naval_and_air_ops` | `cut-10-naval-and-air-ops` | `VERIFIED` (171/171 native, 2/2 `wasm32`, test audit and code critic approved); pushed |
| 17 `europe_atlantic_scenario` | `cut-17-europe-atlantic-scenario` | `VERIFIED` (155/155 native, 2/2 `wasm32`, test audit and code critic approved); peer-reviewed by Machine 1 and answered; merged into `goal-mode` |
| 13 `standard_ai` | `cut-13-standard-ai` | Design written and reviewed (2 rounds, 100 findings decided, no blocker open; DEC-M2-114 to DEC-M2-116); build not started |
| 14 `wasm_bridge` | `cut-14-wasm-bridge` | Waiting for Cuts 12 and 13 |
| 15 `map_renderer` | `cut-15-map-renderer` | Waiting for Cut 14 |
| 16 `web_client` | `cut-16-web-client` | Waiting for Cut 15 |

## Checks on this computer

- Baseline before Cut 10 (Linux, Rust 1.100.1, Node 22.24.0): native tests, `wasm32` tests and `xtask check` passed at `683113d`.
- After Cut 10 (`a940c39`): 652 workspace tests passed, `wasm32` parity 2/2, `xtask check` up to date.

- After Cut 17, with current `goal-mode` merged in (Cut 10 and DEC-088): 939 workspace tests passed, `wasm32` hash tests 2/2, `clippy` and `xtask check` clean.

## Open notes

For Machine 1's `turn_engine` (Cut 10 design §2.2.3 and §2.9 have the full call contract):

- The call is `reconcile_captured_facility(world, hex, new_owner)`. The brief still shows an `old_owner` input.
- `FacilityReconciled` events come back already attributed to a side. The Cut 9 design says `turn_engine` attributes them; it must not do so again.
- Call `expire_power_missions` at a power's turn start and right after a major power capitulates.
- `sim_core::capitulate_nation` alone leaves a nation's units on the map. Cut 10 tolerates such units (they are never fought and they stop a landing, design §2.6) but does not define combat against them; `campaign_and_events::evaluate_capitulations` removes them first.

For the cuts that build on the Europe pack: `docs/openspec/specs/europe_atlantic_scenario/handoff_notes.md`.
