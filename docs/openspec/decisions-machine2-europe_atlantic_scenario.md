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

### DEC-M2-104 — The north edge keeps Murmansk and Narvik (reverses `DEC-M2-103`)
- **Authority:** User decision on 2026-12-31 ("leave murmansk and narvik they are important"; "convoys are important going to russia in the north - but we dont need the large mostly ice covered areas of the north pole")
- **Cut:** `europe_atlantic_scenario`
- **Impact:** Medium
- **Decision:** The frame is `160 × 104` hexes (16,640) again. The north edge lies two to three hexes north of the North Cape, so a convoy can round it to Murmansk. Nothing further north (Svalbard, the polar ice) is on the map. `DEC-M2-103` was a misreading of the user's message and is void.
- **How to Revisit:** `design.md` §2.3.1.

### DEC-M2-105 — Flat grid at H3 cell size, not H3's own cells
- **Authority:** Elephant decision; the user left it to the Elephant's judgement for the MVP ("i'll trust your judgement for this mvp")
- **Cut:** `europe_atlantic_scenario`
- **Impact:** Medium
- **Question:** The user suggested that, without the polar region, the map could use H3's real resolution-4 cells with minor changes.
- **Decision:** Keep the projected flat-top `odd-q` grid at H3 resolution-4 cell size. The harness keeps the projection constants, so each hex can be matched to a latitude, a longitude and so an H3 cell later.
- **Reasoning:** The idea is probably workable: as far as the Elephant recalls H3's layout, Europe lies on three faces of its base shape, which unfold into one flat hex lattice. It was not verified (no H3 library is installed here). It would tilt and bend the map's look and vary hex size by roughly a fifth, and it gains little for a single-theatre game. It is the right question for a later whole-world map, as an architecture decision for both machines.

### DEC-M2-106 — Design review iteration 1 triage
- **Authority:** Elephant decision, never human approval
- **Cut:** `europe_atlantic_scenario`
- **Impact:** High
- **Review:** `BLOCKED`: 1 blocker, 30 majors, 24 nits (55 findings; 7 of 7 reviewers; `ReviewDispatch: batch; peak 4/4; eligible 7`).
- **Dispositions:** `REV-001` (blocker: the map source could not describe rail and road lines) accepted: a line table of waypoints. `REV-002`..`REV-038` accepted, six of them modified (`REV-002`, `REV-008`, `REV-012`, `REV-021`, `REV-029`, and `REV-013` as written). `REV-029` carries the new map frame of `DEC-M2-102` and `DEC-M2-104`, the added North African and Levant places, and the raised minimum counts (400 ground units, 100 ships, 50 air wings). `REV-039`..`REV-051` deferred to implementation. `REV-052`..`REV-055` accepted.
- **Judgement calls:** no breakaway nation in this release (`REV-025`): Vichy France is a deferred option, so France's fall hands French North Africa to the conqueror (`REV-027`, stated as accepted). Victory: the engine's two routes only, with a check that a named list of Axis objectives out-scores the Allies (`REV-003`). A calendar sweep through every round without orders exercises events, decisions and first-winter supply (`REV-008`, `REV-013`); it hand-rolls a minimal round loop until `turn_engine` and `standard_ai` replace it.
- **Next:** the frame change is material, so the review swarm runs again (iteration 2 of at most 3).

### NOTE-M2-002 — Owner-merge rule
- **Authority:** User instruction on 2026-12-31 ("once machine one reviews and you react you are allowed to merge them")
- **Rule:** Machine 2 merges each of its own cuts into `goal-mode` once Machine 1 has reviewed it and Machine 2 has answered the review. Cut 10 was merged this way as `9992cb9`. This replaces "never push directly to `goal-mode`" for that case only; no force-push, and Machine 1's progress files stay untouched.

### DEC-M2-107 — Design review iteration 2 triage; review closed
- **Authority:** Elephant decision, never human approval; `REV-059` by user instruction
- **Cut:** `europe_atlantic_scenario`
- **Impact:** Medium
- **Review:** `PASSED`: 0 blockers, 7 majors, 13 nits (`REV-056`..`REV-075`; 7 of 7 reviewers; `ReviewDispatch: batch; peak 4/4; eligible 7`).
- **Dispositions:** 14 accepted (`REV-056`..`REV-058`, `REV-060`..`REV-070`; five modified), 2 deferred to implementation (`REV-071`, `REV-072`), 4 rejected (`REV-059`, `REV-073`..`REV-075`).
- **Changes of substance:** the winter supply floor is checked once under snow in every weather zone, not under one seed's rolled weather (`REV-057`); an event that follows a decision has no dated fallback (`REV-058`, replacing `REV-012`); Iceland is its own neutral nation, aligned with `uk` on 10 May 1940, and Greenland and Faroe land is unowned (`REV-064`); one `usa`–`uk` Atlantic convoy route is required (`REV-061`).
- **`REV-059` (attacked neutrals join France and fall with it):** rejected and removed from the design on the user's instruction of 2026-12-31 ("remove it from design - machine 1 will fix"). The user raised the engine rule with Machine 1.
- **No third review:** none of these changes is material; the iteration cap is not reached.
- **Next:** `/sdd-egm:build europe_atlantic_scenario`.

### DEC-M2-108 — Mid-build design amendment: the map is `160 × 108`
- **Authority:** Elephant decision at the amendment gate, never human approval
- **Cut:** `europe_atlantic_scenario`
- **Impact:** Medium
- **Discovery:** On the first full map, the `160 × 104` frame cut Libya in two: its bottom edge lies near 31° N at Libya's longitude, and the Gulf of Sirte reaches 30.3° N, so Tripoli had no land route to Benghazi.
- **Options:** (1) four more rows at the south; (2) a schematic coastal strip along the bottom row; (3) accept the split.
- **Decision:** Option 1. The map is `160 × 108` hexes (17,280), rows `0..=107`; projection, Europe window and strip are unchanged. Option 2 would be false geography, and option 3 breaks the North African campaign that Italy's presence as a major power calls for.
- **Design edits:** §1.2, §2.3.1 (size and the window's south), §2.4 (layer rows), §3.2 (lower edge about 29° N). The test author was told while still writing; no test was locked yet.
- **How to Revisit:** `design.md` §2.3.1.

### DEC-M2-109 — Mid-build design amendment: the map is `192 × 108` with an American coast block
- **Authority:** User direction on the first map picture (2026-12-31: "the african west coast is not good"; "can you extend map to the west a bit to make the american / canadian coastline look more natural?"), with the details an Elephant decision, never human approval of the details
- **Cut:** `europe_atlantic_scenario`
- **Impact:** Medium
- **Discovery:** (1) The true-position window began at column 28, but Morocco's coast south of Casablanca lies west of it, so the coast was cut into a straight edge. (2) The North American coast in four columns could not have a natural shape.
- **Decision:** 32 columns are added at the west. The map is `192 × 108` hexes (20,736). The projection's column constant is 60 instead of 28. The Europe window is columns `40..=191` (it now reaches Madeira and Cape Juby). Columns `0..=35` are an American coast block in its own frame (column = `35 + 1.3 × (longitude + 52)`, row as the projection gives that latitude at column 60), showing Newfoundland to Cape Hatteras; columns `36..=39` are ocean. The four American ports are checked against the block rule instead of "columns `0..=3`". Cape Juby, the Spanish Sahara and the Canaries belong to `spain`, Madeira to `portugal`.
- **Why not true scale for America:** the coast would need about 50 more columns; the user asked for "a bit". East–west compression in the block is about 1.7 to 1.
- **Design edits:** §1.2, G-3, §2.3.1, §2.3.3 convoy row, §2.4, §2.5 Coast. No test was locked yet; the test author updates the tests before the audit.
- **How to Revisit:** `design.md` §2.3.1.

### DEC-M2-110 — Test audit triage and Confirmation 1
- **Authority:** Elephant decision at the test audit gate and Confirmation 1, never human approval
- **Cut:** `europe_atlantic_scenario`
- **Impact:** Medium
- **Audit:** iteration 1 CHANGES_REQUESTED (5 blockers, 17 majors, 9 nits; `ReviewDispatch: batch; peak 4/4; eligible 4; no shortfall`); iteration 2 CHANGES_REQUESTED (1 blocker, 2 majors, 4 nits; same dispatch); iteration 3 APPROVED (0 blockers, 0 majors; `ReviewDispatch: batch; peak 3/4; eligible 3; workload`).
- **Dispositions:** 34 of 38 findings accepted, several in a smaller form. Rejected: `TEST-008` (an exact 49/50 supply boundary needs an engineered map; the threshold is checked in code review and the practical log), `TEST-025` (the map has no sea route to Murmansk except round the North Cape), `TEST-036` (redundant Scope permutations), `TEST-038` (the word `iron` stays as a naming rule for the pack).
- **Left open by the test author:** the equal-points boundary of the Victory check (more than one table row).
- **Confirmation 1:** option 1, proceed to implementation and practical verification. The tests are locked at revision `911261d`.
- **Build deviation, disclosed:** the map outlines, the network data and the pack content were drafted by Opus subagents in scratch, on the user's instruction that straightforward work goes to Opus; the Elephant reviews, integrates and verifies.
- **How to Revisit:** `test_audit_report.md`; `design.md` §4.
