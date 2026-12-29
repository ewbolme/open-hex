---
sdd_report_id: TAR-agent_prompts_and_memory
sdd_subsystem_id: agent_prompts_and_memory
test_audit_verdict: APPROVED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: []
---

# Test Audit Report — `agent_prompts_and_memory` (Iteration 5)

## Audit Summary

* **Verdict**: `APPROVED` (`0` 🔴 Blockers, `2` 🟡 Majors, `0` 🟢 Nits)
* **Finding Breakdown**: Of `2` active Major findings, `2` are in-delta / called-helper defects (`TEST-001`, `TEST-002`) and `0` are `[EARLIER-ROUND MISS]` defects, with `0` `[PRE-EXISTING]` legacy findings. Zero spec-ambiguity conflicts exist.
* **Pruned / Fast-Pass Tiers**:
  * `sdd_egm_code_auditor_eval_rigor`: 🟢 FAST_PASS: No eval files to audit (`design.md` §4.3.2 declares `Eval Scope: None` and `TargetTestFiles` contains zero `tests/eval/` files).
  * Unchanged unit test files (`fixtures.js`, `schema_and_validator.test.js`, `staff_cycle_and_partition.test.js`, `stage_parsers_and_subtree.test.js`) carried forward from prior passes with zero open Blockers/Majors (deferred Iteration 2 Nits `TEST-011` and `TEST-013` on untouched `schema_and_validator.test.js` remain honored).
* **Dispatched Auditors**: `sdd_egm_code_auditor_test_rigor` (`compacted: false`), `sdd_egm_code_auditor_test_fidelity` (`compacted: false`, `🟢 PASS`), `sdd_egm_code_auditor_test_maintainability` (`compacted: false`, `🟢 PASS`).
* **Compaction & Clean Full-Audit Tracking**:
  * `CompactedAgents`: `[]`
  * `UnknownCompactionAgents`: `[]`
  * `CleanFullAuditedFiles`: `[]` (both active modified test files—`memory_and_envelope.test.js` and `prompt_assembly_and_hygiene.test.js`—were audited in `delta` mode per `ReadMode`).

### Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :--- | :--- |
| TEST-001 | RESOLVED | Replaced `constraints.length === 0` assertions on `combined.value` (`memory_and_envelope.test.js:687-693`) and `unsealed.value` (`724-730`) with serialized UTF-8 byte shrinkage (`< inputConstraintsBytes`) while retaining `national_intent`, all 16 `objectives_summary` entries, and `payload_utf8 <= MIN_STRATEGIC_BANK_BYTES` checks. |
| TEST-002 | RESOLVED | Added omitted `budgetConfig` (`defaultResult`) and `budgetConfig: {}` (`emptyConfigResult`) assertions in `prompt_assembly_and_hygiene.test.js:269-289`, verifying byte-identical `staticPrefix` to explicit `schemaInPrompt: "omit"` alongside `compactFirst.value.staticPrefix.length > omitResult.value.staticPrefix.length`. |
| TEST-003 | PARTIAL | Added dedicated Step 2 (`memory_and_envelope.test.js:376-410`) and Step 3 (`413-447`) eviction tests with verified UTF-8 byte budgets and order-agnostic assertions, but both fixtures still align their input keys/indices with fallback tie-breakers, allowing defective comparators to pass green (Iteration 5 `TEST-001`, `TEST-002`). |
| TEST-011 | HONORED (REJECTED/DEFERRED) | Prior Iteration 2 Nit on untouched `schema_and_validator.test.js` remains deferred. |
| TEST-013 | HONORED (REJECTED/DEFERRED) | Prior Iteration 2 Nit on untouched `schema_and_validator.test.js` remains deferred. |

---

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🟡 Major | `sdd_egm_code_auditor_test_rigor` | `memory_and_envelope.test.js:413-447` | Step 3 `sector_assessments` fixture aligns with reverse `sector_id` tie-breaker. |
| TEST-002 | 🟡 Major | `sdd_egm_code_auditor_test_rigor` | `memory_and_envelope.test.js:376-410` | Step 2 `estimated_whereabouts` fixture confounds confidence rank and reverse-index tie-break. |

---

## Blocker Findings

None.

---

## Major Findings

### [🟡 Major] TEST-001: Step 3 `sector_assessments` fixture aligns with reverse `sector_id` tie-breaker, masking omitted `strategic_importance` and collapsed threat ranks
* **Location**: `packages/agent-prompts-and-memory/tests/memory_and_envelope.test.js:413-447` (`applyIntelligenceAnalyticalUpdate` — `evicts sector_assessments lexicographically by (threat_level, strategic_importance) across off-diagonal pairs`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```js
        { sector_id: "low_low", threat_level: "low", strategic_importance: "low", assessment: "A".repeat(180) },
        { sector_id: "low_crit", threat_level: "low", strategic_importance: "critical", assessment: "B".repeat(180) },
        { sector_id: "mod_low", threat_level: "moderate", strategic_importance: "low", assessment: "C".repeat(180) },
        { sector_id: "high_low", threat_level: "high", strategic_importance: "low", assessment: "D".repeat(180) }
  ```
* **What's Wrong**:
  1. Per `design.md` §2.3.5 (`G-5`, `INV-4`), Step 3 must evict `sector_assessments` sorted by `(threat_level, strategic_importance)` ascending (`"low" < "moderate" < "high" < "critical"`), then reverse `sector_id` code-point order.
  2. For the only equal-`threat_level` pair (`"low_low"` vs. `"low_crit"`), `"low_low" > "low_crit"` in UTF-16 code-point order (`'l' > 'c'`), so the reverse `sector_id` tie-breaker already evicts `"low_low"` first even when `strategic_importance` is completely ignored.
  3. For `"mod_low"` vs. `"high_low"`, `"mod_low" > "high_low"` (`'m' > 'h'`), so reverse `sector_id` already evicts `"mod_low"` first even when `"moderate"` and `"high"` share the same threat rank; furthermore, neither Step 3 test contrasts `"high"` against `"critical"` on `threat_level`, and the 4 entries are listed in exact eviction order (`[0, 1, 2, 3]`).
  4. **Concrete defective implementation passing 100% of the suite**: A comparator mapping `{ low: 0, moderate: 1, high: 1, critical: 2 }` and omitting `strategic_importance` entirely (falling directly through to reverse `sector_id`) evicts `"low_low"` (`1,150 B`), `"low_crit"` (`900 B`), and `"mod_low"` (`600 B`), leaving `["high_low"]` and passing both lines `285-373` and `413-447` green.
* **Recommended Tests**:
  1. Scramble the fixture input array away from eviction order, assign `sector_id` values strictly ascending along the required eviction order (so reverse `sector_id` opposes every primary and secondary rank step), and cover all four severity ranks (`"low"`, `"moderate"`, `"high"`, `"critical"`):

     | Input Position & `sector_id` | `(threat_level, strategic_importance)` | Required Eviction Order |
     | :--- | :--- | :--- |
     | `[0] p_high_low` | `("high", "low")` | Evicted 4th (after `"moderate"`) |
     | `[1] a_low_low` | `("low", "low")` | Evicted 1st (lowest tuple despite smallest `sector_id`) |
     | `[2] z_critical_low` | `("critical", "low")` | Retained last (highest threat despite largest `sector_id`) |
     | `[3] m_low_critical` | `("low", "critical")` | Evicted 2nd (higher `strategic_importance` than `a_low_low`) |
     | `[4] n_moderate_low` | `("moderate", "low")` | Evicted 3rd (`"moderate"` threat outranks `"low"` regardless of `"critical"` importance) |

  2. Under sequential exact byte caps, assert eviction in order `a_low_low -> m_low_critical -> n_moderate_low -> p_high_low`, retaining `z_critical_low`. Because `"a_low_low" < "m_low_critical" < "n_moderate_low" < "p_high_low" < "z_critical_low"`, omitting `strategic_importance`, swapping/summing tuple components, collapsing adjacent severity ranks, or following array order will immediately fail.

### [🟡 Major] TEST-002: Step 2 `estimated_whereabouts` fixture confounds `"medium" < "high"` and reverse array order with array index and reverse `entity_label`
* **Location**: `packages/agent-prompts-and-memory/tests/memory_and_envelope.test.js:376-410` (`applyIntelligenceAnalyticalUpdate` — `evicts estimated_whereabouts by confidence ascending then reverse array order`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```js
        { entity_label: "high_unit", estimated_region: "West", estimated_hex: null, confidence: "high", rationale: "H".repeat(160) },
        { entity_label: "low_first", estimated_region: "North", estimated_hex: null, confidence: "low", rationale: "A".repeat(160) },
        { entity_label: "medium_unit", estimated_region: "Center", estimated_hex: null, confidence: "medium", rationale: "M".repeat(160) },
        { entity_label: "low_second", estimated_region: "South", estimated_hex: null, confidence: "low", rationale: "B".repeat(160) }
  ```
* **What's Wrong**:
  1. Per `design.md` §2.3.5 (`G-5`, `INV-4`), Step 2 must evict `estimated_whereabouts` sorted by `confidence` ascending (`"low" < "medium" < "high"`), then reverse array order.
  2. **Collapsed `"medium"`/`"high"` rank passes**: Because `high_unit` sits at index `0` and `medium_unit` sits at index `2`, a defective ranker such as `confidence === "low" ? 0 : 1` (or reusing Step 3's `{ low: 0, moderate: 1, high: 2 }` table with fallback `?? 2`) assigns `"medium"` and `"high"` equal rank yet still evicts `medium_unit` before `high_unit` via reverse array order (`2 > 0`) at `maxBytes: 600` (and lines `285-373` contain no `"medium"` entry).
  3. **Wrong tie-breaker (`entity_label` reverse code-point order) passes**: For the tied `"low"` entries, `"low_second" > "low_first"` (`'s' > 'f'`), `"South" > "North"`, and `"B" > "A"`, so breaking equal-confidence ties by reverse `entity_label` (copied from Step 3) instead of reverse array order still evicts `low_second` before `low_first` at `maxBytes: 1_150` (and `"medium_unit" > "high_unit"` aligns the same way).
* **Recommended Tests**:
  1. Place `"medium"` at an earlier array index than `"high"` with a lexicographically smaller `entity_label`, and give the earlier `"low"` entry a lexicographically larger `entity_label` than the later `"low"` entry:

     | Input Position & `entity_label` | `confidence` | Required Eviction Order |
     | :--- | :--- | :--- |
     | `[0] b_medium_unit` | `"medium"` | Evicted 3rd (`"medium" < "high"` despite index `0 < 2` and `"b_medium_unit" < "y_high_unit"`) |
     | `[1] z_low_first` | `"low"` | Evicted 2nd (tied `"low"` at earlier index `1`, despite `"z_low_first" > "a_low_second"`) |
     | `[2] y_high_unit` | `"high"` | Retained last (`"high"` outranks `"medium"` despite later index `2`) |
     | `[3] a_low_second` | `"low"` | Evicted 1st (tied `"low"` at later index `3`, despite smallest `entity_label`) |

  2. Under this layout, collapsing `"medium"`/`"high"` evicts `y_high_unit` (`idx 2`) before `b_medium_unit` (`idx 0`) at `maxBytes: 600`, and breaking `"low"` ties by reverse `entity_label` or forward array order evicts `z_low_first` before `a_low_second` at `maxBytes: 1_150`.

---

### Minor / Nit Findings

None.
