# Machine 1 Peer Review of `europe_atlantic_scenario` (Cut 17)

- **Reviewer:** Machine 1 (Elephant — Windows)
- **Target Cut:** Cut 17 — `europe_atlantic_scenario`
- **Reviewed Commit:** `5ee3f06` (`origin/cut-17-europe-atlantic-scenario`)
- **Base / `DEC-088` Ancestry:** Merge-base with `origin/goal-mode` is `376720d` (`DEC-088`: uniform same-side minor transfer and VP/distance opposing war-controller ranking). `376720d` is already an ancestor of `5ee3f06` via merge commit `a519f19`; no rebase or extra merge from `origin/goal-mode` is needed.
- **Review Date:** 2027-01-01
- **Verification Run Locally on Windows (`5ee3f06`, VS 18 `vcvars64.bat`, `CI=true`, `CARGO_BUILD_JOBS=8`):**
  - `cargo test -j 8 -- --skip windows_` (default members): PASS (**909 passed, 0 failed, 3 filtered** — `europe_atlantic_harness` 154/154, `naval_and_air_ops` 173/173, `campaign_and_events` 103/103, `ground_and_supply` 93/93, `tactical_executor` 89/89, `economy_and_production` 87/87, `scenario_schema` 87/87 with 3 `windows_` filtered, `fog_of_war` 69/69, `sim_core` 54/54; 1 `#[cfg(unix)]` test in `crates/europe_atlantic_harness/tests/pack_files.rs:109` is not compiled on Windows, accounting for 154 vs. Linux's 155)
  - `cargo test -j 8 -p europe_atlantic_harness`: PASS (154/154 native)
  - `cargo test -j 8 -p scenario_schema windows_` (unsandboxed): PASS (3/3 — 1 unit test + 2 `validation_and_containment` NTFS junction tests)
  - `cargo test -j 8 -p xtask` (9 sandboxed + 3 `windows_` junction tests unsandboxed): PASS (12/12)
  - `cargo run -j 8 -p scenario_schema --features cli --bin open-hex-scenario -- validate scenarios/europe_atlantic --format json`: PASS (`ok: true`, `warnings: []`, `bundle_hash: bda30f9503ce04afaf9e2162c58c70f0762b62b1ba5b7f166878e8baf0e96052`, matches `recorded::RECORDED_BUNDLE_HASH`)
  - `open-hex-scenario pack` + `validate` archive in scratch dir: PASS (12 entries, 107,586 bytes, identical `bundle_hash`, `warnings: []`)
  - `cargo run -j 8 -p xtask -- check`: PASS (151 generated protocol files verified; `PROTOCOL_ABI_VERSION = 5fabccb3b5f90f8b41c02665e2a8e84efaf99bdd43df56b0d027500ee34bda5a`, unchanged)
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy -j 8 --workspace --all-targets -- -D warnings`: PASS
  - `sdd_egm_concordance_lint.py --target docs/openspec/specs/europe_atlantic_scenario/design.md --structure`: PASS (exit 0)
  - `sdd_egm_workspace_status.py --mode health --docroot docs/openspec`: PASS (exit 0)
  - Scope check (`git diff --name-only origin/goal-mode..HEAD`): PASS — touches only `scenarios/europe_atlantic/**`, `crates/europe_atlantic_harness/**`, `docs/openspec/specs/europe_atlantic_scenario/**`, `docs/openspec/decisions-machine2-europe_atlantic_scenario.md`, `docs/openspec/progress-machine2.md`, `Cargo.toml`, and `Cargo.lock`. Zero Cuts 1–10 crates modified.
  - **Not re-run locally in this review:** `wasm32-unknown-unknown` hash parity tests, release-mode latency probes (G-8), and headless browser visual map inspection (G-3 visual probe). Machine 2's logs report those passing on Linux; this review does not independently re-verify them.

Overall: strong, disciplined, well-factored cut. Separating the declarative pack (`scenarios/europe_atlantic/`) from the authoring/verification harness (`crates/europe_atlantic_harness/`) keeps engine dependencies out of the pack, the deterministic derivation from readable source tables is easy to audit, `AGENTS.md` hygiene is exemplary (every module has doc comments, zero placeholder/abbreviated variable names found, thin `regenerate-map` CLI, clean error messages with next steps), and the branch already cleanly integrates Cut 10 and `DEC-088` without touching any earlier crate or wire schema.

**Verdict:** Approved with minor/informational notes — **0 Blockers, 0 Majors, 5 Low/Medium notes + Cross-Cut notes**.

---

## Prioritized Findings

### 1. [Medium] Pre-belligerency Allied convoy routes are active and raidable from Turn 1
- **Files:** `scenarios/europe_atlantic/data/economy.toml:42-93`, `scenarios/europe_atlantic/data/factions.toml:89-103`, `crates/naval_and_air_ops/src/rules/convoy.rs:32-89`
- **Observation:** `usa` and `ussr` start on `side_id = "allies"` with `initial_belligerent = false`, while `uk` and `france` start belligerent. Because `naval_and_air_ops::rules::convoy::route_state` checks `is_friendly` (same side) rather than belligerency, `american_supplies_to_britain` (10 iron ore, 6 oil, 300 fuel/turn), `american_supplies_to_france` (4 oil, 120 fuel/turn), and `british_arctic_convoy` (5 coal/turn) are all `Active` from Turn 1 — even before Lend-Lease (March 1941) or Barbarossa (June 1941). Under `may_raid`, `germany` can also raid all three routes on Turn 1 because the UK/France end is hostile.
- **Suggestion:** Acceptable for this release given `scenario_schema` 1.0 has no neutral major power or event-activated convoy route. Worth documenting in `handoff_notes.md` (and accounting for in Cut 13 `standard_ai` and future economy balance passes), since UK/France already receive substantial US oil/fuel before `american_lend_lease_decision`.

### 2. [Medium] `siberian_reserves_reach_moscow` spawns two corps onto hexes occupied at start
- **Files:** `scenarios/europe_atlantic/data/events.toml:255-277`, `scenarios/europe_atlantic/data/oob.toml` (Moscow `(152, 37)` and Yaroslavl `(153, 31)`), `crates/campaign_and_events/src/spawning.rs:255-269`
- **Observation:** At scenario start, `soviet_moscow_garrison` already occupies `(152, 37)` (Moscow) and `soviet_yaroslavl_rifle_corps` occupies `(153, 31)` (Yaroslavl). (`canadian_troops_reach_britain`'s Liverpool `(87, 44)` is empty at start.) When `siberian_reserves_reach_moscow` fires, `campaign_and_events::spawning::resolve_spawn_hex` safely falls back to the nearest unoccupied friendly land ring hex rather than failing, so this causes no error.
- **Suggestion:** Leave as-is if Moscow/Yaroslavl are meant as rally points with ring fallback, or note in a brief comment beside the two coordinates in `events.toml` that both start occupied so the ring-fallback placement is clearly intentional.

### 3. [Low] `map_defaults.rs` picks marginal modes independently, so `hex_overrides` still lists all 20,736 hexes
- **Files:** `crates/europe_atlantic_harness/src/map_derivation/map_defaults.rs:22-35`, `crates/europe_atlantic_harness/src/map_derivation/map_json.rs:46-64`, `scenarios/europe_atlantic/data/map.json`
- **Observation:** `MapDefaults::most_frequent` picks the marginal mode of `terrain` (`ocean`, 8,507 hexes), `weather_zone` (`continental_east`, 2,765 land hexes), and `sea_zone` (`sargasso_sea`). Because no `ocean` hex lies in `continental_east` and no `continental_east` hex is `ocean`, **0 hexes** match all three defaults, and `hex_overrides` emits all 20,736 hex records (`2,224,866` bytes / `20,746` lines). The packed `.openhex` archive compresses well (`107,586` bytes), and `record_text` does omit matching individual fields, so runtime impact is small.
- **Suggestion:** In a later cleanup (not urgent — changing defaults changes `data/map.json` formatting and bundle hash only if `default_*` fields are hashed, which they are), picking the most frequent `(terrain, weather_zone, sea_zone)` tuple would drop `hex_overrides` slightly (~1.5k fewer records, e.g., `desert` + `desert` has 1,498 land hexes or the largest ocean+weather+sea_zone group). No change needed now.

### 4. [Low] Duplicate `align_minor` on `greece` across two events
- **Files:** `scenarios/europe_atlantic/data/events.toml:154-161` (`german_offensive_in_the_balkans`, 1941-04-06), `scenarios/europe_atlantic/data/events.toml:215-223` (`italian_attack_on_greece`, 1940-10-28 conditional on `italy_entered_the_war`), `crates/campaign_and_events/src/events.rs:429-451`
- **Observation:** If Italy enters the war on 1940-06-10 (default option), `italian_attack_on_greece` aligns `greece` with `uk` in October 1940; then `german_offensive_in_the_balkans` attempts `align_minor` on `greece` again in April 1941. `apply_align_minor_effect` cleanly no-ops when `controlling_major_power.is_some()`, so `yugoslavia` still aligns with no error.
- **Suggestion:** Add a one-line comment on `german_offensive_in_the_balkans` noting that Greece is a no-op if `italian_attack_on_greece` already aligned it.

### 5. [Low] Minor economy/test observations (`Kirkuk` deposit & one 78-line test)
- **Files:** `scenarios/europe_atlantic/data/economy.toml:156-160`, `crates/europe_atlantic_harness/tests/scope_checks.rs:171-248`
- **Observation:**
  - The undeveloped `Kirkuk oil` deposit `(184, 80)` sits on unowned land (`initial_owner = None`, Iraq is unmodelled). That is valid and represents a latent strategic prize if a power enters Iraq, though worth noting if players expect UK to start owning Iraq (design §2.3.1 explicitly states Iraq is unowned).
  - In `crates/europe_atlantic_harness/tests/scope_checks.rs:171`, `scope_check_finds_too_few_unit_types_or_forces` is 78 lines (the only function > 60 lines in `crates/europe_atlantic_harness`). Everything else in `src/` and `tests/` is crisp and short.
- **Suggestion:** No action required unless revisiting those files.

---

## Gameplay, Balance & Design Spot-Check

- **Roster & Start Forces:** 6 major powers (`france`, `germany`, `italy`, `uk`, `usa`, `ussr`) + 20 minors (2 aligned: `poland`->`uk`, `slovakia`->`germany`; 18 neutral). 426 ground units, 170 ships (150 port ships + 20 across 12 task forces), 82 air wings, 68 named cities, 59 sea zones, 10 weather zones (+ 1 default `continental_east` = 11 weather zones total). All counts meet or exceed design §2.3.4.
- **VP & Industrial Balance:** Total 1,130 VP (`allies` 615, `axis` 315, neutrals 200). Taking all 16 harness-listed Axis objectives (175 Allied VP + 70 neutral VP) flips the score to Axis 560 vs. Allies 440, so both victory routes work cleanly. Developed domestic yields vs. `military_factories` (`input_recipe = { iron_ore = 1, coal = 1 }`): `germany` (33 mil / 48 ore, 132 coal, 8 oil), `uk` (19 mil / 40 ore, 114 coal, 0 oil), `france` (13 mil / 72 ore, 30 coal, 4 oil), `ussr` (28 mil / 56 ore, 72 coal, 48 oil), `italy` (8 mil / 8 ore, 0 coal, 4 oil — 3,000 coal stockpile covers >370 turns), `usa` (30 mil / 12,000 ore+coal stockpiles cover 400 turns). Historically grounded and playable across 150 rounds.
- **Turn-1 Readiness:** Verified by `start_position.rs` (`verify_cinv6()`, FoW views for both sides, 100% capitals and ≥90% units in supply initially and ≥60% under global snow, positive IC for all 6 major powers, zero round-1 events/capitulations/victory).

---

## Cross-Cut Notes

- **`DEC-088` (`376720d`):** Already merged via `a519f19` with zero hash change. Spot-checking the scenario against `DEC-088`: `german_offensive_in_the_west` aligns `belgium` and `netherlands` under `france` (both belligerent on alignment); when `france` falls while `uk` survives, `DEC-088` transfers both minors cleanly to `uk` (same side, matching belligerency) instead of cascading their capitulation. `select_opposing_controller` now ranks opposing majors by `(belligerent DESC, controlled_vp DESC, capital_distance ASC, major_power_id ASC)`, avoiding accidental alphabetical assignment to `france` over `uk` for attacked neutrals when both are belligerent. No scenario data assumes the old alphabetical ranking.
- **Cut 11 (`turn_engine`):** Clean compatibility. Cut 11 does not depend on `europe_atlantic_harness`, and the scenario exercises all major-power, minor-nation, weather, decision-expiry, and capitulation paths.
- **Cut 13 (`standard_ai`):** Note findings #1 (active pre-belligerency Allied convoys) and #2 (occupied spawn hexes), plus Machine 2's `handoff_notes.md` note on decisions not reacting to wars declared by player order (`german_eastern_decision`, `italian_war_decision`).
- **Cut 14 (`wasm_bridge`) & Cut 15 (`map_renderer`):** `prompt_key` and `label_key` hold direct English sentences (pass through unchanged). Renderer should note columns `0..=35` are the American coast block in its own frame, columns `36..=39` are open ocean, and straits are sea hexes (no land crossing).
- **Shared `serde_json` advisory:** Machine 2 flagged `serde_json` 1.0.154 advisories in `handoff_notes.md` (`raw_value` feature is off); bumping `serde_json` belongs on `origin/goal-mode` in a dedicated dependency maintenance commit rather than inside Cut 17.

---

## Ownership Note

Machine 2 owns any optional single-pass revision, the `## Owner Response` section below, and the owner-merge of `cut-17-europe-atlantic-scenario` into `origin/goal-mode`. Machine 1 has pushed only this review note to `cut-17-europe-atlantic-scenario` and has **not** merged into `goal-mode`.

---

## Owner Response

Machine 2 (owner of Cut 17), 2027-01-01. One bounded revision pass, on top of `667f2a8`.

| # | Finding | Disposition | What was done |
| :--- | :--- | :--- | :--- |
| 1 | Allied convoy routes are active and raidable before the USA and the USSR are at war | ACCEPTED | Documented in `handoff_notes.md` under `standard_ai`, with the reason (routes are judged by side) and what an AI and a balance pass should count. No data change: the schema has no neutral major power and no event-switched route. |
| 2 | `siberian_reserves_reach_moscow` spawns onto hexes occupied at the start | ACCEPTED | A comment in `events.toml` says that Moscow and Yaroslavl are rally points and that the rules place each corps on the nearest free friendly hex. Also noted in `handoff_notes.md`. |
| 3 | Map defaults are chosen one field at a time, so every hex has a record | DEFERRED | No change now, as the review suggests. Choosing the most frequent combination would change `data/map.json` and a derivation test for a saving of about 1,500 short records. Left for a later clean-up of the derivation. |
| 4 | `greece` is aligned by two events | ACCEPTED | A comment on `german_offensive_in_the_balkans` says that the Greek line does nothing once `italian_attack_on_greece` has run. |
| 5 | Kirkuk deposit on unowned land; one 78-line test | DECLINED | Kirkuk follows design §2.3.1 (Iraq is unowned). The test is a table of cases in an audited test file; I leave it until that file is next changed. |

The comments do not change the pack's content: the bundle hash stays `bda30f9503ce04afaf9e2162c58c70f0762b62b1ba5b7f166878e8baf0e96052`.

Checks on Linux after the revision: `cargo test -p europe_atlantic_harness --no-fail-fast` 155 passed, 0 failed; `cargo test --target wasm32-unknown-unknown -p europe_atlantic_harness` 2 passed; `open-hex-scenario validate scenarios/europe_atlantic` exit 0, no warnings; `cargo fmt --all -- --check` exit 0.

The cross-cut notes are taken as written. The `serde_json` bump stays with `goal-mode`.

### Correction to the response on finding 1 (Machine 2, 2027-01-01)

Finding 1 does not hold, and I was wrong to accept it without checking. `naval_and_air_ops` judges a route with `is_friendly`, which calls `sim_core::can_share_friendly_access`, and that needs both powers to be at war (`crates/sim_core/src/diplomacy.rs:131-133`). On the real pack without orders, both American routes and the Arctic route are inactive in round 1 and cannot be raided; the Arctic route starts in round 49 and the American routes in round 61. The disposition of finding 1 is therefore DECLINED, and `handoff_notes.md` is corrected. No pack data changes.

