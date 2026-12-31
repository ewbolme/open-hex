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
