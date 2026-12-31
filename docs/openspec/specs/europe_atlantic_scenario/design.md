---
sdd_cut_archetype: module
sdd_spec_id: SPEC-europe_atlantic_scenario
sdd_level: COMPONENT
sdd_implements: europe_atlantic_scenario
sdd_impl_status: NOT_STARTED
---

# `europe_atlantic_scenario` Technical Design Specification

## 1. Overview, Problem Statement & Measurable Goals

### 1.1 Overview

This cut ships the first real scenario for Open-Hex: the European and North Atlantic theatre from 1 September 1939. It has two parts.

- **The pack**, `scenarios/europe_atlantic/`: static JSON and TOML data that `scenario_schema` validates. It holds no code. The Node launcher of `llm_orchestrator` already uses this directory as its default scenario.
- **The harness**, the crate `crates/europe_atlantic_harness`: development and test code that keeps the pack honest. It holds the readable source of the map, proves that the pack matches it, and runs the checks that the schema does not make. It is never part of the pack.

### 1.2 Problem Statement

Every scenario in the repository so far is a test fixture of a few dozen hexes, built in Rust code. Nothing proves that the schema, the loaders and the rule crates work on a map of real size with real nations, and the browser client has nothing to play. A scenario of this size cannot be written or reviewed as a list of several thousand hex records, and the schema accepts packs that are valid but broken for play: a sea zone in two pieces, a misspelled material, a nation that starts out of supply.

### 1.3 Measurable Goals

| ID | Goal |
| :--- | :--- |
| **G-1** | `open-hex-scenario validate scenarios/europe_atlantic` exits `0` with no warning, and so does validation of the `.openhex` archive packed from it. |
| **G-2** | The pack's content matches the scope of §2.3: map extent and size, powers and minor nations, calendar, and the minimum counts of each kind of content. |
| **G-3** | Every named place of §2.3.2 lies on land with the stated owner. A place in the Europe window lies within one hex of its projected position; a place in the Atlantic strip lies in the strip's columns. |
| **G-4** | The committed map module equals the map that the harness derives from the map source of §2.4. |
| **G-5** | The pack passes every authoring check of §2.5, which the schema does not make. |
| **G-6** | The pack loads into `sim_core`, and the start position is sound under the rule crates on `goal-mode` (§2.6). |
| **G-7** | The bundle hash and the hash of the initial world state are the same on native Rust and `wasm32`, and equal the recorded values. |

## 2. Architecture, Interfaces & Invariants

### 2.1 Structure

```mermaid
flowchart LR
    source["Map source (harness)"] -->|derive| mapfile["data/map.json"]
    subgraph pack["scenarios/europe_atlantic (static data)"]
        manifest["scenario.toml"]
        mapfile
        modules["eight hand-written modules"]
    end
    pack --> schema["scenario_schema (validate, pack, hash)"]
    pack --> harness["europe_atlantic_harness (tests)"]
    harness --> schema
    harness --> rules["sim_core and the rule crates on goal-mode"]
```

The pack depends on nothing but the `scenario_schema` format. The harness depends on `scenario_schema`, `sim_core`, `fog_of_war`, `ground_and_supply`, `economy_and_production` and `campaign_and_events`. No crate depends on the harness.

### 2.2 The pack

#### 2.2.1 Files

| Path | Format | Written by | Content |
| :--- | :--- | :--- | :--- |
| `scenario.toml` | TOML | hand | Manifest: identity, versions, licence, calendar, file table. |
| `data/map.json` | JSON | derived (§2.4) | Map size, sea zones, one record per hex that differs from the defaults. |
| `data/weather.toml` | TOML | hand | Weather zones and their seasonal odds. |
| `data/factions.toml` | TOML | hand | Sides, major powers, minor nations. |
| `data/unit_types.toml` | TOML | hand | Ground, naval and air unit types. |
| `data/oob.toml` | TOML | hand | Command trees, starting forces, forces that minor nations mobilize. |
| `data/economy.toml` | TOML | hand | Stockpiles, factory rules, deposits, convoy routes. |
| `data/tech.toml` | TOML | hand | Technology tracks, national affinities, starting tiers. |
| `data/events.toml` | TOML | hand | Historical events and decisions. |
| `data/roles.toml` | TOML | hand | Staff cycle and each power's roles. |
| `LICENSE` | text | hand | The CC0 1.0 dedication. |
| `README.md` | Markdown | hand | What the pack is, its scale, and how to validate and pack it. |

The pack holds no other file: no art, no script, no generated archive. A hand-written file carries a comment naming the place beside every hex coordinate, because the schema has no field for it.

#### 2.2.2 Manifest values

| Field | Value |
| :--- | :--- |
| `scenario_id` | `europe_atlantic` |
| `display_name` | `Europe and the Atlantic, 1939` |
| `schema_version`, `ruleset_version`, `canonical_hash_version` | `1.0` each |
| `license` | `CC0-1.0` |
| `attribution` | States that the pack is original work made for Open-Hex from general geographic and historical knowledge. |
| `calendar` | Starts 1939-09-01; `days_per_round = 14`; `max_rounds = 150`, which ends the game in early June 1945. |

#### 2.2.3 Text shown to players

The schema has no display names and allows no text file in a pack. Two rules follow.

- Every `prompt_key` and `label_key` is a short English sentence that a client can show as it stands, at most 120 bytes.
- Every identifier is a lower-case English name that reads well when a client replaces `_` by a space, for example `army_group_north`.

### 2.3 Content scope

#### 2.3.1 Map

- **Size:** `64 × 42` hexes (2,688), flat-top `odd-q`, north at `y = 0`.
- **Scale:** about 100 km between the centres of neighbouring hexes in Europe.
- **Europe window:** columns `15..=63` cover longitude 11° W to 51° E; rows cover latitude 71.5° N to 34° N. A place at longitude `L` and latitude `B` projects to column `15 + (L + 11) × 0.79` and row `(71.5 − B) × 1.11`, rounded to the nearest hex with the half-hex shift of odd columns taken into account.
- **Atlantic strip:** columns `0..=14` hold the ocean west of 11° W, compressed about 3.4 to 1 in longitude, with Iceland and, in columns `0..=1`, the North American ports Halifax, New York and Norfolk.
- **Straits:** the schema allows strait edges only between two land hexes. Gibraltar, the Channel, the Danish straits, the Bosporus and Messina are therefore shaped by sea hexes and sea zones.
- **Sea zones:** between 20 and 40, each one connected, covering every sea hex.
- **Weather zones:** between 5 and 10, among them the Arctic, the Atlantic coast, the continental east and the Mediterranean.
- **Ownership:** every land hex of a modelled nation has that nation as owner in its borders of 1 September 1939. Land of nations that are not modelled, such as Iraq and Persia, has no owner.

#### 2.3.2 Named places

The pack names at least these 40 places as cities, with the stated owner. Each is the anchor of goal G-3.

| Owner | Places |
| :--- | :--- |
| `uk` | London, Scapa Flow, Liverpool, Belfast, Gibraltar, Malta, Halifax |
| `france` | Paris, Brest, Marseille, Lyon, Algiers, Tunis |
| `germany` | Berlin, Hamburg, Kiel, Essen, Munich, Vienna, Prague, Koenigsberg |
| `italy` | Rome, Milan, Naples, Taranto, Tirana |
| `ussr` | Moscow, Leningrad, Kiev, Minsk, Stalingrad, Sevastopol, Murmansk, Baku |
| `usa` | New York, Norfolk |
| minor nations | Warsaw, Oslo, Copenhagen, Amsterdam, Brussels, Stockholm, Helsinki, Madrid, Lisbon, Bucharest, Budapest, Belgrade, Athens, Istanbul |

#### 2.3.3 Powers and nations

| Side | Major powers at start |
| :--- | :--- |
| `allies` | `uk` and `france` (at war), `ussr` and `usa` (not at war) |
| `axis` | `germany` (at war), `italy` (not at war) |

- The schema has exactly one Allied and one Axis side and no neutral major power, so the USSR starts as an Allied power that is not at war.
- **Aligned minor nations:** `poland` with `uk`, `slovakia` with `germany`.
- **Unaligned minor nations,** each on its own neutral side: `norway`, `denmark`, `netherlands`, `belgium`, `sweden`, `switzerland`, `spain`, `portugal`, `ireland`, `finland`, `baltic_states`, `romania`, `hungary`, `bulgaria`, `yugoslavia`, `greece`, `turkey`.
- Lands too small for the scale belong to a neighbour: Luxembourg to `belgium`, Albania to `italy`, Austria and the Czech lands to `germany`.
- France moves first in round 1, because `sim_core` starts with the Allied major power whose identifier sorts first.

#### 2.3.4 Minimum content

| Content | Minimum | Rule |
| :--- | :--- | :--- |
| Ground unit types | 6 | Among them infantry, motorized infantry, armour and mountain troops. |
| Naval unit types | 6 | One of each `ship_class`, and two surface types. |
| Air unit types | 4 | Fighter, tactical bomber, strategic bomber, naval patrol. |
| Command nodes | one high command and 2 to 6 theatres per major power | |
| Ground units at start | 120 | At most one per hex; a unit stands for a corps or an army. |
| Ships at start | 60 | In ports and in Task Forces. |
| Air wings at start | 30 | |
| Mobilization forces | 2 per unaligned minor nation | |
| Materials | 2 to 4 | Spelled the same wherever they appear. |
| Deposits | 20 | Among them the oil of Ploesti and Baku and the iron ore of northern Sweden. |
| Convoy routes | 4 | Between two Allied or two Axis major powers, for example `usa` to `uk` and `uk` to `ussr` by Murmansk. |
| Technology tracks | 4 | Each major power has an affinity for at least one. |
| Events | 12 | Among them Italy's entry into the war, the German attack on the USSR, the entry of the USA, and the alignment of Hungary, Romania, Bulgaria and Finland. |
| Decisions | 3 | Each with at least two options and a default. |
| Staff cycle | one stage per phase | Each major power fills all four role archetypes, with one theatre commander per theatre. |

Exact lists and numbers are the pack's own content. The build tunes them within these bounds.

### 2.4 Map source

The harness keeps the map in a form that a person can read and review as a picture.

- **Layers:** text grids of 64 columns and 42 rows, one character per hex, for terrain, owner, sea zone and weather zone. A legend file gives the meaning of each character.
- **Sites:** one table, keyed by place name, with coordinate, city name, victory points, factories, port, airfield, depot and fort levels, and rail and road.
- **River edges** between land hexes are listed in a second table.
- **Derivation** is deterministic and uses no randomness, clock or environment: the same source always gives the same bytes of `data/map.json`.
- **`regenerate-map`,** the harness's only command, rewrites `scenarios/europe_atlantic/data/map.json` from the source. It takes no argument, exits `0` on success and `1` with a message naming the source line when the source is malformed, and changes no other file.

### 2.5 Authoring checks

The harness checks the loaded pack for the faults that the schema accepts.

| Check | Rule |
| :--- | :--- |
| Sea zones | Every sea zone is one connected group of hexes. Two zones are listed as adjacent exactly when hexes of both touch. No zone is empty. |
| Coast | Every port can reach open sea, and every sea hex belongs to a zone that some port can reach. |
| Convoys | Each route's ports belong to its sender and receiver, and each step of its path is a real adjacency. |
| Materials | Every material that appears in a cost, recipe, yield, stockpile, grant or convoy is one of the declared few. |
| Rail | Every rail hex has a rail neighbour, and every capital of a major power lies on rail. |
| Command | Every theatre commands at least one force, and every force of a major power lies within the command tree of that power. |
| Events | Every decision flag that a condition reads is set by some effect. Every event that marks history has a date condition and cannot fire in round 1. |
| Text | Keys obey §2.2.3. |
| Licence | `license` is `CC0-1.0`, and the `LICENSE` file is present and names CC0 1.0. |
| Scope | The counts and lists of §2.3. |

### 2.6 Start position

The harness builds the initial `WorldState` from the pack and checks it with the rule crates that are on `goal-mode`.

- `sim_core` builds the state without error, and its entity conservation check passes.
- `fog_of_war` builds a session and a view for each playable side.
- After `ground_and_supply` computes supply, every major power's capital and at least 90% of each major power's ground units are in supply.
- `economy_and_production` gives every major power a positive industrial capacity in its first turn.
- In round 1, `campaign_and_events` fires no event, no nation meets the terms of capitulation, and no side has won.

### 2.7 System Invariants

| ID | Invariant |
| :--- | :--- |
| **INV-1** | The pack is purely declarative: JSON and TOML files and the two root documents, with no link, no executable content and no path outside the pack. Loading it goes only through `scenario_schema` (CINV-5). |
| **INV-2** | The same pack gives the same bundle hash and the same initial world hash on native Rust and `wasm32`. The pack holds no floating-point number (CINV-1). |
| **INV-3** | The pack depends on nothing but the `scenario_schema` format. Engine dependencies exist only in the harness, and no crate depends on the harness (RSK-026). |
| **INV-4** | `data/map.json` is never edited by hand: it always equals the derivation from the map source. |
| **INV-5** | The pack is original work under CC0 1.0. No map, order of battle, text or art is copied from another game or from a licensed data set. |
| **INV-6** | This cut changes no crate of Cuts 1 to 9 and nothing under `packages/`. Its only edit outside its own directories is the harness's entry in the root `Cargo.toml`. |

### 2.8 External Versions

None. The cut calls no external service, model or package beyond the workspace's pinned dependencies.

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In scope

The pack of §2.2 and §2.3, the harness of §2.4 to §2.6, and the harness's membership in the workspace.

### 3.2 Non-Goals

- **Multi-turn campaigns.** The roadmap asks for headless `standard_ai` against `standard_ai` games and staff-cycle smoke runs on this pack in the harness. `turn_engine` and `standard_ai` do not exist yet. The cuts that build them add those runs to this harness: Cut 13 `standard_ai` adds the headless game, and Cut 16 `web_client` plays the pack in the browser. This cut does not claim them.
- **Naval and air rules.** `naval_and_air_ops` is not yet on `goal-mode`, so the start position is not checked against it here.
- **Balance.** The numbers aim at a plausible 1939 position, not at a tuned game.
- **Art.** No PNG atlas; the renderer draws its defaults.
- **Other theatres and dates.** No Pacific, no Africa south of 34° N, no later start date.
- **Spawnable minor nations**, such as a Vichy state. France falls by the capitulation rules.
- **Schema changes.** The pack lives with what `scenario_schema` 1.0 can express.

### 3.3 Deferred Options

| Option | Why deferred |
| :--- | :--- |
| A text table with translated names and prompts | The schema allows no such file. English keys serve the first release (§2.2.3). |
| A larger map at about 50 km per hex | Four times the hexes; nothing has yet shown that the engine and the client perform at that size. |
| A true-scale Atlantic | Adds about 1,500 empty sea hexes. |
| Deriving the hand-written modules from sources that use place names | More tooling than eight reviewable TOML files justify. |
| Canada, the Dominions and separate Baltic states as nations | More nations than the first release needs. |

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [ ] | `scenarios/europe_atlantic/scenario.toml` | unit, linter |
| [ ] | `scenarios/europe_atlantic/data/map.json` | unit, linter, probe |
| [ ] | `scenarios/europe_atlantic/data/weather.toml` | unit, linter |
| [ ] | `scenarios/europe_atlantic/data/factions.toml` | unit, linter |
| [ ] | `scenarios/europe_atlantic/data/unit_types.toml` | unit, linter |
| [ ] | `scenarios/europe_atlantic/data/oob.toml` | unit, linter |
| [ ] | `scenarios/europe_atlantic/data/economy.toml` | unit, linter |
| [ ] | `scenarios/europe_atlantic/data/tech.toml` | unit, linter |
| [ ] | `scenarios/europe_atlantic/data/events.toml` | unit, linter |
| [ ] | `scenarios/europe_atlantic/data/roles.toml` | unit, linter |
| [ ] | `scenarios/europe_atlantic/LICENSE` | unit |
| [ ] | `scenarios/europe_atlantic/README.md` | linter |
| [ ] | Map source in `crates/europe_atlantic_harness` | unit, probe |
| [ ] | `regenerate-map` | unit |
| [ ] | Authoring checks | unit |
| [ ] | Start position checks | unit |
| [ ] | `Cargo.toml` workspace membership for `crates/europe_atlantic_harness` | linter |

### 4.2 Invariant & Requirement Coverage Table

| ID | Primary Verification Tier | Grading / Verification Policy |
| :--- | :--- | :--- |
| G-1 | linter | Deterministic Assertion: exit code and empty warning list of the schema tool, for the directory and for the archive. |
| G-2 | unit | Deterministic Assertion |
| G-3 | unit | Deterministic Assertion |
| G-4 | unit | Deterministic Assertion |
| G-5 | unit | Deterministic Assertion: each check also rejects a pack that is broken in that one respect. |
| G-6 | unit | Deterministic Assertion |
| G-7 | unit | Deterministic Assertion on native Rust and `wasm32` |
| INV-1 | unit | Deterministic Assertion on the pack's file list and types |
| INV-2 | unit | Deterministic Assertion |
| INV-3 | linter | Deterministic Assertion on the workspace's dependency graph |
| INV-4 | unit | Deterministic Assertion |
| INV-5 | probe | Manual / Live Check |
| INV-6 | linter | Deterministic Assertion on the diff against `goal-mode` |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

- `cargo test -p europe_atlantic_harness`, and the same for `wasm32-unknown-unknown` for the hash tests, with the pack's bytes embedded at compile time and loaded through `load_from_zip_bytes`.
- `cargo run -p scenario_schema --features cli --bin open-hex-scenario -- validate scenarios/europe_atlantic --format json`, and `pack` followed by `validate` on the archive in a scratch directory.
- `cargo fmt --check`, `cargo clippy` for native and `wasm32`, the workspace's tests, and `cargo run -p xtask -- check`.

#### 4.3.2 Behavioral Evaluation Harness Architecture

Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior).

#### 4.3.3 Practical & Real-Environment Testing Strategy

| Outcome | What must be demonstrated | Executor | Environment and limits |
| :--- | :--- | :--- | :--- |
| The map reads as Europe | A picture of the derived map, drawn from the pack with terrain, borders, sea zones and named places, shows recognisable coasts, the five straits passable by sea, and each named place where a reader expects it. | Agent, in a real browser, comparing with a public map viewer as a visual reference only | A scratch page on `127.0.0.1` or a local file; no data is copied from the viewer; the scratch page is deleted afterwards. |
| The launcher accepts the pack | The Node packer of `llm_orchestrator` packs the directory, and the archive validates. | Agent, command line | Scratch directory; no server left running. |
| Clean-room origin (INV-5) | A read of the pack's names, numbers and texts finds nothing copied from another game. | Agent | Read-only. |
