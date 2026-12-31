# Machine 2 Progress

| Cut | Branch | Status |
| :--- | :--- | :--- |
| 10 `naval_and_air_ops` | `cut-10-naval-and-air-ops` | Design review complete (2 iterations, 0 Blockers); build not started |
| 17 `europe_atlantic_scenario` | `cut-17-europe-atlantic-scenario` | Not started |
| 13 `standard_ai` | `cut-13-standard-ai` | Waiting for Cut 11 |
| 14 `wasm_bridge` | `cut-14-wasm-bridge` | Waiting for Cuts 12 and 13 |
| 15 `map_renderer` | `cut-15-map-renderer` | Waiting for Cut 14 |
| 16 `web_client` | `cut-16-web-client` | Waiting for Cut 15 |

## Checks on this computer

- Baseline before Cut 10 (Linux, Rust 1.100.1, Node 22.24.0): native tests, `wasm32` tests and `xtask check` passed at `683113d`.

## Open notes

For Machine 1's `turn_engine` (Cut 10 design §2.2.3 and §2.9 have the full call contract):

- The call is `reconcile_captured_facility(world, hex, new_owner)`. The brief still shows an `old_owner` input.
- `FacilityReconciled` events come back already attributed to a side. The Cut 9 design says `turn_engine` attributes them; it must not do so again.
- Call `expire_power_missions` at a power's turn start and right after a major power capitulates.
