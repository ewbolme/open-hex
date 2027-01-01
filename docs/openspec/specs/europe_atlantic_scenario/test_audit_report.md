---
sdd_report_id: TAR-europe_atlantic_scenario
sdd_subsystem_id: europe_atlantic_scenario
review_dispatch: "batch; peak 3/4; eligible 3; workload (grouped delivery)"
test_audit_verdict: APPROVED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: [crates/europe_atlantic_harness/tests/common/event_fixtures.rs]
---

# Test Audit Report: europe_atlantic_scenario (iteration 3)

## Audit Summary (iteration 3)

**Verdict: APPROVED.** 0 Blockers, 0 Majors, 1 Nit.

* The one finding is in code that the iteration 2 repair changed. There are no `[EARLIER-ROUND MISS]` findings and no pre-existing observations.
* Of the 7 iteration 2 findings, 4 are resolved, 1 is partly resolved (`TEST-037`) and 2 rejections are honored (`TEST-036`, `TEST-038`).
* This is a Pre-Green audit. The production files are stubs (apart from `run_regenerate_map`) and the pack does not exist, so every test is expected to fail. The review was static.
* Reviewers dispatched: `test-rigor`, `test-fidelity`, `test-maintainability`. All three completed and reported `compacted: false`.
* `test-rigor` and `test-fidelity` were requested with model `opus`, effort `medium`. The host reported no substitution.
* `eval-rigor`: `🟢 FAST_PASS: No eval files to audit`.
* `practical-verification`: `🟢 FAST_PASS (Carryover): Unchanged verification strategy`. The build plan is unchanged, so the iteration 2 bookkeeping note about `TEST-008` still applies.
* `🟢 FAST_PASS (Carryover)`: 14 unchanged files are carried forward from earlier passes: `command_checks.rs`, `common/named_places.rs`, `common/scratch_directory.rs`, `common/small_source.rs`, `economy_checks.rs`, `hash_parity.rs`, `map_derivation.rs`, `map_source_parsing.rs`, `pack_files.rs`, `projection.rs`, `released_content.rs`, `sound_pack_checks.rs`, `start_position.rs` and `victory_checks.rs`.

## Summary Index (iteration 3)

Paths in this table are relative to `crates/europe_atlantic_harness/tests/`.

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-039 | 🟢 Nit | test-rigor | `released_map.rs:212-213` | Fuerteventura's hex can also satisfy the Lanzarote ownership row. |

### Minor / Nit Findings (iteration 3)

Paths are relative to `crates/europe_atlantic_harness/tests/`.

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-039 | `released_map.rs:212-213` (`land_belongs_to_its_owner_of_september_1939`, helper `assert_land_owner` at 179-192) | By the reviewer's hand calculation Fuerteventura falls on hex (42, 97) and Lanzarote on its neighbour (43, 96). The helper accepts a matching land hex within one hex, so one Spanish hex at (42, 97) satisfies both rows. A map that omits Lanzarote, or gives its hex to `france`, still passes. | In a small separate test, collect the distinct Spanish land hexes within one hex of either island's position and assert that there are at least two. Leave the other table rows as they are. |

`test-fidelity` independently put Lanzarote at about column 43, row 96, and read `TEST-037` as resolved. No reviewer ran the projection.

### Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :--- | :--- |
| TEST-032 | RESOLVED | The lake and every hex within two steps are land, and the fixture asserts that the port touches only `hidden_lake`. |
| TEST-033 | RESOLVED | The fixture builds its own port on the bay's closed water, so counting closed-water ports now fails the test. |
| TEST-034 | RESOLVED | The event and decision fixtures live in `common/event_fixtures.rs`. |
| TEST-035 | RESOLVED | The module doc is wrapped onto two lines. |
| TEST-036 | HONORED (REJECTED) | Not reopened. |
| TEST-037 | PARTIAL | The Newfoundland row works. The Lanzarote row adds almost nothing (`TEST-039`). |
| TEST-038 | HONORED (REJECTED) | Not reopened. |
| TEST-004 | RESOLVED | Its two remaining parts, `TEST-032` and `TEST-033`, are resolved. |
| TEST-016 | PARTIAL | Only the Lanzarote part remains (`TEST-039`). |
| Other TEST-001 to TEST-031 | RESOLVED or HONORED (REJECTED) | As recorded in iteration 2. No reviewer reopened one. |

---

# Iteration 2 Record

The findings below are kept as written in iteration 2. Their current status is in the iteration 3 Prior-Finding Closure table above, and they are not counted again.

## Audit Summary (iteration 2)

**Verdict: CHANGES_REQUESTED.** 1 Blocker, 2 Majors, 4 Nits.

* All seven findings are in code that the test repair changed. None is an `[EARLIER-ROUND MISS]`, and there are no pre-existing observations, because every test file is new in this cut.
* Of the 31 iteration 1 findings, 27 are resolved, 2 are partly resolved (`TEST-004`, `TEST-016`) and 2 rejections are honored (`TEST-008`, `TEST-025`).
* This is a Pre-Green audit. The production files are stubs (apart from `run_regenerate_map`) and the pack does not exist, so every test is expected to fail. The review was static.
* Reviewers dispatched: `test-rigor`, `test-maintainability`, `test-fidelity`, `practical-verification`. All four completed and reported `compacted: false`.
* `test-rigor` and `test-fidelity` were requested with model `opus`, effort `medium`. The host reported no substitution.
* `practical-verification` ran again because the build plan changed, and it passed the plan. None of the planned real-environment trials has been run yet.
* Bookkeeping note from `practical-verification`, not counted as a finding: the disposition of `TEST-008` says the supply threshold is printed in the practical log, but the build plan does not list that step.
* `eval-rigor`: `🟢 FAST_PASS: No eval files to audit`.
* `🟢 FAST_PASS (Carryover)`: the unchanged files `common/small_source.rs`, `hash_parity.rs`, `projection.rs` and `sound_pack_checks.rs` are carried forward from iteration 1.
* No spec conflict is escalated. `TEST-038` is tagged `SPEC_AMBIGUITY` but is a Nit.

## Summary Index (iteration 2)

Paths in this table are relative to `crates/europe_atlantic_harness/tests/`.

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-032 | 🔴 Blocker | test-fidelity | `map_checks.rs:184-191` | Lake-port fixture usually builds a port beside the open sea. |
| TEST-033 | 🟡 Major | test-rigor | `map_checks.rs:193-207` | Closed-water bay case proves nothing without a closed-water port. |
| TEST-034 | 🟡 Major | test-maintainability | `calendar_sweep.rs:102-171` and others | Event and decision fixtures are copied across sibling test files. |
| TEST-035 | 🟢 Nit | test-maintainability | `regenerate_map.rs:1` | Module doc line exceeds the style limit. |
| TEST-036 | 🟢 Nit | test-rigor | `scope_checks.rs:152-304` | Some Scope clauses have no rejecting case. |
| TEST-037 | 🟢 Nit | test-rigor | `released_map.rs:212, 236-239` | Lanzarote and Newfoundland ownership is still not pinned. |
| TEST-038 | 🟢 Nit | test-fidelity | `released_content.rs:412-418` | Swedish deposit test pins a material name the design leaves open. |

## Blockers (iteration 2)

### [🔴 Blocker] TEST-032: The "port on a lake" fixture usually builds its port beside the open sea

* **Location**: `crates/europe_atlantic_harness/tests/map_checks.rs:184-191` (`dig_lake_with_port`, used at line 214)
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`
* **Verbatim Evidence**:
  ```rust
  let lake = inland_hex(pack, |hex| hex.port_level == 0);
  flood(pack, lake, "hidden_lake");
  let (shore, _) = neighbours(pack, lake)[0];
  edit_hex(pack, shore, |hex| hex.port_level = 1);
  ```
* **What's Wrong**:
  1. The fixture guarantees that the lake's neighbours are land. It does not guarantee that the chosen shore hex is away from the sea.
  2. `inland_hex` returns the first match in row order from the north, and the first neighbour is the northern one. That northern hex was searched earlier and is land without a port, yet it was not chosen. So one of its own neighbours is sea or holds a port.
  3. In the usual case that neighbour is open sea, and the new port reaches it directly. A correct Coast check then does not report the port, so `coast_check_names_the_port_or_zone_that_is_cut_off` fails against a compliant implementation.
  4. If the chosen lake lies in row 0, there is no northern neighbour and the outcome depends on the map.
  5. This fixture is part of the repair of `TEST-004`. `test-rigor` read that finding as resolved.
* **How to Fix**:
  1. Choose a lake whose neighbours are themselves inland, so that every hex within two steps is land. Any shore hex then touches only the lake.
  2. Walk the neighbours instead of calling `hexes_near` for each candidate, because `hexes_near` scans the whole map. The other three cases in this test can stay as they are.

## Majors (iteration 2)

### [🟡 Major] TEST-033: The closed-water bay case is vacuous unless the pack happens to have a closed-water port

* **Location**: `crates/europe_atlantic_harness/tests/map_checks.rs:193-207` (`dig_bay_of_a_closed_water`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  /// Floods a hex of a closed water's shore. The new bay is not a closed water itself, and only the
  /// ports of the closed water reach it, which do not count as open-sea ports.
  fn dig_bay_of_a_closed_water(pack: &mut LoadedPack) -> String {
      let closed_waters = released_source().closed_waters;
  ```
* **Coverage Gap**:
  1. The case exists to prove the §2.5 rule that a port on a closed water does not count as an open-sea port.
  2. The fixture neither creates such a port nor asserts that one exists, and no other test requires one. Without it no port reaches the bay, and the case repeats `dig_lake_without_port`.
  3. A Coast check that counts closed-water ports when deciding which zones are reached still names `hidden_bay`. The shore is the first match in row order, so a port on the other closed water does not help.
  4. `test-fidelity` read this fixture as sound. The finding is kept, because it concerns a defective check that would pass.
* **Recommended Tests**:
  1. After choosing `shore`, pick another land hex that touches the same closed zone and no open water, and set its `port_level` to 1 with `edit_hex`.
  2. Then flood `shore` and expect `hidden_bay` as now.

### [🟡 Major] TEST-034: Event and decision fixtures are copied across sibling test files

* **Location**: in `crates/europe_atlantic_harness/tests/`: `calendar_sweep.rs:102-110, 152-171` (`plain_event`, `follow_up_rounds`); `event_checks.rs:75-84, 90-108` (`add_event`, `add_decision`); `text_and_licence_checks.rs:40-60` (`set_decision_text`); `scope_checks.rs:308-314` (`take_choice_away`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-maintainability`
* **Verbatim Evidence** (`calendar_sweep.rs:154`, same closure at `event_checks.rs:90`):
  ```rust
  let option = |label: &str, effects| DecisionOptionDef {
      label_key: label.to_owned(),
      effects,
  };
  ```
* **What's Wrong**:
  1. `plain_event` builds the same four-field `DeclarativeEventDef` literal as `add_event`.
  2. The two-option accept-or-decline `DecisionSpec` is now built three times, in `follow_up_rounds`, `add_decision` and `set_decision_text`.
  3. The lookup for the first decision of the pack is the same in `take_choice_away` and `set_decision_text`.
  4. This breaks the `AGENTS.md` rule "Code used by more than one module lives in a shared module. Never copy a helper."
* **How to Fix**:
  1. Move `plain_event(condition)` into `common/mod.rs`, and let `add_event` insert its result.
  2. Add a shared `accept_or_decline(target, prompt, default_option, accept_effects, decline_label)` that builds the `DecisionSpec` for all three callers.
  3. Add a shared `first_decision(pack)` for the two lookups.

### Minor / Nit Findings (iteration 2)

Paths are relative to `crates/europe_atlantic_harness/tests/`.

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-035 | `regenerate_map.rs:1` | The module doc line is about 117 characters, over the Rust style limit of 100. | Wrap it onto two `//!` lines. |
| TEST-036 | `scope_checks.rs:152-304` | No case covers the `naval unit types` or `materials` items, a second surface ship type, more than 8 theatres, a missing high command, a theatre without its commander, or the `uk`-`france` and `usa`-`uk` routes; "no Polish ship" and "no decision" test 0 against minimums of 2 and 3. Nit because `released_content.rs` still tests these rules on the released pack. | Add one table row per clause, and lower the two cases to 1 Polish ship and 2 decisions. |
| TEST-037 | `released_map.rs:212, 236-239` | Rest of `TEST-016`: Lanzarote and Newfoundland can be ownerless with every test green (`test-fidelity` read `TEST-016` as resolved). | Add Lanzarote (about 29.0, -13.6) for `spain`, and central Newfoundland (about 48.5, -56.0) for `uk` through `american_block_position`. |
| TEST-038 | `released_content.rs:412-418` | `SPEC_AMBIGUITY`: the Swedish deposit must yield a material with the word `iron`, but design §2.3.4 pins no material identifier. | Pin the identifier in the design, or keep the test and treat `iron` as a naming rule for the pack; add no synonyms. |

### Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :--- | :--- |
| TEST-001 | RESOLVED | The follow-up event fires only when the default option sets its flag. |
| TEST-002 | RESOLVED | With depots removed, the snow count must be below the initial-weather count. |
| TEST-003 | RESOLVED | Real adjacency is re-declared, so only connectivity is broken. |
| TEST-004 | PARTIAL | The lake-port fixture is unsound (`TEST-032`); the bay case can be vacuous (`TEST-033`). |
| TEST-005 | RESOLVED | Each Scope case compares the failing item exactly. |
| TEST-006 | RESOLVED (modified scope) | Exit statuses and message are tested at library level; the binary is a hand trial. |
| TEST-007 | RESOLVED (modified scope) | One unit moved out of supply lowers the count by one. |
| TEST-008 | HONORED (REJECTED) | Not re-raised. |
| TEST-009 | RESOLVED | Both adjacency faults are now two-sided. |
| TEST-010 | RESOLVED (modified scope) | Rows added for early date, list cases and an accepted repeatable event. |
| TEST-011 | RESOLVED | Already-won case added. The equality boundary was not; it was conditional on being one table row. |
| TEST-012 | RESOLVED | The closed-water set must equal exactly the two named waters. |
| TEST-013 | RESOLVED (modified scope) | Whole-word matching with short synonym lists. |
| TEST-014 | RESOLVED (modified scope) | The aligning power must be `germany` or `italy`. |
| TEST-015 | RESOLVED | The file list is read from disk, independently of the harness. |
| TEST-016 | PARTIAL | New ownership probes added; Lanzarote and Newfoundland remain (`TEST-037`). |
| TEST-017 | RESOLVED | Row-count and off-map rows added. |
| TEST-018 | RESOLVED (modified scope) | Rows added per uncovered clause, with 121-byte rejects. |
| TEST-019 | RESOLVED | The 120-byte fixture is now a complete, sound decision. |
| TEST-020 | RESOLVED | Letter case and hyphens are ignored. |
| TEST-021 | RESOLVED | `keep_matching`, `keep` and `pad` replace the copies. |
| TEST-022 | RESOLVED | Sea zone helpers live once in `common/mod.rs`. |
| TEST-023 | RESOLVED | Window edges are tested on both sides. |
| TEST-024 | RESOLVED | The deposit's material is checked (see `TEST-038`). |
| TEST-025 | HONORED (REJECTED) | Not re-raised. |
| TEST-026 | RESOLVED | The old scratch directory is removed before creation. |
| TEST-027 | RESOLVED | Build plan item 5 runs every README command from a scratch copy. |
| TEST-028 | RESOLVED | One `give_port_away` takes the port selector. |
| TEST-029 | RESOLVED | American places and block columns come from shared definitions. |
| TEST-030 | RESOLVED (modified scope) | The table is now the `CONTENT_RULES` constant. |
| TEST-031 | RESOLVED | The cited names now say what they hold or check. |

---

# Iteration 1 Record

The findings below are kept as written in iteration 1. Their status after iteration 2 is in the closure table of the iteration 2 record, updated by the iteration 3 table at the top. They are not counted again.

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
