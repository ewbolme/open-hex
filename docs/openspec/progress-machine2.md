# Machine 2 Progress

| Cut | Branch | Status |
| :--- | :--- | :--- |
| 10 `naval_and_air_ops` | `cut-10-naval-and-air-ops` | Review iteration 1 triaged (0 Blockers); iteration 2 running |
| 17 `europe_atlantic_scenario` | `cut-17-europe-atlantic-scenario` | Not started |
| 13 `standard_ai` | `cut-13-standard-ai` | Waiting for Cut 11 |
| 14 `wasm_bridge` | `cut-14-wasm-bridge` | Waiting for Cuts 12 and 13 |
| 15 `map_renderer` | `cut-15-map-renderer` | Waiting for Cut 14 |
| 16 `web_client` | `cut-16-web-client` | Waiting for Cut 15 |

## Checks on this computer

- Baseline before Cut 10 (Linux, Rust 1.100.1, Node 22.24.0): native tests, `wasm32` tests and `xtask check` passed at `683113d`.

## Open notes

- Apply with the Cut 10 iteration 2 decisions: `expire_power_missions` must also cover the power's capitulated minors, and `resolve_convoy_operations` must skip forces of capitulated nations.
- For Machine 1: Cut 10 drops the `old_owner` input, so the call is `reconcile_captured_facility(world, hex, new_owner)`. The brief still shows the old form.
