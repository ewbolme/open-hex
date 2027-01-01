---
sdd_report_id: CCR-europe_atlantic_scenario
sdd_subsystem_id: europe_atlantic_scenario
sdd_status: OK
review_dispatch: "batch; peak 4/4; eligible 5; delivery (grouped results, no individual refill)"
sdd_code_verdict: APPROVED
active_agents: [sdd-egm-code-auditor-authenticity, sdd-egm-code-auditor-runtime-resilience, sdd-egm-code-auditor-general, sdd-egm-code-auditor-security, sdd-egm-code-auditor-contract-readability]
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - crates/europe_atlantic_harness/Cargo.toml
  - crates/europe_atlantic_harness/build.rs
  - crates/europe_atlantic_harness/map_source/legend.txt
  - crates/europe_atlantic_harness/map_source/lines.txt
  - crates/europe_atlantic_harness/map_source/reference_places.txt
  - crates/europe_atlantic_harness/map_source/sites.txt
  - crates/europe_atlantic_harness/src/authoring_checks/coast.rs
  - crates/europe_atlantic_harness/src/authoring_checks/command.rs
  - crates/europe_atlantic_harness/src/authoring_checks/convoys.rs
  - crates/europe_atlantic_harness/src/authoring_checks/embedded_source.rs
  - crates/europe_atlantic_harness/src/authoring_checks/event_conditions.rs
  - crates/europe_atlantic_harness/src/authoring_checks/event_effects.rs
  - crates/europe_atlantic_harness/src/authoring_checks/events.rs
  - crates/europe_atlantic_harness/src/authoring_checks/licence.rs
  - crates/europe_atlantic_harness/src/authoring_checks/map_grid.rs
  - crates/europe_atlantic_harness/src/authoring_checks/materials.rs
  - crates/europe_atlantic_harness/src/authoring_checks/mod.rs
  - crates/europe_atlantic_harness/src/authoring_checks/nations.rs
  - crates/europe_atlantic_harness/src/authoring_checks/rail.rs
  - crates/europe_atlantic_harness/src/authoring_checks/scope/counts.rs
  - crates/europe_atlantic_harness/src/authoring_checks/scope/mod.rs
  - crates/europe_atlantic_harness/src/authoring_checks/scope/nation_content.rs
  - crates/europe_atlantic_harness/src/authoring_checks/scope/roster.rs
  - crates/europe_atlantic_harness/src/authoring_checks/scope/staff.rs
  - crates/europe_atlantic_harness/src/authoring_checks/sea_zones.rs
  - crates/europe_atlantic_harness/src/authoring_checks/straits.rs
  - crates/europe_atlantic_harness/src/authoring_checks/text.rs
  - crates/europe_atlantic_harness/src/authoring_checks/text_identifiers.rs
  - crates/europe_atlantic_harness/src/authoring_checks/victory.rs
  - crates/europe_atlantic_harness/src/bin/regenerate_map.rs
  - crates/europe_atlantic_harness/src/calendar_sweep.rs
  - crates/europe_atlantic_harness/src/lib.rs
  - crates/europe_atlantic_harness/src/loaded_pack.rs
  - crates/europe_atlantic_harness/src/map_derivation.rs
  - crates/europe_atlantic_harness/src/map_derivation/europe_window.rs
  - crates/europe_atlantic_harness/src/map_derivation/hex_records.rs
  - crates/europe_atlantic_harness/src/map_derivation/land_path.rs
  - crates/europe_atlantic_harness/src/map_derivation/map_defaults.rs
  - crates/europe_atlantic_harness/src/map_derivation/map_json.rs
  - crates/europe_atlantic_harness/src/map_derivation/sea_zone_graph.rs
  - crates/europe_atlantic_harness/src/map_source.rs
  - crates/europe_atlantic_harness/src/map_source/grids.rs
  - crates/europe_atlantic_harness/src/map_source/legend.rs
  - crates/europe_atlantic_harness/src/map_source/lines.rs
  - crates/europe_atlantic_harness/src/map_source/reference_places.rs
  - crates/europe_atlantic_harness/src/map_source/rivers.rs
  - crates/europe_atlantic_harness/src/map_source/sites.rs
  - crates/europe_atlantic_harness/src/map_source/table_rows.rs
  - crates/europe_atlantic_harness/src/projection.rs
  - crates/europe_atlantic_harness/src/recorded.rs
  - crates/europe_atlantic_harness/src/regenerate_map.rs
  - crates/europe_atlantic_harness/src/release_lists.rs
  - crates/europe_atlantic_harness/src/start_position.rs
  - crates/europe_atlantic_harness/src/start_position/supply.rs
  - crates/europe_atlantic_harness/src/world_setup.rs
  - scenarios/europe_atlantic/README.md
  - scenarios/europe_atlantic/data/economy.toml
  - scenarios/europe_atlantic/data/events.toml
  - scenarios/europe_atlantic/data/factions.toml
  - scenarios/europe_atlantic/data/roles.toml
  - scenarios/europe_atlantic/data/tech.toml
  - scenarios/europe_atlantic/data/unit_types.toml
  - scenarios/europe_atlantic/data/weather.toml
  - scenarios/europe_atlantic/scenario.toml
iteration: 1
---

# Code Critic Report: `europe_atlantic_scenario` (iteration 1)

## 1. Executive Summary

**Verdict: APPROVED.** There are 0 Blockers, 11 Majors and 7 Nits.

The Majors fall into these groups:

| Group | Findings |
| :--- | :--- |
| Behavior defects in the pack data and the map command | CODE-001, CODE-002, CODE-003 |
| A gap in what the Scope check enforces | CODE-004 |
| Branches and error paths with no test | CODE-005, CODE-006, CODE-007 |
| A dependency version with published advisories, vulnerable path unused | CODE-008 |
| Readability and shared code | CODE-009, CODE-010, CODE-011 |

**Lens coverage**

* Five lenses ran: `authenticity`, `runtime_resilience`, `general`, `security` and `contract_readability`. None dropped out.
* `agentic_security` was pruned: 🟢 FAST_PASS: No prompts or GenAI SDK integrations detected.
* `prompt_governance` was pruned: 🟢 FAST_PASS: No prompts or GenAI SDK integrations detected.

**Round accounting**

* All target files are new in this cut and were read in full. This is the first round, so all 18 findings are first-round findings and 0 are `[EARLIER-ROUND MISS]`.
* `CompactedAgents`: none. `UnknownCompactionAgents`: none.
* `CleanFullAuditedFiles`: all 64 target files. This records complete, uncompacted reading, not an absence of findings.

**Limits of this audit**

* Every finding comes from reading the code. No reviewer ran a build or a test.
* `data/oob.toml`, `data/map.json` and the grid and river tables were outside the target list and were only sampled where needed.
* `cargo audit` was not run. The dependency findings rest on advisory searches.

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| CODE-001 | 🟡 Major | `general` | `data/events.toml:66-87, 169-190` | War-entry decisions misbehave when the war state already changed |
| CODE-002 | 🟡 Major | `runtime_resilience / general` | `build.rs:15-21` | An invalid pack stops `regenerate-map` from repairing the map |
| CODE-003 | 🟡 Major | `general` | `map_derivation/hex_records.rs:37-49, 72-77` | `regenerate-map` accepts sites or rivers on sea and overwrites map |
| CODE-004 | 🟡 Major | `authenticity` | `authoring_checks/scope/counts.rs:46-76` | Scope check does not enforce the required members of §2.3.4 |
| CODE-005 | 🟡 Major | `authenticity / security` | `regenerate_map.rs:42-51` and others | Error paths are untested; temp file is not created exclusively |
| CODE-006 | 🟡 Major | `authenticity` | `map_source/grids.rs:107-123` and others | Most map-source parser rejections have no test |
| CODE-007 | 🟡 Major | `authenticity` | `authoring_checks/events.rs:215-220` and others | Several authoring-check and derivation branches are never exercised |
| CODE-008 | 🟡 Major | `security` | `Cargo.toml:25` | Inherited `serde_json` has two advisories; vulnerable path unused |
| CODE-009 | 🟡 Major | `contract_readability` | `authoring_checks/scope/counts.rs:25-33, 103-106` | Ship-class shortfall message does not say what is short |
| CODE-010 | 🟡 Major | `contract_readability` | `authoring_checks/materials.rs:91-96` | Deposit fault names an internal hex number, not coordinates |
| CODE-011 | 🟡 Major | `contract_readability` | `map_source/reference_places.rs:61-71` | Nation-identifier match is copied into a second module |
| CODE-012 | 🟢 Nit | `authenticity` | `map_derivation.rs:45-47` | `EmptyMap` error variant cannot occur |
| CODE-013 | 🟢 Nit | `authenticity` | `data/tech.toml:1, 171-196` | Affinity comment hides that unlisted tracks get no research |
| CODE-014 | 🟢 Nit | `runtime_resilience` | `start_position.rs:158` | Conservation check error is reduced to a bool |
| CODE-015 | 🟢 Nit | `runtime_resilience` | `release_lists.rs:42-46, 65-67` | Unparsable release-list constants are dropped silently |
| CODE-016 | 🟢 Nit | `contract_readability` | `start_position.rs:55-73` | Some error text prints Rust debug forms or raw indexes |
| CODE-017 | 🟢 Nit | `contract_readability` | Several map modules | Map rules and frame constants are repeated across modules |
| CODE-018 | 🟢 Nit | `contract_readability` | `authoring_checks/materials.rs:36-50` | `materials.rs` holds both a check and a shared collector |

Paths in this table are shortened. The full paths are in each finding below.

### [🟡 Major] CODE-001: War-entry decisions misbehave when the war state has already changed

* **Location**: `scenarios/europe_atlantic/data/events.toml:66-87, 169-190` (`italian_war_decision`, `german_eastern_decision`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```toml
  label_key = "Italy declares war beside Germany. This happens if Italy does not answer."
  effects = [
      { kind = "declare_war", aggressor = "italy", target = { kind = "major", id = "france" } },
      { kind = "adjust_mobilization", nation = { kind = "major", id = "italy" }, delta_bps = 2000 },
      { kind = "set_decision_flag", flag = "italy_entered_the_war", value = true },
  ```
  ```toml
  [events.german_eastern_decision.decision_prompt.options.keep_the_pact]
  label_key = "Germany stays at peace with the USSR and receives oil and ore from it."
  effects = [
      { kind = "grant_resources", major_power = "germany", materials = { iron_ore = 400, oil = 300 }, fuel = 5000, manpower = 0 },
  ]
  ```
* **What's Wrong**:
  1. **Italy stays out if France has already fallen.** The event is dated 10 June 1940 and fires in round 22 (21 June 1940). If France has capitulated by then, `apply_declare_war_effect` (`crates/campaign_and_events/src/events.rs:367-372`) does nothing, so Italy stays non-belligerent even after `enter_the_war`, which is also the default on expiry. The other two effects still apply. `italy_entered_the_war` is set, and `italian_attack_on_greece` later aligns Greece with the UK although Italy is at peace. The event is one-shot, so the decision never returns. The calendar sweep gives no orders, so France never falls in it and the tests cannot see this.
  2. **The peace options still appear, and pay, when the war has already begun.** If Germany declares war on the USSR by player action in May 1941, the decision still fires on 22 June 1941. `keep_the_pact` then grants 400 iron ore, 300 oil and 5,000 fuel from a power Germany is fighting. The flag `germany_attacked_the_ussr` is never set, so `finland_joins_the_axis`, `lend_lease_for_the_ussr` and `siberian_reserves_reach_moscow` all lapse. Italy has the same fault: if it is already at war, `stay_out_of_the_war` still gives it +500 morale for staying at peace.
* **How to Fix**:
  1. Add a second `declare_war` effect from `italy` against `uk`. While France is still active, the first effect makes Italy belligerent and the second does nothing.
  2. Combine each date condition with `not nation_belligerent` inside an `all` (`ussr` for the German decision, `italy` for the Italian one). The Events check still finds the required date, and the no-orders sweep still fires both events on time. Decide separately how the follow-up events fire when the war began by player action, because they depend only on the decision flag.
* **Tests to Add**: A sweep or event test with France capitulated before June 1940, and one with Germany and the USSR already at war before 22 June 1941.

### [🟡 Major] CODE-002: An invalid pack stops `regenerate-map`, so it cannot repair the file it owns

* **Location**: `crates/europe_atlantic_harness/build.rs:15-21` (`main`)
* **Contributing Lenses**: `runtime_resilience / general`
* **Verbatim Evidence**:
  ```rust
  if let Err(error) = scenario_schema::pack_dir_to_openhex(&pack_directory, &archive_path) {
      panic!(
          "cannot pack {}: {error}; run the open-hex-scenario validate command on it",
          pack_directory.display()
      );
  }
  ```
* **What's Wrong**:
  1. `regenerate-map` is a binary of the same package, so Cargo runs this build script before it can build or run the command. `pack_dir_to_openhex` validates the whole pack, including the existing `data/map.json`, although the command needs only the embedded map source.
  2. A map-source edit that turns a deposit hex such as Ploesti (138, 67) into sea writes a map the schema rejects. Correcting the grid and rerunning the command then fails at build time.
  3. The same happens when `map.json` is missing, truncated, holds merge-conflict markers or names a removed weather zone, and when `oob.toml` or `economy.toml` was edited to match the new map before regenerating.
  4. A run killed between `fs::write` and `fs::rename` (`src/regenerate_map.rs:43-45`) leaves `data/map.json.unfinished`. The loader rejects the stray file, so a rerun fails until someone deletes it by hand.
  5. In these cases the command never reaches its documented exit status 1 or its "data/map.json was left as it was" message. The only way out is to restore an old map or edit it by hand, which INV-4 forbids.
* **How to Fix**: Do not let a refused pack fail the build of the whole package. On error, emit `cargo:warning=` with the diagnostic and write an empty archive to `OUT_DIR`, so the hash tests still fail loudly while the library and `regenerate-map` build. Alternatively, move the archive embedding into a crate or feature that the binary does not build. Update the doc comments on `main` and `PACK_ARCHIVE`, and check the locked tests before changing this behavior.
* **Tests to Add**: Run the command against a pack whose `map.json` is invalid and confirm it rewrites the file.

### [🟡 Major] CODE-003: `regenerate-map` exits 0 and overwrites the map when a site or river edge lies on sea

* **Location**: `crates/europe_atlantic_harness/src/map_derivation/hex_records.rs:37-49, 72-77` (`add_sites`, `add_rivers`), with the parsers at `crates/europe_atlantic_harness/src/map_source/sites.rs:62-93` and `crates/europe_atlantic_harness/src/map_source/rivers.rs:28-45`
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```rust
  pub(super) fn add_rivers(&mut self, river_edges: &[RiverEdge]) {
      for edge in river_edges {
          self.add_river_side(edge.hex, edge.direction);
          self.add_river_side(edge.opposite_hex, edge.direction.opposite());
  ```
* **What's Wrong**:
  1. A port row in `sites.txt` that is one hex off and lands on sea, or a `rivers.txt` row with sea on either side, parses and derives without error. `data/map.json` is replaced and the command exits 0.
  2. `scenario_schema` then rejects the pack (`crates/scenario_schema/src/validate.rs:1321-1339`). Through CODE-002, the next harness build also fails, so correcting the row and rerunning does not help.
  3. §2.4 defines river edges as lying between land hexes and says a malformed source exits 1 and names the line. The parser already refuses a sea hex with an owner, and derivation refuses a waypoint on sea. Sites and rivers have no such check.
* **How to Fix**: Pass the parsed hex layers to `parse_sites` and `parse_rivers`. Return `MalformedSource` with the row's line when a site's hex, or either hex of a river edge, is not land. The same place can refuse factories on land without an owner, which the schema also rejects.
* **Tests to Add**: A site on a sea hex and a river edge touching sea, each expecting the source table and line.

### [🟡 Major] CODE-004: The Scope check omits the required members that §2.3.4 names

* **Location**: `crates/europe_atlantic_harness/src/authoring_checks/scope/counts.rs:46-58, 69-76` (`world_and_unit_counts`, `economy_and_event_counts`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  ("ground unit types", unit_types.ground.len(), at_least(6)),
  ("naval unit types", unit_types.naval.len(), at_least(6)),
  ("air unit types", unit_types.air.len(), at_least(4)),
  ```
* **What's Wrong**: §2.5 defines Scope as the counts and lists of §2.3. The check enforces the totals, ship classes, nations and named places, but not these required members. A pack with six ground types and no infantry passes Scope. The released pack does have all of them and `tests/released_content.rs` asserts them, so nothing shipped is wrong. The gap is in the check, whose public doc says the pack has the required content.

  | Required member | Examples not enforced |
  | :--- | :--- |
  | Ground types | infantry, motorized infantry, armour, mountain troops |
  | Air types | fighter, tactical bomber, strategic bomber, naval patrol |
  | Deposits | Ploesti oil, Baku oil, northern Swedish iron ore |
  | Events | the required war entries and alignments |

* **How to Fix**: Move the member rules from `released_content.rs` into the Scope check with their own item names. Alternatively, state in the `run_authoring_check` doc comment and in the design that these members are checked only by the release tests.
* **Tests to Add**: One shortfall case for each member rule moved into the check.

### [🟡 Major] CODE-005: Error paths have no test, and the map temp file is not created exclusively

* **Location**: `crates/europe_atlantic_harness/src/regenerate_map.rs:42-51` (`replace_file`), plus the sites listed below
* **Contributing Lenses**: `authenticity / security`
* **Verbatim Evidence**:
  ```rust
  if outcome.is_err() {
      // The first failure is the one to report, not a leftover that cannot be removed.
      let _ = fs::remove_file(&unfinished_path);
  }
  ```
  ```rust
  let unfinished_path = path.with_extension("json.unfinished");
  let outcome =
      fs::write(&unfinished_path, content).and_then(|()| fs::rename(&unfinished_path, path));
  ```
* **What's Wrong**:
  1. No test references `StartPositionError`, `CalendarSweepError`, `PackLoadError` or `RegenerateMapError::Write`. The untested behavior is:
     * `regenerate_map.rs:42-51`: every failure leaves the existing file as it was and removes the temp file.
     * `calendar_sweep.rs:154-160`: the early end of the sweep when an event declares a victor.
     * `start_position.rs:221-222`: capitulations are skipped after a round-1 victor.
     * `authoring_checks/victory.rs:119-122`: the fault reported when the rules cannot judge the start position.
     * `loaded_pack.rs:40, 47-49`: a refused pack, and the `None` result for a missing `LICENSE`. The licence test sets `license_text = None` by hand and never uses the loader.
     * Every variant of `StartPositionError` and `CalendarSweepError`.
  2. Rated Nit by the security lens: `fs::write` follows an existing symlink and truncates an existing file at `data/map.json.unfinished`, and two simultaneous runs would share it. This is not exploitable across a trust boundary, because planting the link needs write access to the developer's checkout.
* **How to Fix**:
  1. Add the tests listed below.
  2. Open the temp file with `OpenOptions::new().write(true).create_new(true)`, as `create_sibling_temp_file` does in `crates/scenario_schema/src/pack.rs:286`, and handle a leftover file explicitly.
* **Tests to Add**:
  1. `regenerate_map` on a pack directory without `data/`, expecting `Write`, exit status 1 and no leftover file.
  2. A sweep with an added `TriggerVictory` event, asserting `last_round`.
  3. `LoadedPack::load` on a scratch copy without `LICENSE`, and on an invalid pack.
  4. A world that `sim_core` refuses, passed to `check_start_position`, `run_calendar_sweep` and the Victory check.

### [🟡 Major] CODE-006: Most contradiction checks of the map-source parser have no test

* **Location**: `crates/europe_atlantic_harness/src/map_source/grids.rs:107-123` (`check_layers_agree`), plus the sites listed below
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  let (table, fault) = if hex.terrain.is_sea() && hex.sea_zone.is_none() {
      (SourceTable::SeaZones, "is sea and needs a sea zone")
  } else if hex.terrain.is_land() && hex.sea_zone.is_some() {
      (SourceTable::SeaZones, "is land and cannot have a sea zone")
  } else if hex.terrain.is_sea() && hex.owner.is_some() {
  ```
* **What's Wrong**: The doc comment of `MapSource::parse` (`map_source.rs:179-181`) promises that contradictions are faults. The 20 cases in `tests/map_source_parsing.rs` do not cover the rejections below. The first fault decides the reported table and line, so a wrong line number or a lost check would go unnoticed.

  | File and lines | Untested rejection |
  | :--- | :--- |
  | `grids.rs:109-114` | all three layer contradictions |
  | `legend.rs:47-53, 65-68, 75-77, 82-84, 111-116, 160-162, 174-176` | missing size, unknown row kind, size stated twice, zero size, malformed owner row, character with two meanings, zone defined twice |
  | `sites.rs:45-55` | duplicate hex, duplicate name |
  | `lines.rs:67-69, 80-82, 98-100` | road with depots, single waypoint, spacing without level |
  | `rivers.rs:37-39` | edge on the map border |
  | `reference_places.rs:30-38, 51-57` | unknown owner, bad capital word, angle out of range |

* **How to Fix**: Add these as rows of the existing `GRID_FAULTS` and `TABLE_FAULTS` tables.
* **Tests to Add**: One row per rejection above, each with its expected table and line.

### [🟡 Major] CODE-007: Several authoring-check and derivation branches are never exercised

* **Location**: `crates/europe_atlantic_harness/src/authoring_checks/events.rs:215-220` (`describe_date_outside_game`), plus the sites listed below
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  let last_round = last_round.filter(|last_round| row.date > *last_round)?;
  Some(format!(
      "the listed date {listed_date} is later than the last round, which starts on {}; \
  ```
* **What's Wrong**: §4.2 (G-5) says each check also rejects a pack broken in that one respect. No test breaks the rules below, so removing any of them would leave the suite green.

  | Location | Unexercised rule |
  | :--- | :--- |
  | `events.rs:119-122` | a history event also listed as lapsing |
  | `events.rs:215-220` | a listed date after the last round |
  | `scope/roster.rs:89-97` | a major power on the wrong side |
  | `scope/roster.rs:166-187` | an unplanned power or nation |
  | `scope/staff.rs:82-95` | theatre commanders that do not match the theatres |
  | `scope/nation_content.rs:128-137` | missing UK-France and USA-UK routes (only the USSR route is tested) |
  | `scope/counts.rs:49, 70` | the naval unit type count and the 2..=4 material count |
  | `scope/mod.rs:73` | a default option that is not among the options |
  | `map_derivation/hex_records.rs:64-66` | "higher level wins" where a line depot meets a site depot |

  For the last row, `committed_map_equals_the_map_derived_from_the_source` cannot catch an error, because both sides come from the same function.
* **How to Fix**: Add rows to the shortfall tables in `tests/scope_checks.rs` and the fault tables in `tests/event_checks.rs`.
* **Tests to Add**: The table rows above, plus derivation tests where a line starts on a site with a higher depot level and on one with a lower level.

### [🟡 Major] CODE-008: The inherited `serde_json` 1.0.154 is affected by two published advisories

* **Location**: `crates/europe_atlantic_harness/Cargo.toml:25` (`serde_json`), resolved by `Cargo.toml:13` and `Cargo.lock:634-635`
* **Contributing Lenses**: `security`
* **Verbatim Evidence**:
  ```toml
  serde_json = { workspace = true }
  ```
* **What's Wrong**: The reviewer reports two advisories published on 2026-12-06 and fixed in 1.0.157.

  | Advisory | Affected versions | Fault |
  | :--- | :--- | :--- |
  | [RUSTSEC-2026-0650](https://rustsec.org/advisories/RUSTSEC-2026-0650.html) | 1.0.29 to before 1.0.157 | parsing untrusted input into `serde_json::Value` can bypass the nesting limit and overflow the stack |
  | [RUSTSEC-2026-0649](https://osv.dev/RUSTSEC-2026-0649) | 1.0.131 to before 1.0.157 | deserializing `RawValue` from a `Map<String, Value>` skips JSON validation |

  This is not a Blocker because the vulnerable path is unused. The affected branch is gated behind the `raw_value` feature, which no workspace `Cargo.toml` enables, and the pack loader deserializes into typed structures. The reviewer did not check whether a third-party crate enables the feature through feature unification; `cargo tree -e features -i serde_json` would settle that.
* **How to Fix**: Raise the workspace requirement to `serde_json = "1.0.157"` or later and update `Cargo.lock`. The version predates this cut and is shared by other crates. INV-6 limits this cut's root `Cargo.toml` change to the harness's membership entry, so the bump probably belongs in a separate change on the integration branch.

### [🟡 Major] CODE-009: A ship-class shortfall does not say what is short

* **Location**: `crates/europe_atlantic_harness/src/authoring_checks/scope/counts.rs:25-33, 103-106` (`find_faults`, `check_count`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  check_count(*name, count, &at_least(*minimum))
  ...
  format!("the pack has {count} and needs {needed}; {next_step}"),
  ```
* **What's Wrong**: A pack author sees only item `carrier` and "the pack has 0 and needs at least 1; add the missing ones". Nothing says this counts naval unit types of a ship class in `data/unit_types.toml`, so it reads as if carrier ships are missing from `data/oob.toml`. For `surface`, "has 1 and needs at least 2" does not say two of what.
* **How to Fix**: Keep the item as it is. Give the ship-class path its own reason that names naval unit types of that `ship_class` and the file to edit.

### [🟡 Major] CODE-010: A deposit is located by an internal hex number the pack never writes

* **Location**: `crates/europe_atlantic_harness/src/authoring_checks/materials.rs:91-96` (`economy_tables`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  let deposits = economy.deposit_hexes.iter().map(|(hex_id, deposit)| {
      (
          format!("the deposit of hex {hex_id}"),
  ```
* **What's Wrong**: `HexId` displays as a bare row-major integer. A pack author reads "the deposit of hex 13078", but `data/economy.toml` locates deposits only by `coord = { x, y }`, so the entry cannot be found without working the index backwards from the map width.
* **How to Fix**: Turn the id back into `(x, y)` with the map width, as other faults do through `hex_label`.

### [🟡 Major] CODE-011: The nation-identifier helper is copied

* **Location**: `crates/europe_atlantic_harness/src/map_source/reference_places.rs:61-71` (`find_nation`), original at `crates/europe_atlantic_harness/src/authoring_checks/nations.rs:5-11` (`nation_identifier`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  .find(|nation| match nation {
      NationId::Major { id } => id.as_str() == identifier,
      NationId::Minor { id } => id.as_str() == identifier,
  })
  ```
* **What's Wrong**: This repeats the `Major`/`Minor` match of `nation_identifier` in a second module. The repository rules say never to copy a helper, and that code used by more than one module lives in a shared module.
* **How to Fix**: Move `nation_identifier` to a crate-level shared module and use `find(|nation| nation_identifier(nation) == identifier)`.

### Minor / Nit Findings

Paths below are relative to `crates/europe_atlantic_harness/`, except `scenarios/europe_atlantic/data/tech.toml`.

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| CODE-012 | `src/map_derivation.rs:45-47` (`MapDerivationError::EmptyMap`) | Callers can never receive this public error: `MapSource` can only be built through `parse`, which refuses a zero size. Its message gives no next step. | Say in its doc comment that it is a defensive branch, or carry a non-empty guarantee in the type. |
| CODE-013 | `scenarios/europe_atlantic/data/tech.toml:1, 171-196` (`national_affinities`) | The header says 10000 is average, so a reader takes an unlisted track as average. It is read as 0 and gets no passive research (`crates/economy_and_production/src/research.rs:229-231`). France gets none in aviation or industry. | If intended, say so in the comment. If not, list the other tracks at 10000, which changes the bundle hash and the recorded values. |
| CODE-014 | `src/start_position.rs:158` (`check_start_position`) | `verify_cinv6().is_ok()` discards the `SimError` that names the entity. A bad pack still fails, but is hard to diagnose. | Keep the error text in the report or in a `StartPositionError` variant, if the locked tests' report shape allows. |
| CODE-015 | `src/release_lists.rs:42-46, 65-67` (`identifiers`) | `filter_map(... .ok())` would drop a mistyped constant without notice. No malformed constant exists today. | Add a test that each parsed list has the same length as its constant. |
| CODE-016 | `src/start_position.rs:55-58, 70-73`; `src/authoring_checks/scope/mod.rs:47-50` | Messages print `Major { id: ... }` wrappers, `CalendarSpec` struct dumps and a bare hex index. | Print the nation identifier, give the hex as `(x, y)` and state the calendar in a short sentence. |
| CODE-017 | `src/map_source.rs:205-208`, `src/authoring_checks/map_grid.rs:35-38, 76-97`, `src/map_derivation/hex_records.rs:93-96`, `src/map_source/grids.rs:45`, `src/map_derivation/sea_zone_graph.rs:34-45`, `src/projection.rs:26`, `src/map_derivation/europe_window.rs:10-12`, `src/authoring_checks/scope/nation_content.rs:20`, `src/authoring_checks/scope/mod.rs:25` | Hex lookup, coordinate listing, the zone-touching rule and map frame numbers are repeated, so the values can drift apart. Keeping the adjacency check independent may be intended. | Share the frame constants and coordinate helpers. If the adjacency check is meant to be independent, say so in its doc comment. |
| CODE-018 | `src/authoring_checks/materials.rs:1, 36-50` (`places_by_material`) | The file holds the Materials check and a collector that two other modules also use. | Move the collector to its own shared module, as was done for `event_effects.rs`. |

## 3. Recommended Action Plan

No finding blocks the cut. If the Majors are repaired, this order avoids rework:

1. **CODE-002, then CODE-003.** Unblock `regenerate-map` first, then make it refuse sites and rivers on sea.
2. **CODE-001.** Fix the two decisions. Editing pack data changes the bundle hash, so update the recorded values as `recorded.rs` describes.
3. **CODE-004, CODE-009, CODE-010 and CODE-011.** These are small, contained changes in the harness.
4. **CODE-005, CODE-006 and CODE-007.** These need new cases in test files that are locked and were audited separately. Decide whether to reopen them in this cut or defer.
5. **CODE-008.** Handle the `serde_json` bump on the integration branch, because INV-6 keeps it out of this cut.
6. **Nits.** Fix opportunistically. Any pack data edit (CODE-013) also changes the recorded hashes.
