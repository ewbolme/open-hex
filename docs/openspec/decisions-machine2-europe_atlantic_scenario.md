# Machine 2 decision ledger: `europe_atlantic_scenario` (Cut 17)

Every entry is an Elephant decision made under the user's delegation, never human approval. Blind reviewers do not read this file.

### DEC-M2-101 — Design discovery answers (`europe_atlantic_scenario`)
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `europe_atlantic_scenario`
- **Impact:** High (sets the size and scope of the first playable scenario)
- **Decisions:**
  1. **Map:** `64 × 42` hexes at about 100 km per hex, Europe from 11° W to 51° E and 34° N to 71.5° N, with a compressed Atlantic strip of 15 columns that holds Iceland and three North American ports. Alternative: about 50 km per hex, four times the hexes; rejected because no cut has yet shown engine or client performance at that size.
  2. **Calendar:** 1939-09-01, 14 days per round, 150 rounds.
  3. **Powers:** `uk`, `france`, `ussr`, `usa` on the Allied side and `germany`, `italy` on the Axis side; the USSR and the USA start not at war. The schema allows no neutral major power and no change of side, so the 1939 pact cannot be modelled.
  4. **Minor nations:** `poland` and `slovakia` aligned; 17 unaligned, each on its own neutral side; no spawnable nation.
  5. **Two parts:** a static pack and a separate harness crate `crates/europe_atlantic_harness`, which holds the readable map source and the checks (RSK-026). The harness is added to the root `Cargo.toml`, which the user's prompt allows for the cut's own crate.
  6. **Formats:** a derived `data/map.json` and eight hand-written TOML modules.
  7. **Text:** prompt and label keys are English sentences that a client can show directly, because the schema has no display text and allows no text file.
  8. **Licence:** `CC0-1.0`.
  9. **Multi-turn AI campaigns** are not claimed by this cut: `turn_engine` and `standard_ai` do not exist yet. Cut 13 adds the headless game to the harness and Cut 16 plays the pack in the browser.
- **Stage approvals:** Stages 1 to 3 and promotion approved by the Elephant on 2026-12-31.
- **How to Revisit:** `docs/openspec/specs/europe_atlantic_scenario/design.md`.

### DEC-M2-102 — Map scale corrected to H3 resolution-4 size (supersedes item 1 of `DEC-M2-101`)
- **Authority:** User decision on 2026-12-31 ("res 4"); the frame details are an Elephant decision
- **Cut:** `europe_atlantic_scenario`
- **Impact:** High
- **What was wrong:** The Elephant chose `64 × 42` hexes at about 100 km per hex, reading "smallest playable MVP" as "small map". The user rejected it: a large map is the real target, and the roadmap's limits and renderer rules already assume large maps. No earlier cut or document asked for a small scenario.
- **Decision:** Hexes of about 45 km from centre to centre, the size of an H3 resolution-4 cell. H3 is a size and visual reference only; the grid stays flat-top `odd-q`. Frame: Lambert conformal conic projection, `160 × 104` hexes (16,640): 132 columns for Europe from Lisbon and Casablanca to Baku and from north of the North Cape to Cairo and Suez, plus a compressed Atlantic strip of 28 columns. The North African coast is now in scope, because Italy is a major power.
- **Evidence (scratch stress test, native release build, crates on `goal-mode`):** on synthetic maps of 10,752, 24,192 and 100,000 hexes with 500, 1,182 and 5,000 ground units: scenario load 8, 19 and 90 ms; `recompute_supply` 3, 7 and 29 ms; one side's fog-of-war view 1.3, 3 and 11 ms; viewport query 0.3 to 0.4 ms at every size; validating or executing one ground order under 0.01 ms. Not measured: `wasm32`, combat, ships, aircraft, the AI.
- **Gap noted:** no design from Cut 4 on, Cut 10 included, states or tests per-turn speed on a large map.
- **How to Revisit:** `design.md` §2.3.1.

### DEC-M2-103 — The map leaves out the Arctic (amends the frame in `DEC-M2-102`)
- **Authority:** User decision on 2026-12-31 ("we can not include the arctic circle"); the exact edge is an Elephant decision
- **Cut:** `europe_atlantic_scenario`
- **Impact:** Medium
- **Decision:** The north edge moves down from beyond the North Cape to about the Arctic Circle. A straight map edge cannot follow a curved parallel, so the edge sits two to three hexes north of Arkhangelsk: it reaches about 67.3° N in mid-Scandinavia and lies south of the circle over Russia and the Atlantic. Frame: `160 × 92` hexes (14,720), twelve rows fewer than before.
- **Consequences:** Murmansk, Narvik, Kiruna, Petsamo and the North Cape are off the map. Arkhangelsk replaces Murmansk as the northern Soviet port and convoy end. The Gällivare ore field and Luleå stay on the map, so Swedish ore ships through the Baltic only; the Narvik ore route is not modelled.
- **How to Revisit:** `design.md` §2.3.1.
