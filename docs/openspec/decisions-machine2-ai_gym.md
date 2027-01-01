# Machine 2 decision ledger — Cut 18 `ai_gym`

Decisions here are Elephant decisions under the owner's standing delegation, never human approval, unless an entry says the owner said so. Blind reviewers do not read this file.

## DEC-M2-124 — Design of `ai_gym` drafted and promoted

**Owner's direction (2027-01-01):** the gym is worth a subsystem cut of its own; the other machine should be able to submit AI version candidates without interfering with this machine.

**Elephant decisions at the design gates:**
1. Mode: ad-hoc roadmap cut, slug `ai_gym`, archetype `module` (a library and a command-line tool). The cut block is not appended to `docs/openspec/architecture_brief.md` on this branch, because the standing rule forbids editing that file on feature branches; the new cut is reported to the owner.
2. Phase 1 questions answered by the Elephant:
   * How two versions meet in one game: a referee process and one seat process per version, speaking JSON lines (chosen over linking two copies of the crate under different names, which needs a rename step per version and breaks on shared type names, and over comparing self-play results only, which cannot say who is stronger).
   * How a seat is built: the entry's `crates/standard_ai` laid over the gym's own baseline commit in a detached working copy under the work directory, so every entry of a run shares the rule crates, and a candidate is a branch that changes one directory.
   * Who owns the milestones: the pack's owner (the Standard AI's design and the harness); the gym owns the file format and the scoring.
   * No external boundary to probe: `git` and `cargo` are the repository's own tools. Eval scope: none (deterministic cut).
3. Stages 1 to 3 approved and the draft promoted to `docs/openspec/specs/ai_gym/design.md`; structure and link checks exit 0.
4. Branch `cut-18-ai-gym` off `cut-13-standard-ai` at `974c1b5`. The gym is built and pushed before AI version 2, so that Machine 1 can work on candidates.
