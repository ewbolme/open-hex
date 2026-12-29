---
sdd_report_id: CCR-agent_prompts_and_memory
sdd_subsystem_id: agent_prompts_and_memory
sdd_status: OK
sdd_code_verdict: APPROVED
active_agents:
  - sdd_egm_code_auditor_authenticity
  - sdd_egm_code_auditor_security
  - sdd_egm_code_auditor_runtime_resilience
  - sdd_egm_code_auditor_general
  - sdd_egm_code_auditor_agentic_security
  - sdd_egm_code_auditor_prompt_governance
  - sdd_egm_code_auditor_contract_readability
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - packages/agent-prompts-and-memory/scripts/lint.mjs
  - packages/agent-prompts-and-memory/src/memory_validation.ts
iteration: 3
---

# Code Critic Report: `agent_prompts_and_memory` (Iteration 3)

## 1. Executive Summary

* **Verdict**: `APPROVED` (`sdd_status: OK`)
* **Severity Totals**: **0 `🔴 Blocker`**, **5 `🟡 Major`**, **4 `🟢 Nit`** (9 deduplicated active findings: **9** in-delta/repair follow-up findings, **0** `[EARLIER-ROUND MISS]` findings, and **0** `[PRE-EXISTING]` findings as all 13 target files are `new_in_cut`).
* **Prior-Audit Remediation Progress**: Out of 16 `ACCEPTED` Iteration 2 findings (`Iter2:CODE-001`–`Iter2:CODE-016`), **13 are `RESOLVED`** with verified current-code evidence across all applicable lenses—including **all 3 Iteration 2 `🔴 Blocker` findings** (`Iter2:CODE-001` in `src/subtree.ts`, `Iter2:CODE-002` in `src/provider_projection.ts`, and `Iter2:CODE-003` across `src/allowlist_tables.ts`, `src/audit.ts`, `src/memory_validation.ts`, `src/memory.ts`, and `src/memory_compaction.ts`), plus `Iter2:CODE-004`–`Iter2:CODE-008`, `Iter2:CODE-012`–`Iter2:CODE-016`. Zero test tampering was found across all 6 modified test files in `TestDiff` (`step5_iter2_test_additions.diff`), and both `contract_readability` (`PASS`) and `prompt_governance` (`FAST_PASS`) passed with zero findings. **3 prior `🟡 Major` findings remain `PARTIAL`** (`Iter2:CODE-009`, `Iter2:CODE-010`, `Iter2:CODE-011`) and are retained as `🟡 Major` items (`CODE-001`–`CODE-003`), alongside **2 `🟡 Major` test-reachability/coverage findings** (`CODE-004`, `CODE-005`) where stricter `auditAgainstAllowlist` primitive null/undefined checks short-circuit several new Iteration 3 regression inputs before they exercise the newly added downstream guards.
* **Swarm Execution & Compaction Rollup**: All 7 unsharded critic lenses (`authenticity`, `security`, `runtime_resilience`, `general`, `agentic_security`, `prompt_governance`, `contract_readability`) completed cleanly with zero dropouts (`dropped_agents: []`), zero compactions (`CompactedAgents: []`), and zero unknown compaction states (`UnknownCompactionAgents: []`). Both `ReadMode: "full"` target files (`packages/agent-prompts-and-memory/scripts/lint.mjs` and `packages/agent-prompts-and-memory/src/memory_validation.ts`) are recorded in `CleanFullAuditedFiles` (the remaining 11 `"delta"` files preserve their Iteration 2 clean marks with zero compactions or dropouts).

---

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| `CODE-001` | 🟡 Major | `authenticity / security / agentic_security / general` | `packages/agent-prompts-and-memory/scripts/lint.mjs:170-176,320-365,446-475` (`inspectGlobalRootDestructuring`, `inspectNestedObjectAssignmentPattern`, `inspectAstNode`, `extractStaticStringKey`) | Linter misses constructor assignment destructuring and static string concatenation |
| `CODE-002` | 🟡 Major | `agentic_security` | `packages/agent-prompts-and-memory/scripts/lint.mjs:99-143` (`isAllowedRelativeSpecifier`, `isAllowedModuleSpecifier`) | Linter relative allowlist permits percent-encoded dot-segment path traversal |
| `CODE-003` | 🟡 Major | `general` | `packages/agent-prompts-and-memory/src/json_schema_validator.ts:836-845,897-905` (`validateCandidateBoundsAndKeys`, `validateNumberConstraints`) | Non-finite numbers inside open objects or arrays pass schema validation |
| `CODE-004` | 🟡 Major | `authenticity` | `packages/agent-prompts-and-memory/src/memory_validation.ts:90-443`, `packages/agent-prompts-and-memory/src/memory.ts:906-914` (`validateSightingsEntriesStructure`, `validateAnalyticalPayloadStructure`, `validateTheaterDirectivesStructure`, `validateStandingDirectivesSnapshotStructure`, `validateStrategicNotesStructure`, `reconcileHighCommandDirectives`) | Memory validation branches lack tests due to allowlist short-circuiting |
| `CODE-005` | 🟡 Major | `authenticity` | `packages/agent-prompts-and-memory/src/stage3_validator.ts:1019-1024`, `src/subtree.ts:182-190`, `src/audit.ts:877-886` (`validateStage3OperationalPlan`, `resolveViewingPlayableSide`, `auditTheaterFowSlice`) | Downstream subtree, slice, and capitulation guards are unreached by tests |
| `CODE-006` | 🟢 Nit | `runtime_resilience` | `packages/agent-prompts-and-memory/src/memory_validation.ts:263-271` (`validateAnalyticalPayloadStructure`) | Exported validateAnalyticalPayloadStructure lacks top-level plain-object guard |
| `CODE-007` | 🟢 Nit | `security` | `packages/agent-prompts-and-memory/src/audit.ts:244-253` (`inspectAllowlistValue`) | Allowlist primitive check admits non-JSON JS types like bigint |
| `CODE-008` | 🟢 Nit | `authenticity` | `packages/agent-prompts-and-memory/tests/schema_and_validator.test.js:1126-1133` (`Step 5.3 Iteration 2 regressions`) | Conditional assertion weakens 31-level const projection regression test |
| `CODE-009` | 🟢 Nit | `authenticity` | `packages/agent-prompts-and-memory/src/topology.ts:36-53,87-96` (`ALL_ROLE_ARCHETYPES`, `NATIONAL_ROLE_ARCHETYPES`, `LEGAL_STAGE2_ACTION_CATALOG`) | Topology role-array freeze and set isolation lack direct unit tests |

---

### Prior-Finding Closure

| Prior ID | Disposition | Status | Evidence |
| :--- | :--- | :--- | :--- |
| `Iter2:CODE-001` | `ACCEPTED` | `RESOLVED` | `resolveViewingPlayableSide` (`src/subtree.ts:138-146,182-190`) enforces `isValidIdentifier(view.viewing_side)` (`INVALID_VIEWING_SIDE`) and `isValidIdentifier(activePowerEntry.side_id)` (`INVALID_ACTIVE_POWER_SIDE`), failing closed with `TAINTED_GROUND_TRUTH_FIELD`. (Downstream non-null invalid-string test reachability is tracked separately as Iteration 3 `CODE-005`.) |
| `Iter2:CODE-002` | `ACCEPTED` | `RESOLVED` | `projectProviderStructuredOutputSchema` (`src/provider_projection.ts:685-731`) invokes `pruneUnreachableDefinitionsInPlace(rootProjected.value)` (`84-107`, called at `729`) without re-running depth-32 `cloneJsonValue`, preserving defensive cloning in `pruneUnreachableDefinitions` (`117-122`) for direct callers, while `cloneEmbeddedProjectionValue` (`483-498`, called at `510,517,523`) catches `RangeError` and returns `INVALID_CONFIGURATION` (`SCHEMA_DEPTH_EXCEEDED`). |
| `Iter2:CODE-003` | `ACCEPTED` | `RESOLVED` | `src/allowlist_tables.ts:14-104` tracks nullable and optional keys out-of-band in `WeakMap`s while preserving canonical `getProtocolInputAllowlistTables()` shape (`908-912`); `inspectObjectProperties` (`src/audit.ts:96-119`) and `inspectAllowlistValue` (`237-242`) enforce required/nullable semantics uniformly on `PRIMITIVE` fields; pre-compaction structural/enum/type validators in `src/memory_validation.ts:1-443` are wired across `src/memory.ts:297,613,751-778,825,872,906-918,1240` and re-exported at `src/memory_compaction.ts:25,255`. (Non-null wrong-type/enum test coverage for `src/memory_validation.ts` is tracked separately as Iteration 3 `CODE-004`.) |
| `Iter2:CODE-004` | `ACCEPTED` | `RESOLVED` | `auditTheaterFowSlice` (`src/audit.ts:877-886`) explicitly validates `isValidIdentifier(theaterSlice.major_power_id)` (`INVALID_MAJOR_POWER_ID`), and tagged `EntityOwnershipScope` / `SIDE_ONLY_SCOPE` (`53-58`) replaces nullable power sentinels across `auditNationOwnedMap` (`501-537`), `auditTaskForceMap` (`540-587`), `auditPowerOwnedMap` (`590-624`), `auditFriendlyFowCollections` (`651-706`), and `auditTheaterSliceCollections` (`773-844`). (Non-null malformed-ID test reachability is tracked in `CODE-005`.) |
| `Iter2:CODE-005` | `ACCEPTED` | `RESOLVED` | `packTrailingBuckets` (`src/prompt_packing.ts:480-486`) unconditionally sets `budgetExhaustedByHigherPriority = true` whenever `bucket.omittedCount > 0`, verified by `tests/prompt_assembly_and_hygiene.test.js:1858-1894`. |
| `Iter2:CODE-006` | `ACCEPTED` | `RESOLVED` | `sortAndCapStage1Reports` (`src/prompt_packing.ts:340-369`) uses `measureReportsWithoutFrontlineBytes` (`323-326`) to pop unfittable trailing reports (`355-360`) after Pass 1 before running frontline truncation Pass 2 (`362`), verified by `tests/prompt_assembly_and_hygiene.test.js:1897-1959`. |
| `Iter2:CODE-007` | `ACCEPTED` | `RESOLVED` | `resolveStrategicCompactionMode` (`src/memory.ts:1069-1080`) returns `"notes_only"` when `!hasDirectivesUpdate` (`1079`), and `applyStrategicMemoryUpdate` (`1110-1111,1132-1143`) guards `mergeUpdatedStrategicNotes` with `if (hasNotesUpdate)`, verified by `tests/memory_and_envelope.test.js:1454-1544`. |
| `Iter2:CODE-008` | `ACCEPTED` | `RESOLVED` | `collectSubtreeAirAndNavalAssets` (`src/prompt_buckets.ts:980-1023`) gathers subtree air wings, task forces, port ships, and their anchor coordinates, and `buildTheaterBuckets` (`1123-1142`) merges those anchors into `friendlyAnchorCoordinates` ahead of `collectSortedSpottedContacts`, verified by `tests/prompt_assembly_and_hygiene.test.js:1962-2016`. |
| `Iter2:CODE-009` | `ACCEPTED` | `PARTIAL` | `validateNumberConstraints` (`src/json_schema_validator.ts:897-904`) rejects `!Number.isFinite(candidate)` at leaf checks (tested at `tests/schema_and_validator.test.js:1143-1157`), but `validateCandidateBoundsAndKeys` (`836-845`) still allows `NaN`/`±Infinity` nested inside open objects/arrays (retained as Iteration 3 `CODE-003`). |
| `Iter2:CODE-010` | `ACCEPTED` | `PARTIAL` | `isAllowedRelativeSpecifier`, `isAllowedModuleSpecifier`, and `inspectModuleReferenceNode` (`scripts/lint.mjs:82-143,368-397`) enforce root-bounded POSIX relative specifiers, reject `\`/`\0`/`.`/`..`/empty segments under `@open-hex/protocol-types/...`, and fail closed on non-literal specifiers (tested at `tests/lint_and_hygiene.test.js:302-328`), but permit WHATWG URL percent-encoded dot-segments (`%2e%2e`) that escape `src/`/`dist/` in Node ESM (retained as Iteration 3 `CODE-002`). |
| `Iter2:CODE-011` | `ACCEPTED` | `PARTIAL` | `scripts/lint.mjs:23-47,291-365,400-478` forbids `Buffer`/global-root/timer identifiers, `.constructor`/`["constructor"]` accesses, `BindingElement` constructor destructuring, global-root destructuring, and triple-slash directives, but misses assignment/`for..of` destructuring of `constructor` on non-global expressions and static `+` string concatenation in `extractStaticStringKey` (retained as Iteration 3 `CODE-001`). |
| `Iter2:CODE-012` | `ACCEPTED` | `RESOLVED` | `tests/lint_and_hygiene.test.js:409-558` adds table-driven AST, `dist/`-only-declarations/eval, missing/empty `src/`, manifest, and real directory-junction/symlink branch coverage alongside side-effect-free exports guarded by `isDirectCliInvocation()` (`scripts/lint.mjs:656-683`). |
| `Iter2:CODE-013` | `ACCEPTED` | `RESOLVED` | `validateStage3OperationalPlan` (`src/stage3_validator.ts:1019-1029`) enforces `!isPlainObject(powerView) || powerView.capitulated !== false`. (Non-null falsy-primitive test reachability is tracked separately in Iteration 3 `CODE-005`.) |
| `Iter2:CODE-014` | `ACCEPTED` | `RESOLVED` | `validateCommandTreeKeysAndRoot` (`src/topology.ts:442-478`, called at `485`) enforces `isPrototypePollutingKey(...) || !isValidIdentifier(...)` on every `command_tree` key, verified by `tests/staff_cycle_and_partition.test.js:357-382`. |
| `Iter2:CODE-015` | `ACCEPTED` | `RESOLVED` | `validateGroundObjective` (`src/stage3_validator.ts:695-702`) and `validateSingleNavalMission` (`950-955`) both fail closed with `subtreeViolation(...)` on unrecognized `kind` values. |
| `Iter2:CODE-016` | `ACCEPTED` | `RESOLVED` | `ALL_ROLE_ARCHETYPES` (`src/topology.ts:36-41`) is frozen via `Object.freeze`, and internal authorization checks (`115,187,614,632`) read unexported `INTERNAL_NATIONAL_ROLE_ARCHETYPES` (`44-48`) and `INTERNAL_LEGAL_STAGE2_ACTION_CATALOG` (`87-91`). (Mutation-isolation unit test suggestion tracked as `CODE-009`.) |

---

### [🟡 Major] CODE-001: INV-7 Static Linter Misses Assignment Destructuring of `constructor` and Static String Concatenation in Computed Keys (Incomplete `Iter2:CODE-011`)
* **Location**: `packages/agent-prompts-and-memory/scripts/lint.mjs:170-176, 320-365, 446-475` (`extractStaticStringKey`, `inspectNestedObjectAssignmentPattern`, `inspectGlobalRootDestructuring`, `inspectAstNode`)
* **Contributing Lenses**: `authenticity / security / agentic_security / general`
* **Verbatim Evidence**:
  ```js
  if (
    ts.isBinaryExpression(node) &&
    node.operatorToken.kind === ts.SyntaxKind.EqualsToken &&
    isGlobalRootExpression(node.right)
  ) {
    const target = unwrapExpression(node.left);
  ```
  ```js
  } else if (ts.isBindingElement(node)) {
    if (extractBindingPropertyKey(node.propertyName, node.name) === "constructor") {
      violations.push(`${relativePath}: forbidden constructor destructuring detected`);
    }
  }
  ```
* **What's Wrong**:
  1. **Assignment and loop destructuring of `constructor` on non-global expressions**: `scripts/lint.mjs` blocks `.constructor`, `["constructor"]`, and declaration/parameter `BindingElement` destructuring (`const { constructor: C } = () => {}`), and inspects assignment destructuring in `inspectGlobalRootDestructuring` (`lines 355-364`) only when `isGlobalRootExpression(node.right)` is `true`—while `inspectNestedObjectAssignmentPattern` (`lines 320-342`) only checks `FORBIDDEN_RUNTIME_IDENTIFIERS` (which omits `"constructor"`) and does not recurse into `ArrayLiteralExpression` or nested default-value assignments. Because TypeScript parses assignment destructuring as an `ObjectLiteralExpression` (`PropertyAssignment` / `ShorthandPropertyAssignment`) rather than a `BindingElement`, all of the following return zero violations from `scanSourceForForbiddenUsage` while acquiring the `Function` constructor at runtime (violating `INV-7`):
     | Technique / Input | Example / Outcome |
     | :--- | :--- |
     | Renamed object assignment | `let fn; ({ constructor: fn } = () => {}); fn("return process.getBuiltinModule('node:fs')")();` -> `0` violations |
     | Computed-key assignment | `let fn; ({ ["constructor"]: fn } = () => {});` -> `0` violations |
     | Shorthand assignment | `let constructor; ({ constructor } = () => {});` -> `0` violations |
     | Array-nested assignment | `let fn; ([{ constructor: fn }] = [() => {}]);` -> `0` violations |
     | `for..of` target destructuring | `let fn; for ({ constructor: fn } of [() => {}]) {}` -> `0` violations |
  2. **Unfolded static string concatenation in computed keys**: `extractStaticStringKey` (`scripts/lint.mjs:170-176`) handles only string literals and no-substitution templates, so `(() => {})["con" + "structor"]("return process")()` and `const { ["con" + "structor"]: fn } = () => {}` also pass with zero violations.
  3. **Untested Iteration 3 branches**: The newly added `referencedFiles` (`/// <reference path="..." />`, `lines 436-442`) and `BindingElement` `"constructor"` (`lines 464-468`) checks currently have no unit tests in `tests/lint_and_hygiene.test.js`.
* **How to Fix**:
  1. Add a recursive assignment-target inspector invoked on the LHS of every `=` `BinaryExpression` (regardless of `node.right`) and every `ForOfStatement`/`ForInStatement` whose `initializer` is not a `VariableDeclarationList`, recursing through `unwrapExpression`, `ObjectLiteralExpression` (`PropertyAssignment`, `ShorthandPropertyAssignment`, `SpreadAssignment`), `ArrayLiteralExpression`, and nested default-value `BinaryExpression` targets, flagging `"constructor"` and `"getBuiltinModule"` keys via `extractBindingPropertyKey` (and also checking `"getBuiltinModule"` in `ts.isBindingElement`).
  2. Extend `extractStaticStringKey` (`scripts/lint.mjs:170-176`) to statically fold `BinaryExpression` (`+`) of static string expressions and static `TemplateExpression` spans whose interpolated expressions resolve to static strings.
* **Tests to Add**: Add negative cases in `packages/agent-prompts-and-memory/tests/lint_and_hygiene.test.js` covering `({ constructor: fn } = () => {})`, `({ ["constructor"]: fn } = () => {})`, `({ constructor } = () => {})`, `([{ constructor: fn }] = [() => {}])`, `for ({ constructor: fn } of [() => {}]) {}`, `(() => {})["con" + "structor"]`, `const { constructor: C } = () => {}`, `(() => {})["constructor"]`, and `/// <reference path="../outside.ts" />`.

### [🟡 Major] CODE-002: INV-7 Relative Module Allowlist Permits WHATWG URL Percent-Encoded Dot-Segment Traversal (Incomplete `Iter2:CODE-010`)
* **Location**: `packages/agent-prompts-and-memory/scripts/lint.mjs:99-143` (`isAllowedRelativeSpecifier`, `isAllowedModuleSpecifier`)
* **Contributing Lenses**: `agentic_security`
* **Verbatim Evidence**:
  ```js
    if (segment === "..") {
      if (currentSegments.length <= minimumDepth) {
        return false;
      }
      currentSegments.pop();
  ```
* **What's Wrong**: `isAllowedRelativeSpecifier` splits raw `/` path segments and compares literal `.` and `..`, while `isAllowedModuleSpecifier` (`lines 120-127`) rejects only backslashes (`\`) and NUL bytes (`\0`). Under Node.js ESM (`>=22 LTS`), relative specifiers are resolved with WHATWG URL semantics, where case-insensitive `%2e` normalizes to `.` and `.%2e`, `%2e.`, and `%2e%2e` normalize to `..`. Consequently, `import "./%2e%2e/scripts/lint.mjs"`, `import "./%2e%2e/package.json"`, `import "./sub/%2e%2e/%2e%2e/scripts/lint.mjs"`, and `@open-hex/protocol-types/%2e%2e/...` pass `isAllowedModuleSpecifier` with zero violations while escaping `src/`/`dist/` at runtime.
* **How to Fix**: Reject any specifier containing `%`, `?`, or `#` at the entry guard of `isAllowedModuleSpecifier` (`scripts/lint.mjs:120-127`), since valid workspace ESM paths under `src/`, `dist/`, and `@open-hex/protocol-types/` require neither URL percent-encoding nor query/fragment components.
* **Tests to Add**: Add negative cases in `packages/agent-prompts-and-memory/tests/lint_and_hygiene.test.js` covering `import "./%2e%2e/scripts/lint.mjs"`, `import "./%2E%2E/package.json"`, `import "@open-hex/protocol-types/%2e%2e/other"`, and query/fragment smuggling (`import "./results.js?x=1"`).

### [🟡 Major] CODE-003: Non-Finite Numbers Nested Inside Open Objects or Arrays Pass `validateAgainstJsonSchema` (Incomplete `Iter2:CODE-009`)
* **Location**: `packages/agent-prompts-and-memory/src/json_schema_validator.ts:836-845, 897-905` (`validateCandidateBoundsAndKeys`, `validateNumberConstraints`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
  function validateCandidateBoundsAndKeys(
    current: unknown,
    containerDepth: number,
    activeAncestors: Set<object>
  ): InternalValidationOutcome {
    if (current === null || typeof current !== "object") {
      return { ok: true };
    }
  ```
  ```ts
  function validateNumberConstraints(
    schemaNode: Record<string, unknown>,
    candidate: number,
    path: string
  ): InternalValidationOutcome {
    if (!Number.isFinite(candidate)) {
      return candidateFail(path, "INVALID_NUMBER", "Numeric value must be a finite JSON number.");
    }
  ```
* **What's Wrong**: Because the `!Number.isFinite(candidate)` check exists only inside `validateNumberConstraints`, it executes only when a schema node actually descends into that numeric leaf. `validateCandidateBoundsAndKeys` returns `{ ok: true }` for all primitives (`line 841`), and `validateObjectPropertyEntry` / `validateArrayNode` skip leaf recursion when no property/`additionalProperties`/`items` subschema is declared. As a result, `validateAgainstJsonSchema({}, { a: Number.NaN })`, `validateAgainstJsonSchema({ type: "object" }, { a: Number.POSITIVE_INFINITY })`, `validateAgainstJsonSchema({ type: "array" }, [Number.NaN])`, and `validateAgainstJsonSchema({ type: "object", properties: { known: { type: "string" } } }, { known: "ok", extra: Number.NaN })` all return `{ ok: true }`, whereas `validateAgainstJsonSchema({}, Number.NaN)` returns `SCHEMA_VALIDATION_FAILED` (`INVALID_NUMBER`).
* **How to Fix**: Add `if (typeof current === "number" && !Number.isFinite(current)) { return candidateFail("$", "INVALID_NUMBER", "Numeric value must be a finite JSON number."); }` at entry to `validateCandidateBoundsAndKeys` before returning `{ ok: true }` for primitives (keeping the path non-reflecting at `"$"` so arbitrary unvalidated keys are never echoed, while preserving the path-specific guard in `validateNumberConstraints`).
* **Tests to Add**: Add negative cases in `packages/agent-prompts-and-memory/tests/schema_and_validator.test.js` asserting `SCHEMA_VALIDATION_FAILED` (`INVALID_NUMBER`) for `validateAgainstJsonSchema({}, { a: Number.NaN })`, `validateAgainstJsonSchema({ type: "object" }, { a: Number.POSITIVE_INFINITY })`, `validateAgainstJsonSchema({ type: "array" }, [Number.NaN])`, and open-object extra properties containing `NaN`.

### [🟡 Major] CODE-004: Pre-Compaction Type, Enum, and Range Branches in `src/memory_validation.ts` and `src/memory.ts` Lack Test Coverage Because `CODE-003` Tests Short-Circuit in `auditAgainstAllowlist`
* **Location**: `packages/agent-prompts-and-memory/src/memory_validation.ts:90-443` (`validateWhereaboutsEntries`, `validateSectorAssessmentEntries`, `validateSightingsEntriesStructure`, `validateAnalyticalPayloadStructure`, `validateTheaterDirectivesStructure`, `validateStandingDirectivesSnapshotStructure`, `validateStrategicNotesStructure`), `packages/agent-prompts-and-memory/src/memory.ts:906-914` (`reconcileHighCommandDirectives`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```ts
  if (
    !isPlainObject(entry) ||
    typeof entry.entity_kind !== "string" ||
    !VALID_SIGHTING_ENTITY_KINDS.has(entry.entity_kind) ||
    typeof entry.entity_id !== "string" ||
  ```
* **What's Wrong**: Because `inspectObjectProperties` (`src/audit.ts:96-119`) and `inspectAllowlistValue` (`src/audit.ts:237-242`) now reject `null` and `undefined` on all non-nullable/non-optional `PRIMITIVE` fields during `auditAgainstAllowlist`, 5 of the 6 `CODE-003` regression cases in `tests/memory_and_envelope.test.js:1356-1425` (`strategic_intel_summary: null`, `standingDirectives.national_intent: null`, `highCommandDirectives.national_intent: undefined`, `directive_history[0].theater_directives: null`, `sightings[0].entity_kind: null`) short-circuit with `TAINTED_GROUND_TRUTH_FIELD` before `src/memory_validation.ts` or `reconcileHighCommandDirectives:906-914` runs—masked by the broad `assert.equal(typeof outcome.error.code, "string")` assertion at line 1430. Only `sector_briefs[0].threat_summary: 42` enters `src/memory_validation.ts`, leaving non-null wrong-type primitives, unrecognized closed enums, and out-of-range integer checks across `validateSightingsEntriesStructure` (`216-236`), `validateAnalyticalPayloadStructure` (`267-279`), `validateWhereaboutsEntries` (`100-119`), `validateSectorAssessmentEntries` (`137-156`), `validateTheaterDirectivesStructure` (`333-349`), `validateStandingDirectivesSnapshotStructure` (`376-393`), `validateStrategicNotesStructure` (`421-440`), and `reconcileHighCommandDirectives` (`906-914`) untested.
* **How to Fix**: Expand `packages/agent-prompts-and-memory/tests/memory_and_envelope.test.js` with table-driven negative cases supplying non-null wrong-type primitives, invalid enum literals, and out-of-range integers that pass `auditAgainstAllowlist` and directly exercise `src/memory_validation.ts` and `reconcileHighCommandDirectives`, asserting exact `SCHEMA_VALIDATION_FAILED` codes separately from `TAINTED_GROUND_TRUTH_FIELD` on `null`/`undefined` allowlist rejections.
* **Tests to Add**: Table-driven tests in `tests/memory_and_envelope.test.js` covering `strategic_intel_summary: 123`, `estimated_whereabouts[0].confidence: "certain"`, `sector_assessments[0].threat_level: "extreme"`, `sightings[0].entity_kind: "submarine"`, `sightings[0].strength_bps: 20_000`, `standingDirectives.source: "unknown"`, `theater_directives[0].posture_guidance: "retreat"`, `highCommandDirectives.national_intent: 42`, and `strategic_notes[0].author_archetype: "intelligence_office"`, each asserting `SCHEMA_VALIDATION_FAILED`.

### [🟡 Major] CODE-005: New Downstream Guards in `src/subtree.ts` (`CODE-001`), `src/audit.ts` (`CODE-004`), and `src/stage3_validator.ts` (`CODE-013`) Are Never Reached by Their Regression Tests
* **Location**: `packages/agent-prompts-and-memory/src/stage3_validator.ts:1019-1024` (`validateStage3OperationalPlan`), `packages/agent-prompts-and-memory/src/subtree.ts:182-190` (`resolveViewingPlayableSide`), `packages/agent-prompts-and-memory/src/audit.ts:877-886` (`auditTheaterFowSlice`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```ts
  if (
    activeView.victor !== null ||
    activeView.active_power !== context.expectedScope.major_power_id ||
    !isPlainObject(powerView) ||
    powerView.capitulated !== false
  ) {
  ```
* **What's Wrong**: Tightening `PRIMITIVE` null/undefined enforcement in `auditAgainstAllowlist` (`src/audit.ts:101-119`) causes the Iteration 3 regression inputs for `CODE-001`, `CODE-004`, and `CODE-013` to reject upfront in `auditAgainstAllowlist` (`TAINTED_GROUND_TRUTH_FIELD`, `NULL_CONTAINER`) before reaching the newly added downstream guards:
  1. `tests/stage_parsers_and_subtree.test.js:987-1015` mutates `britain.capitulated` only to `null`/`undefined` (accepting either `SUBTREE_OWNERSHIP_VIOLATION` or `TAINTED_GROUND_TRUTH_FIELD`), never exercising `powerView.capitulated !== false` (`src/stage3_validator.ts:1023`) on falsy non-boolean primitives like `0` or `""`.
  2. `tests/prompt_assembly_and_hygiene.test.js:1801-1810` mutates `france.side_id` only to `null`/`undefined`, never exercising `!isValidIdentifier(activePowerEntry.side_id)` (`src/subtree.ts:182-190`) on invalid non-null primitives like `""`, `"ALLIES"`, or `42`.
  3. `tests/prompt_assembly_and_hygiene.test.js:1825-1843` sets `theaterSlice.major_power_id = null` only, never exercising `!isValidIdentifier(theaterSlice.major_power_id)` (`src/audit.ts:877-886`) on invalid non-null primitives like `""` or `"Britain"`.
* **How to Fix**: Augment all three regression tests with non-null malformed primitives that pass `auditAgainstAllowlist`'s `PRIMITIVE` check and hit each downstream branch directly, asserting the exact expected error code and detail code.
* **Tests to Add**: Add cases for (1) `capitulated: 0` / `""` asserting `SUBTREE_OWNERSHIP_VIOLATION` in `tests/stage_parsers_and_subtree.test.js`; (2) `france.side_id: ""` / `"ALLIES"` asserting `TAINTED_GROUND_TRUTH_FIELD` (`INVALID_ACTIVE_POWER_SIDE`) in `tests/prompt_assembly_and_hygiene.test.js`; and (3) `theaterSlice.major_power_id: ""` / `"Britain"` asserting `TAINTED_GROUND_TRUTH_FIELD` (`INVALID_MAJOR_POWER_ID`) in `tests/prompt_assembly_and_hygiene.test.js`.

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| `CODE-006` | `packages/agent-prompts-and-memory/src/memory_validation.ts:263-271` (`validateAnalyticalPayloadStructure`) | Unlike its sibling exported validators in `memory_validation.ts`, `validateAnalyticalPayloadStructure` dereferences `output.strategic_intel_summary` without checking `!isPlainObject(output)` first (safe for `src/memory.ts` callers behind `auditAgainstAllowlist`, but direct calls with `null`/non-object throw `TypeError`). (`runtime_resilience`) | Add `!isPlainObject(output)` as the first guard condition in `validateAnalyticalPayloadStructure` to fail closed with `SCHEMA_VALIDATION_FAILED`. |
| `CODE-007` | `packages/agent-prompts-and-memory/src/audit.ts:244-253` (`inspectAllowlistValue`) | The `node.kind === "primitive"` check rejects only `typeof current === "object"`, admitting non-JSON JS runtime primitives (`bigint`, `function`, `symbol`, `NaN`, `±Infinity`) from in-process JS callers (where `bigint` can throw inside downstream `JSON.stringify`). (`security`) | Restrict `PRIMITIVE` leaves to finite JSON primitives (`typeof current === "string" \|\| typeof current === "boolean" \|\| (typeof current === "number" && Number.isFinite(current))`), returning `taintedError(path, "INVALID_PRIMITIVE", ...)`. |
| `CODE-008` | `packages/agent-prompts-and-memory/tests/schema_and_validator.test.js:1126-1133` (`Step 5.3 Iteration 2 regressions`) | Conditional `if (deepConstResult.ok) ... else ...` accepts `INVALID_CONFIGURATION` for a valid 31-level `const` schema (container depth `32 === MAX_JSON_DEPTH`), masking potential regressions. (`authenticity`) | Assert `assert.equal(deepConstResult.ok, true)` directly and add a separate 32-level `const` neighbor asserting `INVALID_CONFIGURATION`. |
| `CODE-009` | `packages/agent-prompts-and-memory/src/topology.ts:36-53,87-96` (`ALL_ROLE_ARCHETYPES`, `NATIONAL_ROLE_ARCHETYPES`, `LEGAL_STAGE2_ACTION_CATALOG`) | Frozen `ALL_ROLE_ARCHETYPES` and isolated internal authorization sets (`Iter2:CODE-016`) have no direct regression assertion in `tests/staff_cycle_and_partition.test.js`. (`authenticity`) | Add a unit test verifying `Object.isFrozen(ALL_ROLE_ARCHETYPES)` and that mutating the exported set copies (restored in `finally`) does not alter `isArchetypeCompatibleWithPhase`, `validateStage2ActionPartition`, or `resolveStaffCyclePlan`. |

---

## 3. Recommended Action Plan

The subsystem clears the Iteration 3 gate with **0 `🔴 Blocker`** findings (`APPROVED`). The remaining `🟡 Major` and `🟢 Nit` follow-ups are small, well-scoped hardening and test-tightening items recommended before or alongside downstream Cut 7 integration:

1. **Close Remaining `scripts/lint.mjs` `INV-7` Edge Bypasses (`CODE-001`, `CODE-002`)**:
   * Reject `%`, `?`, and `#` in `isAllowedModuleSpecifier` to block WHATWG URL percent-encoded dot-segment traversal (`./%2e%2e/...`).
   * Add a recursive assignment/`for..of`/`for..in` LHS destructuring inspector flagging `"constructor"` and `"getBuiltinModule"` unconditionally, and fold static `+`/template string concatenations in `extractStaticStringKey`.
2. **Close Open-Container Non-Finite Number Gap (`CODE-003`)**:
   * Reject `typeof current === "number" && !Number.isFinite(current)` at entry to `validateCandidateBoundsAndKeys` in `src/json_schema_validator.ts` (and optionally tighten `inspectAllowlistValue` in `src/audit.ts` per `CODE-007` and add `!isPlainObject(output)` in `validateAnalyticalPayloadStructure` per `CODE-006`).
3. **Tighten Regression Test Reachability (`CODE-004`, `CODE-005`, `CODE-008`, `CODE-009`)**:
   * Add non-null wrong-type/enum/range test cases to `tests/memory_and_envelope.test.js`, non-null malformed-ID/falsy-primitive cases to `tests/prompt_assembly_and_hygiene.test.js` and `tests/stage_parsers_and_subtree.test.js`, the unconditional 31-level + negative 32-level `const` test to `tests/schema_and_validator.test.js`, and the `CODE-016` freeze/mutation-isolation test to `tests/staff_cycle_and_partition.test.js`.
