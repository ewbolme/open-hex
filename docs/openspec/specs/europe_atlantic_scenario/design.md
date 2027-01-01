---
sdd_cut_archetype: module
sdd_spec_id: SPEC-europe_atlantic_scenario
sdd_level: COMPONENT
sdd_implements: europe_atlantic_scenario
sdd_impl_status: VERIFIED
---

# `europe_atlantic_scenario` Technical Design Specification

## 1. Overview, Problem Statement & Measurable Goals

### 1.1 Overview

This cut ships the first real scenario for Open-Hex: the European theatre from 1 September 1939, with the North Atlantic and the North African coast. It has two parts.

- **The pack**, `scenarios/europe_atlantic/`: static JSON and TOML data that `scenario_schema` validates. It holds no code. The Node launcher of `llm_orchestrator` already uses this directory as its default scenario.
- **The harness**, the crate `crates/europe_atlantic_harness`: development and test code that keeps the pack honest. It holds the readable source of the map, proves that the pack matches it, and runs the checks that the schema does not make. It is never part of the pack.

### 1.2 Problem Statement

Every scenario in the repository so far is a test fixture of a few dozen hexes, built in Rust code. Nothing proves that the schema, the loaders and the rule crates work on a map of real size with real nations, and the browser client has nothing to play. A map of 20,736 hexes cannot be written or reviewed as a list of hex records, and the schema accepts packs that are valid but broken for play: a sea zone in two pieces, a misspelled material, a nation that starts out of supply.

### 1.3 Measurable Goals

| ID | Goal |
| :--- | :--- |
| **G-1** | `open-hex-scenario validate scenarios/europe_atlantic` exits `0`, and so does validation of the `.openhex` archive packed from it. |
| **G-2** | The pack matches the calendar of §2.2.2 and the content scope of §2.3: map extent and size, powers and minor nations, and the minimum counts of each kind of content. |
| **G-3** | Every named place of §2.3.2 lies on land with the stated owner. A place in the Europe window lies within one hex of the position that the harness projects from its reference table (§2.4). Halifax, New York, Washington and Norfolk lie in the American coast block, within one hex of the position that the block rule of §2.3.1 gives them. |
| **G-4** | The committed map module equals the map that the harness derives from the map source of §2.4. |
| **G-5** | The pack passes every authoring check of §2.5, which the schema does not make. |
| **G-6** | The pack loads into `sim_core`, the start position is sound and the calendar sweep passes (§2.6) under the rule crates on the integration branch `goal-mode`, where verified cuts are merged. |
| **G-7** | The bundle hash and the hash of the initial world state are the same on native Rust and `wasm32`, and equal the recorded values. |
| **G-8** | On the finished pack, loading the scenario, recomputing supply and building one side's view stay within the time limits of §4.3.3 on native Rust and `wasm32`. |
| **G-9** | Capitulation follows the loss of capitals and cities (§2.3.6): Poland, Norway, Greece and France fall with their capital; Germany and Italy fall only after they have lost their capital and other cities too. |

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
    harness --> rules["sim_core and the rule crates on the integration branch"]
```

The harness depends on `scenario_schema`, `sim_core`, `fog_of_war`, `ground_and_supply`, `economy_and_production` and `campaign_and_events` (INV-3). It is listed in both `members` and `default-members` of the root `Cargo.toml`, so a plain workspace test run includes the pack checks. On `wasm32` only the hash tests run; every other harness test and the `regenerate-map` command are native only.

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

The schema allows no text file in a pack. The pack carries the scenario's display name and its sea-zone, weather-zone and city names as plain text; powers, nations, units and command nodes have only identifiers.

- The display name and the sea-zone, weather-zone and city names are non-empty, at most 40 bytes, and unique within their kind.
- Every identifier is a lower-case English name that reads well when a client replaces `_` by a space, for example `army_group_north`.
- Every `prompt_key` and `label_key` is a short English sentence of at most 120 bytes, which `web_client` shows to the player as written. Both are part of the hashed content, so correcting one changes the bundle hash and the recorded values.
- A decision's prompt states in one sentence what is being decided and by which power. Each option's label states its effect. The prompt or a label names the option taken when the decision expires.

### 2.3 Content scope

#### 2.3.1 Map

- **Size:** `192 × 108` hexes (20,736), flat-top `odd-q`, north at `y = 0`.
- **Scale:** about 45 km from hex centre to hex centre, the size of an H3 resolution-4 cell. H3, a public hexagonal grid of the globe, is a size and visual reference only; no H3 index appears in the pack.
- **Projection:** Lambert conformal conic on a sphere of radius 6,371 km, standard parallels 40° N and 60° N, origin 52° N 15° E. With `x` and `y` the projected distance in km east and north of the origin, column = `60 + (x + 2200) / 38.97` and row = `(2300 − y) / 45`, rounded to the nearest hex. The harness keeps these constants, so each hex can be related to a latitude and longitude.
- **Europe window:** columns `40..=191`, drawn at projected position. It holds Iceland, Lisbon, Madeira and the Moroccan coast down to Cape Juby in the west, Baku in the east, the sea north of the North Cape (so that a convoy can round it to Murmansk) in the north, and Cairo, Suez and the Libyan coast south of the Gulf of Sirte in the south. The polar ice beyond that is not on the map.
- **American coast block:** columns `0..=35`. It shows the coast of North America from Newfoundland to Cape Hatteras in its own frame, so that the coast keeps a natural shape; the ocean between the block and the Europe window is not to scale. In the block, column = `35 + 1.3 × (longitude + 52)` with longitude in degrees east, rounded, and the row is the row that the projection gives that latitude at column 60. Halifax, New York, Washington and Norfolk lie in this block. Columns `36..=39` are open ocean.
- **Straits:** the schema allows strait edges only between two land hexes. Gibraltar, Dover, the Danish straits, Messina, the Dardanelles and the Bosporus are therefore shaped by sea hexes and sea zones.
- **Sea zones:** between 30 and 60, covering every sea hex.
- **Weather zones:** between 6 and 12, among them the Arctic, the Atlantic coast, the continental east and the Mediterranean.
- **Ownership:** every land hex of a modelled nation has that nation as owner in its borders of 1 September 1939. French Morocco, Algeria, Tunisia and the Levant mandate belong to `france`, Libya to `italy`, and Egypt, Palestine, Transjordan and Cyprus to `uk`. Spanish Morocco, Cape Juby, the Spanish Sahara and the two Canary Islands that lie inside the window (Fuerteventura and Lanzarote) belong to `spain`, and Madeira to `portugal`. In the American coast block, Canadian and Newfoundland land belongs to `uk` and United States land to `usa`. Any Greenland or Faroe land drawn on the map has no owner, although `denmark` is modelled. Land of nations that are not modelled, such as Iraq, Iran and Arabia, has no owner.

#### 2.3.2 Named places

Every place in this table is required as a city with the stated owner, and each is an anchor of goal G-3.

| Owner | Capital | Other places |
| :--- | :--- | :--- |
| `uk` | London | Scapa Flow, Liverpool, Belfast, Gibraltar, Malta, Halifax, Alexandria, Cairo, Suez |
| `france` | Paris | Brest, Marseille, Lyon, Algiers, Tunis, Casablanca, Beirut |
| `germany` | Berlin | Hamburg, Kiel, Essen, Munich, Vienna, Prague, Koenigsberg |
| `italy` | Rome | Milan, Naples, Taranto, Tirana, Tripoli, Benghazi, Tobruk |
| `ussr` | Moscow | Leningrad, Kiev, Minsk, Stalingrad, Sevastopol, Murmansk, Baku, Arkhangelsk |
| `usa` | Washington | New York, Norfolk |
| `poland` | Warsaw | |
| `slovakia` | Bratislava | |
| `norway` | Oslo | Narvik |
| `denmark` | Copenhagen | |
| `iceland` | Reykjavik | |
| `netherlands` | Amsterdam | |
| `belgium` | Brussels | |
| `sweden` | Stockholm | |
| `switzerland` | Bern | |
| `spain` | Madrid | |
| `portugal` | Lisbon | |
| `ireland` | Dublin | |
| `finland` | Helsinki | |
| `baltic_states` | Riga | |
| `romania` | Bucharest | |
| `hungary` | Budapest | |
| `bulgaria` | Sofia | |
| `yugoslavia` | Belgrade | |
| `greece` | Athens | |
| `turkey` | Ankara | Istanbul |

#### 2.3.3 Powers and nations

| Side | Major powers at start |
| :--- | :--- |
| `allies` | `uk` and `france` (at war), `ussr` and `usa` (not at war) |
| `axis` | `germany` (at war), `italy` (not at war) |

This roster refines that of the [architecture brief](../../architecture_brief.md) for a 1939 start in Europe: France is a major power, the European Axis is Germany and Italy, and Japan is outside this theatre (RSK-075). In this document `RSK-n` is a settled decision of the brief and `CINV-n` one of its cross-cut invariants.

- The schema has exactly one Allied and one Axis side and no neutral major power, so the USSR starts as an Allied power that is not at war.
- **Aligned minor nations:** `poland` with `uk`, `slovakia` with `germany`. Poland starts with at least 25 ground units, 2 air wings and 2 ships under a theatre of the `uk`; Slovakia with at least 2 ground units under a theatre of `germany`. They count toward the totals of §2.3.4.
- **Unaligned minor nations** (18), each on its own neutral side: `norway`, `denmark`, `iceland`, `netherlands`, `belgium`, `sweden`, `switzerland`, `spain`, `portugal`, `ireland`, `finland`, `baltic_states`, `romania`, `hungary`, `bulgaria`, `yugoslavia`, `greece`, `turkey`.
- Lands too small for the scale belong to a neighbour: Luxembourg to `belgium`, Albania to `italy`, Austria and the Czech lands to `germany`.
- France moves first in round 1, because `sim_core` starts with the Allied major power whose identifier sorts first.

#### 2.3.4 Minimum content

| Content | Minimum | Rule |
| :--- | :--- | :--- |
| Ground unit types | 6 | Among them infantry, motorized infantry, armour and mountain troops. |
| Naval unit types | 6 | One of each `ship_class` (surface, capital, carrier, submarine, transport), and two of class surface. |
| Air unit types | 4 | Fighter, tactical bomber, strategic bomber, naval patrol. |
| Command nodes | one high command and 3 to 8 theatres per major power | |
| Field headquarters | 2 per major power that starts at war, 1 per other major power | |
| Ground units at start | 400 | At most one per hex; a unit stands for a corps or an army. |
| Ships at start | 100 | In ports and in Task Forces. |
| Air wings at start | 50 | |
| Mobilization forces | 2 per unaligned minor nation except `iceland` | `iceland` has none. |
| Materials | 2 to 4 | |
| Deposits | 30 | Among them the oil of Ploesti and Baku and the iron ore of northern Sweden. |
| Convoy routes | 5 | Between two Allied or two Axis major powers. At least one joins `uk` and `france`, one joins `usa` and `uk` across the Atlantic, and one runs from the `uk` round the North Cape to Murmansk or Arkhangelsk. |
| Technology tracks | 4 | Each major power has an affinity for at least one. |
| Events | 13 | Among them Italy's entry into the war, the German attack on the USSR, the entry of the USA, the alignment of Hungary, Romania, Bulgaria and Finland, and a history event dated 10 May 1940 that aligns `iceland` with `uk`. |
| Decisions | 3 | Each with at least two options and a default. |
| Staff cycle | one stage per phase (report, strategic, operational) | Each major power fills all four role archetypes (civilian leadership, intelligence office, high command, theatre commander), with one theatre commander per theatre. |

Exact lists and numbers are the pack's own content. The build tunes them within these bounds.

#### 2.3.5 Victory

The pack uses the engine's two routes only: a side wins when all opposing major powers capitulate; otherwise victory points decide at `max_rounds`, with ties to the Allies. No event triggers victory. Victory points sit on capitals and named places.

#### 2.3.6 Capitulation

The engine lets a nation capitulate when an enemy holds its capital and its morale is at or below its threshold, or when its morale is 0, and only events change morale. The pack sets its numbers so that this rule takes effect in play:

- **Capital alone.** Poland, Norway, Greece and France start with their morale at their threshold. Each capitulates at the next evaluation once an enemy holds its capital.
- **Capital and cities.** Germany and Italy start above their threshold (both at 4,000 basis points). One-shot events lower their morale when the Allies take a city: Naples and Tripoli for Italy; Essen, Hamburg, Munich, Vienna, Koenigsberg, Prague and Kiel for Germany. The amounts are set so that the loss of the capital alone never ends the war for either, that Italy falls once Rome, Naples and Tripoli are lost even at the highest morale the events can give it, and that Germany falls once Berlin, Essen, Hamburg, Munich, Vienna and Koenigsberg are lost even after the morale it gains from the fall of Poland and France.
- A morale loss stays when the city is taken back.
- The other nations keep their numbers of the first release; no case above depends on them.

In 72 full games between two versions of the Standard AI on the first release no nation ever capitulated, although Warsaw, Paris and Berlin fell. That is the fault this section corrects.

### 2.4 Map source

The harness keeps the map in a form that a person can read and review as a picture.

- **Layers:** text grids of 192 columns and 108 rows, one character per hex, for terrain, owner, sea zone and weather zone. A legend file gives the meaning of each character, including the identifier and name of each sea zone and weather zone, and which waters are closed (§2.5). The hand-written `data/weather.toml` repeats the legend's weather-zone identifiers and names, which the Text check of §2.5 compares.
- **Sites:** one table. Each row has a coordinate, an optional name, victory points, factories, and port, airfield, depot and fort levels. A named row is a named place, and its name becomes the hex's city name. An unnamed row only adds these facilities to its hex: it gives no city name and carries no victory points.
- **Lines:** one table. Each rail line and each road line is a named ordered list of waypoints; a waypoint is a named place or a grid coordinate. A rail line may state a depot spacing and a depot level; derivation then places a depot of that level on the line's first hex and on every hex at that spacing along it. The engine charges supply per hex, so at this hex size supply reaches about four rail hexes from a full depot in snow and about sixteen in clear weather; a line that must carry supply through winter therefore states a spacing.
- **River edges** between land hexes are listed in their own table.
- **Reference table:** the real latitude and longitude of each named place, kept apart from the grid positions of the Sites table. G-3 projects it and compares the result with the Sites table.
- **Derivation** is deterministic and uses no randomness, clock or environment: the same source always gives the same bytes of `data/map.json`. It marks every hex on the shortest land hex path between consecutive waypoints of a line as rail or road. It computes sea-zone adjacency from the grid: two zones are adjacent when a hex of one touches a hex of the other, and adjacency is never written by hand. A waypoint on a sea hex, two consecutive waypoints with no land path, or a named place (other than the four ports of the American coast block, §2.3.1) that projects outside the Europe window fails the derivation.
- **`regenerate-map`,** the harness's only command, rewrites `scenarios/europe_atlantic/data/map.json` from the source. It takes no argument and exits `0` on success. It exits `1` when the derivation fails or the source is malformed, naming the source line of a malformed source. It changes no other file.

### 2.5 Authoring checks

The harness checks the loaded pack for the faults that the schema accepts.

| Check | Rule |
| :--- | :--- |
| Sea zones | Every sea zone is one connected group of hexes and none is empty. Adjacency follows §2.4. There is a sea path through each strait that §2.3.1 names. |
| Coast | Open sea is the set of sea hexes connected by sea to the ocean columns `36..=39` between the American coast block and the Europe window. Every port can reach open sea, and every sea hex belongs to a zone that some port can reach. The closed waters (the Caspian Sea, and the Gulf of Suez south of Suez) are exempt, and a port on them does not count as an open-sea port. The Suez Canal is not a passage in this release. |
| Convoys | Each route's ports belong to its sender and receiver, and each step of its path is a real adjacency. |
| Materials | Every material that appears in a cost, recipe, yield, stockpile, grant or convoy is one of the declared few. |
| Rail | Every rail hex has a rail neighbour, and every capital of a major power lies on rail. The check runs on the hexes that derivation marks from the line table. |
| Command | Every theatre commands at least one force, and every force of a major power lies within the command tree of that power. |
| Events | The rules listed below this table. |
| Victory | At the start neither side has won, and the Axis starting points plus the points of the Axis objectives exceed the points the Allies would have left. The Axis objectives are a named list in the harness of places that the Axis does not own at the start. |
| Text | Names, identifiers and keys obey §2.2.3, and the weather-zone identifiers and names of `data/weather.toml` equal those of the map source's legend (§2.4). |
| Licence | `license` is `CC0-1.0`, and the `LICENSE` file is present and names CC0 1.0. |
| Scope | The counts and lists of §2.3, and the manifest's calendar against §2.2.2. |

The Events check holds these rules:

- The harness has a list of history events, each an event identifier with a listed date later than 1 September 1939, and a second list of conditional events. An event on neither list fails.
- A history event is expected in the first round that starts on or after its listed date.
- Every history event carries a date condition matching its entry.
- Every event fires once only, unless the harness lists it as repeatable. That list is empty in this release.
- Every flag an event reads is set by some event or decision outcome of the pack.
- An event that follows from a decision fires only on a flag that an option of that decision sets. An expired decision takes its default option, so the default path always works.
- Such a flag-dependent event has no dated fallback: a date condition able to fire it without the flag fails the check. If the deciding power has fallen before it decides, the event lapses, and the harness lists it as lapsing.

### 2.6 Start position and calendar sweep

The harness builds the initial `WorldState` from the pack and checks it with the rule crates that are on the integration branch.

A hex is in supply when its supply level is at least 50 after supply is recomputed, the level at which combat has no penalty and refit is allowed. A unit is in supply when its hex is. The ground units of a major power are counted together with those of the minor nations aligned to it, and the capitals checked are those of the major powers and of the aligned minors.

- `sim_core` builds the state without error, and its entity conservation check passes.
- `fog_of_war` builds a session and a view for each playable side.
- After `ground_and_supply` computes supply, every capital and at least 90% of each major power's ground units are in supply.
- Separately, for the winter floor, the harness sets every weather zone of the start position to snow (`snow_blizzard`) and recomputes supply: every capital and at least 60% of each major power's ground units are in supply. The check depends on no match seed.
- `economy_and_production` gives every major power a positive industrial capacity in its first turn.
- In round 1, `campaign_and_events` fires no event, no nation meets the terms of capitulation, and no side has won.

**Calendar sweep.** Using only the rule crates already on the integration branch, the harness advances the loaded world through every round to `max_rounds` with no player orders. It rolls weather, evaluates events and lets every pending decision expire to its default. It asserts that:

- no error occurs;
- no event fires more than once;
- each history event fires in its expected round (§2.5), and each conditional event either fires or is reported as not reached.

The sweep is a data check, not a game: the `standard_ai` cut replaces it with real turns.

### 2.7 System Invariants

| ID | Invariant |
| :--- | :--- |
| **INV-1** | The pack is purely declarative: JSON and TOML files and the two root documents, with no link, no executable content and no path outside the pack. Loading it goes only through `scenario_schema` (CINV-5). |
| **INV-2** | The pack holds no floating-point number, so that its hashes agree on every target (G-7, CINV-1). |
| **INV-3** | The pack depends on nothing but the `scenario_schema` format. Engine dependencies exist only in the harness, and no crate depends on the harness (RSK-026). |
| **INV-4** | `data/map.json` is never edited by hand (G-4 detects an edit). |
| **INV-5** | The pack is original work under CC0 1.0, and so is the map source data in the harness (§2.4). No map, order of battle, text or art is copied from another game or from a licensed data set. |
| **INV-6** | Outside the pack, the harness crate, the harness's entry in the root `Cargo.toml`, the resulting `Cargo.lock` change and this cut's own documents under `docs/openspec/`, the cut changes no file. The cut does not edit the architecture brief: its status there is updated on the integration branch, outside this cut's changes. |

### 2.8 External Versions

None. The cut calls no external service, model or package beyond the workspace's pinned dependencies.

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In scope

The pack of §2.2 and §2.3, the harness of §2.4 to §2.6, and the harness's membership in the workspace.

### 3.2 Non-Goals

- **Multi-turn campaigns.** The roadmap's Verification Invariant for this cut, in the architecture brief, asks for headless `standard_ai` against `standard_ai` games and mocked staff-cycle runs on this pack. `turn_engine` and `standard_ai` do not exist yet. The `standard_ai` cut adds the headless multi-turn AI-versus-AI game on this pack to this harness. The `web_client` cut plays the pack in a browser and runs the mocked staff cycle of `llm_orchestrator` on it. Each hand-off is recorded in this cut's hand-off notes at finalization, and the invariant is met only when those two cuts are verified.
- **Showing player text.** The same hand-off notes name `wasm_bridge` as well as `web_client`: the `prompt_key` and `label_key` of §2.2.3 reach the client unchanged through `wasm_bridge`.
- **Naval and air rules.** `naval_and_air_ops` is not yet on the integration branch, so the start position is not checked against it here. The `standard_ai` game runs those rules on this pack.
- **Balance between the sides.** The numbers aim at a plausible 1939 position. They are corrected when games between the AIs show that a rule of the pack cannot take effect, as with capitulation (§2.3.6); they are not tuned to make the sides even.
- **Art.** No PNG atlas; the renderer draws its defaults.
- **Other theatres and dates.** No Pacific, nothing south of the map's lower edge (about 29° N), no later start date.
- **Breakaway nations.** This release departs from the brief (RSK-040): it has no breakaway nation. The engine's own fixtures cover that mechanic.
- **Finer capitulation rules.** When a major power capitulates, the engine gives all its land, overseas land included, to the conquering power and removes its forces. For France this includes French North Africa and the fleet. This release accepts that.
- **Trade with minor nations.** It is not modelled, Baltic ore traffic from Sweden included: the scenario format allows convoy routes only between two major powers of one side.
- **Supply to a capital.** Every depot is a supply source of its own, so the supply checks of §2.6 measure local reach, not a connection to a capital. Line continuity is covered by the Rail check of §2.5, on lines that derivation draws unbroken (§2.4).
- **Crossing straits by land.** Ground units cannot cross a strait drawn as sea hexes. This is accepted for this release.
- **Schema changes.** The pack lives with what `scenario_schema` 1.0 can express.

### 3.3 Deferred Options

| Option | Why deferred |
| :--- | :--- |
| A text table with translated names and prompts | See §2.2.3. |
| A true-scale Atlantic | Adds about 8,700 hexes, nearly all empty sea. |
| Deriving the hand-written modules from sources that use place names | More tooling than eight reviewable TOML files justify. |
| Canada, the Dominions and separate Baltic states as nations | More nations than the first release needs. |
| Vichy France as a breakaway nation | See §3.2. |

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

The test tiers are `unit` (a harness test), `linter` (a static tool check) and `probe` (a live check of §4.3.3).

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [x] | `scenarios/europe_atlantic/scenario.toml` | unit, linter, probe |
| [x] | `scenarios/europe_atlantic/data/map.json` | unit, linter, probe |
| [x] | `scenarios/europe_atlantic/data/weather.toml` | unit, linter, probe |
| [x] | `scenarios/europe_atlantic/data/factions.toml` | unit, linter, probe |
| [x] | `scenarios/europe_atlantic/data/unit_types.toml` | unit, linter, probe |
| [x] | `scenarios/europe_atlantic/data/oob.toml` | unit, linter, probe |
| [x] | `scenarios/europe_atlantic/data/economy.toml` | unit, linter, probe |
| [x] | `scenarios/europe_atlantic/data/tech.toml` | unit, linter, probe |
| [x] | `scenarios/europe_atlantic/data/events.toml` | unit, linter, probe |
| [x] | `scenarios/europe_atlantic/data/roles.toml` | unit, linter, probe |
| [x] | `scenarios/europe_atlantic/LICENSE` | unit, probe |
| [x] | `scenarios/europe_atlantic/README.md` | linter, probe |
| [x] | Map source, its derivation and the map checks of G-3 and G-4, in `crates/europe_atlantic_harness` | unit, probe |
| [x] | `regenerate-map` | unit |
| [x] | Authoring checks | unit |
| [x] | Start position checks | unit |
| [x] | Calendar sweep | unit |
| [x] | Hash parity: native and `wasm32` hash tests with their recorded values | unit |
| [x] | `Cargo.toml` workspace membership for `crates/europe_atlantic_harness` | linter |

### 4.2 Invariant & Requirement Coverage Table

A row is graded by deterministic assertion unless its policy cell says otherwise. Each row names its one primary tier; the Covers column of §4.3.3 lists the goal or invariant that each live check supports.

| ID | Primary Verification Tier | Grading / Verification Policy |
| :--- | :--- | :--- |
| G-1 | linter | |
| G-2 | unit | |
| G-3 | unit | |
| G-4 | unit | |
| G-5 | unit | Each check also rejects a pack that is broken in that one respect. |
| G-6 | unit | |
| G-7 | unit | On native Rust and `wasm32`. |
| G-8 | probe | Manual / Live Check |
| G-9 | unit | On the released pack, through the campaign rules, with the cases of §2.3.6. |
| INV-1 | unit | Over the pack's file list and types. |
| INV-2 | unit | |
| INV-3 | linter | Over the workspace's dependency graph. |
| INV-4 | unit | |
| INV-5 | probe | Manual / Live Check |
| INV-6 | linter | Over the cut's diff against the integration branch. |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

- `cargo test -p europe_atlantic_harness`, and the same for `wasm32-unknown-unknown` for the hash tests, with the pack's bytes embedded at compile time and loaded through `load_from_zip_bytes`.
- `cargo run -p scenario_schema --features cli --bin open-hex-scenario -- validate scenarios/europe_atlantic --format json`, and `pack` followed by `validate` on the archive in a scratch directory.
- `cargo fmt --check`, `cargo clippy` for native and `wasm32`, the workspace's tests, and `cargo run -p xtask -- check`.

#### 4.3.2 Behavioral Evaluation Harness Architecture

Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior).

#### 4.3.3 Practical & Real-Environment Testing Strategy

| Outcome | Covers | What must be demonstrated | Executor | Environment and limits |
| :--- | :--- | :--- | :--- | :--- |
| The map reads as Europe | G-3 | A picture of the derived map, drawn from the pack with terrain, borders, sea zones and named places, shows recognisable coasts, the six named straits passable by sea, and each named place where a reader expects it. | Agent, in a real browser, comparing with a public map viewer as a visual reference only | A scratch page on `127.0.0.1` or a local file; no data is copied from the viewer; the scratch page is deleted afterwards. |
| The launcher accepts the pack | G-1 | The Node packer of `llm_orchestrator` packs the directory, and the archive validates. | Agent, command line | Scratch directory; no server left running. |
| Player text and README | G-1, G-5 | The agent reads every player-facing text of the pack (prompts, labels, names) as a player would, and runs each command the README gives. | Agent | A scratch copy. |
| Costs at real size | G-8 | On the finished pack the build measures and records the time to load the scenario, to recompute supply and to build one side's view, in a native release build and as `wasm32` under Node. Each stays under 250 ms native and 1 s on `wasm32`. | Agent, command line | Scratch directory; a measurement outside the harness's tests. |
| Clean-room origin | INV-5 | A read of the names, numbers and texts of the pack and of the map source data finds nothing copied from another game. | Agent | Read-only. |
