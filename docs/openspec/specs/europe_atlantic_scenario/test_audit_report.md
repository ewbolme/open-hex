---
sdd_report_id: TAR-europe_atlantic_scenario
sdd_subsystem_id: europe_atlantic_scenario
review_dispatch: "batch; peak 4/4; eligible 4; no shortfall (grouped delivery)"
test_audit_verdict: CHANGES_REQUESTED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: [crates/europe_atlantic_harness/tests/calendar_sweep.rs, crates/europe_atlantic_harness/tests/command_checks.rs, crates/europe_atlantic_harness/tests/common/mod.rs, crates/europe_atlantic_harness/tests/common/named_places.rs, crates/europe_atlantic_harness/tests/common/scratch_directory.rs, crates/europe_atlantic_harness/tests/common/small_source.rs, crates/europe_atlantic_harness/tests/economy_checks.rs, crates/europe_atlantic_harness/tests/event_checks.rs, crates/europe_atlantic_harness/tests/hash_parity.rs, crates/europe_atlantic_harness/tests/map_checks.rs, crates/europe_atlantic_harness/tests/map_derivation.rs, crates/europe_atlantic_harness/tests/map_source_parsing.rs, crates/europe_atlantic_harness/tests/pack_files.rs, crates/europe_atlantic_harness/tests/projection.rs, crates/europe_atlantic_harness/tests/regenerate_map.rs, crates/europe_atlantic_harness/tests/released_content.rs, crates/europe_atlantic_harness/tests/released_map.rs, crates/europe_atlantic_harness/tests/scope_checks.rs, crates/europe_atlantic_harness/tests/sound_pack_checks.rs, crates/europe_atlantic_harness/tests/start_position.rs, crates/europe_atlantic_harness/tests/text_and_licence_checks.rs, crates/europe_atlantic_harness/tests/victory_checks.rs]
---

# Test Audit Report: europe_atlantic_scenario (iteration 1)

## Audit Summary

**Verdict: CHANGES_REQUESTED.** 5 Blockers, 17 Majors, 9 Nits.

* This is a Pre-Green audit. The production files are stubs and the pack does not exist, so every test fails now. That is not a finding. The findings are about what a wrong implementation or pack could still get past these tests.
* The review was static. No reviewer compiled or ran anything.
* All five Blockers come from the coverage and assertion-strength lens. `TEST-005` was also raised by two other reviewers.
* `TEST-013` is tagged `SPEC_AMBIGUITY`: the design names kinds of troops but no identifiers. It is a Major, so no escalation is raised.
* Reviewers dispatched: `test-rigor`, `test-maintainability`, `test-fidelity`, `practical-verification`. All four completed and reported `compacted: false`.
* `test-rigor` and `test-fidelity` were requested with model `opus`, effort `medium`. The host reported no substitution.
* `eval-rigor`: `🟢 FAST_PASS: No eval files to audit`.

### How overlapping findings were merged

| Finding | Reviewer ratings | Kept as |
| :--- | :--- | :--- |
| `TEST-005` | rigor Blocker, fidelity Major, maintainability side note | Blocker |
| `TEST-006` | rigor Major, practical-verification Nit (remedies differ) | Major |
| `TEST-013` | rigor Major, fidelity Major | Major |
| `TEST-020` | fidelity Major, practical-verification Nit | Major |

The `test-rigor` reply states 12 Majors but lists 13. All 13 are kept.

## Summary Index

Paths in this table are relative to `crates/europe_atlantic_harness/tests/`.

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🔴 Blocker | test-rigor | `calendar_sweep.rs:88-119` | Calendar sweep tests never prove decisions expire to their defaults. |
| TEST-002 | 🔴 Blocker | test-rigor | `start_position.rs:112-145` | Winter supply tests pass even if snow is never applied. |
| TEST-003 | 🔴 Blocker | test-rigor | `map_checks.rs:44-59` | Split sea zone fixture also breaks adjacency, masking connectivity rule. |
| TEST-004 | 🔴 Blocker | test-rigor | `map_checks.rs:140-176` | Coast tests never prove that ports must reach open sea. |
| TEST-005 | 🔴 Blocker | test-rigor, test-fidelity, test-maintainability | `scope_checks.rs:19-32, 277-284` | Scope check negatives accept any failure, so rules stay masked. |
| TEST-006 | 🟡 Major | test-rigor, practical-verification | `regenerate_map.rs:1-101` | The regenerate-map command and its exit codes are never run. |
| TEST-007 | 🟡 Major | test-rigor | `start_position.rs:75-86, 147-160` | Several start-position report fields could be hardcoded unnoticed. |
| TEST-008 | 🟡 Major | test-rigor | `start_position.rs:61-73` | The supply threshold of 50 is never tested. |
| TEST-009 | 🟡 Major | test-rigor | `map_checks.rs:72-97` | One-sided adjacency faults let a symmetry check pass. |
| TEST-010 | 🟡 Major | test-rigor | `event_checks.rs:151-203` | Event checks miss early dates and several list cases. |
| TEST-011 | 🟡 Major | test-rigor | `victory_checks.rs:51-61` | Victory check lacks an already-won case and a boundary. |
| TEST-012 | 🟡 Major | test-rigor | `released_map.rs:281-294` | Extra closed waters could silently disable the Coast check. |
| TEST-013 | 🟡 Major | test-rigor, test-fidelity | `released_content.rs:283-311` | Unit types matched by loose word fragments; design pins none. |
| TEST-014 | 🟡 Major | test-rigor | `released_content.rs:202-206, 461-474` | Axis alignment and one-unit-per-hex rules are weak or untested. |
| TEST-015 | 🟡 Major | test-rigor | `pack_files.rs:72-76` | Pack file list is verified only through harness code. |
| TEST-016 | 🟡 Major | test-rigor | `released_map.rs:233-247` | American block and Canary Islands ownership is not pinned. |
| TEST-017 | 🟡 Major | test-rigor | `map_source_parsing.rs:15-125` | Parser tests miss wrong row counts and off-map coordinates. |
| TEST-018 | 🟡 Major | test-rigor | `text_and_licence_checks.rs:92-155` | Text check negatives cover only part of each rule. |
| TEST-019 | 🟡 Major | test-fidelity | `text_and_licence_checks.rs:165-173` | The 120-byte accept fixture can break other player-text rules. |
| TEST-020 | 🟡 Major | test-fidelity, practical-verification | `pack_files.rs:144-150` | Attribution test rejects a compliant sentence over letter case. |
| TEST-021 | 🟡 Major | test-maintainability | `scope_checks.rs:42-49, 76-96, 206-223` | Trim-to-N and pad-to-N blocks are copied in scope checks. |
| TEST-022 | 🟡 Major | test-maintainability | `map_checks.rs:89-93`, `economy_checks.rs:48-54` | Sea zone helpers are copied across sibling test files. |
| TEST-023 | 🟢 Nit | test-rigor | `map_derivation.rs:279-296` | Europe window edges are tested only with distant places. |
| TEST-024 | 🟢 Nit | test-rigor | `released_content.rs:381-387` | Swedish deposit test accepts any material. |
| TEST-025 | 🟢 Nit | test-rigor | `released_content.rs:412-423` | Arctic convoy route is checked only by its destination. |
| TEST-026 | 🟢 Nit | test-fidelity | `common/scratch_directory.rs:11-19` | Scratch directory may reuse leftovers from a killed run. |
| TEST-027 | 🟢 Nit | practical-verification | BuildPlan item 5 | Build plan omits running the README commands. |
| TEST-028 | 🟢 Nit | test-maintainability | `economy_checks.rs:21-34` | Two port-reassignment helpers differ only in one field. |
| TEST-029 | 🟢 Nit | test-maintainability | `map_derivation.rs:301-306` | American port coordinates and block columns are restated. |
| TEST-030 | 🟢 Nit | test-maintainability | `released_content.rs:183-274` | One test file is large and holds an overlong test. |
| TEST-031 | 🟢 Nit | test-maintainability | `command_checks.rs:80-83` and others | A few names do not say what they hold or check. |

## Blockers

### [🔴 Blocker] TEST-001: The calendar sweep's default expiry of decisions is never tested

* **Location**: `crates/europe_atlantic_harness/tests/calendar_sweep.rs:88-119` (`each_conditional_event_fires_or_is_reported_as_not_reached`, `sweep_with_event`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let has_fired = !rounds_of(report, &event).is_empty();
  let is_not_reached = report.conditional_events_not_reached.contains(&event);
  assert!(has_fired != is_not_reached, "{event}");
  ```
* **Coverage Gap**:
  1. Design §2.6 requires the sweep to let every pending decision expire to its default.
  2. A sweep that never resolves decisions passes. Every flag-dependent event is then reported as not reached, which this assertion accepts.
  3. The synthetic event always has `decision_prompt: None`.
* **Recommended Tests**:
  1. Add a decision whose default option sets a flag, plus a conditional event that reads it. Assert that the event fires.
  2. Add the mirror case, where only the non-default option sets the flag. Assert that the event is not reached.
  3. Assert `last_round == 12` on the shortened pack, so that 150 cannot be hardcoded.

### [🔴 Blocker] TEST-002: The winter supply check passes when snow is never applied

* **Location**: `crates/europe_atlantic_harness/tests/start_position.rs:112-145` (`every_capital_is_in_supply_in_snow`, `six_in_ten_ground_units_of_each_major_power_are_in_supply_in_snow`, `fewer_ground_units_are_in_supply_in_snow_without_depots_and_rail`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  units_in_supply(&stripped_report.snow_supply)
      < units_in_supply(&released_report().snow_supply)
  ```
* **Coverage Gap**:
  1. An implementation that sets `snow_supply = initial_supply.clone()` passes.
  2. The snow floor (60%) is weaker than the initial floor (90%) and the capital rule is the same.
  3. The stripped-pack comparison only shows that supply depends on depots and rail. The winter floor of §2.6 could be unmet with every test green.
* **Recommended Tests**:
  1. Add a test that separates the two reports. For example, thin out the depots on a copy of the pack and assert that fewer units are in supply in `snow_supply` than in `initial_supply`.

### [🔴 Blocker] TEST-003: The "zone in two pieces" fixture also breaks adjacency and masks the connectivity rule

* **Location**: `crates/europe_atlantic_harness/tests/map_checks.rs:44-59` (`split_sea_zone`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  .expect("another zone has a hex away from the first");
  edit_hex(pack, far_hex, |hex| hex.sea_zone_id = Some(zone.clone()));
  zone.to_string()
  ```
* **What's Wrong**:
  1. The moved hex now touches the zone around it. Unless that zone was already a neighbour of the first zone, the declared adjacency no longer matches the grid.
  2. The adjacency rule then reports the same zone identifier, and `assert_names_item` looks only at the identifier. A Sea zones check with no connectivity rule passes.
  3. Design §1.2 names this exact fault as a reason for the harness, and no other test covers it.
* **How to Fix**:
  1. After moving the hex, recompute the declared adjacency of the affected zones, so that connectivity is the only fault.
  2. Or choose a far hex whose surrounding zones are already adjacent to the first zone, and assert that precondition.

### [🔴 Blocker] TEST-004: The Coast tests never prove that a port must reach the open sea

* **Location**: `crates/europe_atlantic_harness/tests/map_checks.rs:140-176` (`cut_port_off`, `dig_lake_without_port`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  for (coord, hex) in neighbours(pack, port) {
      if hex.terrain.is_sea() {
          fill_with_land(pack, coord);
  ```
* **Coverage Gap**:
  1. The cut-off port ends with no sea beside it at all, and the lake has no port.
  2. A check that only asks whether each port touches some sea hex, and whether some port touches or connects to each zone, passes both faults and the released pack.
  3. Such a check never looks at the ocean columns `36..=39`, which define open sea in §2.5.
* **Recommended Tests**:
  1. Add a port on an enclosed lake that is not a closed water, and assert that the port's hex is named.
  2. Add a case where a port keeps its adjacent sea hex but that water is sealed off further out.

### [🔴 Blocker] TEST-005: Scope check negatives accept any failure, and some are masked by another rule

* **Location**: `crates/europe_atlantic_harness/tests/scope_checks.rs:19-32, 64, 142-165, 243-245, 256-258, 277-284` (`assert_shortfalls_are_found` and its fixtures)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`, `sdd-egm-code-auditor-test-fidelity`, `sdd-egm-code-auditor-test-maintainability`
* **Verbatim Evidence**:
  ```rust
  edit_hex(pack, paris, |hex| {
      hex.initial_owner = Some(major("france"));
      hex.city_name = None;
      hex.victory_points = 10;
  });
  ```
* **What's Wrong**:
  1. Design §4.2 (G-5) requires each check to reject a pack broken in that one respect. The helper passes on any Scope failure with a non-empty item.
  2. "Victory points away from every named place" removes the city name of Paris, which also breaks the named-place rule. The victory-point rule can be missing and the test still passes.
  3. Changing `map.width` to 191 reinterprets every hex id, so capitals and cities no longer match. The capital rule can fail instead of the size rule.
  4. Depending on the pack's identifiers, `keep` can remove something required by name. Examples are the UK-USA convoy route, the US entry event, Polish forces or a required ground branch. The count rule could then be missing unnoticed.
* **How to Fix**:
  1. State in the doc comment of `run_authoring_check` what the Scope check puts in `item`. Give each shortfall its expected item and assert it with `assert_names_item`.
  2. Leave Paris alone and put the victory points on an owned land hex that has no city name.
  3. For the count cases, remove only entries that no other rule requires.

## Majors

### [🟡 Major] TEST-006: The `regenerate-map` command and its exit codes are never run

* **Location**: `crates/europe_atlantic_harness/tests/regenerate_map.rs:1-101` (whole file); BuildPlan item 5
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`, `sdd-egm-code-auditor-practical-verification`
* **Verbatim Evidence**:
  ```rust
  //! The library side of `regenerate-map`, run on a scratch directory (design §2.4).
  ```
* **Coverage Gap**:
  1. Design §2.4 fixes exit `0` and exit `1`, and §4.1 lists the command under tier `unit`. A `main` that always returns success, or targets the wrong directory, passes.
  2. The malformed-source test never checks that the old map is kept, which the doc comment of `regenerate_map` promises.
  3. The binary's printed message is never observed, and nothing in the build plan exercises the failure path.
* **Recommended Tests**:
  1. `test-rigor`: run `env!("CARGO_BIN_EXE_regenerate-map")` and assert exit `0` with `data/map.json` unchanged.
  2. `test-rigor`: move the mapping from result to exit code into a small library function and test both outcomes there. Assert that `OUTDATED_MAP` survives a malformed source.
  3. `practical-verification` (no new automated tests): add a manual trial to the build plan. Run the command on the finished pack, then with an unknown terrain character in a scratch copy of the repository. Expect exit `1`, a message naming the table and line, and the old map left in place.
* **Synthesizer note**: the command takes no argument and rewrites the real pack, so fix 1 can overwrite a stale `data/map.json` and hide a G-4 failure. Fixes 2 and 3 avoid that.

### [🟡 Major] TEST-007: Several start-position report fields can be hardcoded

* **Location**: `crates/europe_atlantic_harness/tests/start_position.rs:75-86, 147-160` (`start_position_conserves_entities`, `every_major_power_has_industrial_capacity_in_its_first_turn`, `no_event_fires_in_round_one`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  assert_eq!(released_report().events_in_round_one, []);
  ```
* **Coverage Gap**:
  1. A report with `events_in_round_one: vec![]`, a capacity of `1` for every power and `entities_conserved: true` passes.
  2. Supply and capitulation have controls showing that the report follows the pack. These fields have none.
* **Recommended Tests**:
  1. Add an event with `TurnAtLeast { turn: 1 }` and assert that it is reported.
  2. Remove one power's factories and assert that its capacity changes.

### [🟡 Major] TEST-008: The supply threshold of 50 is not tested

* **Location**: `crates/europe_atlantic_harness/tests/start_position.rs:61-73` (`assert_share_in_supply`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  units.in_supply * 100 >= units.total * percent,
  ```
* **Coverage Gap**:
  1. Design §2.6 counts a hex as supplied at level 50 or more. Counting any level above 0 passes and makes the 90% and 60% floors easier to meet.
* **Recommended Tests**:
  1. Compute supply in the test with `ground_and_supply`, count the units at level 50 or more, and compare with the report.
  2. Or expose the predicate and test levels 49 and 50.

### [🟡 Major] TEST-009: The adjacency faults are one-sided, so a symmetry check is enough

* **Location**: `crates/europe_atlantic_harness/tests/map_checks.rs:72-97` (`forget_sea_zone_adjacency`, `invent_sea_zone_adjacency`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let definition = sea_zones.get_mut(&zone).expect("the first zone exists");
  definition.adjacent_sea_zones.insert(stranger);
  ```
* **What's Wrong**:
  1. A check that only compares the two declarations with each other, and never reads the grid, catches both faults. Design §2.5 requires adjacency to follow the grid.
* **How to Fix**:
  1. Drop or invent the adjacency on both zones, as `add_false_step` in `economy_checks.rs` already does.

### [🟡 Major] TEST-010: Event checks lack an early date and several list cases

* **Location**: `crates/europe_atlantic_harness/tests/event_checks.rs:151-203` (`events_check_names_an_event_that_contradicts_the_lists`, `events_check_names_a_history_event_with_a_wrong_date`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  ("one day late", |pack, lists| {
      let next_day = CalendarDate {
          day: JUNE_1941.day + 1,
  ```
* **Coverage Gap**:
  1. No condition is earlier than its list entry, so a check that rejects only later dates passes.
  2. A conditional event that is absent from the pack is not tested.
  3. A non-`one_shot` event that `repeatable_events` allows is not tested.
* **Recommended Tests**:
  1. Add "one day early".
  2. Add "listed as conditional but missing from the pack".
  3. Add a positive case for a listed repeatable event.

### [🟡 Major] TEST-011: The Victory check has no already-won case and no boundary case

* **Location**: `crates/europe_atlantic_harness/tests/victory_checks.rs:51-61` (`victory_check_fails_when_the_objectives_cannot_outweigh_the_allies`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  edit_hex(&mut pack, washington, |hex| hex.victory_points = 60_000);
  ```
* **Coverage Gap**:
  1. The §2.5 rule "at the start neither side has won" has no negative test, so it can be omitted.
  2. The points rule is tested only with an overwhelming value. Using `>=` for `>`, or forgetting to subtract the objectives from the Allied total, passes.
* **Recommended Tests**:
  1. Reuse the collapsed-Axis edit from `start_position.rs` and assert a Victory failure.
  2. Set the points of Washington so that the totals are exactly equal (must fail), then one point apart (must pass).

### [🟡 Major] TEST-012: The closed-water exemption is not limited to the two named waters

* **Location**: `crates/europe_atlantic_harness/tests/released_map.rs:281-294` (`caspian_sea_and_gulf_of_suez_are_closed_waters`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  .any(|zone| closed_waters.contains(&zone));
  assert!(touches_closed_water, "{water}");
  ```
* **Coverage Gap**:
  1. The tests require these two waters to be closed but allow others. Marking a stray, unreachable sea as `closed` in the legend silences the Coast check with every test green.
* **Recommended Tests**:
  1. Assert that every hex of a closed zone lies in the Caspian or the Gulf of Suez region, or compare `closed_waters` with the exact expected set.

### [🟡 Major] TEST-013: Required unit types are recognised by loose word fragments (`SPEC_AMBIGUITY`)

* **Location**: `crates/europe_atlantic_harness/tests/released_content.rs:283-311` (`unit_types_include_the_required_branches`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`, `sdd-egm-code-auditor-test-fidelity`
* **Verbatim Evidence**:
  ```rust
  let required_words = [
      "infantry",
      "motor",
      "arm",
      "mountain",
  ```
* **What's Wrong**:
  1. False acceptance: `motorized_infantry` satisfies both "infantry" and "motor", so a pack with no plain infantry passes. "arm" matches any identifier containing "army". Ground and air identifiers are pooled.
  2. False rejection: a compliant pack with `medium_tank`, `alpine_corps` or `maritime_reconnaissance` fails.
  3. Design §2.3.4 names kinds of troops and §2.2.3 asks only for readable identifiers. Neither fixes the words.
* **How to Fix**:
  1. Pin the eight required identifiers in the design or in `HarnessLists`.
  2. Assert exact membership per unit-type table, for example `infantry`, `motorized_infantry`, `armour` and `mountain_troops` among ground types. Do not add more word alternatives.
  3. Add a matching shortfall to `scope_checks.rs`.

### [🟡 Major] TEST-014: Two content rules are missing or too weak

* **Location**: `crates/europe_atlantic_harness/tests/released_content.rs:202-206, 461-474` (`events_align_the_four_later_axis_partners`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  EventEffect::AlignMinor { minor_nation, .. } if minor_nation.as_str() == nation
  ```
* **Coverage Gap**:
  1. The test name promises Axis partners, but aligning Hungary with the `uk` passes.
  2. Design §2.3.4 allows at most one ground unit per hex, and no target test checks this.
* **Recommended Tests**:
  1. Assert that `controlling_major_power` is an Axis power.
  2. Assert that the hexes of all ground units are distinct, and add a Scope shortfall for two units on one hex.

### [🟡 Major] TEST-015: The pack's file list is checked only through harness code

* **Location**: `crates/europe_atlantic_harness/tests/pack_files.rs:72-76` (`pack_holds_exactly_the_files_of_the_design`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  assert_eq!(released_pack().files, PACK_FILES);
  ```
* **Coverage Gap**:
  1. If `LoadedPack::load` returns a constant list, or lists only the manifest's files, a stray image or script in the pack goes unnoticed. INV-1 rests on this test.
* **Recommended Tests**:
  1. Compare `PACK_FILES` with the files found by the test's own `entries_below`, and compare `released_pack().files` with the same walk.

### [🟡 Major] TEST-016: Ownership in the American block and the Canary Islands is not pinned

* **Location**: `crates/europe_atlantic_harness/tests/released_map.rs:233-247` (`land_at_the_american_ports_belongs_to_the_uk_or_the_usa`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  || [major("uk"), major("usa")]
      .map(Some)
      .contains(&hex.initial_owner);
  ```
* **Coverage Gap**:
  1. Design §2.3.1 gives Canadian and Newfoundland land to `uk` and United States land to `usa`. British land around New York, or ownerless Newfoundland, passes.
  2. Fuerteventura and Lanzarote, named as Spanish by the design, are missing from `land_belongs_to_its_owner_of_september_1939`.
  3. The Denmark test does not notice Greenland or the Faroes being owned by another nation.
* **Recommended Tests**:
  1. Use `american_block_position` for a table of points: St. John's and inland Nova Scotia for `uk`, Boston and inland Virginia for `usa`.
  2. Add both Canary Islands to the ownership table.
  3. Assert that any land drawn at Greenland or the Faroes has owner `None`.

### [🟡 Major] TEST-017: Parser tests miss wrong row counts and off-map coordinates

* **Location**: `crates/europe_atlantic_harness/tests/map_source_parsing.rs:15-125` (`GRID_FAULTS`, `TABLE_FAULTS`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  "terrain row one character short",
  |text| text.terrain = text.terrain.replacen("~~..~.", "~~..~", 1),
  ```
* **Coverage Gap**:
  1. `MapSource::parse` promises to reject a grid of the wrong size and a coordinate off the map. Only row width and site coordinates are tested.
  2. A parser that ignores a missing or extra grid row, an off-map waypoint or an off-map river passes.
* **Recommended Tests**:
  1. Add table rows for one grid row too few and one too many, waypoint `6,1`, river `6 | 1 | se`, and a legend without a `size` row.

### [🟡 Major] TEST-018: Text check negatives cover only part of each rule

* **Location**: `crates/europe_atlantic_harness/tests/text_and_licence_checks.rs:92-155`
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  ("a prompt of more than 120 bytes", |pack| {
      let (event, decision) = first_decision(pack);
      decision.prompt_key = format!("Italy {}.", "waits ".repeat(20));
  ```
* **Coverage Gap**:
  1. The long prompt and label are 127 bytes, so any limit from 120 to 126 passes.
  2. Identifiers are tested only on technology tracks. A check that ignores nations, units, command nodes and events passes.
  3. A legend weather zone missing from the pack is not tested, so a one-way comparison passes.
  4. Empty sea-zone names, city names, prompts and labels are not tested.
* **Recommended Tests**:
  1. Use exactly 121 bytes for the prompt and label rejects, and accept a label of 120.
  2. Add bad identifiers for at least a command node, a unit type and an event.
  3. Remove one weather zone from the pack.
  4. Add the empty-text cases.

### [🟡 Major] TEST-019: The 120-byte prompt test can force a prompt that breaks other text rules

* **Location**: `crates/europe_atlantic_harness/tests/text_and_licence_checks.rs:165-173` (`text_check_accepts_a_prompt_of_120_bytes`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`
* **Verbatim Evidence**:
  ```rust
  let prompt = format!("Italy {}now.", "waits ".repeat(20))[..119].to_owned() + ".";
  assert_eq!(prompt.len(), 120);
  first_decision(&mut pack).1.prompt_key = prompt;
  assert_eq!(run_release_check(AuthoringCheck::Text, &pack), []);
  ```
* **What's Wrong**:
  1. Design §2.2.3 also says the prompt states which power decides, and that the prompt or a label names the option taken on expiry.
  2. The fixture replaces the first decision's prompt with "Italy waits waits ... waits.". If the decision belongs to another power, or its default was named only in the old prompt, the pack now breaks §2.2.3.
  3. A compliant check of either rule then fails the `[]` assertion, which pushes the author to drop the rule.
* **How to Fix**:
  1. Keep the fixture valid in every respect except length: lengthen the pack's own prompt to exactly 120 bytes, or set power, prompt, labels and default together to a sound example.
  2. Or assert only that no failure concerns the prompt's length.
  3. If those two rules are meant for human review only, say so in §2.5.

### [🟡 Major] TEST-020: The attribution test rejects a compliant sentence because of a capital letter

* **Location**: `crates/europe_atlantic_harness/tests/pack_files.rs:144-150` (`manifest_attribution_states_original_work`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`, `sdd-egm-code-auditor-practical-verification`
* **Verbatim Evidence**:
  ```rust
  let attribution = released_pack().metadata.attribution.unwrap_or_default();
  assert!(attribution.contains("original"), "{attribution}");
  assert!(attribution.contains("Open-Hex"), "{attribution}");
  ```
* **What's Wrong**:
  1. Design §2.2.2 fixes what the attribution states, not its wording. "Original work made for Open-Hex ..." meets it and fails the first assertion.
* **How to Fix**:
  1. Compare in lower case (`attribution.to_lowercase().contains("original")`), or pin the exact text in §2.2.2 and assert equality. Add no further wording assertions.

### [🟡 Major] TEST-021: Trim-to-N and pad-to-N blocks are copied within `scope_checks.rs`

* **Location**: `crates/europe_atlantic_harness/tests/scope_checks.rs:42-49, 76-96, 206-223` (`keep_ground_units_of`, `scope_check_finds_too_few_or_too_many_zones`, `scope_check_finds_an_incomplete_command_or_staff`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-maintainability`
* **Verbatim Evidence**:
  ```rust
  pack.bundle.oob.ground_units.retain(|_, unit| {
      let belongs = unit.owner_nation == minor(nation);
      kept += usize::from(belongs);
      !belongs || kept <= count
  });
  ```
* **What's Wrong**:
  1. The same counting `retain` is written three times: Polish and Slovak units, Italian theatres and German headquarters.
  2. Cloning the first zone and inserting copies until there are N is written twice, for sea zones and weather zones.
  3. Both break the `AGENTS.md` rule "Do not repeat a block of logic. Factor it into one function."
* **How to Fix**:
  1. Next to `keep`, add `keep_matching(table, count, |entry| ...)` and `pad(table, count, prefix)`, so that each of the five sites becomes one call.

### [🟡 Major] TEST-022: Sea zone helper logic is copied across sibling test files

* **Location**: `crates/europe_atlantic_harness/tests/map_checks.rs:62-65, 89-93` (`invent_sea_zone_adjacency`, `first_sea_zone`); `economy_checks.rs:48-54` (`add_false_step`); `text_and_licence_checks.rs:14-18` (`first_sea_zone`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-maintainability`
* **Verbatim Evidence**:
  ```rust
  let stranger = sea_zones
      .keys()
      .find(|other| **other != zone && !sea_zones[&zone].adjacent_sea_zones.contains(*other))
      .expect("some zone is not adjacent to the first")
      .clone();
  ```
* **What's Wrong**:
  1. Two files search for a zone not adjacent to a given one, with the same predicate and `expect` message.
  2. `first_sea_zone` is defined twice with different signatures.
  3. Both break the `AGENTS.md` rules "Never copy a helper" and "Code used by more than one module lives in a shared module."
* **How to Fix**:
  1. Put `first_sea_zone_id(pack)` and `non_adjacent_zone(sea_zones, zone)` in `tests/common/mod.rs`. The text test can call `get_mut` on the returned identifier.

### Minor / Nit Findings

Paths are relative to `crates/europe_atlantic_harness/tests/`.

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-023 | `map_derivation.rs:279-296` | Only distant places (Tashkent, Khartoum) test the window, so an off-by-one at column 191 or row 107 goes unnoticed. | Add points that project to columns 39, 40, 191 and 192 and to rows 107 and 108. |
| TEST-024 | `released_content.rs:381-387` | Any deposit with a non-empty yield satisfies "the iron ore of northern Sweden". | Assert the material that stands for iron ore once its identifier is fixed. |
| TEST-025 | `released_content.rs:412-423` | The route round the North Cape is checked by destination only, not by path. | Assert that `sea_zone_path` includes the zone north of the North Cape. |
| TEST-026 | `common/scratch_directory.rs:11-19` | `create_dir_all` can reuse a directory left by a killed run with the same process id. | Remove any existing directory first, then use `create_dir`. |
| TEST-027 | BuildPlan item 5 | Design §4.3.3 requires running each README command, but the plan's label "G-5 (player text)" omits it. | Add a trial that runs each command of the pack's `README.md` from a scratch copy. |
| TEST-028 | `economy_checks.rs:21-34` | `give_origin_port_away` and `give_destination_port_away` differ only in the port field. | Use one `give_port_away` that takes the field selector. |
| TEST-029 | `map_derivation.rs:301-306`, `released_content.rs:43-46`, `released_map.rs:136, 149` | American port coordinates and block column limits repeat constants held elsewhere. | Filter `NAMED_PLACES` by `AMERICAN_PORTS` and move the column constants into `common`. |
| TEST-030 | `released_content.rs:183-274` | One test is about 90 lines, mostly table, in a file of about 600 lines (reviewer rates this borderline). | Move the table to a module-level `const CONTENT_RULES`. |
| TEST-031 | `command_checks.rs:80-83`, `common/mod.rs:82`, `scope_checks.rs:238` | `fleets`, `on_map` and `..._too_little_economy_technology_or_events` do not match what they hold or check. | Rename to `task_forces`, `hex_coord_of` and `..._a_faulty_economy_technology_or_event_set`. |
