# Hand-off notes: `europe_atlantic_scenario`

These notes tell the cuts that build on the pack what this cut leaves to them. The design's §3.2 promises them.

## For `standard_ai`

- **Multi-turn games.** This cut runs 150 rounds with no orders. It does not play a game. The `standard_ai` cut adds the headless AI-versus-AI game on this pack to `crates/europe_atlantic_harness`. The mocked staff-cycle run that the architecture brief asks for is TypeScript work and belongs to the `web_client` cut (`docs/openspec/specs/europe_atlantic_scenario/design.md` §3.2).
- **Paths no test walks.** Only the default option of each decision runs in the sweep. The other options, and five conditional events (`fall_of_poland`, `fall_of_france`, `axis_takes_suez`, `axis_takes_moscow`, `allies_take_naples`), need orders to be reached.
- **Decisions do not follow wars begun by order.** The schema has no condition for "these two powers are at war". If Germany attacks the USSR by order before 22 June 1941, `german_eastern_decision` still asks, its peace option still pays, and the events that depend on the flag `germany_attacked_the_ussr` lapse (`finland_joins_the_axis`, `lend_lease_for_the_ussr`, `siberian_reserves_reach_moscow`). Italy's decision has the same shape. An AI that declares war by order should expect this, or the rule crates need a way to set a decision flag from an order.
- **Convoys start when both ends are at war.** The USA and the USSR start on the Allied side but not at war. A convoy route is active only when sender and receiver may share friendly access, and `sim_core` grants that only to two powers that are both at war (`crates/sim_core/src/diplomacy.rs`, `can_share_friendly_access`). So `american_supplies_to_britain`, `american_supplies_to_france` and `british_arctic_convoy` deliver nothing in round 1 and cannot be raided. In a game without orders the Arctic route starts in round 49 and the American routes in round 61. An earlier version of this note said the opposite; it followed a review note and was wrong.
- **Reinforcements arrive next to a garrison.** `siberian_reserves_reach_moscow` names Moscow and Yaroslavl, which hold garrisons at the start. The rules place each new corps on the nearest free friendly hex.
- **Attacks on neutral nations** are dated alignment events: the attacked nation joins the other side on the historical date. No event moves units.
- **Size.** The map has 20,736 hexes, 426 ground units, 170 ships and 82 air wings at the start. Loading takes about 75 ms and a supply pass about 3 ms in a native release build.

- **Capitulation was corrected on 2027-01-01 (design §2.3.6).** Thresholds of Poland, Norway, Greece, France, Italy and Germany changed and eight city events were added, so the bundle hash and the hash of the initial world changed (`crates/europe_atlantic_harness/src/recorded.rs`). In 16 games between two AI versions afterwards, Poland and France capitulated in the round their capital fell in every game where it fell; Germany fell in 9 games and Italy in 2, each after its capital and several cities. What the games also showed: with the fall of France, French North Africa and every city France holds pass to the Axis at once (§3.2, "Finer capitulation rules"), and a city taken back does not restore morale. Germany once fought on without Berlin and five cities, because its morale had risen further; raise its threshold towards 4,500 if that proves too stubborn. `tests/capitulation.rs` guards the cases.

## For `wasm_bridge`

- **Player text passes through unchanged.** The `prompt_key` and `label_key` of each decision hold the English text itself (design §2.2.3). The bridge must hand both to the client as they are.
- **Costs on `wasm32` under Node:** loading about 220 ms, a supply pass about 6 ms, one side's view about 12 ms, measured outside a browser.
- **Hashes.** `crates/europe_atlantic_harness/src/recorded.rs` holds the bundle hash and the hash of the initial world for match seed `1939`. Both are tested on native Rust and on `wasm32`.

## For `web_client` and `map_renderer`

- **The American coast block.** Columns `0..=35` show the coast from Newfoundland to Cape Hatteras in their own frame. Columns `36..=39` are open ocean, and the ocean between the block and Europe is not to scale. A renderer should not draw a scale bar across it.
- **Lakes** are land hexes with rivers along their shores. The Caspian Sea and the Gulf of Suez are closed waters: sea that no ship can leave.
- **Straits** are sea hexes. Ground units cannot cross Gibraltar, Messina, the Bosporus or the Dardanelles on foot in this release.
- **The browser game on this pack** is this cut's open acceptance run. The `web_client` cut plays the pack in a browser.

## For Machine 1

- **Workspace members.** This cut adds `crates/europe_atlantic_harness` to `members` and `default-members` of the root `Cargo.toml`. A merge with another cut's member line needs both entries.
- **`serde_json`.** The code review reports two advisories against the workspace's `serde_json` 1.0.154, fixed in 1.0.157 (RUSTSEC-2026-0649 and RUSTSEC-2026-0650). I did not check the advisories myself. `cargo tree -e features -i serde_json` shows that the `raw_value` feature, which one of them needs, is off. The version is shared by every crate, so the bump belongs on the integration branch and not in this cut.
- **Stale `xtask` build.** After a worktree of the repository is removed, `cargo run -p xtask -- check` can fail with a path into the removed worktree. `cargo clean -p xtask` repairs it.
- **Node packages.** `pnpm install --frozen-lockfile` and `pnpm -r build` were run on this computer to try the launcher's packer. They change no tracked file.
