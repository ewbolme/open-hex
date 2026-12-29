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
  - sdd_egm_code_auditor_contract_readability
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: []
iteration: 4
---

# Code Critic Report: `agent_prompts_and_memory` (Iteration 4)

## 1. Executive Summary

* **Verdict**: `APPROVED` (`sdd_status: OK`)
* **Severity Totals**: **0 `🔴 Blocker`**, **3 `🟡 Major`**, **0 `🟢 Nit`** (3 deduplicated active findings: **3** in-delta/repair follow-up findings, **0** `[EARLIER-ROUND MISS]` findings, and **0** `[PRE-EXISTING]` findings as all 4 target files are `new_in_cut`).
* **Prior-Audit Remediation Progress**: Out of 9 Iteration 3 findings (`Iter3:CODE-001`–`Iter3:CODE-009`):
  * **2 `ACCEPTED` findings are `RESOLVED`** with verified current-code evidence across all 5 active lenses: `Iter3:CODE-006` (`validateAnalyticalPayloadStructure` top-level `!isPlainObject(output)` guard in `src/memory_validation.ts`) and `Iter3:CODE-007` (`inspectAllowlistValue` finite JSON primitive guard in `src/audit.ts`).
  * **3 `ACCEPTED` findings are `PARTIAL`** and carried into Iteration 4 as `🟡 Major` follow-ups (`CODE-001`–`CODE-003`): `Iter3:CODE-002` closed `%`/`?`/`#` URL smuggling in `scripts/lint.mjs` but still permits WHATWG URL control-character (`\t`, `\n`, `\r`) and trailing-space dot-segment traversal (`CODE-001`); `Iter3:CODE-001` closed assignment/`for..of`/`for..in` destructuring and static string concatenation up to depth 64 in `scripts/lint.mjs` but its two new depth caps fail open silently past depth 64 (`CODE-002`); and `Iter3:CODE-003` closed plain-object/array `NaN`/`±Infinity` in `src/json_schema_validator.ts` but `validateCandidateBoundsAndKeys` still exits early `{ ok: true }` on non-plain objects (including boxed/wrapped `NaN` and cyclic non-plain objects), sparse array holes, and non-JSON primitives such as `undefined` satisfying `required` keys (`CODE-003`).
  * **4 `REJECTED` findings are `HONORED`** (`Iter3:CODE-004`, `Iter3:CODE-005`, `Iter3:CODE-008`, `Iter3:CODE-009`) and excluded from active counts; no Iteration 4 diff invalidated their recorded rationales.
  * **Test Authenticity & Hygiene**: `authenticity` audited the complete `TestDiff` (`step5_iter3_test_additions.diff`) across all 4 `ModifiedTestFiles` and verified purely additive regression suites with zero test tampering, weakened assertions, skipped tests, or mock traps. `runtime_resilience` and `contract_readability` also passed with zero findings.
* **Swarm Execution & Compaction Rollup**:
  * **Active Dispatched Lenses (5)**: `sdd_egm_code_auditor_authenticity`, `sdd_egm_code_auditor_security`, `sdd_egm_code_auditor_runtime_resilience`, `sdd_egm_code_auditor_general`, and `sdd_egm_code_auditor_contract_readability` all completed cleanly (`dropped_agents: []`, `CompactedAgents: []`, `UnknownCompactionAgents: []`).
  * **Pre-Dispatch Pruned Lenses (2)**: `sdd_egm_code_auditor_agentic_security` and `sdd_egm_code_auditor_prompt_governance` recorded `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` (`design.md` declares `Eval Scope: None` and `TargetProductionFiles` contains zero prompt/skill/agent blueprint files).
  * **Clean Full-Audit Rollup**: `CleanFullAuditedFiles: []` — all 4 target files were audited in `"delta"` mode this round (prior clean marks remain intact with zero compactions or dropouts).

---

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| `CODE-001` | 🟡 Major | `security / general` | `packages/agent-prompts-and-memory/scripts/lint.mjs:128-155` (`isAllowedModuleSpecifier`, `isAllowedRelativeSpecifier`) | WHATWG URL control-character and trailing-space stripping bypasses specifier traversal check |
| `CODE-002` | 🟡 Major | `security` | `packages/agent-prompts-and-memory/scripts/lint.mjs:182-185, 382-386` (`extractStaticStringKey`, `inspectAssignmentTargetPattern`) | Fail-open depth caps bypass AST destructuring and static-key guards |
| `CODE-003` | 🟡 Major | `general` | `packages/agent-prompts-and-memory/src/json_schema_validator.ts:836-897` (`validateCandidateBoundsAndKeys`) | Candidate pre-check admits non-JSON primitives, sparse arrays, and non-plain objects |

---

### Prior-Finding Closure

| Prior ID | Disposition | Status | Evidence |
| :--- | :--- | :--- | :--- |
| `Iter3:CODE-001` | `ACCEPTED` | `PARTIAL` | `scripts/lint.mjs:62-68,182-213,382-421,540-552` adds `FORBIDDEN_DESTRUCTURED_PROPERTY_KEYS` (`"constructor"`, `"getBuiltinModule"`), static `+`/template folding in `extractStaticStringKey`, recursive `inspectAssignmentTargetPattern` wired into `=` assignments and non-declaration `for..of`/`for..in` targets, and `ts.isBindingElement` checks (verified by `tests/lint_and_hygiene.test.js:564-642`). However, both new recursion bounds (`MAX_ASSIGNMENT_PATTERN_DEPTH = 64`, `MAX_STATIC_KEY_DEPTH = 64`) fail open silently past depth 64 (retained as Iteration 4 `CODE-002`). |
| `Iter3:CODE-002` | `ACCEPTED` | `PARTIAL` | `scripts/lint.mjs:128-139` rejects `%`, `?`, and `#` at entry to `isAllowedModuleSpecifier`, closing `./%2e%2e/...` percent-encoded traversal (verified by `tests/lint_and_hygiene.test.js:645-700`). However, ASCII control characters (`\t`, `\n`, `\r`, C0/DEL) and leading/trailing spaces stripped/trimmed by WHATWG URL resolution still bypass dot-segment checking (retained as Iteration 4 `CODE-001`). |
| `Iter3:CODE-003` | `ACCEPTED` | `PARTIAL` | `src/json_schema_validator.ts:841-843` rejects `typeof current === "number" && !Number.isFinite(current)` at entry to `validateCandidateBoundsAndKeys` with non-reflecting `"$"` / `INVALID_NUMBER` across top-level values and plain objects/arrays (verified by `tests/schema_and_validator.test.js:1161-1206`). However, lines `844-846`, `862-871`, and `875-877` still exit `{ ok: true }` on non-plain objects (admitting boxed/wrapped `NaN` and cyclic non-plain objects), sparse array holes, and non-JSON primitives such as `undefined` (retained as Iteration 4 `CODE-003`). |
| `Iter3:CODE-004` | `REJECTED` | `HONORED` | Engineer rejection rationale (pure test-expansion request; zero production defect) honored; no new defect or rationale invalidation introduced in Iteration 4. Excluded from active Findings Matrix and counts. |
| `Iter3:CODE-005` | `REJECTED` | `HONORED` | Engineer rejection rationale (pure test-expansion request; zero production defect) honored; no new defect or rationale invalidation introduced in Iteration 4. Excluded from active Findings Matrix and counts. |
| `Iter3:CODE-006` | `ACCEPTED` | `RESOLVED` | `src/memory_validation.ts:267-280` prepends `!isPlainObject(output)` as the first guard in `validateAnalyticalPayloadStructure`, failing closed with `SCHEMA_VALIDATION_FAILED` (`INVALID_ANALYTICAL_FIELD`) without throwing `TypeError`; unchanged external caller `src/memory.ts:613` (`validateAnalyticalUpdateInputs`) verified compatible, and regression tests added at `tests/memory_and_envelope.test.js:1548-1574`. |
| `Iter3:CODE-007` | `ACCEPTED` | `RESOLVED` | `src/audit.ts:244-264` (`inspectAllowlistValue`) preserves `UNEXPECTED_OBJECT` for `typeof current === "object"` (`245-251`) and rejects non-finite numbers (`NaN`/`±Infinity`) and non-JSON primitives (`bigint`, `symbol`, `function`) with non-reflecting `TAINTED_GROUND_TRUTH_FIELD` (`INVALID_PRIMITIVE`); all 4 same-file callers (`113, 171, 196, 301`) verified compatible, and regression tests added at `tests/prompt_assembly_and_hygiene.test.js:2020-2060`. |
| `Iter3:CODE-008` | `REJECTED` | `HONORED` | Engineer rejection rationale (test-only Nit on locked test file) honored; no new defect or test tampering introduced in Iteration 4 `TestDiff`. Excluded from active Findings Matrix and counts. |
| `Iter3:CODE-009` | `REJECTED` | `HONORED` | Engineer rejection rationale (pure test-expansion request; zero production defect) honored; `src/topology.ts` untouched and rationale remains valid. Excluded from active Findings Matrix and counts. |

---

### [🟡 Major] CODE-001: WHATWG URL Control-Character and Trailing-Space Stripping Bypasses Relative Specifier Traversal Guard (Incomplete `Iter3:CODE-002`)
* **Location**: `packages/agent-prompts-and-memory/scripts/lint.mjs:128-155` (`isAllowedModuleSpecifier`, `isAllowedRelativeSpecifier`)
* **Contributing Lenses**: `security / general`
* **Verbatim Evidence**:
  ```js
    specifier.includes("\\") ||
    specifier.includes("\0") ||
    specifier.includes("%") ||
    specifier.includes("?") ||
    specifier.includes("#")
  ```
* **What's Wrong**:
  1. `isAllowedModuleSpecifier` (`scripts/lint.mjs:128-139`) rejects `\`, `\0`, `%`, `?`, and `#`, closing percent-encoded traversal (`./%2e%2e/...`), but still permits ASCII tab (`\t`, `U+0009`), LF (`\n`, `U+000A`), CR (`\r`, `U+000D`), other C0/DEL control characters, and leading/trailing ASCII spaces (`U+0020`).
  2. Both Node.js ESM (`new URL(specifier, parentURL)` on `./`/`../` specifiers) and browser module loaders parse relative specifiers under the WHATWG URL Standard, which removes all `\t`, `\n`, and `\r` characters anywhere in the string and trims leading/trailing C0 controls and spaces *before* resolving dot segments.
  3. Because TypeScript decodes `\t` in string literals into `U+0009` (leaving zero backslashes in `node.moduleSpecifier.text`), `isAllowedRelativeSpecifier` splits `"./.\t./scripts/lint.mjs"` on `"/"` into `[".", ".\t.", "scripts", "lint.mjs"]`, treats `".\t."` as an ordinary directory segment rather than `".."`, and returns `[]` violations for `dist/index.js` or `src/index.ts`. Similarly, `"./.. "` passes because `".. " !== ".."` yet trims to `"./.."` under WHATWG URL parsing.
     | Technique / Input | Example / Outcome |
     | :--- | :--- |
     | Embedded tab in dot-segment | `import "./.\t./scripts/lint.mjs";` -> `0` violations, resolves to `./../scripts/lint.mjs` outside `src/`/`dist/` |
     | Embedded LF/CR in dot-segment | `import "./.\n./scripts/lint.mjs";` / `./.\r./...` -> `0` violations, escapes `src/`/`dist/` |
     | Trailing space on parent segment | `import "./.. ";` -> `0` violations, trims to `./..` under WHATWG URL parsing |
* **How to Fix**: Reject all ASCII C0/DEL control characters (`/[\u0000-\u001F\u007F]/`) and leading/trailing whitespace (`specifier !== specifier.trim()`, or any `\s`) at entry to `isAllowedModuleSpecifier` alongside `\`, `%`, `?`, and `#`.
* **Tests to Add**: Add negative cases in `packages/agent-prompts-and-memory/tests/lint_and_hygiene.test.js` covering `import "./.\t./scripts/lint.mjs";`, `import "./.\n./scripts/lint.mjs";`, `import "./.\r./scripts/lint.mjs";`, and `import "./.. ";` against `dist/index.js` / `src/index.ts`.

### [🟡 Major] CODE-002: Fail-Open Recursion Depth Caps Bypass `INV-7` Destructuring and Static-Key Guards (Incomplete `Iter3:CODE-001`)
* **Location**: `packages/agent-prompts-and-memory/scripts/lint.mjs:182-185, 382-386` (`extractStaticStringKey`, `inspectAssignmentTargetPattern`)
* **Contributing Lenses**: `security`
* **Verbatim Evidence**:
  ```js
  function inspectAssignmentTargetPattern(expression, relativePath, violations, depth = 0) {
    if (!expression || depth > MAX_ASSIGNMENT_PATTERN_DEPTH) {
      return;
    }
    const target = unwrapExpression(expression);
  ```
* **What's Wrong**:
  1. **Silent fail-open in `inspectAssignmentTargetPattern` (`scripts/lint.mjs:382-386`)**: When nesting exceeds `MAX_ASSIGNMENT_PATTERN_DEPTH` (`64`), `inspectAssignmentTargetPattern` executes `return;` without recording a violation. Because assignment target properties parse as `ObjectLiteralExpression`/`PropertyAssignment` rather than `BindingElement` (and `isNonReferenceIdentifierPosition` exempts `PropertyAssignment.name` at line `266`), a 65-level nested destructuring assignment such as `[[... (65x) ... { constructor: fn } ...]] = source` or `({ a: { a: ... (65x) ... { getBuiltinModule: fn } ... } } = source)` produces zero violations. Since `inspectAstNode` (`line 562`) already walks the full AST without a depth bound, this silent early return does not prevent stack overflow—it creates a fail-open `INV-7` bypass.
  2. **Silent fail-open in `extractStaticStringKey` (`scripts/lint.mjs:182-185`)**: A left-associative `+` chain exceeding `MAX_STATIC_KEY_DEPTH` (`64`) string literals (such as `({})["" + "" + ... (65x) + "con" + "structor"]` or `const { ["" + ... (65x) + "getBuiltinModule"]: fn } = host`) returns `null`, bypassing both bracket-access and computed-destructuring checks for `"constructor"` and `"getBuiltinModule"`.
* **How to Fix**:
  1. Fail closed in `inspectAssignmentTargetPattern` by pushing a violation (`${relativePath}: assignment destructuring pattern exceeds maximum inspection depth`) whenever `depth > MAX_ASSIGNMENT_PATTERN_DEPTH`.
  2. Fold `+` chains and template spans iteratively in `extractStaticStringKey` using an explicit worklist/stack so arbitrary-length static string concatenations fold in $O(n)$ without recursion limits (or record a fail-closed violation on computed key expressions exceeding the depth cap).
* **Tests to Add**: Add negative cases in `packages/agent-prompts-and-memory/tests/lint_and_hygiene.test.js` covering a 65-level nested destructuring assignment targeting `constructor`/`getBuiltinModule` and a 65-operand static string concatenation in bracket access (`({})["" + ... + "con" + "structor"]`) and computed destructuring.

### [🟡 Major] CODE-003: `validateCandidateBoundsAndKeys` Admits Non-JSON Primitives, Sparse Arrays, and Non-Plain Objects Including Boxed/Wrapped `NaN` (Incomplete `Iter3:CODE-003`)
* **Location**: `packages/agent-prompts-and-memory/src/json_schema_validator.ts:836-897` (`validateCandidateBoundsAndKeys`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
  if (current === null || typeof current !== "object") {
    return { ok: true };
  }
  ```
* **What's Wrong**:
  1. **Non-JSON primitives pass pre-validation (`lines 844-846`)**: After checking `!Number.isFinite(current)` at lines `841-843`, `validateCandidateBoundsAndKeys` returns `{ ok: true }` for all other non-`"object"` values. Consequently, `validateAgainstJsonSchema({ type: "object", required: ["x"] }, { x: undefined })` returns `{ ok: true, value: undefined }`—treating non-JSON `undefined` as satisfying `required: ["x"]` even though JSON serialization omits `"x"` (`"{}"`)—and `validateAgainstJsonSchema({}, { count: 1n, cb: () => {}, tag: Symbol("k") })` succeeds on non-JSON JS primitives (inconsistent with `strictJsonCanonicalKey` / `areJsonValuesEqual` in the same module).
  2. **Sparse array holes pass unchecked (`lines 862-871`)**: The array loop does not verify `Object.hasOwn(current, index)`, allowing `validateAgainstJsonSchema({ type: "array" }, sparseArray)` to return `{ ok: true, value: undefined }`.
  3. **Non-plain objects short-circuit all recursive checks (`lines 875-877`)**: Returning `{ ok: true }` immediately when `!isPlainObject(current)` allows non-plain objects to bypass finite-number, acyclicity, depth, and prototype-key enforcement on open schemas—so `validateAgainstJsonSchema({}, new Number(Number.NaN))`, `validateAgainstJsonSchema({}, Object.assign(new Date(), { bad: Number.NaN }))`, and `const d = new Date(); d.self = d; validateAgainstJsonSchema({}, d)` all return `{ ok: true, value: undefined }`.
* **How to Fix**:
  1. In `validateCandidateBoundsAndKeys`, retain the `INVALID_NUMBER` check for non-finite `number` first, then accept only `current === null || typeof current === "string" || typeof current === "boolean" || typeof current === "number"` as valid JSON primitives and reject `undefined`/`bigint`/`symbol`/`function` with `candidateFail("$", "INVALID_JSON_VALUE", ...)`.
  2. Reject sparse array holes (`!Object.hasOwn(current, index)`) inside the array traversal loop with `candidateFail("$", "INVALID_JSON_VALUE", ...)`.
  3. Replace the early `if (!isPlainObject(current)) return { ok: true };` at line `875` with `candidateFail("$", "INVALID_JSON_VALUE", ...)`.
* **Tests to Add**: Add negative cases in `packages/agent-prompts-and-memory/tests/schema_and_validator.test.js` asserting `SCHEMA_VALIDATION_FAILED` (`INVALID_JSON_VALUE` at `"$"`) for `{ x: undefined }` against `{ type: "object", required: ["x"] }`, `{ count: 1n, cb: () => {}, tag: Symbol("k") }`, sparse arrays, `new Number(Number.NaN)`, `Object.assign(new Date(), { bad: Number.NaN })`, and cyclic `new Date()`.

---

### Minor / Nit Findings

None.

---

## 3. Recommended Action Plan

The subsystem clears the Iteration 4 gate with **0 `🔴 Blocker`** findings (`APPROVED`). The 3 remaining `🟡 Major` items are small, surgical hardening fixes in `scripts/lint.mjs` and `src/json_schema_validator.ts`:

1. **Harden `isAllowedModuleSpecifier` Against WHATWG URL Control/Whitespace Stripping (`CODE-001`)**:
   * Reject `/[\u0000-\u001F\u007F]/` and `specifier !== specifier.trim()` (or any `\s`) at entry to `isAllowedModuleSpecifier` in `packages/agent-prompts-and-memory/scripts/lint.mjs`, and add regression tests for embedded `\t`/`\n`/`\r` and trailing-space dot-segment specifiers.
2. **Eliminate Fail-Open Depth Caps in `scripts/lint.mjs` (`CODE-002`)**:
   * Push a fail-closed violation when `inspectAssignmentTargetPattern` exceeds `MAX_ASSIGNMENT_PATTERN_DEPTH`, and replace recursive folding in `extractStaticStringKey` with an iterative worklist/stack (or fail-closed depth violation).
3. **Restrict `validateCandidateBoundsAndKeys` to Strictly Valid JSON Values (`CODE-003`)**:
   * Reject non-JSON primitives (`undefined`, `bigint`, `symbol`, `function`), sparse array holes (`!Object.hasOwn(current, index)`), and non-plain objects (`!isPlainObject(current)`) with non-reflecting `candidateFail("$", "INVALID_JSON_VALUE", ...)` in `packages/agent-prompts-and-memory/src/json_schema_validator.ts`, and add matching regression tests.
