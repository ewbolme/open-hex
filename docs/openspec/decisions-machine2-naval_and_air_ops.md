# Machine 2 Decisions: `naval_and_air_ops` (Cut 10)

> **Authority and isolation notice:** Every entry is an **Elephant decision, never human approval**. The user delegated approval gates in advance. Adopted rules live in `specs/naval_and_air_ops/design.md`. Do **not** pass this file to blind reviewers or code and test auditors.

### DEC-M2-001 — Cut 10 architecture and turn hooks
- **Authority:** Elephant decision, never human approval (delegated by the user for all design gates)
- **Cut:** `naval_and_air_ops`; no edits to Cuts 1–9 or `packages/**`
- **Impact:** High (sets the calls `turn_engine` must make)
- **Related Findings:** `RSK-011`, `RSK-014`, `RSK-034`, `RSK-042`, `RSK-069`, `RSK-074`, `RSK-120`, `RSK-121`, `RSK-133`
- **Decision:** One validator, one action executor, and separate functions for ground attack support, convoy operations, directive expiry, interdiction expiry and facility reconciliation. No standalone engine.
- **Rationale:** `turn_engine` arrives in Cut 11, so a second engine would be thrown away.
- **Main Alternative & Trade-off:** A `NavalAirSliceEngine` like Cut 4's would allow conformance tests now, at the cost of duplicate turn logic.
- **Affected Contracts / Cuts:** `turn_engine`, `standard_ai`.
- **How to Revisit:** Change the call table in design §2.2.3 before Cut 11 is built.

### DEC-M2-002 — Opposing sea and air forces resolve simultaneously (RSK-014)
- **Authority:** Elephant decision, never human approval
- **Cut:** `naval_and_air_ops`
- **Impact:** High (balance and determinism)
- **Related Findings:** `RSK-014`, `RSK-034`
- **Decision:** Engagements happen in action order across a turn. Inside one engagement both sides' losses use pre-engagement strength. Missions run weather, interception, anti-aircraft fire, effect.
- **Rationale:** Turns are already sequential, so only the inside of an engagement needed a rule, and simultaneous losses avoid a first-mover bonus from identifier order.
- **Main Alternative & Trade-off:** Resolve all air missions together at a turn phase. That hides results from the player until later and gives planners no feedback.
- **Affected Contracts / Cuts:** `turn_engine`, `standard_ai`.
- **How to Revisit:** Exchange rules sit in one kernel.

### DEC-M2-003 — Missions last until the owner's next turn; interdiction lasts one enemy half
- **Authority:** Elephant decision, never human approval
- **Cut:** `naval_and_air_ops`
- **Impact:** Medium
- **Related Findings:** `RSK-069`
- **Decision:** Directives clear at the start of the owner's turn. Interdiction clears at the start of a side's half on every hex that side does not own.
- **Rationale:** Effects reach the opponent's supply and movement exactly once and cannot go stale.
- **Main Alternative & Trade-off:** Repeating orders would save clicks but needs a fuel upkeep rule. A client can reissue orders.
- **Affected Contracts / Cuts:** `turn_engine`, `web_client`.
- **How to Revisit:** Change the two expiry functions.

### DEC-M2-004 — Moving fleets may still act; hostile contact fights
- **Authority:** Elephant decision, never human approval
- **Cut:** `naval_and_air_ops`
- **Impact:** Medium (differs from `ReferenceEngine`, which marks a moved fleet as acted)
- **Related Findings:** `RSK-042`, `RSK-121`
- **Decision:** A completed move leaves the fleet ready. Hostile contact halts and fights a meeting engagement. Neutral contact never fights. New Task Forces cannot act on their first turn.
- **Rationale:** `tactical_executor` moves next to a target and then attacks only if the fleet is still ready, so marking movement as an action would make every approach useless.
- **Main Alternative & Trade-off:** Halt without combat on hostile contact. There is no wire event to report that.
- **Affected Contracts / Cuts:** `tactical_executor`, `standard_ai`.
- **How to Revisit:** Design §2.4.

### DEC-M2-005 — Captured bases: relocate with damage or destroy
- **Authority:** Elephant decision, never human approval
- **Cut:** `naval_and_air_ops`
- **Impact:** Medium
- **Related Findings:** `RSK-011`
- **Decision:** Ships flee by sea path up to 24 hexes, wings within their range, each losing 2,000 bps. Anything else is destroyed. Ships are never captured.
- **Rationale:** A sea path stops ships from jumping between unconnected seas. Transfer would need new ownership rules.
- **Main Alternative & Trade-off:** Straight-line distance is simpler but allows impossible escapes.
- **Affected Contracts / Cuts:** `turn_engine`, `campaign_and_events`.
- **How to Revisit:** Constants in design §2.2.4.

### DEC-M2-006 — Design review iteration 1 triage (`REV-001`–`REV-053`)
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `naval_and_air_ops`
- **Impact:** High (0 Blockers, 28 Majors, 25 Nits; 48 accepted, 3 deferred to the build, 2 rejected)
- **Related Findings:** `REV-001`–`REV-053`; rejected `REV-050`, `REV-053`; deferred `REV-045`–`REV-047`
- **Decision:** The choices that change play:
  - Convoy routes are active only between powers friendly to each other, so neutral fleets are never drawn into a convoy fight.
  - A Task Force may stop in a hex with a neutral one; only hostile contact halts it.
  - Sailing out into a hostile fleet starts a battle at distance 0. This is how a blockade works.
  - Every meeting engagement costs attack fuel, up to what is left.
  - Convoy missions expire each turn, like air missions.
  - Overseas supply and supply effects on ships and wings are deferred after v1.
- **Rationale:** Each choice removes a special case or closes a free action.
- **Main Alternative & Trade-off:** Rejecting moves into visible enemies would be clearer to players, but `ValidationView` cannot look up Task Forces by hex.
- **Affected Contracts / Cuts:** `turn_engine` (hook renamed `expire_power_missions`), `standard_ai`.
- **How to Revisit:** Design §2.4 and §2.8. These changes are material, so a second review follows.
- **Note on blindness:** Three reviewers opened this ledger in iteration 1. Later dispatches tell reviewers not to.

### DEC-M2-007 — Design review iteration 2 triage (`REV-054`–`REV-082`) and review completion
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `naval_and_air_ops`
- **Impact:** Medium (0 Blockers, 8 Majors, 21 Nits; 28 accepted, 1 deferred to the build)
- **Related Findings:** `REV-054`–`REV-082`; deferred `REV-076`
- **Decision:** A convoy route is active exactly when the economy ships goods, including port access. Mission expiry covers capitulated powers and their minors, and forces of capitulated nations are ignored everywhere. Formulas round once at the end. Support function renamed `resolve_ground_attack_support`. No third review.
- **Rationale:** The changes correct mismatches and missing cases without changing the design's structure. The build's test and code audits check them against real code.
- **Main Alternative & Trade-off:** A third review might find more wording issues, at the cost of another full reviewer run.
- **Affected Contracts / Cuts:** `turn_engine` must call `expire_power_missions` after a major power capitulates and reconcile captured bases inside the capturing closure.
- **How to Revisit:** Design §2.2.3 and §2.8.

### DEC-M2-008 — Test audit iteration 1 triage (`TEST-001`–`TEST-028`)
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `naval_and_air_ops`
- **Impact:** Medium (1 Blocker, 18 Majors, 9 Nits on the 118-test Red suite)
- **Related Findings:** `TEST-001`–`TEST-028`
- **Decision:** Accept all findings except one sub-item of `TEST-013`. The no-sea-zone rejection stays untested because scenario validation makes it unreachable. `TEST-001`: recorded parity values move to a fixture file outside the test lock, filled once from the native run after Green, with an outcome digest per step. `TEST-014`, `TEST-022`, `TEST-023` change the build plan, not the tests: the wasm32 parity test is run after recording, INV-9 includes the workspace test run and the `packages/` diff, and the practical trial reads per-side logs through `FowSession`.
- **Rationale:** Each accepted gap lets a wrong implementation pass. Fixes are limited to the smallest check.
- **Main Alternative & Trade-off:** Keeping the hashes in the locked file would need an unlock, repair and full re-audit after Green just to paste values.
- **Affected Contracts / Cuts:** None.
- **How to Revisit:** `test_audit_report.md` in the cut's spec folder.

### DEC-M2-009 — Test audit iteration 2 triage (`TEST-029`–`TEST-046`)
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `naval_and_air_ops`
- **Impact:** Medium (audit `APPROVED`; 0 Blockers, 15 Majors, 3 Nits)
- **Related Findings:** `TEST-029`–`TEST-046`
- **Decision:** Accept all. Each Major names a wrong implementation that the suite would pass. The fixes are rows in existing tables or single tests, plus one unarmored ship type in the fixture. `TEST-046` changes the practical trial: it captures a port or airfield that holds ships or wings and reads both sides' filtered logs. No third audit swarm: the audit approved the suite, so the Elephant checks the repair diff directly, as the build skill prescribes.
- **Rationale:** Closing the gaps before the lock is cheaper than an unlock and re-audit after Green.
- **Main Alternative & Trade-off:** Deferring the Majors would let the code critic find the same gaps against locked tests.
- **Affected Contracts / Cuts:** None.
- **How to Revisit:** `test_audit_report.md`, Iteration 2.

### DEC-M2-010 — Test audit round 2 repairs checked; Confirmation 1 (`naval_and_air_ops`)
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `naval_and_air_ops`
- **Impact:** Medium
- **Related Findings:** `TEST-029`–`TEST-045`; Red impasse on `TEST-036`
- **Decision:** (1) `TEST-036`: an order to a capitulated minor nation's force is refused with `UnknownVisibleEntity`, not `NotOwnedByActivePower`. Design §2.3.2 checks "listed in the view" before "controlled", and the side's view does not list a capitulated nation's forces. No design change. (2) The repair diff was checked by the Elephant: additions and strengthened loops only, no assertion weakened; True Red holds at 0 passed, 162 failed. (3) Confirmation 1: proceed to implementation and practical verification, and lock the tests.
- **Rationale:** The audit approved the suite before these repairs, so the build skill asks for a diff check, not a third swarm.
- **Main Alternative & Trade-off:** A third audit swarm would cost a full review round for changes that only add checks.
- **Affected Contracts / Cuts:** None.
- **How to Revisit:** `test_audit_report.md` Iteration 2; commit of the round 2 repairs.

### DEC-M2-011 — Implementation verified; Confirmation 2 (`naval_and_air_ops`)
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `naval_and_air_ops`
- **Impact:** Medium
- **Related Findings:** `TEST-046` (practical trial scope)
- **Decision:** Confirmation 2: proceed to the code critic swarm. The locked suite passes (162 of 162 natively; both parity tests on wasm32 against the native recording), the lock digest is intact, and the practical trial passed 26 of 26 checks. The trial played two rounds through a real `FowSession` in the §2.2.3 call order, captured Kiel while it held a ship and a wing, and read both sides' filtered logs. Three points the tests leave open were settled as coded: embarked units are not counted in naval loss totals; both sides' survivors gain experience in a long-range attack; an assembly into a waiting hostile fleet pays attack fuel up to the fuel that remains.
- **Rationale:** No production change came out of the trial, so there is nothing to retry before review.
- **Main Alternative & Trade-off:** A longer trial with every action type would repeat what the locked tests already assert.
- **Affected Contracts / Cuts:** None.
- **How to Revisit:** Commit `c5d525c`; `code_critic_report.md` when it exists.

### DEC-M2-012 — Code critic iteration 1 triage (`CODE-001`–`CODE-017`)
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `naval_and_air_ops`
- **Impact:** Medium (review `APPROVED`; 0 Blockers, 11 Majors, 6 Nits)
- **Related Findings:** `CODE-001`–`CODE-017`
- **Decision:**

| Finding | Disposition | What is done |
| :--- | :--- | :--- |
| `CODE-001` | ACCEPTED (MODIFIED) | A hostile occupant whose controlling power is not active cannot be fought by `ground_and_supply`. It is treated as a unit that stops the landing: seen, the assault is refused with `TargetOccupied`; unseen, §2.6 rule 3 applies. Support is cleared before a combat error is returned. No design edit. Two tests. |
| `CODE-002` | ACCEPTED (MODIFIED) | Live facts list the same units as the view (none of a non-active nation); a visibility error reads as "seen", which refuses. A landing that finds such a unit keeps the unit aboard as in §2.6 rule 3, for assault and for disembarking. No design edit. Two tests. |
| `CODE-003` | ACCEPTED | Convoy and reconciliation execution propagate lookup errors. Rule checks keep their refusing default. |
| `CODE-004` | ACCEPTED | Literal reading of §2.4: a move that ends beside neutral Task Forces reports the contact also when hostile forces halted it, if the Task Force is still afloat. One test. |
| `CODE-005` | ACCEPTED | One test of a Task Force that loses one of two transports. |
| `CODE-006` | ACCEPTED (MODIFIED) | Tests: close air support over an own-side hex with a friendly battery; an allied power's command node in the assembly table. Anti-aircraft ratings are summed without a cap. The island and `FieldHq` cases are declined as extra permutations. |
| `CODE-007`, `CODE-009`–`CODE-011` | ACCEPTED | Doc comments state the full error contract and what each check requires. |
| `CODE-008` | ACCEPTED | Side lookups move to the diplomacy module. |
| `CODE-012` | ACCEPTED | Assembly reads the stockpile before its first write. |
| `CODE-013` | REJECTED | Interdiction is computed from the survivors, so it must follow the battle commit. The arithmetic cannot overflow `u128` with `u16` statistics and `u16` strengths. |
| `CODE-014`–`CODE-017` | ACCEPTED | Unreachable arm removed where the types allow, doc comments corrected, duplicated blocks factored, variable renamed. |

- **Rationale:** Code review policy: accept every valid fix, decline demands for many extra tests. `CODE-001` and `CODE-002` need a nation that capitulated while its units stayed on the map, which the Cut 9 capitulation rules remove; the fixes make the validator and a direct call agree anyway and never error on hidden state (§2.3.1).
- **Main Alternative & Trade-off:** A design amendment to §2.6 for the two capitulation cases would cost an unlock, a test audit and a re-lock for states that normal play does not reach. The gap is passed to the peer review instead.
- **Affected Contracts / Cuts:** None. Note for `turn_engine` and `campaign_and_events`: `sim_core::capitulate_nation` leaves units on the map; this cut tolerates that state but does not define combat against them.
- **How to Revisit:** `code_critic_report.md`, Iteration 1.

### DEC-M2-013 — Mid-build design amendment: units that cannot be fought stop a landing (`naval_and_air_ops` §2.3.2, §2.6)
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `naval_and_air_ops`
- **Impact:** Low (cut-local; no interface, constant or cross-cut contract changes)
- **Related Findings:** `CODE-001`, `CODE-002`; supersedes the "No design edit" notes in `DEC-M2-012`
- **Decision:** Amend §2.3.2 and §2.6. A hostile unit is fought only when its controlling power is active. A unit that is not fought and that the view does not show stops a landing with the unit left aboard: an unseen non-hostile unit, a unit of a non-active nation, or an unseen hostile unit whose controlling power is not active. Seen, the last kind refuses the assault with `TargetOccupied`. The same stay-aboard outcome applies to disembarking onto a friendly hex that holds a unit of a non-active nation.
- **Rationale:** The test author reported that the regression tests for `CODE-001` and `CODE-002` contradicted the design's wording (§2.1 "Hostile", §2.6 rule 1, and the sentence that an occupant of a friendly hex is always seen). Tests and design must say the same thing. The change is not material: it covers states that Cut 9's capitulation rules remove, so the design review is not rerun; the build skill's delta test audit for an amended requirement is run.
- **Main Alternative & Trade-off:** Leaving the design unchanged would hand Machine 1 tests that contradict the contract.
- **Affected Contracts / Cuts:** None. Amended requirements for the delta audits: `G-1`, `INV-2`.
- **How to Revisit:** Design §2.3.2 row `AmphibiousAssault`, §2.6; `tests/landing_on_inactive_forces.rs`.

### DEC-M2-014 — Delta test audit iteration 3 triage (`TEST-047`–`TEST-053`)
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `naval_and_air_ops`
- **Impact:** Low (audit `APPROVED`; 0 Blockers, 3 Majors, 4 Nits)
- **Related Findings:** `TEST-047`–`TEST-053`
- **Decision:** Accept all seven. `TEST-047` adds the control case in which a minor nation's unit is fought while its controlling power is active. `TEST-048` shows that a stopped landing uses no air support. `TEST-049` adds the reveal check and shares the event literal. The four Nits are one-line changes in files that are open anyway. No further audit swarm: the audit approved the delta, so the Elephant checks the repair diff.
- **Rationale:** Each Major names a wrong repair that the tests would pass, and each fix is one case on an existing fixture.
- **Main Alternative & Trade-off:** Deferring them would leave the amended rule guarded on one side only.
- **Affected Contracts / Cuts:** None.
- **How to Revisit:** `test_audit_report.md`, Iteration 3.

### DEC-M2-015 — Code critic repairs verified; Confirmation 3 and finalization (`naval_and_air_ops`)
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `naval_and_air_ops`
- **Impact:** Medium
- **Related Findings:** `CODE-001`–`CODE-012`, `CODE-014`–`CODE-017` (repaired in `a940c39`); `CODE-013` rejected
- **Decision:** Proceed to finalization. The code critic round had 0 Blockers, so the Elephant checked the repair diff itself and did not re-run the swarm. Set `sdd_impl_status: VERIFIED`.
- **Evidence:** test lock verified (24 files); 171/171 native tests; 2/2 `wasm32` parity tests against the unchanged native recording; 652/652 workspace tests; format, native and `wasm32` lint clean; `xtask check` up to date; no file outside the crate changed. A scratch session check of three neighbouring cases passed (blocked first step beside a neutral fleet gives no contact event; a stopped disembarkation and a stopped assault spend the unit and leave nothing in either side's view or log).
- **Not run:** the multi-turn practical trial of Step 4c was not repeated in full after the repairs; the wasm parity scenario and the locked tests cover the changed paths.
- **Affected Contracts / Cuts:** None beyond `DEC-M2-013`.
- **How to Revisit:** `code_critic_report.md`, Iteration 1.

### NOTE-M2-001 — User instructions received on 2026-12-31 (not Elephant decisions)
- Peer-review Machine 1's Cut 9 before starting Cut 17. Done: `origin/peer-notes-m2`, `docs/openspec/peer-notes/m2-review-of-campaign_and_events.md`.
- After each cut, wait for Machine 1's review of it before starting any cut that depends on it in the roadmap graph. Machine 1 is expected to commit its notes on the cut's own branch; wait with successive ten-minute waits. For Machine 2's cuts this gates Cut 14 (on Cut 13's review), Cut 15 (on Cut 14's) and Cut 16 (on Cut 15's).

### DEC-M2-016 — Owner response to Machine 1's review; one bounded revision pass
- **Authority:** Elephant decision, never human approval; the user asked on 2026-12-31 to answer the review quickly so Cut 10 can be merged
- **Cut:** `naval_and_air_ops`
- **Impact:** Medium
- **Decision:** Notes 1, 2, 3 (for `Interdiction`) and 5 accepted; note 4 declined as intended behaviour. Details are in the Owner Response of `docs/openspec/peer-notes/m1-review-of-naval_and_air_ops.md`.
- **Process note:** The pass ran after finalization, outside the locked test loop. A general-purpose Opus agent wrote the two new tests and the production changes together; the Elephant read the diff and reran the checks. No existing test or assertion changed, and the `wasm32` recording is unchanged.
- **Checks:** 173/173 native, 2/2 `wasm32`, 654/654 workspace, `fmt`, `clippy` (native and `wasm32` lib) and `cargo doc` clean. The multi-turn practical trial was not repeated.
- **Design:** §2.5 gained one clause on the long-range reveal. `sdd_impl_status` stays `VERIFIED`.
