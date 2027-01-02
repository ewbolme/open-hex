# Machine 2 Progress

| Cut | Branch | Status |
| :--- | :--- | :--- |
| 10 `naval_and_air_ops` | `cut-10-naval-and-air-ops` | `VERIFIED` (171/171 native, 2/2 `wasm32`, test audit and code critic approved); pushed |
| 17 `europe_atlantic_scenario` | `cut-17-europe-atlantic-scenario` | `VERIFIED` (155/155 native, 2/2 `wasm32`, test audit and code critic approved); peer-reviewed by Machine 1 and answered; merged into `goal-mode` |
| 13 `standard_ai` | `cut-13-standard-ai` | `VERIFIED` as the functional AI, version 1 (194 crate tests, 5 on `wasm32`, test audit and code critic approved, eight whole games on the real pack); play quality moved to Cut 19 (DEC-M2-145); reviewed by Machine 1 on 2027-01-01 (approved: 0 blockers, 0 majors, 2 medium, 4 low) and answered with one bounded revision (195 crate tests, DEC-M2-153); merged into `goal-mode` together with Cut 18 |
| 18 `ai_gym` | `cut-18-ai-gym` | `VERIFIED` (315 native tests, empty on `wasm32`, test audit and code critic approved, live checks on the real pack); pushed. On 2027-01-01 the branch was moved forward to the head of `cut-13-standard-ai`, which carries the gym's `merge` command and its repairs, so both branches hold the same commit. Machine 1 reviewed it on Windows on 2027-01-01 (1 blocker, 2 majors, 1 medium, 2 low); answered with one bounded revision (317 native tests on Linux; DEC-M2-152). The revision is not run on Windows: Machine 1 is asked to run it there again. Merged into `goal-mode` together with Cut 13 |
| 19 `ai_play_quality` | none yet | Registered in the brief; no design yet. Input: `docs/openspec/specs/ai_play_quality/scope_from_standard_ai.md`. Waits for the owner's go-ahead |
| 14 `wasm_bridge` | `cut-14-wasm-bridge` | `VERIFIED` on 2027-01-02 (212 crate tests, 7 on `wasm32`, 163 package tests; test audit approved; code critic approved in three rounds, the last a full sweep, so every production file has a clean audit; Node story and browser trial on the real pack passed); three faults of earlier cuts fixed at the source (DEC-M2-156); peer-reviewed by Machine 1 on 2027-01-02 (0 blockers, 3 medium, 1 low) and answered with one revision (164 package tests); the Windows repairs are not confirmed on Windows; merged into `goal-mode` |
| 15 `map_renderer` | `cut-15-map-renderer` | Hold lifted by the owner on 2027-01-01; follows Cut 14 |
| 16 `web_client` | `cut-16-web-client` | Hold lifted by the owner on 2027-01-01; follows Cut 15 |

## Checks on this computer

- Baseline before Cut 10 (Linux, Rust 1.100.1, Node 22.24.0): native tests, `wasm32` tests and `xtask check` passed at `683113d`.
- After Cut 10 (`a940c39`): 652 workspace tests passed, `wasm32` parity 2/2, `xtask check` up to date.

- After Cut 17, with current `goal-mode` merged in (Cut 10 and DEC-088): 939 workspace tests passed, `wasm32` hash tests 2/2, `clippy` and `xtask check` clean.

- After Cut 18 (`088db4a`, stacked on the unfinished Cut 13): 1,487 workspace tests passed and 2 failed (the harness's two AI hash tests, which wait on the recorded value of the Cut 13 build); `clippy` and `xtask check` clean. Gym figures on the real pack are in `docs/openspec/specs/ai_gym/handoff_notes.md`.

- After Cut 13 (2027-01-01): 1,521 workspace tests passed, 5 `wasm32` tests passed (with both AI hash tests), `clippy` and `xtask check` clean, the harness's six release tests over eight whole games on the real pack passed. Cost figures and the faults of play are in `docs/openspec/specs/standard_ai/handoff_notes.md`.

- After Cut 14 (2027-01-02): 1,859 workspace tests passed, 7 `wasm32` tests of `wasm_bridge` passed, 163 tests of `@open-hex/wasm-bridge` passed, `clippy` (native and `wasm32`) and `xtask check` clean, `pnpm -r run build` and `pnpm -r run test` passed. `PROTOCOL_ABI_VERSION` is `461980c4…e8183`. From this cut on the package build needs `wasm-pack` and the pinned `wasm-bindgen-cli`.

- After both review answers, with `goal-mode` (Cut 12 `match_protocol`) merged in (2027-01-01, Linux only): 1,633 workspace tests passed (109 of them in `match_protocol`), 6 `wasm32` tests passed, `clippy` on the workspace and on `wasm32` and `xtask check` clean, the harness's six release tests over eight whole games passed. What Machine 1 found on Windows and what is still open there is in `docs/openspec/specs/ai_gym/handoff_notes.md` ("On Windows").

## Open notes

For Machine 1's `turn_engine` (Cut 10 design §2.2.3 and §2.9 have the full call contract):

- The call is `reconcile_captured_facility(world, hex, new_owner)`. The brief still shows an `old_owner` input.
- `FacilityReconciled` events come back already attributed to a side. The Cut 9 design says `turn_engine` attributes them; it must not do so again.
- Call `expire_power_missions` at a power's turn start and right after a major power capitulates.
- `sim_core::capitulate_nation` alone leaves a nation's units on the map. Cut 10 tolerates such units (they are never fought and they stop a landing, design §2.6) but does not define combat against them; `campaign_and_events::evaluate_capitulations` removes them first.

For the cuts that build on the Europe pack: `docs/openspec/specs/europe_atlantic_scenario/handoff_notes.md`.
