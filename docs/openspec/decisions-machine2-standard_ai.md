# Machine 2 decision ledger: `standard_ai` (Cut 13)

Every entry is an Elephant decision made under the user's delegation, never human approval. Blind reviewers do not read this file.

### DEC-M2-114 — Design discovery answers (`standard_ai`)
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `standard_ai`
- **Impact:** High (sets what the computer player does in the first playable release)
- **Decisions:**
  1. **Shape of the interface.** Pure planners from `FowView` (strategic candidates, theatre plans), a turn player that applies them through any `SimulationEngine`, and a native match runner. Reason: the TypeScript `FallbackPolicy` seam passes a view and a role topology but no engine, so planners must work without one; `tactical_executor` applies unit actions itself, so the turn player must too. Alternative: one function that returns a list of actions for the caller to apply; rejected because the executor cannot return unapplied unit orders.
  2. **The turn player does not end the turn.** The caller calls `end_turn`. It accepts any entry stage, because the orchestrator's fallback can arrive after strategic actions are committed.
  3. **Legality.** Every candidate goes through `validate_action`; refused candidates are dropped and counted. The guarantee is zero applied refusals and zero poisoned sessions; the drop count is reported, with no threshold.
  4. **Decisions and diplomacy.** The AI answers every decision with its default option and never declares war or influences a minor. Reason: the pack starts wars by dated events, and a war begun by order sets no decision flag (Cut 17 hand-off notes).
  5. **No sea transport or landings in this release.** Stated openly as a deferred option: the USA and the UK do not reach the continent by sea.
  6. **Theatres follow the enemy.** A theatre with no hostile hex in reach advances its free units toward the nearest hostile victory hex by land. Reason: without this, German army groups would stop in Poland and the game would have no campaign in the west. No `ReassignCommand`.
  7. **Standing orders.** A Rust `StandingOrderSummary` with the JSON shape of the TypeScript `StandingDirectivesSnapshot`, caps taken from `packages/agent-prompts-and-memory/src/constants.ts` (32 theatres, 1,024-byte texts). Prior orders keep their posture and priority per theatre. No change under `packages/`; the type export is left to `wasm_bridge`.
  8. **Random streams.** `sim_core::AiRngKey` only, used to break exact ties. Planner steps start at 2^32 so they never share a key with the executor, which restarts its steps at 0 for the same role.
  9. **Batch.** Standard-library threads, no new crate. Summaries sorted by `(scenario_id, seed)`; duplicate jobs refused.
  10. **Goal that the AI fights a war (G-4).** Includes "Poland capitulates by round 26 in every recorded-seed game" (one year of game time; history took three rounds). Risk: the heuristics may need tuning to meet it. If the rule crates make it unreachable, the build raises a design amendment and does not weaken a test silently.
  11. **Full games run in a release build.** The full 150-round tests are marked to run only in release, with an explicit command in the verification plan, because a debug build is too slow. A shorter game runs in debug.
  12. **Mocked staff-cycle run.** Stays with `web_client`, as the Cut 17 design says; it is TypeScript work. The Cut 17 hand-off note that gave it to this cut is corrected in this cut.
  13. **Evaluation scope.** None: the cut has no language-model behaviour.
  14. **External versions and probes.** No external service, no new third-party crate; no probe needed.
- **Stage approvals:** Stage 1 (problem and goals), Stage 2 (architecture, interfaces, scope) and Stage 3 (deliverables and verification) approved by the Elephant; the draft was promoted to `design.md`. Structure check and link check exit 0.
- **How to Revisit:** `docs/openspec/specs/standard_ai/design.md`; the design review that follows.
