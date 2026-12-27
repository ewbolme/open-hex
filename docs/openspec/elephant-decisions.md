# Open-Hex Elephant Decisions Ledger

> **Authority & Isolation Notice:** Every entry below is an **Elephant decision** made under upfront user delegation—never a fresh human sign-off. Adopted requirements live in each cut's `design.md` (or `architecture_brief.md` for cross-cut alignments). Do **not** pass this ledger to blind Goldfish reviewers or code/test auditors.

---

## High-Impact / Hard-to-Reverse Choices Flagged for Review

*(Populated as high-impact cross-cut or contract choices are made. Note: `sim_core` `REV-004` — eliminating `Stage2StagingTx`/`try_transact`/CoW wrappers in favor of forward-only mutators — was already recorded in commit `34e307a` prior to this `/goal` run and is preserved as a prior settled decision.)*

---

## Decision Log

### DEC-001 — Legacy Cut 1 (`scenario_schema`) SDD-EGM v1.3.1 Metadata Adaptation
- **Authority:** Elephant decision (delegated upfront by user)
- **Cut:** `scenario_schema`
- **Impact:** Low (metadata/structure only; zero behavioral or schema changes)
- **Related Findings:** None (`sdd_egm_workspace_status.py` / `sdd_egm_concordance_lint.py --structure`)
- **Decision:** Add `sdd_impl_status: VERIFIED` to `docs/openspec/specs/scenario_schema/design.md` frontmatter and adapt Section 4.1 from the legacy `Target Files Delta Table` to the SDD-EGM v1.3.1 `Deliverable Status` table (`Done | Deliverable | Test Tier`) with `[x]` on all verified deliverables, after confirming 100% pass across all native, Windows NTFS junction, `wasm32`, `clippy`, `fmt`, `xtask check`, and `pnpm` checks.
- **Rationale:** Cut 1 was built before SDD-EGM v1.3.1 required `sdd_impl_status` and `Deliverable Status` columns; without adaptation, `sdd_egm_workspace_status.py` marks `scenario_schema` `[TODO]` and reports `sim_core` as blocked.
- **Main Alternative & Trade-off:** Leave legacy Section 4.1 untouched and manually override status routing. Rejected because `sdd_egm_concordance_lint.py --structure` fails with exit 1 and downstream tooling relies on `sdd_impl_status: VERIFIED`.
- **Affected Contracts / Cuts:** `docs/openspec/specs/scenario_schema/design.md`, SDD-EGM routing for Cuts 2–17.
- **How to Revisit:** Edit `docs/openspec/specs/scenario_schema/design.md` frontmatter or Section 4.1 directly; zero code impact.
