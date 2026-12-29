---
sdd_report_id: CCR-agent_prompts_and_memory
sdd_subsystem_id: agent_prompts_and_memory
sdd_status: OK
sdd_code_verdict: CHANGES_REQUESTED
active_agents:
  - sdd_egm_code_auditor_authenticity#shard-1
  - sdd_egm_code_auditor_authenticity#shard-2
  - sdd_egm_code_auditor_security#shard-1
  - sdd_egm_code_auditor_security#shard-2
  - sdd_egm_code_auditor_runtime_resilience#shard-1
  - sdd_egm_code_auditor_runtime_resilience#shard-2
  - sdd_egm_code_auditor_general#shard-1
  - sdd_egm_code_auditor_general#shard-2
  - sdd_egm_code_auditor_agentic_security#shard-1
  - sdd_egm_code_auditor_agentic_security#shard-2
  - sdd_egm_code_auditor_prompt_governance#shard-1
  - sdd_egm_code_auditor_prompt_governance#shard-2
  - sdd_egm_code_auditor_contract_readability#shard-1
  - sdd_egm_code_auditor_contract_readability#shard-2
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - packages/agent-prompts-and-memory/scripts/lint.mjs
  - packages/agent-prompts-and-memory/src/allowlist_tables.ts
  - packages/agent-prompts-and-memory/src/audit.ts
  - packages/agent-prompts-and-memory/src/hex_grid.ts
  - packages/agent-prompts-and-memory/src/json_schema_validator.ts
  - packages/agent-prompts-and-memory/src/memory.ts
  - packages/agent-prompts-and-memory/src/memory_compaction.ts
  - packages/agent-prompts-and-memory/src/parsers.ts
  - packages/agent-prompts-and-memory/src/prompt_buckets.ts
  - packages/agent-prompts-and-memory/src/prompt_packing.ts
  - packages/agent-prompts-and-memory/src/prompts.ts
  - packages/agent-prompts-and-memory/src/provider_projection.ts
  - packages/agent-prompts-and-memory/src/results.ts
  - packages/agent-prompts-and-memory/src/stage3_validator.ts
  - packages/agent-prompts-and-memory/src/subtree.ts
  - packages/agent-prompts-and-memory/src/topology.ts
iteration: 2
---

# Code Critic Report: `agent_prompts_and_memory` (Iteration 2)

## 1. Executive Summary

* **Verdict**: `CHANGES_REQUESTED` (`sdd_status: OK`)
* **Severity Totals**: **3 `🔴 Blocker`**, **11 `🟡 Major`**, **2 `🟢 Nit`** (16 deduplicated active findings: **14** in-delta/repair-regression/incomplete-fix findings including `CODE-003`'s shared in-delta allowlist bypass and `[EARLIER-ROUND MISS]` memory primitive guards, plus **2** standalone `[EARLIER-ROUND MISS]` findings [`CODE-013`, `CODE-014`]; **0** `[PRE-EXISTING]` findings as all 17 target files are `new_in_cut`).
* **Prior-Audit Remediation Progress**: Out of 30 `ACCEPTED` Iteration 1 findings (`CODE-001`–`CODE-030`), **25 are fully `RESOLVED`** with verified current-code evidence (including `CODE-001`, `CODE-004`–`CODE-012`, `CODE-014`–`CODE-016`, `CODE-018`–`CODE-019`, and all readability/layout/governance items `CODE-021`–`CODE-030`—both `contract_readability` shards and both `prompt_governance` shards passed with zero findings, and `authenticity` confirmed zero test tampering across all 5 modified test files). **5 prior findings remain `PARTIAL`** (`CODE-002`, `CODE-003`, `CODE-013`, `CODE-017`, `CODE-020`) due to one new `RangeError` regression and incomplete primitive/bucket/linter edge coverage.
* **Swarm Execution & Compaction Rollup**: All 14 sharded critic tasks across all 7 lenses (`authenticity`, `security`, `runtime_resilience`, `general`, `agentic_security`, `prompt_governance`, `contract_readability` × `shard-1`, `shard-2`) completed with zero dropouts (`dropped_agents: []`), zero compactions (`CompactedAgents: []`), and zero unknown compaction states (`UnknownCompactionAgents: []`). All **16/16** `ReadMode: "full"` target files are recorded in `CleanFullAuditedFiles` (`packages/agent-prompts-and-memory/src/role_schemas.ts` was audited in `"delta"` mode and is therefore excluded from `CleanFullAuditedFiles`, preserving its Iteration 1 clean mark).
* **Critical Blockers Requiring Immediate Remediation**:
  1. **`CODE-001` (`security / agentic_security / general`)**: `resolveViewingPlayableSide` (`src/subtree.ts:157-177`) guards `isPlainObject(activePowerEntry)` but never validates `activePowerEntry.side_id`; because `audit.ts:107` permits `null`/omitted `PRIMITIVE` fields, a missing/`null` `side_id` silently **inverts** `viewingPlayableSide` to the opposing side, letting opposing-side `CombatReport.own_combat_support_summary` bypass `CINV-2` isolation into prompts.
  2. **`CODE-002` (`runtime_resilience / authenticity / security / general`)**: Regression from Iteration 1 `CODE-002`—`validateSchemaStructure` and `projectSchemaNode` count depth per schema node (up to `32`), whereas `pruneUnreachableDefinitions` (`src/provider_projection.ts:91-115, 691`) calls `cloneJsonValue` enforcing `MAX_JSON_DEPTH = 32` on raw JS container depth, throwing an uncaught top-level `RangeError` on valid depth 16–32 schemas (or 9 nested optional objects, or `{ const: nested31Arrays }`).
  3. **`CODE-003` (`runtime_resilience / authenticity / security`)**: Incomplete closure of Iteration 1 `CODE-003`—`inspectObjectProperties` (`src/audit.ts:107`) unconditionally overrides `isNullable` to `true` for all `PRIMITIVE` properties (leaving 19 primitive nullability declarations in `allowlist_tables.ts` dead), and `applyIntelligenceAnalyticalUpdate` / `applyStrategicMemoryUpdate` (`src/memory.ts`, `src/memory_compaction.ts`) lack primitive string-type and `directive_history[*].theater_directives` array guards, throwing uncaught top-level `TypeError` crashes inside `truncateUtf8ToBytes` / `truncateMutableDirectivesSnapshot` (and producing `priority_score: NaN` on `entity_kind: null` in `syncIntelSightingsFromFowView`).

---

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| `CODE-001` | 🔴 Blocker | `security / agentic_security / general` | `packages/agent-prompts-and-memory/src/subtree.ts:157-177` (`resolveViewingPlayableSide`) | Missing active-power `side_id` inverts `PlayableSide` and bypasses `CombatReport` `CINV-2` isolation |
| `CODE-002` | 🔴 Blocker | `runtime_resilience / authenticity / security / general` | `packages/agent-prompts-and-memory/src/provider_projection.ts:91-115,648-693` (`projectProviderStructuredOutputSchema`, `pruneUnreachableDefinitions`) | `projectProviderStructuredOutputSchema` throws uncaught `RangeError` on valid depth 16-32 schemas |
| `CODE-003` | 🔴 Blocker | `runtime_resilience / authenticity / security` | `packages/agent-prompts-and-memory/src/audit.ts:93-108`, `allowlist_tables.ts:127-871`, `memory.ts:563-1145`, `memory_compaction.ts:432-751` | Bypassed primitive nullability crashes memory updates with uncaught `TypeError` |
| `CODE-004` | 🟡 Major | `security` | `packages/agent-prompts-and-memory/src/audit.ts:783-818,837-879` (`auditTheaterFowSlice`, `auditTheaterSliceCollections`) | Null `theaterSlice.major_power_id` aliases optional-filter sentinel in `auditTheaterFowSlice` |
| `CODE-005` | 🟡 Major | `general` | `packages/agent-prompts-and-memory/src/prompt_packing.ts:465-470` (`packTrailingBuckets`) | `packTrailingBuckets` retains Bucket 3-4 reserves after Bucket 2 drops frontline items |
| `CODE-006` | 🟡 Major | `general` | `packages/agent-prompts-and-memory/src/prompt_packing.ts:346-351` (`sortAndCapStage1Reports`) | `sortAndCapStage1Reports` wipes critical `frontline_assessment` before popping unfittable trailing reports |
| `CODE-007` | 🟡 Major | `general` | `packages/agent-prompts-and-memory/src/memory.ts:1089-1144` (`applyStrategicMemoryUpdate`, `resolveStrategicCompactionMode`) | Empty `strategicNotes` array selects wrong compaction mode and trims notes |
| `CODE-008` | 🟡 Major | `general` | `packages/agent-prompts-and-memory/src/prompt_buckets.ts:1103-1116` (`buildTheaterBuckets`) | `buildTheaterBuckets` excludes air and naval anchors from spotted-enemy proximity sorting |
| `CODE-009` | 🟡 Major | `general` | `packages/agent-prompts-and-memory/src/json_schema_validator.ts:897-912` (`validateNumberConstraints`) | `validateNumberConstraints` accepts `NaN` and `Infinity` on type-less numeric bound schemas |
| `CODE-010` | 🟡 Major | `security / agentic_security` | `packages/agent-prompts-and-memory/scripts/lint.mjs:74-81,256-275` (`isAllowedModuleSpecifier`, `inspectAstNode`) | `lint.mjs` import allowlist permits `../` escapes outside `src` and `dist` |
| `CODE-011` | 🟡 Major | `security / agentic_security / general` | `packages/agent-prompts-and-memory/scripts/lint.mjs:196-311` (`inspectCallOrNewExpression`, `inspectGlobalRootDestructuring`, `inspectAstNode`) | `lint.mjs` AST denylist misses indirect `constructor`, destructuring, `Buffer`, and triple-slash directives |
| `CODE-012` | 🟡 Major | `authenticity` | `packages/agent-prompts-and-memory/scripts/lint.mjs:196-308,342-485` (`scripts/lint.mjs`, `tests/lint_and_hygiene.test.js`) | New AST, symlink, `dist`-scan, and manifest branches in `lint.mjs` lack tests |
| `CODE-013` | 🟡 Major | `security / agentic_security / general` | `packages/agent-prompts-and-memory/src/stage3_validator.ts:1006-1020` (`validateStage3OperationalPlan`) | `[EARLIER-ROUND MISS]` Stage 3 root preconditions fail open on null `capitulated` |
| `CODE-014` | 🟡 Major | `general` | `packages/agent-prompts-and-memory/src/topology.ts:435-446` (`validateCommandTreeNodes`) | `[EARLIER-ROUND MISS]` `validateCommandTreeNodes` accepts invalid `CommandNodeId` keys failing memory sealing |
| `CODE-015` | 🟢 Nit | `security` | `packages/agent-prompts-and-memory/src/stage3_validator.ts:694-698,900-947` (`validateGroundObjective`, `validateSingleNavalMission`) | Stage 3 ground/naval switches lack fail-closed default branches |
| `CODE-016` | 🟢 Nit | `security` | `packages/agent-prompts-and-memory/src/topology.ts:36-47,82-85` (`ALL_ROLE_ARCHETYPES`, `LEGAL_STAGE2_ACTION_CATALOG`) | Exported mutable role and catalog collections back topology authorization |

---

### Prior-Finding Closure

| Prior ID | Disposition | Status | Evidence |
| :--- | :--- | :--- | :--- |
| `Iter1:CODE-001` | `ACCEPTED` | `RESOLVED` | `VALID_HEX_VISIBILITIES = new Set(["unseen", "transient", "persistent"])` enforced in `src/audit.ts:50, 450-456` returning `TAINTED_GROUND_TRUTH_FIELD` (`INVALID_HEX_VISIBILITY`), with regression tests in `tests/prompt_assembly_and_hygiene.test.js`. |
| `Iter1:CODE-002` | `ACCEPTED` | `PARTIAL` | `json_schema_validator.ts:84-88, 171-261, 668-741` (`activeAncestors`/`verifiedMaxDepth` + `const`/`enum`/`default`), `results.ts:733-792` (`cloneJsonValue` cycle/depth/`Object.defineProperty`), and `provider_projection.ts:34-81, 536-582` are fixed, but `cloneJsonValue`'s depth check causes an uncaught `RangeError` at `provider_projection.ts:691` (tracked as Iteration 2 `CODE-002`). |
| `Iter1:CODE-003` | `ACCEPTED` | `PARTIAL` | `allowlist_tables.ts:14-98` (`WeakMap` metadata), `audit.ts:93-105, 165-237, 715-721, 849-858` (non-nullable containers & `viewing_side`), `prompts.ts`, and `stage3_validator.ts` container guards are fixed, but `audit.ts:107` still bypasses primitive nullability, leaving `subtree.ts` (`CODE-001`), `memory.ts` (`CODE-003`), and `auditTheaterFowSlice` (`CODE-004`) exposed. |
| `Iter1:CODE-004` | `ACCEPTED` | `RESOLVED` | `SUPPLY_LEVEL_GOOD_THRESHOLD = 70` and `SUPPLY_LEVEL_MODERATE_THRESHOLD = 30` verified at `src/prompt_buckets.ts:39-42, 384-390` with boundary regression test. |
| `Iter1:CODE-005` | `ACCEPTED` | `RESOLVED` | Post-`JSON.parse` `hasWellFormedStringsDeep(..., MAX_JSON_DEPTH)` verified in `parseRawLlmJsonObject` (`src/parsers.ts:137-145`) and `parseAndCheckEnvelopeInnerJson` (`src/memory.ts:1645-1653`) with escaped lone-surrogate tests across all 4 parsers and `unsealMemoryEnvelope`. |
| `Iter1:CODE-006` | `ACCEPTED` | `RESOLVED` | `validateStage3Context` (`src/stage3_validator.ts:331-339`) calls `auditStage3ContextViews` (`138-184`, checking `isPlainObject`, `auditFowView`/`auditTheaterFowSlice`, and `1..=65_535` map bounds at `153-164`) before `resolveStage3MapBounds` (`187-230`), with regression tests. |
| `Iter1:CODE-007` | `ACCEPTED` | `RESOLVED` | `isActiveNationControlledByMajorPower` (`src/subtree.ts:96-121`) enforces `spawned === true && capitulated === false` on minors (and `capitulated === false` on majors), wired at `src/stage3_validator.ts:500, 800`, with regression tests in `tests/stage_parsers_and_subtree.test.js`. |
| `Iter1:CODE-008` | `ACCEPTED` | `RESOLVED` | `validateFallbackSynthesisInputs` checks `hasWellFormedStringsDeep(strategicBank)` (`src/memory.ts:750-758, 1165`) and `fowView.diplomacy.major_powers[majorPowerId]?.side_id === fowView.viewing_side` (`1184-1199`); `buildCarriedForwardDirectives` calls `validateTheaterDirectivesStructure` (`1221-1227`), with regression tests. |
| `Iter1:CODE-009` | `ACCEPTED` | `RESOLVED` | `makeProjectedSchemaNullable` (`src/provider_projection.ts:193-198`) and `projectPrimitiveOrAnyOfNode` (`513-530`) wrap nullable `enum` in `anyOf`; `guardProjectableSchemaNode` hoists `additionalProperties !== false` (`569-580`); `projectContainerTypeUnionNode` (`411-473, 614-625`) handles nullable arrays/objects, with regression tests. |
| `Iter1:CODE-010` | `ACCEPTED` | `RESOLVED` | Strict JSON equality helpers `areJsonValuesEqual` and `strictJsonCanonicalKey` (`src/results.ts:447-698`) reject `NaN`, `Infinity`, `undefined`, sparse holes, and own `undefined` keys in `const`/`enum`/`uniqueItems` (`src/json_schema_validator.ts:942-975, 1018-1045`), with regression tests. |
| `Iter1:CODE-011` | `ACCEPTED` | `RESOLVED` | Default directives are truncated (`src/memory.ts:932`), `advanceDirectiveHistory` caps history when `active_standing_directives === null` (`1031-1044`), and `"combined"` compaction / `sealMemoryEnvelope` enforces text/count caps and priority-sorted note eviction (`src/memory_compaction.ts:828-905`), with regression tests. |
| `Iter1:CODE-012` | `ACCEPTED` | `RESOLVED` | `evaluateRetryCandidate` (`src/prompt_packing.ts:482-502, 846-859`) checks both `\n${candidateText} <= retryReserveTokens` and `${staticPrefix}\n${bucketsContext}\n${candidateText} <= maxPromptTokens`, with a super-additive newline regression test. |
| `Iter1:CODE-013` | `ACCEPTED` | `PARTIAL` | `renderPackableBucket` omits empty list keys (`src/prompt_packing.ts:361-364`) and unfitting shells are skipped, but `packTrailingBuckets` (`465-470`) only sets `budgetExhaustedByHigherPriority` in `else if`, letting Buckets 3–4 retain items after Bucket 2 drops items (tracked as Iteration 2 `CODE-005`). |
| `Iter1:CODE-014` | `ACCEPTED` | `RESOLVED` | `buildNationalBucketFourSections` (`src/prompt_buckets.ts:668-704`) exposes `secondary_sightings` to all national roles (keeping `intel_analytical` exclusive to `intelligence_office`) and `buildTheaterBucketOne` (`870-873`) includes `own_diplomacy_summary`, with regression tests. |
| `Iter1:CODE-015` | `ACCEPTED` | `RESOLVED` | `prefixErrorDetailPath` (`src/parsers.ts:207-215`) prefixes Stage 2 `TURN_ACTION_SCHEMA` failure paths with `$.strategic_actions[${index}]` in `validateStage2StrategicActions` (`380-391`), with regression test. |
| `Iter1:CODE-016` | `ACCEPTED` | `RESOLVED` | Hand-rolled comment/string scanners replaced with TypeScript's AST parser (`ts.createSourceFile` at `scripts/lint.mjs:10, 323-330, 406-417`), with parser-differential tests in `tests/lint_and_hygiene.test.js`. |
| `Iter1:CODE-017` | `ACCEPTED` | `PARTIAL` | Strict import allowlist and expanded runtime/DOM/network AST checks added in `scripts/lint.mjs`, but `isAllowedModuleSpecifier` (`74-81`) permits `../` escapes (`CODE-010`) and AST checks (`196-311`) miss indirect `.constructor`, nested/assignment/param destructuring, `Buffer`, and triple-slash directives (`CODE-011`). |
| `Iter1:CODE-018` | `ACCEPTED` | `RESOLVED` | `scripts/lint.mjs` fails closed on missing/empty `src/` and compiled-JS `dist/` (`465-476`), rejects symlinks via `fs.lstatSync` (`391-431, 446-455`), normalizes extensions to lowercase (`424`), and includes `.cts` (`17`). |
| `Iter1:CODE-019` | `ACCEPTED` | `RESOLVED` | `validatePackageManifest` (`scripts/lint.mjs:342-388`) asserts plain-object root/`dependencies` and rejects non-empty `optionalDependencies`, `peerDependencies`, `bundledDependencies`, and `bundleDependencies`. |
| `Iter1:CODE-020` | `ACCEPTED` | `PARTIAL` | Side-effect-free exports (`scanSourceForForbiddenUsage`, `validatePackageManifest`, `lintPackage`), `isDirectCliInvocation()` CLI guard (`scripts/lint.mjs:488-515`), and `tests/lint_and_hygiene.test.js` were added, but numerous new AST/symlink/`dist/`/manifest error branches remain untested (tracked as Iteration 2 `CODE-012`). |
| `Iter1:CODE-021` | `ACCEPTED` | `RESOLVED` | `truncateSectorBrief` is private (`src/memory_compaction.ts:448-460`) and reused at `533`; dead `DIGEST_HEX_PATTERN` and `isSafeUint16` removed from `src/results.ts`. |
| `Iter1:CODE-022` | `ACCEPTED` | `RESOLVED` | Shared `filterSubtreeControlledEntities` (`src/prompt_buckets.ts:127-145`), `appendSpottedContacts`/`collectSortedSpottedContacts` (`214-282`), and `runReverseReportCappingPass` (`src/prompt_packing.ts:305-320`) factored and reused. |
| `Iter1:CODE-023` | `ACCEPTED` | `RESOLVED` | All exported functions in `src/results.ts` carry complete JSDoc contracts documenting parameters, return semantics, edge cases, and thrown `RangeError` (`contract_readability#shard-2` `PASS`). |
| `Iter1:CODE-024` | `ACCEPTED` | `RESOLVED` | All exported functions across all 17 audited modules document inputs, preconditions, results, and error codes (`contract_readability#shard-1` and `#shard-2` `PASS`). |
| `Iter1:CODE-025` | `ACCEPTED` | `RESOLVED` | All previously oversized functions across all modules (plus extracted `src/prompt_buckets.ts`) are decomposed into single-screen helpers (`<= 78` lines in `shard-1`, `<= 79` lines in `shard-2`). |
| `Iter1:CODE-026` | `ACCEPTED` | `RESOLVED` | `PATTERN_CACHE` capped at 512 with FIFO eviction (`src/json_schema_validator.ts:78-81, 150-168`), auxiliary keywords validated (`336-472`), and `validateCandidateBoundsAndKeys` enforces depth/cycles/prototype keys on open schemas (`836-894, 1358`). |
| `Iter1:CODE-027` | `ACCEPTED` | `RESOLVED` | Explicit `bank_kind` validation returning `CROSS_FACTION_ISOLATION_VIOLATION` verified across all 4 memory mutation/synthesis entrypoints (`src/memory.ts:321-329, 571-579, 741-749, 767, 1165`) with regression tests. |
| `Iter1:CODE-028` | `ACCEPTED` | `RESOLVED` | Unread `frontlineDistanceHexes` removed from `ResolvedMemoryCompactionConfig` (`src/memory_compaction.ts:54-65`) while retaining safe-integer config validation (`170-183`). |
| `Iter1:CODE-029` | `ACCEPTED` | `RESOLVED` | `resolveCommandSubtree` decomposed into `traceFieldHqToTheaterRoot` and single-screen helpers (`<= 71` lines max in `src/subtree.ts`). |
| `Iter1:CODE-030` | `ACCEPTED` | `RESOLVED` | Shared `measureCodePointUtf8Step` (`src/results.ts:188-203`) reused across `utf8ByteLength` (`214`), `unicodeCodePointLength` (`230`), and `truncateUtf8ToBytes` (`252`). |

---

### [🔴 Blocker] CODE-001: Missing `activePowerEntry.side_id` Validation in `resolveViewingPlayableSide` Inverts `PlayableSide` and Bypasses `CINV-2` `CombatReport` Isolation
* **Location**: `packages/agent-prompts-and-memory/src/subtree.ts:157-177` (`resolveViewingPlayableSide`)
* **Contributing Lenses**: `security / agentic_security / general`
* **Verbatim Evidence**:
  ```ts
    const viewingPlayableSide: PlayableSide =
      activePowerEntry.side_id === view.viewing_side
        ? view.active_side
        : view.active_side === "allies"
          ? "axis"
          : "allies";
  ```
* **What's Wrong**: In Iteration 2 (`CODE-003`), `resolveViewingPlayableSide` was updated to verify `isPlainObject(activePowerEntry)` (`src/subtree.ts:161`), but it never verifies that `activePowerEntry.side_id` (or `view.viewing_side`) is a valid non-empty string identifier. Because `MAJOR_POWER_PUBLIC_NODE` types `side_id` as `PRIMITIVE` (`src/allowlist_tables.ts:134`), `inspectObjectProperties` (`src/audit.ts:93-107`) permits omitted/`undefined` or `null` primitive properties, and `auditDiplomacyView` (`src/audit.ts:308-320`) allows another same-side `active_power` with `side_id: null` or `undefined` when `morale_bps` and `mobilization_bps` are `null`, a tainted `FowView` or `TheaterFowSlice` passes `auditFowView`/`auditTheaterFowSlice`. `activePowerEntry.side_id === view.viewing_side` then evaluates `false` (`null === "allies"` or `undefined === "allies"`) and silently **inverts** `viewingPlayableSide` to the opposing playable side (`"axis"`) instead of failing closed with `TAINTED_GROUND_TRUTH_FIELD` as required by `design.md` §2.3.3. Downstream in `buildRolePrompt` (`src/prompts.ts:295-334, 713-722`), `auditCombatReportLog` (`src/audit.ts:997-1007`) uses that inverted `viewingPlayableSide`, admitting an unredacted opposing-faction `CombatReport.own_combat_support_summary` directly into prompt context (`INV-1` / `CINV-2` violation).
* **How to Fix**: Import `isValidIdentifier` from `./results.js` in `src/subtree.ts` and fail closed with `TAINTED_GROUND_TRUTH_FIELD` in `resolveViewingPlayableSide` whenever `!isValidIdentifier(view.viewing_side)` or `!isValidIdentifier(activePowerEntry.side_id)` before computing `viewingPlayableSide` (and pair with primitive nullability enforcement in `CODE-003`).
* **Tests to Add**: Add negative `CINV-2` tests in `tests/prompt_assembly_and_hygiene.test.js` passing `FowView` and `TheaterFowSlice` inputs where `diplomacy.major_powers[view.active_power].side_id` is omitted, `null`, or malformed (paired with an opposing-side `CombatReport.own_combat_support_summary`), asserting `TAINTED_GROUND_TRUTH_FIELD`.

### [🔴 Blocker] CODE-002: `projectProviderStructuredOutputSchema` Throws Uncaught `RangeError` on Valid Depth 16–32 Schemas (Regression from Iteration 1 `CODE-002`)
* **Location**: `packages/agent-prompts-and-memory/src/provider_projection.ts:91-115, 648-693` (`projectProviderStructuredOutputSchema`, `pruneUnreachableDefinitions`)
* **Contributing Lenses**: `runtime_resilience / authenticity / security / general`
* **Verbatim Evidence**:
  ```ts
    const structureCheck = validateSchemaStructure(schema);
    if (!structureCheck.ok) {
      return structureCheck;
    }
  ...
    const pruned = pruneUnreachableDefinitions(rootProjected.value);
    return okResult(deepFreeze(pruned));
  }
  ```
* **What's Wrong**:
  1. **Schema-node depth vs. raw JS container depth mismatch**: Both `validateSchemaStructure` (`src/json_schema_validator.ts:502-507, 668-741`) and `projectSchemaNode` (`src/provider_projection.ts:390, 551, 585-636`) count depth as `1` per logical schema node (skipping intervening `.properties`, `.oneOf`, `.anyOf`, and `.$defs` containers), so they accept valid closed schemas up to logical depth `MAX_JSON_DEPTH = 32` (and `{ const: nested31Arrays }` passes `inspectEmbeddedJsonValue` at depth `32 <= 32`).
  2. **Uncaught `RangeError` in `pruneUnreachableDefinitions`**: At line 691, `projectProviderStructuredOutputSchema` calls `pruneUnreachableDefinitions(rootProjected.value)`, which unconditionally calls `cloneJsonValue(rootSchema)` (`src/provider_projection.ts:94`) with default `maxDepth = MAX_JSON_DEPTH (32)`. Because Iteration 1 `CODE-002` added raw JS container-depth enforcement to `cloneJsonNode` (`src/results.ts:744-746`), every projected closed object consumes 2 raw container levels (`{ type: "object", properties: { k: ... } }`) and every optional property wrapped in `{ anyOf: [projected, { type: "null" }] }` adds 2 more. Any valid schema with 16 nested required objects (logical depth `17 <= 32`, raw container depth `33`), 9 nested optional objects (logical depth `10 <= 32`, raw container depth `33`), or `{ const: nested31Arrays }` (rewritten to `{ enum: [nested31Arrays] }`, raw container depth `33`) passes `validateSchemaStructure` and `projectSchemaNode` and then crashes `projectProviderStructuredOutputSchema` with an uncaught `RangeError`, violating `design.md` §2.2.3's no-throw `PromptMemoryResult` contract.
* **How to Fix**:
  1. Remove the redundant `cloneJsonValue` re-clone inside `projectProviderStructuredOutputSchema` by pruning unreachable `$defs` directly on the freshly constructed `rootProjected.value` (using `collectReachableDefinitionNames(rootProjected.value)`), or pass an explicit container-depth ceiling matching projected expansion.
  2. Align container-depth enforcement across `validateSchemaStructure`, `projectSchemaNode`, and `pruneUnreachableDefinitions`, returning `singleDetailError("INVALID_CONFIGURATION", ...)` cleanly if a schema exceeds maximum depth so `RangeError` can never escape a public `PromptMemoryResult` entrypoint.
* **Tests to Add**: Add unit tests in `tests/schema_and_validator.test.js` passing (a) a valid 16–17-level nested closed object schema, (b) a 9–10-level nested optional object schema, and (c) `{ const: nested31Arrays }` to `projectProviderStructuredOutputSchema`, asserting deterministic `PromptMemoryResult` returns with zero uncaught `RangeError`.

### [🔴 Blocker] CODE-003: Bypassed Primitive Nullability Metadata and Missing Primitive String/Array Guards Cause Uncaught `TypeError` Crashes in Memory Updates (Incomplete `CODE-003` + `[EARLIER-ROUND MISS]`)
* **Location**: `packages/agent-prompts-and-memory/src/audit.ts:93-108`, `packages/agent-prompts-and-memory/src/allowlist_tables.ts:127-871`, `packages/agent-prompts-and-memory/src/memory.ts:209-235, 563-677, 835-963, 1075-1145`, `packages/agent-prompts-and-memory/src/memory_compaction.ts:432-445, 495-535, 722-751` (`inspectObjectProperties`, `syncIntelSightingsFromFowView`, `applyIntelligenceAnalyticalUpdate`, `applyStrategicMemoryUpdate`, `initializeTruncatedAnalyticalLayer`, `truncateMutableDirectivesSnapshot`)
* **Contributing Lenses**: `runtime_resilience / authenticity / security`
* **Verbatim Evidence**:
  ```ts
  // packages/agent-prompts-and-memory/src/audit.ts:104-108
      continue;
    }

    const childAllowNull = childNode.kind === "primitive" ? true : isNullable;
    const propertyResult = inspectAllowlistValue(
  ```
  ```ts
  // packages/agent-prompts-and-memory/src/memory_compaction.ts:500-506
    return {
      last_analytical_turn: layer.last_analytical_turn,
      strategic_intel_summary: truncateUtf8ToBytes(layer.strategic_intel_summary, maxText),
      estimated_enemy_spare_resources: truncateUtf8ToBytes(
        layer.estimated_enemy_spare_resources,
        maxText
      ),
  ```
* **What's Wrong**:
  1. **Dead primitive nullability declarations in `allowlist_tables.ts`**: `src/allowlist_tables.ts` registers 19 nullable primitive properties in `NULLABLE_PROPERTY_SETS` (including `morale_bps`, `mobilization_bps`, `supply_level`, `parent`, `victor`, `fallback_reason`, `entrenchment`, `ship_count`, `strength_bps`, `unit_type_id`, `theater_command_id`, and `command_node_id`), yet `inspectObjectProperties` (`src/audit.ts:107`) unconditionally overrides `isNullable` to `true` for every `PRIMITIVE` leaf and (`lines 93-105`) silently skips missing/`undefined` non-optional primitives—rendering all 19 primitive nullability declarations dead.
  2. **`[EARLIER-ROUND MISS]` Uncaught `TypeError` crashes in `applyIntelligenceAnalyticalUpdate` and `applyStrategicMemoryUpdate`**: Unlike `sealMemoryEnvelope` (which validates against `INTEL_MEMORY_BANK_SCHEMA`/`STRATEGIC_MEMORY_BANK_SCHEMA`) and `prompts.ts` (which validates string fields explicitly), `applyIntelligenceAnalyticalUpdate` and `applyStrategicMemoryUpdate` rely solely on `auditAgainstAllowlist` + `hasWellFormedStringsDeep` (which returns `true` for non-string primitives). Supplying `null`, `undefined`, or numeric values for any required narrative field (`output.strategic_intel_summary`, `output.sector_briefs[*].threat_summary`, `update.standingDirectives.national_intent`, `update.highCommandDirectives.national_intent`, omitted `fallback_reason: undefined`, `bank.strategic_notes[*].topic`) or a `bank.directive_history` entry with non-array `theater_directives` passes auditing and throws an uncaught top-level `TypeError` inside `truncateUtf8ToBytes` (`src/results.ts:246, 260`) or `truncateMutableDirectivesSnapshot` (`src/memory_compaction.ts:722-751`), violating `design.md` §2.2.3.
  3. **`NaN` priority score on `entity_kind: null`**: Passing `entity_kind: null` on a pre-existing sighting in `syncIntelSightingsFromFowView` bypasses auditing and produces `priority_score: NaN` (`src/memory.ts:209-235`).
* **How to Fix**:
  1. Wire `isNullable` for primitive properties in `src/audit.ts:107` (`const childAllowNull = isNullable;`) and reject `null` or missing/`undefined` values on non-optional, non-nullable primitives (marking genuinely omittable protocol `Option` fields in `OPTIONAL_PROPERTY_SETS` where protocol schemas allow omission).
  2. Add pre-compaction structural/string/array validation in `validateAnalyticalUpdateInputs`, `validateStrategicUpdatePreconditions`, `buildFromStandingDirectivesSnapshot`, `reconcileHighCommandDirectives`, and `syncIntelSightingsFromFowView` (verifying `typeof === "string"` on required narrative/ID/enum fields, `string | null` on `fallback_reason`, and `Array.isArray(snapshot.theater_directives)` on `directive_history` entries without prematurely enforcing `maxLength` before truncation), returning `SCHEMA_VALIDATION_FAILED` on type faults.
* **Tests to Add**: Add negative unit tests in `tests/memory_and_envelope.test.js` covering `null`, `undefined`, and numeric values for required narrative fields across `applyIntelligenceAnalyticalUpdate` and `applyStrategicMemoryUpdate`, malformed `directive_history` entries, and `entity_kind: null` in `syncIntelSightingsFromFowView`, asserting structured `{ ok: false }` results with zero uncaught exceptions or `NaN` scores.

---

### [🟡 Major] CODE-004: Fail-Open Sentinel Aliasing in `auditTheaterFowSlice` Bypasses Subtree Major-Power Checks When `theaterSlice.major_power_id` Is `null`
* **Location**: `packages/agent-prompts-and-memory/src/audit.ts:783-818, 837-879` (`auditTheaterFowSlice`, `auditTheaterSliceCollections`)
* **Contributing Lenses**: `security`
* **Verbatim Evidence**:
  ```ts
    const collectionsCheck = auditTheaterSliceCollections(theaterSlice);
    if (!collectionsCheck.ok) {
      return collectionsCheck;
    }
    return okResult({ viewingPlayableSide: playableSideResult.value });
  ```
* **What's Wrong**: While `auditTheaterFowSlice` validates `theaterSlice.viewing_side` (`src/audit.ts:849-858`), it never validates that `theaterSlice.major_power_id` is a valid non-null identifier string before forwarding it as `requiredMajorPowerId: MajorPowerId | null` to `auditPowerOwnedMap`, `auditNationOwnedMap`, and `auditTaskForceMap` (`src/audit.ts:783-818`). Because `audit.ts:107` allows `null` on `PRIMITIVE` fields and those three helpers treat `requiredMajorPowerId === null` as the sentinel meaning "do not enforce controlling-major-power ownership" (`src/audit.ts:520, 564, 601`), a malformed `TheaterFowSlice` with `major_power_id: null` and same-side allied entities planted inside `subtree_command_nodes`, `subtree_ground_units`, `subtree_port_ships`, `subtree_task_forces` (including nested `ships`), or `subtree_air_wings` silently bypasses all five subtree major-power isolation checks and returns `{ ok: true }` from `auditTheaterFowSlice`. (Current callers `prompts.ts:336` and `stage3_validator.ts:257` subsequently compare `theaterSlice.major_power_id !== targetMajorPowerId`, capping severity at `🟡 Major`.)
* **How to Fix**: Validate `typeof theaterSlice.major_power_id === "string" && isValidIdentifier(theaterSlice.major_power_id)` explicitly in `auditTheaterFowSlice` immediately after the `viewing_side` check, returning `taintedError("$.theater_slice.major_power_id", "INVALID_MAJOR_POWER_ID", ...)` when invalid (and prefer an explicit tagged mode instead of overloading `null` for `requiredMajorPowerId`).
* **Tests to Add**: Add a unit test in `tests/prompt_assembly_and_hygiene.test.js` calling `auditTheaterFowSlice` with `major_power_id: null` and allied-owned subtree entities and asserting `TAINTED_GROUND_TRUTH_FIELD`.

### [🟡 Major] CODE-005: `packTrailingBuckets` Retains Lower-Priority Bucket 3–4 Items After a Higher-Priority Bucket Truncates (Incomplete `CODE-013`)
* **Location**: `packages/agent-prompts-and-memory/src/prompt_packing.ts:465-470` (`packTrailingBuckets`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
      if (packedResult.value.text !== null) {
        assembledParts.push(packedResult.value.text);
        bucketTokenCounts[index] = packedResult.value.tokens;
      } else if (bucket.omittedCount > 0) {
        budgetExhaustedByHigherPriority = true;
      }
  ```
* **What's Wrong**: When Bucket 2 drops engaged frontline units or spotted enemies (`bucket.omittedCount > 0`) to fit within `bucketsMaxCeiling` and its compact omission shell (`BUCKET_2:\n{"omitted_count":2,"truncation_reason":"max_prompt_tokens"}`, ~18 tokens) still fits (`text !== null`), `packTrailingBuckets` enters the `if` branch and skips `else if (bucket.omittedCount > 0)`, leaving `budgetExhaustedByHigherPriority === false`. The loop then packs 100% of Bucket 3 (`supply_summary`, `weather_zones`) and Bucket 4 (`rear_ground_units` rear reserves) into the remaining headroom, yielding a prompt that dropped **all** engaged frontline units while keeping rear reserves and reporting only `truncatedBuckets: ["bucket2"]`, violating `design.md` §2.3.3 and `INV-6`.
* **How to Fix**: Move `if (bucket.omittedCount > 0) { budgetExhaustedByHigherPriority = true; }` outside the `else` branch in `packTrailingBuckets` so any truncated higher-priority bucket drains lower-priority buckets (`bucket3`/`bucket4`) and records them accurately in `truncatedBuckets`.
* **Tests to Add**: Add a tight-budget Stage 3 theater prompt test in `tests/prompt_assembly_and_hygiene.test.js` where Bucket 2 drops an engaged frontline unit and emits a small omission shell while Bucket 4 holds a small rear reserve unit, asserting Bucket 4 rear reserves are omitted rather than retained ahead of Bucket 2.

### [🟡 Major] CODE-006: `sortAndCapStage1Reports` Wipes High-Priority `frontline_assessment` Before Dropping Unfittable Trailing Reports
* **Location**: `packages/agent-prompts-and-memory/src/prompt_packing.ts:346-351` (`sortAndCapStage1Reports`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
    runReverseReportCappingPass(sorted, maxTotalBytes, false);
    runReverseReportCappingPass(sorted, maxTotalBytes, true);

    while (sorted.length > 0 && utf8ByteLength(JSON.stringify(sorted)) > maxTotalBytes) {
      sorted.pop();
    }
  ```
* **What's Wrong**: When two reports `[criticalReport, inactiveReport]` have ~277 bytes of required JSON framing each and a 150-byte `frontline_assessment` (`427` bytes each) under `maxTotalBytes = 550`, `[criticalReport]` alone fits cleanly (`429 <= 550`), whereas two minimal empty-string shells already exceed the budget (`277 + 277 + 3 = 557 > 550`). Because Pass 2 (`allowFrontlineTruncation = true`) runs from `index = 1` down to `0` *before* the `while` loop pops unfittable trailing reports, Pass 2 wipes both `inactiveReport.frontline_assessment` and `criticalReport.frontline_assessment` to `""`, and only afterward does `sorted.pop()` remove `inactiveReport`—returning `[criticalReport]` at 279 bytes with its `frontline_assessment` destroyed despite 271 bytes of unused headroom (`design.md` §2.3.3 violation).
* **How to Fix**: After Pass 1 (`allowFrontlineTruncation = false`), pop trailing reports from `sorted` while the serialized size of `sorted` with empty `frontline_assessment` strings still exceeds `maxTotalBytes`, and only then run Pass 2 (`allowFrontlineTruncation = true`) over the surviving reports.
* **Tests to Add**: Add a unit test in `tests/prompt_assembly_and_hygiene.test.js` calling `sortAndCapStage1Reports([criticalReport, inactiveReport], 4096, 550)` and asserting `criticalReport.frontline_assessment` is preserved intact after `inactiveReport` is dropped.

### [🟡 Major] CODE-007: `applyStrategicMemoryUpdate` Mishandles Empty `strategicNotes: []` Across Notes-Only and Directives-Only Compaction Modes
* **Location**: `packages/agent-prompts-and-memory/src/memory.ts:1058-1068, 1089-1144` (`resolveStrategicCompactionMode`, `applyStrategicMemoryUpdate`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
    const hasDirectivesUpdate =
      update.standingDirectives !== undefined || update.highCommandDirectives !== undefined;
    const hasNotesUpdate =
      update.strategicNotes !== undefined && update.strategicNotes.length > 0;
  ```
* **What's Wrong**:
  1. **Notes-only update with `strategicNotes: []`**: When a strategic role emits 0 notes (`hasDirectivesUpdate === false`, `hasNotesUpdate === false`), `resolveStrategicCompactionMode(false, false)` (`src/memory.ts:1060`) falls into `"combined"` mode instead of `"notes_only"`, causing `compactStrategicMemoryBank` (`src/memory_compaction.ts:872-902`) to truncate `active_standing_directives` and evict `directive_history` **before** `strategic_notes`—violating `design.md` §2.3.5's notes-only preservation rule.
  2. **Directives update with `strategicNotes: []`**: When directives are updated with `strategicNotes: []`, `resolveStrategicCompactionMode(true, false)` selects `"directives_only"` (intended to preserve `strategic_notes` pre-compaction), yet line 1113 checks `if (update.strategicNotes !== undefined)` instead of `hasNotesUpdate`, invoking `mergeUpdatedStrategicNotes` and trimming `strategic_notes` down to `maxStrategicEntries` pre-compaction.
* **How to Fix**: Guard `mergeUpdatedStrategicNotes` at `src/memory.ts:1113` with `if (hasNotesUpdate)` and update `resolveStrategicCompactionMode(false, false)` to return `"notes_only"` so zero-directive updates never enter `"combined"` mode and evict `directive_history` ahead of `strategic_notes`.
* **Tests to Add**: Add unit tests in `tests/memory_and_envelope.test.js` covering (a) `{ turn: 2, strategicNotes: [] }` under a tight `maxStrategicBankBytes` verifying `strategic_notes` evict before `directive_history`, and (b) `{ turn: 2, standingDirectives, strategicNotes: [] }` with `maxStrategicEntries < bank.strategic_notes.length` verifying pre-existing notes stay untouched pre-compaction.

### [🟡 Major] CODE-008: `buildTheaterBuckets` Excludes Air and Naval Subtree Anchors When Sorting `spotted_enemies` by Proximity
* **Location**: `packages/agent-prompts-and-memory/src/prompt_buckets.ts:1103-1116` (`buildTheaterBuckets`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
    const friendlyAnchorCoordinates: HexCoord[] = [
      ...partitionedUnits.anchorCoordinates,
      ...fieldHqSummary.anchorCoordinates
    ];
  ```
* **What's Wrong**: Unlike `buildSingleTheaterAggregate` (`src/prompt_buckets.ts:487-491`) and `collectFriendlyAnchorHexSet` (`src/memory.ts`), `buildTheaterBuckets` builds `friendlyAnchorCoordinates` solely from ground units and Field HQs, omitting `subtree_air_wings`, `subtree_task_forces`, and `subtree_port_ships`. In a naval-only or air-only theater (or mixed theater with fleets/airfields away from land units), `friendlyAnchorCoordinates` is empty or land-only: `findMinimumHexDistance` returns `Infinity` for every contact and `compareSpottedContacts` falls back to `entityId` code-point order, ranking a distant enemy `tf_a` (distance 55) ahead of an adjacent enemy `tf_z` (distance 1 from our fleet) and evicting the immediate threat first under token pressure (`design.md` §2.3.3 violation).
* **How to Fix**: Filter the theater's `subtreeAirWings`, `subtreeTaskForces`, and `subtreePortShips` prior to `collectSortedSpottedContacts`, append their `airfield_hex`, `sea_hex`, and `port_hex` coordinates to `friendlyAnchorCoordinates`, and pass those already-filtered arrays into `buildTheaterBucketThreeSections` (eliminating duplicate filtering as well).
* **Tests to Add**: Add a Stage 1/Stage 3 naval-theater test in `tests/prompt_assembly_and_hygiene.test.js` with zero ground units, one friendly task force at `{ x: 5, y: 5 }`, and two spotted enemy task forces (`tf_z` at `{ x: 5, y: 6 }` and `tf_a` at `{ x: 40, y: 40 }`), asserting `tf_z` ranks ahead of `tf_a`.

### [🟡 Major] CODE-009: `validateNumberConstraints` Accepts `NaN` and `±Infinity` Against Numeric Bound Schemas Without `type`
* **Location**: `packages/agent-prompts-and-memory/src/json_schema_validator.ts:897-912` (`validateNumberConstraints`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
    if (typeof schemaNode.minimum === "number" && candidate < schemaNode.minimum) {
      return candidateFail(path, "MINIMUM_VIOLATION", "Numeric value is smaller than the allowed minimum.");
    }
    if (typeof schemaNode.maximum === "number" && candidate > schemaNode.maximum) {
      return candidateFail(path, "MAXIMUM_VIOLATION", "Numeric value exceeds the allowed maximum.");
    }
    return { ok: true };
  ```
* **What's Wrong**: `validateSchemaStructure` permits Draft 2020-12 schemas containing `minimum`/`maximum` without an explicit `type` keyword (e.g., `{ minimum: 0, maximum: 10 }`). When `validateAgainstJsonSchema({ minimum: 0, maximum: 10 }, Number.NaN)` or `validateAgainstJsonSchema({ minimum: 0 }, Number.POSITIVE_INFINITY)` is called, `validateCandidateNode` dispatches `typeof value === "number"` to `validateNumberConstraints`, where `NaN < 0`, `NaN > 10`, and `Infinity < 0` all evaluate to `false` and return `{ ok: true }`—accepting non-JSON non-finite numbers.
* **How to Fix**: Add `if (!Number.isFinite(candidate)) { return candidateFail(path, "INVALID_NUMBER", "Numeric value must be a finite JSON number."); }` at the entry of `validateNumberConstraints` (and/or reject non-finite numbers during candidate traversal in `validateCandidateBoundsAndKeys`).
* **Tests to Add**: Add negative tests in `tests/schema_and_validator.test.js` asserting `validateAgainstJsonSchema({ minimum: 0, maximum: 10 }, Number.NaN)` and `validateAgainstJsonSchema({ minimum: 0 }, Number.POSITIVE_INFINITY)` return `SCHEMA_VALIDATION_FAILED`.

### [🟡 Major] CODE-010: `scripts/lint.mjs` Import Allowlist Permits `../` Parent Traversal Escaping `src/`/`dist/` and `..` Under `@open-hex/protocol-types/` (Incomplete `CODE-017`)
* **Location**: `packages/agent-prompts-and-memory/scripts/lint.mjs:74-81, 256-275` (`isAllowedModuleSpecifier`, `inspectAstNode`)
* **Contributing Lenses**: `security / agentic_security`
* **Verbatim Evidence**:
  ```js
      specifier.startsWith("./") ||
      specifier.startsWith("../") ||
      specifier === "@open-hex/protocol-types" ||
      specifier.startsWith("@open-hex/protocol-types/")
  ```
* **What's Wrong**:
  1. **Relative parent traversal escape**: `isAllowedModuleSpecifier` accepts any specifier starting with `"./"` or `"../"` without resolving it relative to the scanned file's directory (`src/` or `dist/`). A production file in `src/` can import `"../scripts/lint.mjs"` (pulling `node:fs`, `node:path`, `node:url`, and `typescript` into the browser runtime) or `"./../../../node_modules/..."` and pass `lintPackage()` with zero violations.
  2. **Subpath traversal under `@open-hex/protocol-types/`**: `specifier.startsWith("@open-hex/protocol-types/")` permits `..` segments or backslashes (e.g., `"@open-hex/protocol-types/../../evil.js"`).
  3. **Non-literal specifiers ignored**: `inspectAstNode` (`scripts/lint.mjs:258, 268`) silently skips `ImportDeclaration`/`ExportDeclaration`/`ImportTypeNode` specifiers if they are not plain `StringLiteral` nodes rather than failing closed.
* **How to Fix**: Pass `relativePath` into `isAllowedModuleSpecifier(specifier, relativePath)`: normalize POSIX paths and require resolved relative imports to stay strictly inside the scanned file's root (`src/` for `src/*`, `dist/` for `dist/*`); reject backslashes and `.`/`..`/empty segments under `@open-hex/protocol-types/...`; and fail closed if `moduleSpecifier` or `ImportTypeNode.argument` is non-literal.
* **Tests to Add**: Add negative tests in `tests/lint_and_hygiene.test.js` covering `import "../scripts/lint.mjs"`, `import "./../../other.js"`, and `import "@open-hex/protocol-types/../other"`.

### [🟡 Major] CODE-011: `scripts/lint.mjs` AST Denylist Bypassable via Indirect `.constructor`, Nested/Assignment/Parameter Global Destructuring, Global Aliasing, `Buffer`, and Triple-Slash Directives (Incomplete `CODE-017`)
* **Location**: `packages/agent-prompts-and-memory/scripts/lint.mjs:196-311` (`inspectCallOrNewExpression`, `inspectGlobalRootDestructuring`, `inspectAstNode`)
* **Contributing Lenses**: `security / agentic_security / general`
* **Verbatim Evidence**:
  ```js
  function inspectGlobalRootDestructuring(node, relativePath, violations) {
    if (!ts.isObjectBindingPattern(node.name) || !node.initializer) {
      return;
    }
    if (!isGlobalRootExpression(node.initializer)) {
  ```
* **What's Wrong**: Several JavaScript/TypeScript forms pass `scanSourceForForbiddenUsage` with zero violations despite executing dynamic code or accessing forbidden Node/network APIs (`INV-7`):
  1. **Indirect and tagged-template `.constructor`**: `inspectCallOrNewExpression` (`scripts/lint.mjs:204-211`) only flags `.constructor` when it is the direct callee of `CallExpression`/`NewExpression`, missing `const C = (() => {}).constructor; C("return 1")();`, `(() => {}).constructor.call(null, "return 1")()`, and `` (() => {}).constructor`return 1`() `` (`TaggedTemplateExpression` is never checked).
  2. **Nested, assignment, and parameter-default global-root destructuring**: `inspectGlobalRootDestructuring` only inspects flat top-level `VariableDeclaration` bindings (`scripts/lint.mjs:299-300`), missing `const { navigator: { sendBeacon: send } } = globalThis;`, `let run; ({ eval: run } = globalThis);`, and `function probe({ fetch: net } = globalThis) { return net(url); }`.
  3. **Global-root aliasing & computed bracket keys**: `GLOBAL_ROOT_IDENTIFIERS` (`globalThis`, `window`, `self`, `global`, `navigator`) are not themselves forbidden, so `const host = globalThis; host.fetch(url);` and `globalThis["fe" + "tch"](url)` pass undetected.
  4. **Node-only `Buffer` & triple-slash directives**: `Buffer` is absent from `FORBIDDEN_RUNTIME_IDENTIFIERS` (`scripts/lint.mjs:23-39`) and `sourceFile.typeReferenceDirectives` (`/// <reference types="node" />`) is never inspected by `ts.forEachChild`.
* **How to Fix**: Forbid direct references to `GLOBAL_ROOT_IDENTIFIERS` (`globalThis`, `window`, `self`, `global`, `navigator`) and `Buffer` in this pure-logic package (or recursively inspect nested/assignment/parameter destructuring, all `.constructor` property/bracket accesses, `TaggedTemplateExpression` tags, and non-static bracket accesses on global roots), reject `sourceFile.typeReferenceDirectives`/`referencedFiles` targeting disallowed types/paths, and reject any `setTimeout`/`setInterval` calls (the package is strictly synchronous).
* **Tests to Add**: Add negative tests in `tests/lint_and_hygiene.test.js` covering indirect/tagged-template `.constructor`, nested/assignment/parameter global destructuring, global aliasing (`const host = globalThis`), `Buffer.from(...)`, and `/// <reference types="node" />`.

### [🟡 Major] CODE-012: Newly Added AST-Evasion, Symlink/Filesystem, `dist/`-Scan, and Manifest Error Branches in `scripts/lint.mjs` Lack Unit Test Coverage (Incomplete `CODE-020`)
* **Location**: `packages/agent-prompts-and-memory/scripts/lint.mjs:196-308, 342-485` (`inspectCallOrNewExpression`, `inspectGlobalRootDestructuring`, `inspectAstNode`, `validatePackageManifest`, `collectCodeFiles`, `lintPackage`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```js
  if (directoryStat.isSymbolicLink()) {
    violations.push(`${relativeDirectory}: symbolic links are forbidden`);
    return { exists: true, files: [] };
  }
  ```
* **What's Wrong**: While `tests/lint_and_hygiene.test.js` exercises the baseline Iteration 1 cases, multiple newly-authored fail-closed branches in `scripts/lint.mjs` remain unexecuted by `TargetTestFiles`:
  1. **AST evasion helpers (`136-155, 196-298`)**: `.constructor()`/`["constructor"]()`, string-argument `setTimeout`/`setInterval` (`isStringLikeExpression`), `inspectGlobalRootDestructuring`, `globalThis["fetch"]`, `getBuiltinModule` access, disallowed re-exports (`export * from "node:fs"`), CommonJS `import x = require(...)`, and TypeScript `type T = import("node:fs").X`.
  2. **Filesystem & `dist/`-scan branches (`400-419, 444-482`)**: symlink rejection on `package.json`/`src/`/`dist/`/children, `dist/` containing only `.d.ts` files with zero compiled `.js`/`.mjs`/`.cjs`, forbidden calls inside compiled `dist/*.js`, missing/empty `src/`, and missing/invalid-JSON `package.json`.
  3. **Manifest branches (`344-374`)**: non-object root manifest, extra/wrong-version `dependencies`, and non-empty `optionalDependencies`.
* **How to Fix**: Expand the table-driven suites in `packages/agent-prompts-and-memory/tests/lint_and_hygiene.test.js` to exercise every AST, filesystem/`dist/`/symlink (using a directory junction on Windows if file symlinks require elevation), and manifest violation branch above, alongside clean positive neighbors.
* **Tests to Add**: Add table-driven test cases in `tests/lint_and_hygiene.test.js` covering each item in Points 1–3 above.

### [🟡 Major] CODE-013: `[EARLIER-ROUND MISS]` Stage 3 Root Precondition Truthiness Check Fails Open on `null` or Omitted `powerView.capitulated`
* **Location**: `packages/agent-prompts-and-memory/src/stage3_validator.ts:1006-1020` (`validateStage3OperationalPlan`)
* **Contributing Lenses**: `security / agentic_security / general`
* **Verbatim Evidence**:
  ```ts
    if (
      activeView.victor !== null ||
      activeView.active_power !== context.expectedScope.major_power_id ||
      powerView === undefined ||
      powerView.capitulated
    ) {
  ```
* **What's Wrong**: Unlike `isActiveNationControlledByMajorPower` (`src/subtree.ts:109`), which strictly requires `powerView.capitulated === false`, `validateStage3OperationalPlan` checks `powerView.capitulated` via truthiness (`src/stage3_validator.ts:1014`). Because `auditAgainstAllowlist` allows omitted (`undefined`) or `null` values on `PRIMITIVE` fields (`src/allowlist_tables.ts:131`, `src/audit.ts:93-107`), a malformed `FowView` or `TheaterFowSlice` omitting `diplomacy.major_powers[majorPowerId].capitulated` or setting it to `null` passes root preconditions. For an empty `TheaterPlanBundle` (`{ operational: null, air: null, naval: null }`) or an `OperationalPlan` containing `relocate_field_hq` objectives (which do not call `isActiveNationControlledByMajorPower`), `validateStage3OperationalPlan` returns `{ ok: true }` instead of failing closed with `SUBTREE_OWNERSHIP_VIOLATION`.
* **How to Fix**: Replace `powerView.capitulated` with `powerView.capitulated !== false` (and verify `isPlainObject(powerView)` if called directly) at `src/stage3_validator.ts:1014`.
* **Tests to Add**: Add negative tests in `tests/stage_parsers_and_subtree.test.js` passing empty Stage 3 plans and `relocate_field_hq` plans with `powerView.capitulated` set to `null` and `undefined`, asserting `SUBTREE_OWNERSHIP_VIOLATION`.

### [🟡 Major] CODE-014: `[EARLIER-ROUND MISS]` `validateCommandTreeNodes` Accepts Invalid `CommandNodeId` Keys That Fail Downstream Memory Sealing
* **Location**: `packages/agent-prompts-and-memory/src/topology.ts:435-446` (`validateCommandTreeNodes`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
    const commandNodeIds = Object.keys(commandTree);
    for (let index = 0; index < commandNodeIds.length; index += 1) {
      if (isPrototypePollutingKey(commandNodeIds[index]!)) {
        return singleDetailError(
          "UNKNOWN_ROLE_OR_POWER",
  ```
* **What's Wrong**: Unlike `majorPowerId`, `stage_id`, `side_id`, `national_high_command`, and `roleId`—all validated via `isValidIdentifier` (`^[a-z][a-z0-9_-]{0,63}$`, matching `RoleTopology.schema.json`'s `command_tree.propertyNames`)—`validateCommandTreeNodes` checks only `isPrototypePollutingKey`. Passing a `RoleTopology` with a non-identifier `command_tree` key such as `"Theater_1"`, `""`, or `"\uD800"` passes `resolveStaffCyclePlan`, `validatePowerRoleTopology`, `synthesizeFallbackStandingDirectives`, and `applyStrategicMemoryUpdate`, only to fail downstream in `sealMemoryEnvelope` with `SCHEMA_VALIDATION_FAILED` (or `INVALID_JSON` on lone surrogates).
* **How to Fix**: Change `src/topology.ts:437` to `if (isPrototypePollutingKey(commandNodeIds[index]!) || !isValidIdentifier(commandNodeIds[index]!))` (mirroring `validateSingleRoleBinding` at line 577).
* **Tests to Add**: Add negative tests in `tests/staff_cycle_and_partition.test.js` with `command_tree` keys `"Theater_1"` and `""` asserting `UNKNOWN_ROLE_OR_POWER`.

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| `CODE-015` | `packages/agent-prompts-and-memory/src/stage3_validator.ts:694-698, 900-947` (`validateGroundObjective`, `validateSingleNavalMission`) | `validateGroundObjective` falls through to `okResult(undefined)` on unrecognized `objective.kind`, and `validateSingleNavalMission` lacks a fail-closed `default:` branch on the exported `validateStage3OperationalPlan` path. (`security`) | Return `okResult(undefined)` inside the `relocate_field_hq` branch and return `subtreeViolation(...)` as the fallthrough / `default:` branch in both functions. |
| `CODE-016` | `packages/agent-prompts-and-memory/src/topology.ts:36-47, 82-85` (`ALL_ROLE_ARCHETYPES`, `NATIONAL_ROLE_ARCHETYPES`, `LEGAL_STAGE2_ACTION_CATALOG`) | Exported as mutable runtime `Array`/`Set` instances (unlike `deepFreeze`d `DEFAULT_STAGE2_ACTION_PARTITION`) while also serving as the internal authorization source of truth for Stage 2 partition and topology validation. (`security`) | `Object.freeze(...)` `ALL_ROLE_ARCHETYPES` and keep private unexported `Set` copies for internal authorization checks. |

---

## 3. Recommended Action Plan

1. **Phase 1 — Resolve All 3 `🔴 Blocker` Findings First (Security & Crash Safety)**:
   * **`CODE-001` (`src/subtree.ts`)**: Enforce `isValidIdentifier(view.viewing_side)` and `isValidIdentifier(activePowerEntry.side_id)` in `resolveViewingPlayableSide`, failing closed with `TAINTED_GROUND_TRUTH_FIELD`.
   * **`CODE-002` (`src/provider_projection.ts`, `src/json_schema_validator.ts`)**: Eliminate the redundant `cloneJsonValue` depth-32 throw in `projectProviderStructuredOutputSchema` (prune `$defs` directly on freshly projected nodes and align depth checks to return `INVALID_CONFIGURATION` cleanly rather than throwing `RangeError`).
   * **`CODE-003` (`src/audit.ts`, `src/allowlist_tables.ts`, `src/memory.ts`, `src/memory_compaction.ts`)**: Wire `isNullable` for primitive properties in `inspectObjectProperties` (`audit.ts:107`), mark genuinely omittable protocol `Option` fields in `OPTIONAL_PROPERTY_SETS`, and add pre-compaction string/enum/`theater_directives`-array guards across `applyIntelligenceAnalyticalUpdate`, `applyStrategicMemoryUpdate`, and `syncIntelSightingsFromFowView`.
2. **Phase 2 — Fix Core Correctness, Isolation & Parity `🟡 Major` Findings (`src/`)**:
   * **`CODE-004` (`src/audit.ts`)**: Validate `isValidIdentifier(theaterSlice.major_power_id)` in `auditTheaterFowSlice` before calling `auditTheaterSliceCollections`.
   * **`CODE-005` & `CODE-006` (`src/prompt_packing.ts`)**: Set `budgetExhaustedByHigherPriority = true` unconditionally whenever `bucket.omittedCount > 0` in `packTrailingBuckets`, and drop unfittable trailing Stage 1 reports before Pass 2 truncates higher-priority `frontline_assessment` fields in `sortAndCapStage1Reports`.
   * **`CODE-007` & `CODE-008` (`src/memory.ts`, `src/prompt_buckets.ts`)**: Guard `mergeUpdatedStrategicNotes` with `hasNotesUpdate` and map `(false, false)` to `"notes_only"` in `applyStrategicMemoryUpdate`; include `subtree_air_wings`, `subtree_task_forces`, and `subtree_port_ships` in `friendlyAnchorCoordinates` in `buildTheaterBuckets`.
   * **`CODE-009`, `CODE-013`, `CODE-014` (`src/json_schema_validator.ts`, `src/stage3_validator.ts`, `src/topology.ts`)**: Reject non-finite numbers in `validateNumberConstraints`, change `powerView.capitulated` to `powerView.capitulated !== false` in `validateStage3OperationalPlan`, and validate `isValidIdentifier` on `command_tree` keys in `validateCommandTreeNodes`.
3. **Phase 3 — Harden `scripts/lint.mjs` & Complete `INV-7` Test Coverage**:
   * **`CODE-010`, `CODE-011`, `CODE-012`**: Constrain relative import specifiers to stay within `src/` or `dist/`, reject `..`/backslashes under `@open-hex/protocol-types/` and non-literal specifiers, forbid global-root references/aliasing/`Buffer`/indirect `.constructor`/nested-assignment-param destructuring/triple-slash directives, and expand `tests/lint_and_hygiene.test.js` to cover every AST, symlink/`dist/`, and manifest branch.
4. **Phase 4 — Quick Defense-in-Depth Nits & Verification**:
   * Apply `CODE-015` (fail-closed `default:` branches in `stage3_validator.ts`) and `CODE-016` (freeze/isolate `ALL_ROLE_ARCHETYPES`/`LEGAL_STAGE2_ACTION_CATALOG` in `topology.ts`).
   * Re-run `pnpm --filter @open-hex/agent-prompts-and-memory build`, `pnpm --filter @open-hex/agent-prompts-and-memory test`, and `pnpm --filter @open-hex/agent-prompts-and-memory lint`, then request Iteration 3 re-audit.
