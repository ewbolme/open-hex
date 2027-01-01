---
sdd_spec_id: SPEC-europe_atlantic_scenario
sdd_review_verdict: PASSED
sdd_iteration: 2
review_dispatch: "batch; peak 4/4; eligible 7; delivery (results returned grouped, 4 then 3, no individual refill)"
sdd_timestamp: '2026-12-31'
responsive_agents:
  - sdd-egm-gr-zoom-out
  - sdd-egm-gr-comprehension
  - sdd-egm-gr-boundary
  - sdd-egm-gr-codebase-details
  - sdd-egm-gr-hostile-critic
  - sdd-egm-gr-implementation-readiness
  - sdd-egm-gr-conciseness
dropped_agents: []
---

# Goldfish Review Swarm Report: Europe and the Atlantic 1939 Scenario (`europe_atlantic_scenario`)

## Executive Summary

**Verdict: BLOCKED** on one finding, REV-001: the map source of §2.4 has no proper way to describe rail or road lines, while INV-4 forbids editing `data/map.json` by hand and §2.5 and §2.6 depend on a connected rail network.

| Table | Blocker | Major | Nit | Total |
| :--- | ---: | ---: | ---: | ---: |
| 1. Macro architecture | 1 | 22 | 15 | 38 |
| 2. Implementation deferrals | 0 | 8 | 5 | 13 |
| 3. Relitigations | 0 | 0 | 0 | 0 |
| 4. Formatting and mechanical quality | 0 | 0 | 4 | 4 |
| **All** | **1** | **30** | **24** | **55** |

* 🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module).
* All 7 eligible reviewers replied. No retries and no dropouts.
* Severity is the highest that any contributing lens gave. Split items keep the severity of the finding they came from.
* Claims about engine and repository code are as the reviewers reported them. The synthesizer did not re-check source files.
* No `architecture_triage_log.md` and no earlier report exist. Settled decisions were taken from `architecture_brief.md` Section 2 and Section 4.

## Executive Triage Table

### Table 1: Macro Architecture Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-001 | 🔴 Blocker | Comprehension, Zoom-Out | **Hazard**: The map source carries rail and road only on named places, so lines across the unnamed hexes between cities cannot be described properly (§2.4, §2.5, §2.6, INV-4). | Add rail and road as text layers or as a table of line paths with a fixed path rule, and keep the Sites table for real places. | ACCEPTED | The map source gains a line table. Each rail line and each road line is a named ordered list of waypoints; a waypoint is a named place or a grid coordinate. The derivation marks every hex on the shortest land hex path between consecutive waypoints as rail or road. A waypoint on a sea hex, or two consecutive waypoints with no land path, fails the derivation. The Rail check of §2.5 runs on the derived hexes. |
| REV-002 | 🟡 Major | Zoom-Out, Boundary, Comprehension, Codebase Details, Hostile Critic, Implementation Readiness, Conciseness | **Hazard**: The brief's mocked staff-cycle acceptance run is deferred with no owning cut, and neither hand-off is recorded where the receiving cut will see it (§3.2, RSK-026). | Name an owner and expected evidence for the staff-cycle run, or run it now with the existing mock CLI, and record both hand-offs. | ACCEPTED (MODIFIED) | §3.2 names an owner for every deferred check: the cut `standard_ai` adds the headless multi-turn AI-versus-AI game on this pack to this harness; the cut `web_client` plays the pack in a browser and runs the mocked staff cycle of `llm_orchestrator` on it. §3.2 states that each hand-off is recorded in this cut's hand-off notes at finalization, and that the roadmap's Verification Invariant for this cut is met only when those two cuts are verified. |
| REV-003 | 🟡 Major | Zoom-Out | **Hazard**: The design never says how either side wins, and the engine's defaults are reported to favour the Allies (§2.3, §2.6, §3.2). | Add a Victory item with win conditions and victory-point spread, plus one authoring check on it. | ACCEPTED | Victory item in §2.3: the engine's two routes only (all opposing major powers capitulate; otherwise victory points at `max_rounds`, ties to the Allies) and no victory-triggering event. Victory points sit on capitals and named places. The harness holds a named list of Axis objectives. Victory check in §2.5: at the start neither side has won, and Axis starting points plus the points of the Axis objectives exceed the points the Allies would have left. |
| REV-004 | 🟡 Major | Boundary, Codebase Details, Hostile Critic, Implementation Readiness, Comprehension | **Hazard**: INV-6 allows only a root `Cargo.toml` edit, but a correct build must also change `Cargo.lock` and the cut's documents (INV-6, §4.2). | Add the harness's `Cargo.lock` entry and the cut's own documents to INV-6's allowed edits and to §4.1. | ACCEPTED | INV-6: outside the pack, the harness crate, the root `Cargo.toml` entry, `Cargo.lock` and this cut's documents, the cut changes no file. |
| REV-005 | 🟡 Major | Boundary, Codebase Details, Implementation Readiness | **Hazard**: The design does not say whether the harness joins `default-members`, so a normal `cargo test` may skip every pack check (§3.1, §4.1). | State the membership, and if it is a default member say which parts are native-only. | ACCEPTED | The harness is listed in both `members` and `default-members`. On `wasm32` only the hash tests run; every other harness test and `regenerate-map` are native only. |
| REV-006 | 🟡 Major | Codebase Details, Hostile Critic, Comprehension, Zoom-Out | **Hazard**: "In supply" has no numeric threshold, so the start-position check can pass on a badly supplied army (§2.6, G-6). | Define in supply as `supply_level >= 50`, or state another number on purpose. | ACCEPTED | A hex is in supply when its supply level is at least 50 after supply is recomputed, the level at which combat has no penalty and refit is allowed. A unit is in supply when its hex is. |
| REV-007 | 🟡 Major | Hostile Critic, Codebase Details | **Hazard**: Polish and Slovak units belong to minor nations, so the supply rule may never check the army attacked in round 1 (§2.6). | Apply the supply rule to aligned-minor units and list any permitted exceptions by unit. | ACCEPTED | The supply rule counts the ground units of each major power together with those of the minor nations aligned to it, and covers the capitals of aligned minors. |
| REV-008 | 🟡 Major | Hostile Critic | **Hazard**: Supply is checked only in opening weather, so sparse areas can fail in the first winter (§2.6). | Add a read-only supply check under snow with a stated lower floor. | ACCEPTED (MODIFIED) | Two parts. (1) Map source: a rail line of the line table may state a depot spacing and a depot level; the derivation then places a depot of that level on the line's first hex and on every hex at that spacing along it. The engine charges supply per hex, so at this hex size supply reaches about four rail hexes from a full depot in snow and about sixteen in clear weather; lines that must carry supply through winter therefore state a spacing. (2) The calendar sweep recomputes supply in every round of the first winter (December 1939 to February 1940) after the weather roll; in each of those rounds every capital and at least 60% of each major power's ground units, counted with its aligned minors, are in supply. |
| REV-009 | 🟡 Major | Hostile Critic, Comprehension | **Hazard**: "Open sea" and "reach" are undefined, and the Coast check cannot be satisfied for the Caspian inside the map window (§2.5, §2.3.1). | Define open sea as the sea connected to a named Atlantic zone, and either list exempt inland seas or say how the Caspian is drawn. | ACCEPTED | Open sea is the set of sea hexes connected by sea to the west edge of the Atlantic strip. The legend names the closed waters (the Caspian Sea and the Gulf of Suez south of Suez); they are exempt from the sea connection check and a port on them does not count as an open-sea port. The Suez Canal is not a passage in this release. |
| REV-010 | 🟡 Major | Comprehension, Codebase Details, Implementation Readiness | **Hazard**: Nothing in the pack says which events "mark history", so the Events check cannot be written as stated (§2.5). | Apply the date rule to every event, or keep an explicit list of historical event identifiers. | ACCEPTED | The harness lists history events, each with the date on which it is expected to fire, later than 1 September 1939, and carrying a matching date condition. Every event is on this list or on a second list of conditional events; an event on neither fails the Events check. |
| REV-011 | 🟡 Major | Hostile Critic | **Hazard**: A history event with `one_shot = false` passes every check and then fires again in every later round (§2.5, G-5). | Require `one_shot = true` for history events and for events with spawns, grants or decisions, unless listed as repeatable. | ACCEPTED | Every event fires once only, unless the harness lists it as repeatable. That list is empty in this release. |
| REV-012 | 🟡 Major | Hostile Critic | **Hazard**: If a decision's target power has capitulated, its flags are never set and dependent events never fire (§2.5). | Require every flag-dependent event to have a path that works when the deciding power has fallen. | ACCEPTED (MODIFIED) | Every flag an event reads is set by some event or decision outcome. An event that reads a flag set by a decision either has a second, dated condition that lets it fire without the flag, or is listed as lapsing when the deciding power has fallen. |
| REV-013 | 🟡 Major | Hostile Critic | **Hazard**: No event effect or decision option is ever run, because the only event check is that round 1 fires nothing (§2.6, G-6). | Add a calendar sweep to `max_rounds` that evaluates events, takes default decisions and checks firing rounds. | ACCEPTED | §2.6 calendar sweep with the rule crates on the integration branch: every round to `max_rounds`, no player orders, weather rolled, events evaluated, decisions expiring to default. No error; no event fires twice; each history event fires in the round of its date; each conditional event fires or is reported as not reached. A data check that the `standard_ai` cut replaces with real turns. |
| REV-014 | 🟡 Major | Comprehension | **Hazard**: G-3 gives no real coordinates for the named places, so the harness could end up comparing the map source with itself (§1.3, §2.3). | Keep a separate harness table of latitude and longitude per place. | ACCEPTED | The harness holds a reference table of the named places with real latitude and longitude, separate from the site table. G-3 projects it and compares the result with the site table. |
| REV-015 | 🟡 Major | Comprehension, Conciseness, Implementation Readiness | **Hazard**: The text requires "these 40 places" but the table lists 50, so the required set of G-3 anchors is unclear (§2.3.2). | Require all listed places and drop the number. | ACCEPTED | Every place in the named-place table is required; the separate count is removed. |
| REV-016 | 🟡 Major | Comprehension, Implementation Readiness | **Hazard**: The 14 minor-nation places have no stated owner, although G-3 tests "the stated owner" (§2.3.2). | Give the owner identifier beside each minor-nation place. | ACCEPTED | The named-place table gives an owner for every place, minor-nation places included. |
| REV-017 | 🟡 Major | Comprehension | **Hazard**: No capital is named for any power or minor nation, and several likely capitals are missing from the place list (§2.3.2, §2.5, §2.6). | Add a capital column for all 6 major powers and 19 minor nations, and add the missing places. | ACCEPTED | The named-place table marks the capital of all 6 major powers and 19 minor nations, and adds the missing places. |
| REV-018 | 🟡 Major | Zoom-Out | **Hazard**: The map source does not say where sea-zone names and adjacency come from (§2.4, §2.5). | Take names from the legend, derive adjacency from touching hexes and drop the checks that then become redundant. | ACCEPTED | Sea-zone identifiers and names come from the map source's legend. Derivation computes adjacency from touching hexes; it is never written by hand. |
| REV-019 | 🟡 Major | Comprehension, Codebase Details, Boundary | **Hazard**: "The schema has no display names" is wrong, and city, sea-zone and weather-zone names have no text rule (§2.2.3, §2.5). | Correct the statement and extend the text rules and check to the existing name fields. | ACCEPTED (MODIFIED) | As applied before, and extended to weather-zone names: the pack carries the scenario's display name and sea-zone, weather-zone and city names as plain text; the Text check requires each to be non-empty, at most 40 bytes, and unique within its kind. Weather-zone names come from the map source's legend, like sea-zone names. |
| REV-020 | 🟡 Major | Comprehension | **Hazard**: Decision prompts and option labels have no content rule, so a player may not learn what each choice does or what happens by default (§2.2.3). | Require each prompt and label set to state the decision, each effect and the default, with one example. | ACCEPTED | A decision's prompt states in one sentence what is being decided and by which power. Each option's label states its effect. The prompt or a label names the option taken on expiry. |
| REV-021 | 🟡 Major | Implementation Readiness | **Hazard**: No live check judges whether player-facing text reads well or whether the README's commands work (§4.3.3). | Add a §4.3.3 row that reads all prompts, labels and identifiers as shown and follows the README. | ACCEPTED (MODIFIED) | §4.3.3 row: the agent reads every player-facing text (prompts, labels, names) as a player would and runs each README command in a scratch copy. Executor: Agent. |
| REV-022 | 🟡 Major | Implementation Readiness | **Hazard**: Live checks in §4.3.3 do not line up with the tiers in §4.1 and §4.2, so they can be skipped while every row is marked done (§4). | Add `probe` to every deliverable INV-5 covers and map each live outcome to an ID. | ACCEPTED (MODIFIED) | Section 4.2 names exactly one primary tier per row. A goal whose only evidence is a live check (G-8) names `probe`; every other row keeps its single offline tier (`unit` or `linter`). The Covers column of §4.3.3 lists the goal or invariant that each live check supports. Section 4.1 rows verified in part by a live check list `probe` beside their other tier. |
| REV-023 | 🟡 Major | Comprehension | **Hazard**: `goal-mode` is never defined, so a reader cannot tell what G-6 and INV-6 refer to (§2.6, §3.2, INV-6). | Say at first use what `goal-mode` is. | ACCEPTED | Defined at first use as the integration branch `goal-mode`, where verified cuts are merged; later mentions say "the integration branch". |
| REV-024 | 🟢 Nit | Boundary, Zoom-Out | **Hazard**: The major powers differ from the brief's list (RSK-075) and the design does not say so (§2.3.3). | Add one sentence recording the refinement and its reason. | ACCEPTED | §2.3.3: the roster refines the brief's (RSK-075) for a 1939 start in Europe; France is a major power, the European Axis is Germany and Italy, Japan is outside this theatre. |
| REV-025 | 🟢 Nit | Boundary, Comprehension | **Hazard**: The brief asks the pack to exercise all v1 mechanics, but breakaway spawns are excluded without noting that (§3.2, RSK-040). | Record the departure and say that fixtures cover the spawn mechanic. | ACCEPTED | §3.2 records the departure from the brief (RSK-040): no breakaway nation; the engine's fixtures cover the mechanic. Vichy France is listed in the Deferred Options table. |
| REV-026 | 🟢 Nit | Comprehension | **Hazard**: The minimum content requires no Field HQ, so that mechanic may not appear in the pack (§2.3.4). | Require some Field HQs or record the omission. | ACCEPTED | Each major power that starts at war has at least two field headquarters, every other major power at least one. |
| REV-027 | 🟢 Nit | Zoom-Out | **Hazard**: The design does not say that a French capitulation hands North Africa to the Axis and removes the French fleet (§3.2). | Accept this in writing, or add a hex-transfer event for North Africa. | ACCEPTED | §3.2 accepts that capitulation gives all of a major power's land, overseas land included, to the conqueror and removes its forces; for France this includes French North Africa and the fleet. |
| REV-028 | 🟢 Nit | Zoom-Out | **Hazard**: Both example convoy routes are idle in 1939, so the pack can meet the minimum with no working convoy (§2.3.4). | Require at least one route between powers at war at the start. | ACCEPTED | At least one convoy route joins `uk` and `france`; the routes also include one from the `uk` to Murmansk or Arkhangelsk round the North Cape. |
| REV-029 | 🟢 Nit | Zoom-Out, Comprehension, Codebase Details, Implementation Readiness, Hostile Critic | **Hazard**: The stated limits of 51° E and 34° N project just off the 64 by 42 grid (§2.3.1, G-3). | Narrow the limits or state an edge rule (reviewers disagree on clamping versus rejecting). | ACCEPTED (MODIFIED) | Map frame replaced: `160 × 104` hexes (16,640), about 45 km centre to centre, flat-top `odd-q`, Lambert conformal conic (40° N and 60° N, origin 52° N 15° E); Europe window columns `28..=159`; Atlantic strip columns `0..=27` compressed about four to one; a place projecting outside the window fails the derivation. North African coast and eastern Mediterranean in scope, with added places and ownership. 30 to 60 sea zones, 6 to 12 weather zones, 400 ground units, 100 ships, 50 air wings, 30 deposits, 5 convoy routes, 3 to 8 theatres per major power. Applied with the row of a strip port's latitude taken at the window's western edge (column 28). |
| REV-030 | 🟢 Nit | Comprehension | **Hazard**: The American ports belong in columns 0 to 1, but G-3 accepts any Atlantic strip column (§2.3.1, G-3). | Make G-3 check columns 0 to 1 for those ports. | ACCEPTED | G-3 checks that Halifax, New York, Washington and Norfolk lie in columns `0..=3` and in the row of their latitude, within one hex. |
| REV-031 | 🟢 Nit | Comprehension | **Hazard**: The starting forces and command placement of Poland and Slovakia are not described (§2.3.3, §2.5). | State whether they have units and which British and German command nodes they join. | ACCEPTED | Poland starts with at least 25 ground units, 2 air wings and 2 ships under a theatre of the `uk`; Slovakia with at least 2 ground units under a theatre of `germany`. They count toward the totals. |
| REV-032 | 🟢 Nit | Hostile Critic | **Hazard**: Only some of the five straits are proven passable by the authoring checks (§2.3.1, §2.5). | Check each strait through a short named set of sea hexes. | ACCEPTED | The Sea zones check proves a sea path through Gibraltar, Dover, the Danish straits, Messina, the Dardanelles and the Bosporus. |
| REV-033 | 🟢 Nit | Hostile Critic | **Hazard**: Sea-hex straits also stop land movement and supply across them, and the design does not accept this (§2.3.1). | Add one sentence accepting the loss of land crossings. | ACCEPTED | §3.2 states that ground units cannot cross a strait drawn as sea hexes, accepted for this release. |
| REV-034 | 🟢 Nit | Hostile Critic | **Hazard**: The pack is meant to prove real size, but no cost is measured (§1.2, §2.6). | Record load time, supply time and view size without pass or fail limits. | ACCEPTED | §4.3.3 row: the build measures scenario load, supply recompute and one side's view, native release and `wasm32` under Node; each under 250 ms native and 1 s on `wasm32`. |
| REV-035 | 🟢 Nit | Boundary | **Hazard**: Prompt and label sentences are part of the bundle hash, so fixing a typo breaks parity with existing games (§2.2.3). | State this consequence. | ACCEPTED | Prompt and label keys are part of the hashed content, so correcting one changes the bundle hash and the recorded values. |
| REV-036 | 🟢 Nit | Boundary | **Hazard**: Clients must show keys as text, but no consuming cut is named (§2.2.3). | Name `web_client` as the consumer of this convention. | ACCEPTED | `web_client` shows prompt and label keys to the player as they are written. |
| REV-037 | 🟢 Nit | Conciseness | **Hazard**: G-2 includes the calendar, but the Scope check covers only §2.3 and no check names the calendar (§1.3, §2.5). | Point G-2 and the Scope row at the calendar of §2.2.2. | ACCEPTED | The Scope check also compares the manifest's calendar with the design's values (applied as §2.2.2, where the calendar is defined; the decision text said §2.3). |
| REV-038 | 🟢 Nit | Zoom-Out | **Hazard**: "No warning" in G-1 cannot fail for a pack with no asset manifest (G-1). | Keep it as a later guard if wanted, but do not count it as evidence. | ACCEPTED | G-1 requires exit status 0 on the directory and on the packed archive; "no warning" is removed. |

#### REV-001: The map source cannot properly describe rail and road lines

* **Scope**: §2.4 Map source, §2.5 "Rail" check, §2.6 supply, G-4, INV-4.
* **What's Wrong**: §2.4 offers text layers only for terrain, owner, sea zone and weather zone. Rail and road appear only in the Sites table, which is keyed by place name. Named places are several hexes apart, and `data/map.json` may not be edited by hand. Forts away from a named place have the same problem. Rail strongly affects supply, so the start-position check of §2.6 depends on it. Severity differs between lenses: Comprehension rates this Blocker because the line hexes have nowhere to be written. Zoom-Out rates it Major because each line hex could be entered as a site under an invented place name. The higher rating applies.
* **How to Fix**: Add rail and road to §2.4, either as two more 64 by 42 layers or as a table of named lines with waypoints and a deterministic path rule between them. Keep only point features in the Sites table, and say where forts outside named places are written.

#### REV-002: The brief's multi-turn acceptance runs have no complete hand-off

* **Scope**: §3.2 "Multi-turn campaigns", §4.3.3, brief Verification Invariant for this cut, RSK-026 (`ARCHITECTURAL_DIVERGENCE`).
* **What's Wrong**: The brief requires headless `standard_ai` games and mocked `llm_orchestrator` staff-cycle campaigns in this harness, both ending in deterministic state hashes. §3.2 gives the headless game to Cut 13 and browser play to Cut 16. Nobody gets the staff-cycle run, and browser play does not replace it. The reason given (`turn_engine` and `standard_ai` do not exist) does not explain why the mocked run must wait. Nothing in this cut advances a turn on a real-size map, and `roles.toml` ships unproven.
* **How to Fix**: Name the cut that adds the mocked staff-cycle run, its location and its expected final hash, and record both deferrals in the brief or its triage log. Trade-off between reviewers: Zoom-Out proposes running it now with `open-hex-cli run --scenario scenarios/europe_atlantic --mode mock --replay-verify` (land rules only, no new code, INV-6 holds; read but not run by the reviewer). Boundary notes that a run brought into this cut as a test would need a location outside `packages/` or a change to INV-6.

#### REV-003: Victory conditions are not designed

* **Scope**: §2.3.3, §2.3.4, §2.6, §3.2 "Balance".
* **What's Wrong**: The design mentions only a "victory points" column. As reported from `campaign_and_events`, a side wins when all opposing major powers capitulate, otherwise on points at `max_rounds` with ties to the Allies. Points of non-belligerent majors count for their side, so Soviet and American cities score for the Allies from round 1. The build could ship a scenario the Axis cannot win while passing every goal.
* **How to Fix**: Add a "Victory" item to §2.3 with intended Axis and Allied win conditions, the victory-point spread and any use of `TriggerVictory`. Add one §2.5 check, for example that a named set of Axis objectives gives the Axis more points than the Allies.

#### REV-004: INV-6 fails on a correct build

* **Scope**: §2.7 INV-6, §3.1, §4.1 membership row, §4.2 INV-6 row.
* **What's Wrong**: Adding a workspace crate adds a package entry to the committed `Cargo.lock`. The cut's spec documents under `docs/` also lie outside its two new directories. A literal diff check fails, and leaving the lockfile stale breaks `--locked` builds.
* **How to Fix**: Allow the harness's `Cargo.lock` entry (with no version changes to existing packages) and the cut's documents, and list the lockfile in §4.1. Reviewers differ on how wide the document exemption should be: all of `docs/` or only the cut's own spec directory.

#### REV-005: Default workspace membership is not decided

* **Scope**: §3.1, §4.1 membership row, §4.3.1.
* **What's Wrong**: The root `Cargo.toml` has separate `members` and `default-members` lists, and the design says only "membership". The brief's pipeline tests through `default-members`. Outside that list a plain `cargo test` skips the pack checks. Inside it, default `wasm32` builds also compile the harness and its file-writing `regenerate-map`.
* **How to Fix**: State which lists the harness joins. If it is a default member, say that `regenerate-map` and the directory-based tests are native-only.

#### REV-006: "In supply" has no definition

* **Scope**: §2.6 third bullet, G-6.
* **What's Wrong**: Supply is a level from 0 to 100, not a yes or no state. Combat has no penalty at 50 or above, a graded penalty from 49 to 1 and the worst at 0, and refit also requires 50. "Above 0" and "at least 50" give very different results.
* **How to Fix**: State that a hex is in supply when `supply_level >= 50` after supply is recomputed (matching `MIN_SUPPLY_LEVEL_FOR_REFIT`), or state another number on purpose.

#### REV-007: Aligned-minor units may escape the supply check

* **Scope**: §2.6 supply bullet, §2.3.3.
* **What's Wrong**: The rule counts "each major power's ground units". Polish and Slovak units have minor-nation owners.
* **How to Fix**: Say that aligned-minor units count toward their controller's 90% or are checked on their own, and list any permitted exceptions by unit.

#### REV-008: Winter supply is not checked

* **Scope**: §2.6 supply bullet.
* **What's Wrong**: Only the opening weather is tested. Snow adds to every supply step, so sparse areas such as Murmansk can pass in September and fail in the first winter.
* **How to Fix**: Add a read-only supply check under snow with a stated lower floor.

#### REV-009: "Open sea" is undefined and the Caspian breaks the Coast check

* **Scope**: §2.5 "Coast" row, §2.3.1 map window, Baku in §2.3.2.
* **What's Wrong**: "Open sea" and "can reach" are not defined. The northern Caspian falls inside the window. If drawn as sea it needs a port for one half of the check, and that landlocked port then fails the other half. The likely workaround draws it as unowned land beside Baku.
* **How to Fix**: Define open sea as the connected sea containing a named Atlantic zone. Either list inland seas that are exempt from the reach rule or state that the Caspian is left out and how its hexes are shown. Test a blocked strait and the inland case.

#### REV-010: The Events check cannot tell which events are historical

* **Scope**: §2.5 "Events" row.
* **What's Wrong**: The event definition has no field that marks history.
* **How to Fix**: Choose one of two options the reviewers offer: apply the date-condition rule to every event (simpler, but forbids undated events), or keep an explicit list or naming rule for historical event identifiers, at least those in §2.3.4. State that the required date is later than 1939-09-01.

#### REV-011: History events can repeat every round

* **Scope**: §2.5 "Events" row, G-5.
* **What's Wrong**: `one_shot` is an authored flag that the schema does not check, and a date condition stays true once reached. Such an event repeats grants, spawns, morale changes and prompts for the rest of the game.
* **How to Fix**: Require `one_shot = true` for every history event and for every event with a spawn, grant or decision unless it is on an explicit repeatable list.

#### REV-012: A fallen power can strand dependent events

* **Scope**: §2.5 "Events" row.
* **What's Wrong**: If a prompt's target power has capitulated, the one-shot event is marked as fired but the decision is never registered, so its flags are never set.
* **How to Fix**: Require a flag-dependent event to have a path that still works when the deciding power has capitulated.

#### REV-013: Event effects are never exercised

* **Scope**: §2.6 last bullet, G-5, G-6.
* **What's Wrong**: The 12 events and 3 decisions ship without their effects ever running.
* **How to Fix**: Using crates already on `goal-mode`, advance through `max_rounds` without orders, evaluate events and take default decisions. Assert no error, each history event fires at most once and in its expected round, and each is reached or listed as conditional.

#### REV-014: G-3 has no independent reference

* **Scope**: G-3, §2.3.1, §2.3.2, §2.4.
* **What's Wrong**: The design gives no latitude and longitude for the named places, so a test could read the expected position from the map source it is meant to check.
* **How to Fix**: Keep a harness table of real latitude and longitude per place, separate from the Sites table, and project from it.

#### REV-015: The named-place count is wrong

* **Scope**: §2.3.2, G-3.
* **What's Wrong**: The table holds 50 places (7, 6, 8, 5, 8, 2 and 14), not 40. An implementer cannot tell whether any 40 will do.
* **How to Fix**: Say that all listed places are required and remove the count, or mark the required 40.

#### REV-016: Minor-nation places have no owner

* **Scope**: §2.3.2, last table row.
* **What's Wrong**: "Minor nations" is not an owner identifier.
* **How to Fix**: State the owner beside each of the 14 places.

#### REV-017: Capitals are never named

* **Scope**: §2.3.2, §2.3.3, §2.5 "Rail", §2.6.
* **What's Wrong**: The schema requires a capital hex, owned at the start, for every major power and minor nation, and two checks test major capitals. The USA lists no Washington, Turkey no Ankara, and Switzerland, Ireland, Bulgaria, Slovakia and the Baltic states list no capital at all.
* **How to Fix**: Add a capital column for all 6 major powers and 19 minor nations, state the choice for the USA and the Baltic states, and add missing places to the anchor list.

#### REV-018: Sea-zone names and adjacency have no source

* **Scope**: §2.4, §2.5 "Sea zones" and "Convoys" rows.
* **What's Wrong**: The schema needs a `name` and `adjacent_sea_zones` for each zone. §2.4 does not say where either is written, although adjacency can be computed from the grid.
* **How to Fix**: State that the legend gives names and derivation computes adjacency. Then drop the adjacency half of the "Sea zones" check and the path-step part of "Convoys", which the schema already checks against declared adjacency.

#### REV-019: Display-name statement and text rules are wrong or incomplete

* **Scope**: §2.2.3, §2.5 "Text" row.
* **What's Wrong**: The schema has `display_name`, `SeaZoneDef.name`, `WeatherZoneDef.name` and hex `city_name`. The two text rules cover only keys and identifiers, so nothing says how these names are written (for example "New York" or `new_york`).
* **How to Fix**: Say which things lack display names (powers, nations, units, command nodes) and add a rule with an example for city, sea-zone and weather-zone names.

#### REV-020: Player prompts have no content rule

* **Scope**: §2.2.3 decision `prompt_key` and option `label_key`.
* **What's Wrong**: The only rules are "short English sentence" and 120 bytes.
* **How to Fix**: Require what is being decided, each option's effect and the default. For example "Offer Finland aid?" with "Send aid: Finland leans to the Allies" and "Stay out: no change (default)".

#### REV-021: No human check of player-facing text

* **Scope**: §2.2.3, §2.5 "Text", §4.3.3.
* **What's Wrong**: A test can enforce length and lower case but not clarity. No live row reads the text or follows the README.
* **How to Fix**: Add a §4.3.3 row in which a reader goes through every prompt, label and identifier as a client would show it and runs the README's validate and pack commands as written.

#### REV-022: Live checks and test tiers do not line up

* **Scope**: §4.1 Test Tier column, §4.2, §4.3.3.
* **What's Wrong**: INV-5 is verified by `probe` over names, numbers and texts, but the rows for the hand-written modules carry no `probe`. "The map reads as Europe" and "The launcher accepts the pack" trace to no goal or invariant.
* **How to Fix**: Add `probe` to every deliverable INV-5 covers and map the two outcomes to an ID in §4.2 (for example a live tier on G-1 and G-3, or a new map-legibility goal).

#### REV-023: `goal-mode` is undefined

* **Scope**: G-6, §2.1 diagram, §2.6, §3.2, INV-6.
* **What's Wrong**: A reader cannot tell whether it is a branch, a feature or a build mode.
* **How to Fix**: At first use, say what it is (for example the integration branch, if that is right).

#### REV-024: Roster differs from the brief without saying so

* **Scope**: §2.3.3, brief CINV-2, CINV-6, RSK-075 (`ARCHITECTURAL_DIVERGENCE`).
* **What's Wrong**: The brief lists UK, US and USSR against "European Axis" and Japan. The design adds France as a major power and splits the European Axis into Germany and Italy. Nothing breaks, but later cuts reading the brief will expect a different roster.
* **How to Fix**: Add one sentence in §2.3.3 recording the refinement and the reason.

#### REV-025: Breakaway spawns are not exercised

* **Scope**: §3.2 "Spawnable minor nations", brief Section 2 Goals, RSK-040 (`ARCHITECTURAL_DIVERGENCE`).
* **What's Wrong**: The brief asks for a pack that exercises all v1 mechanics and names Vichy France and Allied Italy as breakaway spawns.
* **How to Fix**: Record the departure in §3.2 and say that fixtures, not this pack, cover the mechanic.

#### REV-026: No Field HQs are required

* **Scope**: §2.3.4 "Command nodes".
* **What's Wrong**: The minimums name only high commands and theatres.
* **How to Fix**: Require some Field HQs, or record the omission as deliberate.

#### REV-027: Consequences of France falling are unstated

* **Scope**: §3.2 "Spawnable minor nations".
* **What's Wrong**: As reported, capitulation transfers all owned land to one conquering major and removes all its units, ships and air wings, so Algiers, Tunis and the French fleet change or vanish at once.
* **How to Fix**: State this as an accepted simplification, or add an event that uses `TransferHexes` for North Africa.

#### REV-028: No convoy may work at the start

* **Scope**: §2.3.4 "Convoy routes".
* **What's Wrong**: A route runs only when sender and receiver are both belligerent, so `usa` to `uk` and `uk` to `ussr` stay idle.
* **How to Fix**: Require at least one route between powers at war at the start, such as `uk` and `france`, and note that others wake on war entry.

#### REV-029: The projection runs off the grid at two edges

* **Scope**: §2.3.1 "Europe window", G-3.
* **What's Wrong**: 51° E gives column 63.98, which rounds to 64 (last column is 63). 34° N gives row 41.6, which rounds to 42 in even columns (last row is 41). No named place is affected.
* **How to Fix**: Narrow the limits (about 50° E and 34.5° N) or state an edge rule. Trade-off: several reviewers accept clamping, while Hostile Critic also asks the harness to reject an out-of-grid projection.

#### REV-030: G-3 is looser than the map scope for American ports

* **Scope**: §2.3.1, G-3.
* **What's Wrong**: §2.3.1 puts the three ports in columns 0 to 1, but G-3 accepts any strip column.
* **How to Fix**: Check columns 0 to 1 for those ports.

#### REV-031: Aligned-minor forces are not described

* **Scope**: §2.3.3, §2.5 "Command".
* **What's Wrong**: The schema requires Poland and Slovakia to share their controller's war status and have a command node in its tree. The design says neither, nor whether they start with units.
* **How to Fix**: State whether their units start on the map and which command nodes they attach to.

#### REV-032: Straits are only partly tested

* **Scope**: §2.3.1 "Straits", §2.5, §4.3.3.
* **What's Wrong**: The Coast check can prove some straits through ports behind them, but Messina and the Channel have ways round and rest on visual review alone.
* **How to Fix**: Add a check that each of the five straits is passable through a named short set of sea hexes.

#### REV-033: Loss of land crossings is not accepted

* **Scope**: §2.3.1 "Straits".
* **What's Wrong**: Sea-hex straits break land movement and supply, for example to Sicily and Zealand.
* **How to Fix**: Say that this is accepted.

#### REV-034: Nothing is measured at real size

* **Scope**: §1.2, §2.6, §3.3 "A larger map".
* **What's Wrong**: The pack is presented as the first proof at real size, and a larger map is deferred for unproven performance, yet no baseline is recorded.
* **How to Fix**: Record load time, supply computation time and serialized view size per side, and compare the view size with the existing 32 MiB stdio line cap.

#### REV-035: Text edits change the bundle hash

* **Scope**: §2.2.3.
* **What's Wrong**: `prompt_key` and `label_key` are inside the canonical bundle hash, so a typo fix changes `scenario_bundle_hash` and breaks parity with saves and play-by-email games.
* **How to Fix**: State this consequence so that wording changes are treated as pack version changes.

#### REV-036: No consumer is named for keys shown as text

* **Scope**: §2.2.3.
* **What's Wrong**: Clients must know to show the keys as they stand, and no cut is told.
* **How to Fix**: Name `web_client` as the consumer of this convention.

#### REV-037: The calendar has no check

* **Scope**: G-2, §2.2.2, §2.5 "Scope" row.
* **What's Wrong**: G-2 lists the calendar as part of the §2.3 scope, but it is defined in §2.2.2, and the Scope check covers only §2.3.
* **How to Fix**: Make G-2 read "the calendar of §2.2.2 and the content scope of §2.3" and include the calendar in the Scope row.

#### REV-038: "No warning" is not evidence

* **Scope**: G-1.
* **What's Wrong**: As reported, the only schema warning is `UnknownSpriteKey`, which needs an asset manifest the pack does not have.
* **How to Fix**: Keep the wording as a guard for later if wanted, but do not count it as evidence.

### Table 2: Implementation Deferrals ([DEFERRED_TO_IMPLEMENTATION])

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-039 | 🟡 Major | Comprehension, Boundary, Implementation Readiness | **Hazard**: [DEFERRED_TO_IMPLEMENTATION] `regenerate-map` has no stated invocation, path resolution or behaviour on read or write failure (§2.4). | Give the command line, resolve paths from the crate directory and make any failure exit `1` leaving the old file unchanged. | [DEFERRED_TO_IMPLEMENTATION] | The build fixes the command's paths and keeps the old file when writing fails. |
| REV-040 | 🟡 Major | Comprehension | **Hazard**: [DEFERRED_TO_IMPLEMENTATION] Harness errors and check failures have no required content, so an author may not learn what failed or what to do (§2.4, §2.5, §2.6). | Require file and line where they exist, the check, the item by name and coordinate, and the next step. | [DEFERRED_TO_IMPLEMENTATION] | The build makes each failure name the check, the item, its location and the next step. |
| REV-041 | 🟡 Major | Comprehension, Implementation Readiness | **Hazard**: [DEFERRED_TO_IMPLEMENTATION] The Materials check compares against "the declared few", which are declared nowhere (§2.3.4, §2.5). | Let the harness hold the authoritative list and say whether it includes `raw_materials`. | [DEFERRED_TO_IMPLEMENTATION] | The harness holds the list of allowed materials. |
| REV-042 | 🟡 Major | Comprehension, Codebase Details | **Hazard**: [DEFERRED_TO_IMPLEMENTATION] The initial-state hash has no fixed match seed or stated point of capture (G-7, §2.6). | Pin a named seed constant and hash the state before or after supply computation, as stated. | [DEFERRED_TO_IMPLEMENTATION] | The build pins one match seed and takes the world hash straight after the world is built. |
| REV-043 | 🟡 Major | Comprehension, Hostile Critic | **Hazard**: [DEFERRED_TO_IMPLEMENTATION] Nothing says where the recorded hashes live or how they are updated, which invites pasting over real drift (G-7). | Name their location and require a stated reason and native and `wasm32` agreement for each update. | [DEFERRED_TO_IMPLEMENTATION] | The build keeps the recorded values in one harness file whose comment says when they may be updated. |
| REV-044 | 🟡 Major | Comprehension | **Hazard**: [DEFERRED_TO_IMPLEMENTATION] The half-hex rounding rule of the projection is described but not given as a formula (§2.3.1, G-3). | Write the rounding formula. | [DEFERRED_TO_IMPLEMENTATION] | The build fixes the rounding of projected positions; G-3's one-hex tolerance absorbs it. |
| REV-045 | 🟡 Major | Comprehension | **Hazard**: [DEFERRED_TO_IMPLEMENTATION] The Sites table's "place name" and "city name" are not told apart (§2.4). | Define both, including for sites with no city. | ACCEPTED (MODIFIED) | A row of the Sites table has an optional name. A named row is a named place, and its name becomes the hex's city name. An unnamed row only adds facilities to its hex (port, airfield, depot, fort, factories, victory points) and gives it no city name. |
| REV-046 | 🟡 Major | Hostile Critic | **Hazard**: [DEFERRED_TO_IMPLEMENTATION] A diff against the moving `goal-mode` branch is empty after merge and cannot guard INV-6 later (§4.2). | Describe it as a one-time gate before merge against a recorded base commit. | [DEFERRED_TO_IMPLEMENTATION] | The build checks INV-6 once against the commit the cut branched from. |
| REV-047 | 🟢 Nit | Codebase Details, Implementation Readiness | **Hazard**: [DEFERRED_TO_IMPLEMENTATION] The INV-3 and INV-6 linter checks name no command (§4.2, §4.3.1). | Add the two commands to §4.3.1. | [DEFERRED_TO_IMPLEMENTATION] | The build chooses the commands. |
| REV-048 | 🟢 Nit | Implementation Readiness | **Hazard**: [DEFERRED_TO_IMPLEMENTATION] It is unclear whether G-1 is enforced by harness tests or run by hand (§4.3.1). | Say where G-1 is enforced. | [DEFERRED_TO_IMPLEMENTATION] | The build decides where G-1 is run. |
| REV-049 | 🟢 Nit | Codebase Details | **Hazard**: [DEFERRED_TO_IMPLEMENTATION] "Entity conservation check" and "industrial capacity" do not match API names (§2.6). | Name `WorldState::verify_cinv6()` and the intended economy report field. | [DEFERRED_TO_IMPLEMENTATION] | The build maps the design's terms to the engine's function names. |
| REV-050 | 🟢 Nit | Boundary, Hostile Critic | **Hazard**: [DEFERRED_TO_IMPLEMENTATION] Plain-text grids may be checked out with CRLF and break parsing (§2.4). | Accept LF and CRLF and reject wrong widths or unknown characters with the line number. | [DEFERRED_TO_IMPLEMENTATION] | The build accepts both line endings. |
| REV-051 | 🟢 Nit | Boundary, Comprehension | **Hazard**: [DEFERRED_TO_IMPLEMENTATION] The `wasm32` tests need archive bytes that no step produces (§4.3.1). | Say how the test archive is built and that it is never committed. | [DEFERRED_TO_IMPLEMENTATION] | The build decides how the embedded archive is produced. |

#### REV-039: `regenerate-map` needs a complete command contract

* **Scope**: §2.4 `regenerate-map`.
* **What's Wrong**: No command line is shown, the output path may depend on the current directory, and exit `1` is defined only for a malformed source, not for a failed read or write.
* **How to Fix**: Show the `cargo run -p europe_atlantic_harness` form, resolve paths from the crate's manifest directory, validate the whole source before an atomic replace and exit `1` on any failure with the old file unchanged.

#### REV-040: Failure messages need required content

* **Scope**: §2.4, §2.5, §2.6, G-4.
* **What's Wrong**: The `regenerate-map` error names only "the source line", not the file or the fault, and some faults have no single line. Check failures have no stated content, including that a G-4 mismatch is fixed by regenerating.
* **How to Fix**: State what each message must tell its reader and show one example, such as "rail: (31,12) near Minsk has no rail neighbour; fix the map source and run regenerate-map".

#### REV-041: The material list has no home

* **Scope**: §2.3.4 "Materials", §2.5 "Materials".
* **What's Wrong**: The schema has no material declaration, and the design names neither the materials nor where the list lives.
* **How to Fix**: Make the harness hold the list and say whether the pack uses `DEFAULT_MATERIAL_ID` (`raw_materials`).

#### REV-042: The initial-state hash inputs are not fixed

* **Scope**: G-7, INV-2, §2.6.
* **What's Wrong**: The state depends on `match_seed`, and computing supply changes hex supply levels.
* **How to Fix**: Use a named seed constant and say whether `compute_hash()` runs straight after `from_scenario` or after supply is computed.

#### REV-043: Recorded hashes need a home and an update rule

* **Scope**: G-7, §2.6.
* **What's Wrong**: Any content tuning changes both hashes, and later engine changes can alter the world hash.
* **How to Fix**: Name the file or constants, say how a developer obtains new values and require a reason plus native and `wasm32` agreement before recording them.

#### REV-044: The rounding rule needs a formula

* **Scope**: §2.3.1, G-3.
* **What's Wrong**: "Rounded to the nearest hex with the half-hex shift of odd columns" can be implemented more than one way.
* **How to Fix**: Give the column and row formula.

#### REV-045: "Place name" and "city name" are not distinguished

* **Scope**: §2.4 Sites.
* **What's Wrong**: The table is keyed by place name and also holds a city name.
* **How to Fix**: Define each and say what a site with no city contains.

#### REV-046: The INV-6 diff check needs a fixed base

* **Scope**: §4.2 INV-6 row.
* **What's Wrong**: Once the cut merges, a diff against `goal-mode` is empty.
* **How to Fix**: Record the base commit and describe the check as a gate run once before merge.

#### REV-047: Two linter checks have no command

* **Scope**: §4.2 INV-3 and INV-6, §4.3.1.
* **What's Wrong**: `cargo run -p xtask -- check` checks protocol drift only, not the dependency graph or the diff.
* **How to Fix**: For example `cargo tree -i europe_atlantic_harness` for INV-3 and `git diff --name-only <base>` for INV-6.

#### REV-048: The G-1 enforcement point is unstated

* **Scope**: G-1, §4.3.1.
* **What's Wrong**: The validate and pack commands may be harness tests or manual steps.
* **How to Fix**: Say which.

#### REV-049: Two start-position terms do not match the code

* **Scope**: §2.6 first and fourth bullets.
* **What's Wrong**: `sim_core` has no "entity conservation check". "Industrial capacity" could be `nominal_ic` or `produced_ic`, and the latter falls with raw-material shortage.
* **How to Fix**: Write that `WorldState::verify_cinv6()` returns `Ok` and that `start_power_economy_turn` reports `produced_ic > 0`, if that is the intent.

#### REV-050: Grid files must tolerate both line endings

* **Scope**: §2.4 "Layers".
* **What's Wrong**: `.gitattributes` forces LF only for JSON, TOML and generated files, Windows is a verified platform and INV-6 forbids editing `.gitattributes`.
* **How to Fix**: State that derivation ignores line-ending style and rejects wrong widths or unknown characters with the line number.

#### REV-051: The `wasm32` test archive has no source

* **Scope**: §4.3.1.
* **What's Wrong**: `load_from_zip_bytes` needs an archive, the pack contains none and `pack_dir_to_openhex` is native-only.
* **How to Fix**: Reviewers offer two options: zip the embedded pack files in memory inside the test, or build the archive in a build script. Either way it is not committed.

### Table 3: Relitigation Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |

No relitigations. Findings that mention RSK-026, RSK-040 or RSK-075 report that the design does not meet them, so they are new findings in Table 1.

### Table 4: Minor Formatting & Mechanical Quality

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-052 | 🟢 Nit | Comprehension | **Hazard**: Several terms and references are used without explanation (§2.3.4, §2.7, §3.2, §4.1). | Define them once and link the architecture brief. | ACCEPTED | Each term is defined once at first use, as the finding lists. |
| REV-053 | 🟢 Nit | Conciseness | **Hazard**: Several constraints are stated twice (§1.3, §2.1, §2.3, §2.5, §2.7). | Keep the IDs and only the content unique to each place. | ACCEPTED | One copy of each repeated constraint is kept. |
| REV-054 | 🟢 Nit | Conciseness | **Hazard**: The two §4 tables repeat the same cell text (§4.1, §4.2). | State the default policy once and merge rows only if per-file tracking is not needed. | ACCEPTED | The default is stated once above the table and only exceptions remain in the cells; §4.1 keeps its three columns and one row per deliverable. |
| REV-055 | 🟢 Nit | Conciseness | **Hazard**: §3.2 and §3.3 contain repeated rationale and filler. | Shorten the text-table cell and drop the last sentence of the multi-turn bullet. | ACCEPTED | Trimmed as the finding lists. |

#### REV-052: Unexplained terms

* **Scope**: §2.3.4, §2.7, §3.2, §4.1.
* **What's Wrong**: "One stage per phase", "four role archetypes", "surface types", `ship_class`, the "probe" test tier, `CINV-*` and `RSK-026` are undefined in the document.
* **How to Fix**: Name the phases, the four archetypes and the five ship classes, define "probe" and link the brief.

#### REV-053: Constraints stated twice

* **Scope**: §1.3, §2.1, §2.3, §2.5, §2.7.
* **What's Wrong**: INV-4 restates G-4, INV-2 partly restates G-7, the text under the diagram restates INV-3, and two phrases in §2.3 restate §2.5 checks.
* **How to Fix**: Keep each rule in one place and cross-refer.

#### REV-054: Repetitive table cells

* **Scope**: §4.1, §4.2.
* **What's Wrong**: "Deterministic Assertion" repeats in nearly every row and §4.1 repeats the paths of §2.2.1.
* **How to Fix**: State the default policy once. Merging pack-file rows is optional and conflicts with REV-022 if per-file `probe` tiers are wanted, so keep separate rows in that case.

#### REV-055: Filler in the scope section

* **Scope**: §3.2, §3.3.
* **What's Wrong**: The text-table row repeats the §2.2.3 reason, and "This cut does not claim them" is implied by the heading.
* **How to Fix**: Remove both, keeping whatever hand-off wording REV-002 adds.

## Clean Architectural Passes

* **Operability**: 🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module).
* **Structure** (Zoom-Out, Boundary): The split into a static pack and a separate leaf harness is sound and follows RSK-026. The pack depends only on `scenario_schema`, there is no dependency cycle, and the single map-derivation layer is justified.
* **Trust and safety** (Boundary, Hostile Critic): The archetype is `module`. The pack is first-party static data with no secrets, agent tools or executable content, loaded only through the fail-closed `scenario_schema` loader. No runtime single point of failure, race or unbounded service was found.
* **Grounding** (Codebase Details, Zoom-Out): The default scenario path, Node packer, `open-hex-scenario validate`, `load_from_zip_bytes` on `wasm32`, harness dependencies, "France moves first", the calendar ending in early June 1945 and the Cut 13 and Cut 16 numbering were confirmed by the reviewers. The `goal-mode` branch was not verified.
* **Readiness** (Implementation Readiness): `sdd_impl_status: NOT_STARTED` is present, deliverable rows are unique and unchecked, every pack file has a row, `Eval Scope: None` is valid and no walking skeleton is required.
* **Economy of text** (Conciseness): No Blocker or Major. No embedded implementation code and no sprawling defensive error matrix.

## Iteration 2 Review Findings

### Executive Summary

**Verdict: PASSED.** No Blocker and no dropped reviewer. Seven Major findings await triage. The ones that most reviewers or the game's behaviour point to are the meaning of an event's expected round (REV-056), a winter supply check that depends on one match seed (REV-057), a dated fallback that can undo a refusal (REV-058) and attacked neutrals that fall with France (REV-059).

| Table | Blocker | Major | Nit | Total |
| :--- | ---: | ---: | ---: | ---: |
| 1. Macro architecture | 0 | 7 | 8 | 15 |
| 2. Implementation deferrals | 0 | 0 | 2 | 2 |
| 3. Relitigations | 0 | 0 | 1 | 1 |
| 4. Formatting and mechanical quality | 0 | 0 | 2 | 2 |
| **All** | **0** | **7** | **13** | **20** |

* 🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module).
* All 7 eligible reviewers replied. No retries and no dropouts. The four heavy reviewers were requested with model `opus` and effort `medium`, and the host reported no substitution.
* ReviewDispatch: `batch; peak 4/4; eligible 7; delivery (results returned grouped, 4 then 3, no individual refill)`
* Severity is the highest that any contributing lens gave. One Boundary finding on convoy routes was split into REV-061 and REV-062, which keep its severity.
* Claims about engine and repository code are as the reviewers reported them. The synthesizer did not re-check source files.
* Settled decisions were taken from `review_triage_log.md`, the iteration 1 report and the architecture brief. No `architecture_triage_log.md` exists. The brief is too large for one read, so the synthesizer read only lines 1 to 120 and 555 to 575 of it.

### Table 1: Macro Architecture Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-056 | 🟡 Major | Hostile Critic, Implementation Readiness, Comprehension, Codebase Details | **Hazard**: "Fires in the round of its listed date" reads as the round that contains the date, but the engine fires a date condition in the first round that starts on or after it (§2.5, §2.6, G-6). | Define the expected round, either as the first round starting on or after the listed date or by listing round start dates. | ACCEPTED | A history event is expected in the first round that starts on or after its listed date. |
| REV-057 | 🟡 Major | Hostile Critic, Implementation Readiness, Zoom-Out | **Hazard**: The winter supply check sees only the weather that one match seed rolls, so a rail line that fails in snow can pass (§2.4, §2.6, G-6). | Keep the sweep and add one seed-independent supply check in the most costly winter weather, or record in §3.2 that one seed is accepted. | ACCEPTED (MODIFIED) | The winter supply floor is checked once, independent of any seed: on the start position the harness sets every weather zone to snow, recomputes supply, and requires every capital and at least 60% of each major power's ground units, counted with its aligned minors, to be in supply. The calendar sweep no longer asserts supply. |
| REV-058 | 🟡 Major | Hostile Critic | **Hazard**: The dated fallback for a flag-dependent event can also fire after a player has chosen to refuse, which cancels the decision (§2.2.3, §2.5). | Require that the fallback cannot fire once the deciding power has chosen an option that withholds the event, and check this. | ACCEPTED (MODIFIED) | The two-path rule is replaced. An event that follows from a decision fires only on a flag that an option of that decision sets; an expired decision takes its default option, so the default path always works. Such an event has no dated fallback. If the deciding power has fallen before it decides, the event lapses, and the harness lists it as lapsing. The Events check fails a flag-dependent event that also has a date condition able to fire it without the flag. |
| REV-059 | 🟡 Major | Codebase Details | **Hazard**: A neutral that Germany attacks joins France and passes to Germany when France capitulates, which includes Iceland if Denmark was attacked (§2.3.3, §2.3.4, §3.2). | Make each history event that attacks a neutral align it with `uk` before declaring war, or accept the behaviour in §3.2. | REJECTED | Not a matter for this design: the rule belongs to the engine crate `campaign_and_events`, and its owner is changing it. The §3.2 entry on attacked neutrals that the earlier decision added is removed, including its rule for history events that attack a neutral. The design says nothing about this engine behaviour. |
| REV-060 | 🟡 Major | Implementation Readiness | **Hazard**: §4.1 has no row for the hash tests and their recorded values and none names the G-3 or G-4 checks, so every row can be ticked while they are missing (§4.1). | Add a hash parity row and widen the map source row to cover derivation and the map checks. | ACCEPTED | A §4.1 row is added for hash parity (the native and `wasm32` hash tests with their recorded values). The map source row now covers the map source, its derivation and the map checks of G-3 and G-4. |
| REV-061 | 🟡 Major | Boundary | **Hazard**: The pack can meet the convoy minimum with no `usa` to `uk` route, although the brief asks for Atlantic routes (§2.3.4). | Require at least one route between `usa` and `uk` across the Atlantic strip. | ACCEPTED | The convoy routes include at least one between `usa` and `uk` across the Atlantic strip. |
| REV-062 | 🟡 Major | Boundary | **Hazard**: The brief asks for Baltic routes, which the schema cannot express for trade with a minor nation such as Sweden, and the design records no departure (§2.3.4, §3.2). | Add a §3.2 line saying that Baltic and neutral trade is not modelled, and why. | ACCEPTED | §3.2 states that trade with minor nations, Baltic ore traffic from Sweden included, is not modelled: the scenario format allows convoy routes only between two major powers of one side. |
| REV-063 | 🟢 Nit | Boundary, Zoom-Out, Implementation Readiness | **Hazard**: Weather-zone names are written in both the map legend and `data/weather.toml` with no check that they agree (§2.4, §2.5). | Add a §2.5 rule that the zone identifiers and names in `data/weather.toml` equal those of the legend. | ACCEPTED | The Text check also requires the weather-zone identifiers and names of `data/weather.toml` to equal those of the map source's legend. |
| REV-064 | 🟢 Nit | Zoom-Out | **Hazard**: Iceland passes to the Axis at once if Denmark capitulates, and §3.2 accepts that kind of transfer only for major powers (§2.3.2, §3.2). | Extend the §3.2 acceptance to minor nations and name Iceland, or add a dated event that gives Iceland to `uk`. | ACCEPTED (MODIFIED) | Iceland is its own unaligned minor nation `iceland` with capital Reykjavik, its own neutral side and no mobilization forces; it no longer belongs to `denmark`. The unaligned minors number 18. A history event dated 10 May 1940 aligns `iceland` with `uk`. The lists, counts and tables that name the minor nations, their capitals or the events are updated (the minimum number of events rises by one). Any Greenland or Faroe land drawn on the map is unowned. |
| REV-065 | 🟢 Nit | Comprehension | **Hazard**: It is unclear whether an unnamed site row may carry victory points (§2.3.5, §2.4). | State that an unnamed row has no victory points. | ACCEPTED | An unnamed site row carries no victory points. |
| REV-066 | 🟢 Nit | Comprehension | **Hazard**: The owner of the Canadian land around Halifax is not stated, so a lone `uk` hex and a `uk` coast both pass (§2.3.1, §2.3.2). | Say in the ownership bullet whether Canadian land belongs to `uk`. | ACCEPTED | In the Atlantic strip, Canadian and Newfoundland land belongs to `uk` and United States land to `usa`. |
| REV-067 | 🟢 Nit | Boundary | **Hazard**: INV-6 does not allow an edit to this cut's status in the shared architecture brief (INV-6). | Allow this cut's entry in the brief, or state that the status edit happens outside the cut's diff. | ACCEPTED (MODIFIED) | INV-6 adds: this cut does not edit the architecture brief; the cut's status there is updated on the integration branch, outside this cut's changes. |
| REV-068 | 🟢 Nit | Boundary | **Hazard**: The player-text hand-off names `web_client`, but prompts and labels can reach it only through `wasm_bridge`, which gets no note (§2.2.3, §3.2). | Extend the hand-off note to `wasm_bridge`. | ACCEPTED | The hand-off for player text names `wasm_bridge` as well as `web_client`: keys reach the client unchanged through it. |
| REV-069 | 🟢 Nit | Boundary | **Hazard**: The CC0 map is derived from harness data whose licence would default to the code licence (§2.4, INV-5). | State in INV-5 that the map source data is also original work under CC0 1.0. | ACCEPTED | INV-5 states that the map source data in the harness is also original work under CC0 1.0. |
| REV-070 | 🟢 Nit | Hostile Critic | **Hazard**: Every depot is a supply source of its own, so the supply checks pass on a cut rail line and prove local reach only (§2.4, §2.6). | Record the effect as accepted in §3.2 and say what the supply checks measure. | ACCEPTED | §3.2 states that every depot is a supply source of its own, so the supply checks measure local reach; the Rail check covers line continuity. |

#### REV-056: The expected round of a dated event is ambiguous

* **Scope**: §2.5 history events, §2.6 calendar sweep, G-6. Follows REV-010 and REV-013.
* **What's Wrong**: A round spans 14 days. As reported from `campaign_and_events`, the `DateAtLeast` condition compares the listed date with the first day of the round. An event dated inside a round therefore fires one round later. Italy's entry on 10 June 1940 falls in the round that starts on 7 June and fires in the round of 21 June. The attack of 22 June 1941 falls in the round of 20 June and fires in that of 4 July. One builder writes a sweep assertion that rejects a correct pack, and another ships events up to 13 days late without anyone having decided that. Hostile Critic and Implementation Readiness rate this Major, Comprehension and Codebase Details Nit. The higher rating applies.
* **How to Fix**: Trade-off between two definitions. (a) Expect the first round that starts on or after the listed date and accept the delay (all four lenses offer this). (b) If an event should fire in the round that contains the historical date, list that round's start date and keep the true date as a comment (Hostile Critic and Implementation Readiness).

#### REV-057: The winter supply check samples one weather draw

* **Scope**: §2.6 winter assertion, §2.4 depot spacing, G-6. Follows REV-008.
* **What's Wrong**: Weather is rolled from the match seed and the sweep runs one world, so the winter rule covers about six rounds of one draw per zone. A zone that draws little snow passes with a depot spacing that fails in snow, where reach is about 4 rail hexes instead of 16. Another seed then puts that army out of supply, and an unrelated change to the seed or the odds can turn the check red or green. Hostile Critic and Implementation Readiness rate this Major, Zoom-Out Nit. For triage: the iteration 1 proposal under REV-008 was a check under snow, and the decision replaced it with the rolled-weather sweep. The seed dependence is a hazard of that replacement, and the fix below keeps the sweep and its thresholds.
* **How to Fix**: Add one supply pass on the start position with every weather zone set to its most costly state that has non-zero winter odds, with the same capital and 60% thresholds. Implementation Readiness offers an alternative: record in §3.2 that winter supply is checked for one seed only and that this is accepted.

#### REV-058: The dated fallback can override a refusal

* **Scope**: §2.5 last Events rule, §2.2.3 option labels. Follows REV-012.
* **What's Wrong**: The fallback was added for a deciding power that has fallen and so never sets its flag. As worded, a dated condition also fires when the power is alive and chose the other option, because the flag is unset then too. The choice has no lasting effect and its label is false. The sweep does not catch this.
* **How to Fix**: Require that the fallback cannot fire after the deciding power has chosen an option that withholds the event. Either join the fallback date with "the deciding power has capitulated", or have the refusing option set its own flag that the fallback excludes. The reviewer reports that the current schema can express both. Add the rule to the Events check.

#### REV-059: Attacked neutrals join France and fall with it

* **Scope**: §2.3.3, §2.3.4 events, §3.2 "Finer capitulation rules". Follows REV-027.
* **What's Wrong**: As reported from `campaign_and_events`, an attacked unaligned minor joins the opposing belligerent major that sorts first by identifier, which for a German attack is `france` and not `uk`. This holds for declarations by events and by players. When France capitulates, every minor it controls capitulates with it, whether or not its capital is occupied. Norway, Denmark or the Low Countries attacked before the fall of France therefore pass whole to Germany, and Denmark takes Iceland with it. §3.2 accepts only the loss of a major power's own land and forces, and the sweep runs no capitulation, so nothing shows this.
* **How to Fix**: Choose one. (a) In every history event that attacks a neutral, apply `AlignMinor` to `uk` before `DeclareWar` in the same effects list; attacks that a player declares still go to France, so §3.2 must accept that. (b) Accept the whole behaviour in §3.2, Iceland included. Neither covers the capitulation of Denmark itself (REV-064).

#### REV-060: Promised checks have no Deliverable Status row

* **Scope**: §4.1 against G-3, G-4, G-7, §2.1 and §4.3.1.
* **What's Wrong**: §4.1 lists the authoring checks, the start position checks and the calendar sweep, but not the hash tests or their recorded values, which are the only part of the harness that runs on `wasm32`. The build tracks completion from §4.1. No row names the comparison of the committed map with the derived map (G-4) or the named-place position check (G-3) either.
* **How to Fix**: Add a row "Hash parity check with recorded values (native and `wasm32`)" with tier `unit`. Widen the map source row to "Map source, derivation and map checks", or add a row for G-3 and G-4.

#### REV-061: No Atlantic convoy route is required

* **Scope**: §2.3.4 "Convoy routes"; brief, this cut's Key Capabilities (`ARCHITECTURAL_DIVERGENCE`). Follows REV-028.
* **What's Wrong**: The brief assigns this cut Atlantic, North Sea and Baltic convoy and trade routes. §2.3.4 names only a `uk` to `france` route and the North Cape route. A `usa` to `uk` route can be expressed but is not required, although the Atlantic strip exists for that theatre. REV-028 settled the other two routes and did not consider this one.
* **How to Fix**: Add to the convoy row that at least one route joins `usa` and `uk` across the Atlantic strip.

#### REV-062: The loss of Baltic trade is not recorded

* **Scope**: §2.3.4, §3.2; brief, this cut's Key Capabilities (`ARCHITECTURAL_DIVERGENCE`).
* **What's Wrong**: As reported from the schema validator, a convoy's sender and receiver must be distinct major powers on the same side. Swedish iron ore to Germany, the obvious Baltic trade, cannot be expressed because Sweden is a minor nation. §2.3.4 still requires the Swedish deposits, so a reader may expect the trade to work. §3.2 records other departures from the brief but not this one.
* **How to Fix**: Add a §3.2 line saying that Baltic and neutral trade is not modelled, because schema 1.0 allows convoys only between major powers of one side.

#### REV-063: Two copies of the weather-zone names are never compared

* **Scope**: §2.4 "Layers", §2.5 "Text". Follows REV-019.
* **What's Wrong**: The legend is the source of weather-zone names and the hand-written `data/weather.toml` repeats them. `data/map.json` carries only zone identifiers, so G-4 cannot see a mismatch, and the Text check covers only form and uniqueness. Sea-zone names are derived, so they do not have this problem.
* **How to Fix**: Add to a §2.5 check that the weather-zone identifiers and names in `data/weather.toml` equal those of the legend.

#### REV-064: Denmark's capitulation hands Iceland to the Axis

* **Scope**: §2.3.2 (`denmark` owns Reykjavik), §3.2 "Finer capitulation rules". Follows REV-027.
* **What's Wrong**: As reported from `campaign_and_events`, all land of any capitulating nation passes to the conquering major power. If Germany takes Copenhagen and Denmark capitulates, Germany gets Reykjavik and its facilities at once, at the edge of the Atlantic strip. §3.2 accepts this kind of transfer only for a major power.
* **How to Fix**: Extend the §3.2 acceptance to minor nations and name Iceland, or add a dated `TransferHexes` event that gives Iceland to `uk`. Neither needs a schema or engine change.

#### REV-065: Victory points on unnamed site rows

* **Scope**: §2.4 "Sites", §2.3.5. Follows REV-003 and REV-045.
* **What's Wrong**: §2.4 gives every row a victory-points column, says that an unnamed row only adds facilities and then that victory points follow §2.3.5, which puts them on capitals and named places. The resolution of REV-045 lists victory points among what an unnamed row adds, which does not match REV-003. An implementer cannot tell whether such points are allowed, ignored or an error, and no §2.5 check covers where they sit.
* **How to Fix**: State one rule, for example that an unnamed row has no victory points, and note that this narrows the wording of REV-045.

#### REV-066: The owner of Canadian land is undetermined

* **Scope**: §2.3.1 "Ownership", §2.3.2 (`uk`: Halifax), §3.3. Follows REV-029.
* **What's Wrong**: Halifax must be owned by `uk`. Canada is not a modelled nation, and land of unmodelled nations has no owner. The reader cannot tell whether the other Canadian hexes are unowned or belong to `uk`. G-3 tests only the Halifax hex.
* **How to Fix**: Say in the ownership bullet whether Canadian land belongs to `uk` or only the Halifax hex does.

#### REV-067: INV-6 does not cover the status edit in the brief

* **Scope**: INV-6, §4.2. Follows REV-004.
* **What's Wrong**: REV-004 allows this cut's own documents. `architecture_brief.md` is shared by all cuts and keeps a status for each one, currently `Proposed` for this cut. If finalization updates it on this branch, the INV-6 diff check fails.
* **How to Fix**: Name this cut's entry in the brief as allowed, or state that the status edit happens outside the cut's diff. This does not reverse REV-004.

#### REV-068: The player-text hand-off misses `wasm_bridge`

* **Scope**: §2.2.3, §3.2. Follows REV-036.
* **What's Wrong**: In the brief, `web_client` reaches Rust only through `wasm_bridge`, which keeps the scenario bundle on the Rust side and exports a slim summary. As reported, no existing view or transport type carries `prompt_key`. If only `web_client` receives the note, `wasm_bridge` can be finished without exposing the text.
* **How to Fix**: Extend the §3.2 hand-off note to say that `wasm_bridge` must expose decision prompts and option labels to `web_client`.

#### REV-069: The licence of the map source is not stated

* **Scope**: §2.4, INV-5.
* **What's Wrong**: `data/map.json` ships under CC0 1.0 but is derived from grids and tables in the harness crate, and the workspace licence for crates is `MIT OR Apache-2.0`. INV-5 covers only the pack. Later contributions to the map source would arrive under the code licence while their output is published as CC0.
* **How to Fix**: Add to INV-5 that the map source data is original work under CC0 1.0, while the harness code keeps the workspace licence.

#### REV-070: Derived depots supply on their own

* **Scope**: §2.4 "Lines", §2.6, §3.2. Follows REV-008.
* **What's Wrong**: As reported from `ground_and_supply`, every depot, port, named city and victory-point hex on active land is a supply source that needs no link to a capital. Spaced depots keep an encircled army supplied and give an invader new sources when captured. The supply checks still pass when a rail line is cut in the middle.
* **How to Fix**: Keep the REV-008 mechanism. Record the effect as accepted in §3.2 and state that the supply checks measure local reach, not connection to a capital.

### Table 2: Implementation Deferrals ([DEFERRED_TO_IMPLEMENTATION])

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-071 | 🟢 Nit | Zoom-Out | **Hazard**: [DEFERRED_TO_IMPLEMENTATION] No rule says which depot level wins when a site and a line, or two lines, put one on the same hex (§2.4). | Use the highest level from any source, so that table order does not matter. | [DEFERRED_TO_IMPLEMENTATION] | The build uses the highest level from any source. |
| REV-072 | 🟢 Nit | Implementation Readiness | **Hazard**: [DEFERRED_TO_IMPLEMENTATION] The hand-off notes that §3.2 promises have no named document (§3.2, §4.1). | Name the document under `docs/openspec/` that finalization writes. | [DEFERRED_TO_IMPLEMENTATION] | The build names the document at finalization. |

#### REV-071: Depot level conflicts

* **Scope**: §2.4 "Sites" and "Lines". Follows REV-008.
* **What's Wrong**: A line often starts at a city that has its own depot, and lines meet at junctions. If the last one written wins, reordering the line table can silently lower a major depot.
* **How to Fix**: The highest level from any source applies.

#### REV-072: The hand-off notes have no location

* **Scope**: §3.2, §4.1. Follows REV-002.
* **What's Wrong**: The notes are the only record that `standard_ai` and `web_client` still owe part of this cut's Verification Invariant, but no document is named and no §4.1 row covers them.
* **How to Fix**: Name the document under `docs/openspec/`, and either add a row for it or state that finalization, not the build, produces it.

### Table 3: Relitigation Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-073 | 🟢 Nit | Hostile Critic | **Hazard**: Non-default options and unreached conditional events never run, which reopens the default-only sweep settled in REV-013 (§2.6). | No change is required, though this coverage may be named in the `standard_ai` hand-off. | REJECTED | Settled under REV-013: the sweep takes defaults only; real play in the `standard_ai` cut covers the rest. |

#### REV-073: Only default options are exercised

* **Scope**: §2.6 calendar sweep. Relitigates REV-013.
* **What's Wrong**: REV-013 accepted a sweep in which decisions expire to their default and each conditional event fires or is reported as not reached, to be replaced later by real turns from `standard_ai`. Asking the harness to apply every other option and unreached event once reopens that scope.
* **How to Fix**: No change is required. The reviewer's lighter alternative, naming this coverage in the `standard_ai` hand-off of §3.2, would not reverse REV-013.

### Table 4: Minor Formatting & Mechanical Quality

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-074 | 🟢 Nit | Conciseness | **Hazard**: The unaligned minor nations are listed in §2.3.3 and again as owners in §2.3.2, so the two lists can drift (§2.3). | Replace the §2.3.3 list with a rule that derives it from the §2.3.2 owners. | REJECTED | Prose only; both lists stay, and the Scope check compares the pack with them. |
| REV-075 | 🟢 Nit | Conciseness | **Hazard**: The American port rule appears in G-3 with a one-hex tolerance and in §2.3.1 without it (§1.3, §2.3.1). | Keep the rule and its tolerance in G-3, and leave in §2.3.1 only how the row of a latitude is found. | REJECTED | Prose only; no change. |

#### REV-074: The minor nations are listed twice

* **Scope**: §2.3.3, §2.3.2. Follows REV-016 and REV-017.
* **What's Wrong**: The 17 identifiers of the bullet match the owner column from `norway` to `turkey`, and the Scope check reads both.
* **How to Fix**: Write "Unaligned minor nations: every owner in §2.3.2 that is neither a major power nor an aligned minor, each on its own neutral side."

#### REV-075: The American port rule is stated twice

* **Scope**: §1.3 G-3, §2.3.1 "Atlantic strip". Follows REV-030 and REV-053.
* **What's Wrong**: Both places put the four ports in columns `0..=3` in the row of their latitude, but only G-3 allows one hex of difference, so §2.3.1 reads as an exact row. REV-053 settled that one copy of each repeated constraint is kept.
* **How to Fix**: Keep the rule and tolerance in G-3. Reduce §2.3.1 to "In the strip, the row of a latitude is the row that the projection gives it at column 28; G-3 places the American ports."

### Clean Architectural Passes

* **Operability**: 🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module).
* **Structure** (Zoom-Out, Boundary): The static pack, separate harness and single derived file are proportionate, with no new abstraction layer, no dependency cycle and no private access needed by the calendar sweep.
* **Map frame** (Zoom-Out, Codebase Details, Hostile Critic, Implementation Readiness): Hand projection puts the limiting places inside the `160 × 104` frame, and 150 rounds end in early June 1945.
* **Supply arithmetic** (Zoom-Out, Codebase Details, Implementation Readiness): The stated reach of about 4 rail hexes in snow and 16 in clear weather matches the engine's costs.
* **Trust and safety** (Boundary): First-party static data with no network interface, secrets or runtime agent.
* **Grounding** (Codebase Details): The rule crates, validator command, launcher default directory, `wasm32` test runner, France moving first, land-only strait edges and the pack's root file allowlist match the code.
* **Readiness** (Implementation Readiness): The frontmatter status is present, deliverable rows are unique and unchecked, `Eval Scope: None` is valid and no walking skeleton is required.
* **Economy of text** (Conciseness): No Blocker or Major. No sample code and no defensive error matrix.
