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
  - packages/agent-prompts-and-memory/package.json
  - packages/agent-prompts-and-memory/scripts/lint.mjs
  - packages/agent-prompts-and-memory/src/allowlist_tables.ts
  - packages/agent-prompts-and-memory/src/audit.ts
  - packages/agent-prompts-and-memory/src/constants.ts
  - packages/agent-prompts-and-memory/src/hex_grid.ts
  - packages/agent-prompts-and-memory/src/index.ts
  - packages/agent-prompts-and-memory/src/json_schema_validator.ts
  - packages/agent-prompts-and-memory/src/memory.ts
  - packages/agent-prompts-and-memory/src/memory_compaction.ts
  - packages/agent-prompts-and-memory/src/parsers.ts
  - packages/agent-prompts-and-memory/src/prompt_packing.ts
  - packages/agent-prompts-and-memory/src/prompts.ts
  - packages/agent-prompts-and-memory/src/provider_projection.ts
  - packages/agent-prompts-and-memory/src/results.ts
  - packages/agent-prompts-and-memory/src/role_schemas.ts
  - packages/agent-prompts-and-memory/src/schemas.ts
  - packages/agent-prompts-and-memory/src/sha256.ts
  - packages/agent-prompts-and-memory/src/stage3_validator.ts
  - packages/agent-prompts-and-memory/src/subtree.ts
  - packages/agent-prompts-and-memory/src/topology.ts
  - packages/agent-prompts-and-memory/src/types.ts
  - packages/agent-prompts-and-memory/tsconfig.json
iteration: 1
---

# Code Critic Report: `agent_prompts_and_memory` (Iteration 1)

## 1. Executive Summary

* **Verdict**: `CHANGES_REQUESTED` (`sdd_status: OK`)
* **Severity Totals**: **3 `🔴 Blocker`**, **22 `🟡 Major`**, **5 `🟢 Nit`** (30 deduplicated findings; all 30 are new Cut 6 findings in `new_in_cut` files; 0 `[PRE-EXISTING]`, 0 `[EARLIER-ROUND MISS]`).
* **Swarm Execution & Compaction Rollup**: All 14 sharded critic tasks across all 7 lenses (`authenticity`, `security`, `runtime_resilience`, `general`, `agentic_security`, `prompt_governance`, `contract_readability` × `shard-1`, `shard-2`) completed with zero dropouts (`dropped_agents: []`), zero compactions (`compacted_agents: []`), and zero unknown compaction states (`unknown_compaction_agents: []`). All **23/23** target production files were cleanly full-audited (`clean_full_audited_files: 23 files`).
* **Verified Strengths**: All core algorithms—FIPS 180-4 SHA-256, pure-TypeScript CSP-safe Draft 2020-12 schema validation, write-disjoint Stage 2 partitioning, `RoleTopology` staff-cycle validation, and dual-layer memory isolation—are genuinely implemented with zero `node:*` imports, zero third-party runtime dependencies, zero hardcoded stubs/mock traps, and clean prompt governance (`prompt_governance` passed both shards cleanly).
* **Critical Blockers Requiring Immediate Remediation**:
  1. **`CODE-001` (`security`)**: `auditHexViews` (`src/audit.ts:397-413`) checks `hex.visibility === "unseen"` without enforcing the closed `HexVisibility` enum, failing open when `visibility` is missing, `null`, or non-canonical and leaking hidden enemy hex attributes (`fort_level`, factories, mines, damage) into prompt context (`CINV-2` / `INV-1`).
  2. **`CODE-002` (`runtime_resilience / security`)**: `validateSchemaStructure` tracks a global `visitedNodes` set instead of active recursion ancestors and skips cycle/depth/prototype checks on `const`/`enum`/`default`, allowing cyclic JS schema objects to crash `validateAgainstJsonSchema` and `projectProviderStructuredOutputSchema` with uncaught `RangeError` or an infinite loop in `collectReachableDefinitionNames`, while `results.ts:cloneJsonValue` mutates prototypes on `__proto__` keys.
  3. **`CODE-003` (`runtime_resilience / security / general`)**: `auditAgainstAllowlist` passes `allowNull = true` for every nested property, record value, and array element without required-container/type validation, causing reproducible top-level uncaught `TypeError` crashes on public `PromptMemoryResult` entrypoints (`directive_history: [null]`, `spotted_ground_units: null`, `sectorBrief.brief: null`, `stage1Reports: [null]`, `intelBank.analytical: null`) and failing to validate `fowView.viewing_side`.
* **High-Impact Functional Majors Highlight**: `prompt_packing.ts` compares `hex.supply_level` against `7_000`/`3_000` instead of the `0..=100` simulation scale (`CODE-004`), `parsers.ts`/`memory.ts` miss JSON-escaped lone surrogates (`"\\ud800"`) after `JSON.parse` (`CODE-005`), `stage3_validator.ts` fails open on `fowView` map bounds (`CODE-006`) and accepts unspawned/capitulated minor nations on `assemble_fleet` (`CODE-007`), `provider_projection.ts` breaks optional `enum` nullability and nullable arrays/objects (`CODE-009`), and `scripts/lint.mjs` has parser-differential bypasses, missing `dist/` fail-open behavior, and zero unit tests (`CODE-016`–`CODE-020`).

---

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| `CODE-001` | 🔴 Blocker | `security` | `packages/agent-prompts-and-memory/src/audit.ts:397-413` (`auditHexViews`) | Fail-open `FowHexView.visibility` check leaks hidden enemy hex attributes |
| `CODE-002` | 🔴 Blocker | `runtime_resilience / security` | `packages/agent-prompts-and-memory/src/json_schema_validator.ts:140-169,203-401,645-695`, `provider_projection.ts:27-72,204-288`, `results.ts:396-411` | Cyclic schema objects and `cloneJsonValue` crash or loop public entrypoints |
| `CODE-003` | 🔴 Blocker | `runtime_resilience / security / general` | `packages/agent-prompts-and-memory/src/audit.ts:80-85,121-206,542-749,931-947`, `memory.ts`, `prompts.ts` | Allowlist `allowNull` permits missing containers causing uncaught `TypeError` crashes |
| `CODE-004` | 🟡 Major | `general` | `packages/agent-prompts-and-memory/src/prompt_packing.ts:448-454` (`buildNationalTheaterAggregates`) | National supply distribution checks `7_000`/`3_000` instead of `0..100` scale |
| `CODE-005` | 🟡 Major | `security` | `packages/agent-prompts-and-memory/src/parsers.ts:62-134`, `memory.ts:1230-1312` | JSON-escaped lone surrogates bypass `isWellFormed` in parsers and `unsealMemoryEnvelope` |
| `CODE-006` | 🟡 Major | `security` | `packages/agent-prompts-and-memory/src/stage3_validator.ts:163-192` (`validateStage3Context`) | Stage 3 validator dereferences `fowView` pre-audit and skips map bounds |
| `CODE-007` | 🟡 Major | `general` | `packages/agent-prompts-and-memory/src/stage3_validator.ts:778-785`, `subtree.ts:53-69` | Stage 3 validator accepts `assemble_fleet` for unspawned or capitulated minors |
| `CODE-008` | 🟡 Major | `agentic_security / general` | `packages/agent-prompts-and-memory/src/memory.ts:956-968` (`synthesizeFallbackStandingDirectives`) | `synthesizeFallbackStandingDirectives` omits `fowView` side alignment and directive integrity checks |
| `CODE-009` | 🟡 Major | `authenticity / general` | `packages/agent-prompts-and-memory/src/provider_projection.ts:129-155,245-268` | Provider projection breaks optional enums, nullable containers, and bare `additionalProperties` |
| `CODE-010` | 🟡 Major | `authenticity / general` | `packages/agent-prompts-and-memory/src/json_schema_validator.ts:589-615`, `results.ts:323-328` | Schema `const`/`enum` validation falsely accepts `NaN`, `Infinity`, and `undefined` |
| `CODE-011` | 🟡 Major | `authenticity / general` | `packages/agent-prompts-and-memory/src/memory.ts:705-712,799-805,1120-1129`, `memory_compaction.ts:648-708` | Strategic sealing ignores caps, evicts unsorted notes, skips default truncation |
| `CODE-012` | 🟡 Major | `authenticity / general` | `packages/agent-prompts-and-memory/src/prompt_packing.ts:1087-1190,1337-1370` | Retry-feedback capping ignores newline separator and combined token ceiling |
| `CODE-013` | 🟡 Major | `general` | `packages/agent-prompts-and-memory/src/prompt_packing.ts:491-508,1243-1331` | Empty truncated bucket shells bloat framing and displace Bucket 2 |
| `CODE-014` | 🟡 Major | `authenticity / general` | `packages/agent-prompts-and-memory/src/prompt_packing.ts:708-741,837-859` | Prompt packing drops non-intel secondary sightings and theater diplomacy summary |
| `CODE-015` | 🟡 Major | `general` | `packages/agent-prompts-and-memory/src/parsers.ts:502-507` (`parseAndTranslateStage2Output`) | Stage 2 parser reports root path `"$"` instead of action index |
| `CODE-016` | 🟡 Major | `authenticity / security / general` | `packages/agent-prompts-and-memory/scripts/lint.mjs:19-118` (`stripComments`, `stripStringLiterals`) | Hand-rolled `lint.mjs` scanners break on regex, templates, comments, and terminators |
| `CODE-017` | 🟡 Major | `authenticity / security / general` | `packages/agent-prompts-and-memory/scripts/lint.mjs:170-196` (`scanFileForForbiddenUsage`) | `lint.mjs` regex denylist misses global `Function`, Node imports, and DOM APIs |
| `CODE-018` | 🟡 Major | `authenticity / security` | `packages/agent-prompts-and-memory/scripts/lint.mjs:123-139,205-228` (`collectCodeFiles`, `main`) | `lint.mjs` fails open on missing `dist/` and skips symlinks |
| `CODE-019` | 🟡 Major | `authenticity / security / general` | `packages/agent-prompts-and-memory/scripts/lint.mjs:145-164` (`validatePackageManifest`) | `validatePackageManifest` omits `peerDependencies`, `bundledDependencies`, and `bundleDependencies` checks |
| `CODE-020` | 🟡 Major | `authenticity` | `packages/agent-prompts-and-memory/scripts/lint.mjs:201-231` (`main`) | Zero unit test coverage for `scripts/lint.mjs` and `INV-7` enforcement |
| `CODE-021` | 🟡 Major | `authenticity / contract_readability` | `packages/agent-prompts-and-memory/src/memory_compaction.ts:405-414,710-723`, `results.ts:19,109-117` | Dead internal exports and duplicated `TheaterSectorBrief` truncation logic |
| `CODE-022` | 🟡 Major | `contract_readability` | `packages/agent-prompts-and-memory/src/prompt_packing.ts:267-287,393-424,926-965,984-1007` | Repeated subtree filtering, spotted-contact, and report-capping loops in `prompt_packing.ts` |
| `CODE-023` | 🟡 Major | `contract_readability` | `packages/agent-prompts-and-memory/src/results.ts:55,134,182,220,268,308` | `results.ts` JSDoc omits thrown `RangeError` on `canonicalJsonStringify` and edge contracts |
| `CODE-024` | 🟡 Major | `contract_readability` | `packages/agent-prompts-and-memory/src/{audit,memory,memory_compaction,parsers,prompt_packing,stage3_validator,json_schema_validator,hex_grid,role_schemas,subtree,topology}.ts` | Public JSDoc omits input, result, and error contracts across 11 modules |
| `CODE-025` | 🟡 Major | `contract_readability` | `packages/agent-prompts-and-memory/src/{prompts,json_schema_validator,memory,prompt_packing,provider_projection,topology,memory_compaction,parsers,stage3_validator,audit}.ts` | 26 oversized functions exceed single-screen readability across 10 `src` modules |
| `CODE-026` | 🟢 Nit | `runtime_resilience / security` | `packages/agent-prompts-and-memory/src/json_schema_validator.ts:73-74,112-124,203-401,701-855` | Unbounded `PATTERN_CACHE` and missing keyword/open-schema guards in validator |
| `CODE-027` | 🟢 Nit | `agentic_security` | `packages/agent-prompts-and-memory/src/memory.ts:277-290,497-505,604-612,956-968` | Missing explicit `bank_kind` validation on memory mutation and synthesis entrypoints |
| `CODE-028` | 🟢 Nit | `authenticity` | `packages/agent-prompts-and-memory/src/memory_compaction.ts:64,120-121,178` | Unused `frontlineDistanceHexes` field retained on `ResolvedMemoryCompactionConfig` |
| `CODE-029` | 🟢 Nit | `contract_readability` | `packages/agent-prompts-and-memory/src/subtree.ts:117-223` (`resolveCommandSubtree`) | Borderline 107-line function length in `resolveCommandSubtree` |
| `CODE-030` | 🟢 Nit | `contract_readability` | `packages/agent-prompts-and-memory/src/results.ts:134-159,182-217` | Duplicated UTF-16 surrogate and UTF-8 byte-width branching in `results.ts` |

---

### [🔴 Blocker] CODE-001: Fail-Open `FowHexView.visibility` Check Leaks Hidden Enemy Hex Attributes
* **Location**: `packages/agent-prompts-and-memory/src/audit.ts:397-413` (`auditHexViews`)
* **Contributing Lenses**: `security`
* **Verbatim Evidence**:
  ```ts
      if (hex.visibility === "unseen") {
        const gatedFields = [
          hex.infra_damage,
          hex.air_interdiction,
          hex.fort_level,
          hex.civilian_factories,
          hex.military_factories,
          hex.mine_developed
        ];
        if (gatedFields.some((field) => field !== null && field !== undefined)) {
  ```
* **What's Wrong**: `auditHexViews` is a `CINV-2` Fog-of-War policy gate that must reject unredacted hidden enemy hex fields (`infra_damage`, `air_interdiction`, `fort_level`, `civilian_factories`, `military_factories`, `mine_developed`) before views enter prompt assembly (`prompt_packing.ts:1061` serializes `activeView.hexes` directly into `BUCKET_4`). Because `FOW_HEX_NODE` in `allowlist_tables.ts:145` types `visibility` as `PRIMITIVE` and `auditAgainstAllowlist` allows `null`/`undefined` or arbitrary strings, `auditHexViews` fails open whenever a non-friendly `FowHexView` omits `visibility` (`undefined`/`null`) or supplies any non-canonical value (e.g., `"UNSEEN"`, `"hidden"`, `"unknown"`): `hex.visibility === "unseen"` evaluates to `false`, skipping the entire redaction check and leaking hidden opponent fortifications, factory counts, mines, and infrastructure damage into `AssembledPrompt.dynamicContext`.
* **How to Fix**: Validate `hex.visibility` explicitly against the closed `HexVisibility` set (`"unseen" | "transient" | "persistent"`) for every hex in `auditHexViews`, failing closed with `taintedError(..., "INVALID_HEX_VISIBILITY", ...)` on any missing or unrecognized value, and allow non-null visibility-gated fields on non-friendly hexes strictly when `hex.visibility === "transient" || hex.visibility === "persistent"`.
* **Tests to Add**: Add `CINV-2` negative tests in `prompt_assembly_and_hygiene.test.js` passing non-friendly `FowHexView` entries with `visibility: undefined`, `visibility: null`, and `visibility: "UNSEEN"` carrying non-null `fort_level`/`military_factories` and asserting `TAINTED_GROUND_TRUTH_FIELD` with non-reflecting diagnostics.

### [🔴 Blocker] CODE-002: Cyclic JavaScript Schema Objects and Prototype-Mutating Cloning Crash or Loop Public Schema Entrypoints
* **Location**: `packages/agent-prompts-and-memory/src/json_schema_validator.ts:140-169, 203-401, 645-695`, `packages/agent-prompts-and-memory/src/provider_projection.ts:27-72, 204-288`, `packages/agent-prompts-and-memory/src/results.ts:396-411` (`validateSchemaStructure`, `validateAgainstJsonSchema`, `projectProviderStructuredOutputSchema`, `collectReachableDefinitionNames`, `cloneJsonValue`)
* **Contributing Lenses**: `runtime_resilience / security`
* **Verbatim Evidence**:
  ```ts
  // packages/agent-prompts-and-memory/src/json_schema_validator.ts:140-156
  const visitedNodes = new Set<object>();

  /** Recursively verifies keywords, formats, patterns, and local `$ref` targets. */
  function inspectNode(
    schemaNode: unknown,
    nodePath: string,
    depth: number
  ): PromptMemoryResult<void> {
    ...
    if (visitedNodes.has(schemaNode)) {
      return okResult(undefined);
    }
    visitedNodes.add(schemaNode);
  ```
  ```ts
  // packages/agent-prompts-and-memory/src/results.ts:403-410
  const cloned: Record<string, unknown> = {};
  const record = source as Record<string, unknown>;
  const keys = Object.keys(record);
  for (let index = 0; index < keys.length; index += 1) {
    const key = keys[index]!;
    cloned[key] = cloneJsonValue(record[key]);
  }
  return cloned as Target;
  ```
* **What's Wrong**:
  1. **Cyclic schema objects pass `validateSchemaStructure` and crash `validateAgainstJsonSchema`**: `validateSchemaStructure` uses a global `visitedNodes` set instead of an active recursion-ancestor set, so a back-edge cycle (`const schema: any = {}; schema.anyOf = [schema];` or `oneOf`) immediately returns `okResult(undefined)`. Calling `validateAgainstJsonSchema(schema, 42)` then recurses indefinitely at `containerDepth = 0` with an empty `activeReferences` set (`json_schema_validator.ts:648, 673`) until throwing an uncaught `RangeError: Maximum call stack size exceeded`.
  2. **Cyclic schemas crash or infinitely loop `projectProviderStructuredOutputSchema`**: Passing `{ type: "array", items: <self> }`, cyclic `properties`/`anyOf`/`oneOf`, or `{ const: cyclicObj }` / `{ enum: [cyclicObj] }` / `{ default: cyclicObj }` bypasses `validateSchemaStructure` (which never checks `const`, `enum`, or `default` for cycles, depth, or prototype keys) and causes `projectNode` (`provider_projection.ts:213`) or `cloneJsonValue` (`provider_projection.ts:78, 264, 266`) to throw an uncaught `RangeError`—or causes `collectReachableDefinitionNames` (`provider_projection.ts:32-69`, which has no `visited` set) to loop infinitely in `while (pendingNodes.length > 0)` when `$defs` is present.
  3. **Prototype mutation in `cloneJsonValue`**: Despite its doc comment claiming "without using prototypes", `results.ts:403-410` constructs `{}` (inheriting `Object.prototype`'s `__proto__` setter) and assigns `cloned[key] = ...` directly without `Object.defineProperty` or prototype-key filtering and with no cycle/depth guard; cloning a JSON-parsed `const`/`enum` object containing an own `"__proto__"` key mutates the clone's `[[Prototype]]`.
* **How to Fix**:
  1. Track active recursion ancestors (`activeAncestors`) in `validateSchemaStructure` (deleting `schemaNode` on exit, with a separate `verifiedNodes` set only for completed acyclic subtrees) so any JS object cycle fails closed with `INVALID_CONFIGURATION`.
  2. Validate `const`, `enum`, and `default` values inside `inspectNodeKeywordValues` for acyclicity, `MAX_JSON_DEPTH`, and absence of prototype-polluting keys (`__proto__`, `constructor`, `prototype`).
  3. Add `activeAncestors` + depth guards to `projectNode` and a `visitedNodes` set to `collectReachableDefinitionNames` in `provider_projection.ts`.
  4. Add cycle and `maxDepth` guards to `cloneJsonValue` (`results.ts`) and copy properties via `Object.defineProperty` (or reject prototype-polluting keys).
* **Tests to Add**: Add unit tests in `schema_and_validator.test.js` passing self-referential `anyOf`/`items`/`$defs`/`const` schema objects and JSON-parsed `{"const":{"__proto__":{"polluted":true}}}` schemas to both `validateAgainstJsonSchema` and `projectProviderStructuredOutputSchema`, asserting `INVALID_CONFIGURATION` without throwing or hanging.

### [🔴 Blocker] CODE-003: Permissive `allowNull: true` Allowlist Auditing Permits Missing/Null Required Containers and Uncaught `TypeError` Crashes
* **Location**: `packages/agent-prompts-and-memory/src/audit.ts:80-85, 121-206, 542-749, 931-947`, `packages/agent-prompts-and-memory/src/memory.ts:213-242, 363-422, 474-535, 577-887, 932-1000`, `packages/agent-prompts-and-memory/src/prompts.ts:314-608` (`auditAgainstAllowlist`, `auditFowView`, `auditTheaterFowSlice`, `auditStrategicBankNestedScopes`, `auditAndValidatePromptInputs`)
* **Contributing Lenses**: `runtime_resilience / security / general`
* **Verbatim Evidence**:
  ```ts
  // packages/agent-prompts-and-memory/src/audit.ts:80-85, 122
  if (current === null || current === undefined) {
    if (allowNull) {
      return okResult(undefined);
    }
    return taintedError(path, "NULL_CONTAINER", "Required container value is missing or null.");
  }
  ```
  ```ts
  // packages/agent-prompts-and-memory/src/audit.ts:931-937
  if (Array.isArray(bank.directive_history)) {
    for (let index = 0; index < bank.directive_history.length; index += 1) {
      const archived = bank.directive_history[index]!;
      if (
        archived.side_id !== bank.side_id ||
        archived.major_power_id !== bank.major_power_id
      ) {
  ```
* **What's Wrong**: `auditAgainstAllowlist` passes `allowNull = true` for every nested property, record entry, and array element (`audit.ts:122, 140, 167, 204`) and never checks required-key presence or primitive types. Public `PromptMemoryResult`-returning entrypoints rely on allowlist auditing alone and then dereference unverified fields, violating `design.md` §2.2.3 ("never throwing untyped exceptions on caller/LLM input validation faults"):
  1. **View container and nested field crashes**: `auditFowView` / `auditTheaterFowSlice` do not verify presence/plain-object status of `spotted_ground_units`, `spotted_task_forces`, `spotted_air_wings`, `spotted_port_ships`, `spotted_field_hqs`, or `weather_zones`, nor non-nullness of `friendly_ground_units[*].location`, `friendly_command_nodes[*].kind`, `friendly_task_forces[*].sea_hex`, `friendly_air_wings[*].airfield_hex`, or `spotted_*[*].hex`. Omitting `spotted_ground_units` (or passing `null`) passes `auditFowView` and throws uncaught `TypeError` in `syncIntelSightingsFromFowView` (`memory.ts:216, 363`), `buildRolePrompt` (`prompt_packing.ts:308, 365, 889, 926`), and `parseAndValidateTheaterOperationalOutput` (`stage3_validator.ts:529`).
  2. **Null array element crash in `auditStrategicBankNestedScopes`**: Passing `directive_history: [null]` passes `STRATEGIC_MEMORY_BANK_ALLOWLIST` and throws `TypeError: Cannot read properties of null (reading 'side_id')` at `audit.ts:935` across `applyStrategicMemoryUpdate`, `synthesizeFallbackStandingDirectives`, and `buildRolePrompt`.
  3. **Memory & prompt input crashes**: Passing `bank.sightings: null`, `bank.analytical: null`, `output.inferred_enemy_priorities: null`, `bank.strategic_notes: null`, `stage1Reports: [null]`, `sectorBrief.brief: null`, or `retryFeedback.errors: null` passes allowlist checks and throws uncaught `TypeError` in `memory.ts:510`, `prompts.ts:324, 422`, and `prompt_packing.ts:823, 1127`.
  4. **Unchecked `viewing_side` identifier**: `auditFowView` does not verify `typeof fowView.viewing_side === "string" && isValidIdentifier(fowView.viewing_side)`, allowing `viewing_side: undefined` to bypass `powerView.side_id !== viewingSide` in `auditDiplomacyView` when a diplomacy entry also omits `side_id`.
* **How to Fix**:
  1. Add explicit `nullable?: boolean` metadata to `ProtocolAllowlistNode` (defaulting to non-nullable for required containers, record values, and array elements) so `auditAgainstAllowlist` rejects `null`/`undefined` on non-nullable paths with `TAINTED_GROUND_TRUTH_FIELD`.
  2. Validate `IntelMemoryBank`, `StrategicMemoryBank`, and parsed role outputs structurally (via `validateAgainstJsonSchema`, as `sealMemoryEnvelope` already does) or guard required fields/types before dereferencing in `memory.ts`, `prompts.ts`, and `auditStrategicBankNestedScopes` (`isPlainObject(archived)`).
  3. Explicitly assert `typeof view.viewing_side === "string" && isValidIdentifier(view.viewing_side)` in `auditFowView` and `auditTheaterFowSlice`.
* **Tests to Add**: Add negative unit tests in `prompt_assembly_and_hygiene.test.js` and `memory_and_envelope.test.js` passing `directive_history: [null]`, `spotted_ground_units: null`, `viewing_side: undefined`, `bank.analytical: null`, `stage1Reports: [null]`, `sectorBrief.brief: null`, and `retryFeedback.errors: null`, asserting structured `{ ok: false }` results with zero uncaught exceptions.

---

### [🟡 Major] CODE-004: National Supply Distribution Uses `7_000`/`3_000` Thresholds Instead of the `0..=100` Scale
* **Location**: `packages/agent-prompts-and-memory/src/prompt_packing.ts:448-454` (`buildNationalTheaterAggregates`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
        if (hex.supply_level >= 7_000) {
          supplyGood += 1;
        } else if (hex.supply_level >= 3_000) {
          supplyModerate += 1;
        } else {
          supplyLow += 1;
        }
  ```
* **What's Wrong**: In Open-Hex, `hex.supply_level` is on a `0..=100` scale (`crates/ground_and_supply/src/lib.rs:62` defines `pub const MAX_SUPPLY_CAP: u16 = 100`), not basis points (`0..=10_000`). On any real `FowView` emitted by the simulation engine (for example, friendly hexes at `supply_level: 100` and `supply_level: 60`), `buildNationalTheaterAggregates` compares against `7_000` and `3_000` and classifies 100% of friendly hexes into `supply_distribution.low` (`{ good: 0, moderate: 0, low: N }`), systematically misreporting national supply health to `intelligence_office`, `civilian_leadership`, and `high_command`.
* **How to Fix**: Change the thresholds in `buildNationalTheaterAggregates` to the `0..=100` scale (`>= 70` for `good`, `>= 30` for `moderate`, `< 30` for `low`, aligned with `MAX_SUPPLY_CAP = 100`).
* **Tests to Add**: Add a unit test in `prompt_assembly_and_hygiene.test.js` with friendly hexes at `supply_level` values `100`, `70`, `69`, `30`, `29`, and `0` and assert exact `{ good: 2, moderate: 2, low: 2 }` distribution counts in the assembled national prompt.

### [🟡 Major] CODE-005: JSON-Escaped Unpaired Surrogates Bypass `isWellFormed()` in Stage 1–3 Parsers and `unsealMemoryEnvelope`
* **Location**: `packages/agent-prompts-and-memory/src/parsers.ts:62-134`, `packages/agent-prompts-and-memory/src/memory.ts:1230-1312` (`parseRawLlmJsonObject`, `unsealMemoryEnvelope`)
* **Contributing Lenses**: `security`
* **Verbatim Evidence**:
  ```ts
  // packages/agent-prompts-and-memory/src/parsers.ts:91-94
  let parsed: unknown;
  try {
    parsed = JSON.parse(rawJson);
  } catch (caughtError) {
  ```
  ```ts
  // packages/agent-prompts-and-memory/src/memory.ts:1263-1267
  let parsedInner: unknown;
  try {
    parsedInner = JSON.parse(typedEnvelope.payload_utf8);
  } catch (caughtError) {
  ```
* **What's Wrong**: Both `parseRawLlmJsonObject` (`parsers.ts:63`) and `unsealMemoryEnvelope` (`memory.ts:1231`) check `.isWellFormed()` only on the raw JSON string *before* `JSON.parse` and never call `hasWellFormedStringsDeep` *after* `JSON.parse`. An ASCII JSON escape for a lone surrogate (e.g., `"\\ud800"` inside any narrative string or object key) is well-formed UTF-16 as raw text (`rawJson.isWellFormed() === true`) and passes SHA-256 verification, yet decodes via `JSON.parse` into an unpaired UTF-16 surrogate (`isWellFormed() === false`). This lets ill-formed strings pass all four Stage 1–3 parsers and `unsealMemoryEnvelope`, causing downstream `applyIntelligenceAnalyticalUpdate`, `applyStrategicMemoryUpdate`, `syncIntelSightingsFromFowView`, and `sealMemoryEnvelope` calls to permanently fail with `ILL_FORMED_UTF16` or silently corrupt text to `U+FFFD` across UTF-8/Rust boundaries.
* **How to Fix**: Run `hasWellFormedStringsDeep(parsed, MAX_JSON_DEPTH)` immediately after `JSON.parse` in both `parseRawLlmJsonObject` (`parsers.ts`) and `unsealMemoryEnvelope` (`memory.ts`), failing closed with `INVALID_JSON` (`ILL_FORMED_UTF16`) whenever any decoded string or property key is ill-formed.
* **Tests to Add**: Add unit tests in `stage_parsers_and_subtree.test.js` and `memory_and_envelope.test.js` with JSON inputs containing `"\\ud800"` and `"\\udfff"` in narrative fields and assert `INVALID_JSON` rejection from all Stage 1–3 parsers and `unsealMemoryEnvelope`.

### [🟡 Major] CODE-006: Stage 3 Validator Dereferences `fowView` Pre-Audit and Fails Open on `fowView` Map Bounds
* **Location**: `packages/agent-prompts-and-memory/src/stage3_validator.ts:163-192` (`validateStage3Context`)
* **Contributing Lenses**: `security`
* **Verbatim Evidence**:
  ```ts
    if (
      context.fowView !== undefined &&
      (context.mapBounds.map_width !== context.fowView.map_width ||
        context.mapBounds.map_height !== context.fowView.map_height)
    ) {
  ```
  ```ts
  } else if (context.fowView !== undefined) {
    effectiveMapBounds = {
      mapWidth: context.fowView.map_width,
      mapHeight: context.fowView.map_height
    };
  }
  ```
* **What's Wrong**:
  1. `validateStage3Context` reads `context.fowView.map_width` and `context.fowView.map_height` before `auditFowView(context.fowView)` executes at line 188; passing `fowView: null as unknown as FowView` throws an uncaught `TypeError` instead of returning a `PromptMemoryResult` error.
  2. When `context.mapBounds` is omitted and `context.fowView` is supplied, `map_width` and `map_height` are never validated with `isSafeIntegerInRange(..., 1, 65_535)`. If a malformed `fowView` omits `map_width`/`map_height` or sets them to `NaN`/non-integers, `coord.x >= effectiveMapBounds.mapWidth` in `checkCoordBounds` (`stage3_validator.ts:491-497`) evaluates to `false` and silently fails open on all Stage 3 hex coordinate bounds checks.
* **How to Fix**: Reject non-plain-object `fowView`/`theaterSlice` and run `auditFowView`/`auditTheaterFowSlice` before reading `map_width`/`map_height`, and enforce `isSafeIntegerInRange(context.fowView.map_width, 1, 65_535)` and `isSafeIntegerInRange(context.fowView.map_height, 1, 65_535)` before constructing `effectiveMapBounds`.
* **Tests to Add**: Add tests in `stage_parsers_and_subtree.test.js` passing `fowView: null`, `fowView.map_width = 0`, `fowView.map_width = undefined`, and `fowView.map_height = 70_000` with omitted `mapBounds`, asserting structured failure without uncaught exceptions.

### [🟡 Major] CODE-007: Stage 3 Validator Accepts `assemble_fleet` Owned by Unspawned or Capitulated Minor Nations
* **Location**: `packages/agent-prompts-and-memory/src/stage3_validator.ts:778-785`, `packages/agent-prompts-and-memory/src/subtree.ts:53-69` (`validateNavalSubPlan`, `isNationControlledByMajorPower`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
  if (nation.kind === "minor") {
    const minorView = getOwnProperty(diplomacy.minor_nations, nation.id);
    return minorView !== undefined && minorView.controlling_major_power === majorPowerId;
  }
  ```
* **What's Wrong**: When a `FowView` or `TheaterFowSlice` contains a minor nation (e.g., `"romania"`) with `controlling_major_power: "germany"` but `capitulated: true` or `spawned: false`, `parseAndValidateTheaterOperationalOutput` returns `{ ok: true }` for an `assemble_fleet` mission specifying `owner_nation: { kind: "minor", id: "romania" }`. Downstream Cut 5 `crates/tactical_executor/src/validation.rs:86-96` (`is_nation_controlled_by_power`) requires `status.spawned && !status.capitulated && status.controlling_major_power == Some(active_power)` and rejects the mission with `ForeignOwner`, breaking Stage 3 pre-move parity (`G-4`).
* **How to Fix**: Require `minorView.spawned === true && minorView.capitulated === false` when verifying minor-nation control/ownership for `assemble_fleet` (and audit whether `isNationControlledByMajorPower` itself should enforce active minor status or provide a dedicated active-owner check matching Cut 5 `is_nation_controlled_by_power`), failing closed with `SUBTREE_OWNERSHIP_VIOLATION`.
* **Tests to Add**: Add tests in `stage_parsers_and_subtree.test.js` with `assemble_fleet` targeting a controlled minor nation with `spawned: false` and another with `capitulated: true`, asserting `SUBTREE_OWNERSHIP_VIOLATION`.

### [🟡 Major] CODE-008: `synthesizeFallbackStandingDirectives` Omits `fowView` Power-to-Side Isolation and Carried-Forward Integrity Checks
* **Location**: `packages/agent-prompts-and-memory/src/memory.ts:956-968` (`synthesizeFallbackStandingDirectives`)
* **Contributing Lenses**: `agentic_security / general`
* **Verbatim Evidence**:
  ```ts
  if (
    powerTopology.side_id !== strategicBank.side_id ||
    strategicBank.major_power_id !== majorPowerId ||
    fowView.viewing_side !== strategicBank.side_id
  ) {
  ```
* **What's Wrong**:
  1. **Missing `fowView.diplomacy.major_powers` side alignment**: Unlike `buildRolePrompt` (`prompts.ts:269-278`) and `syncIntelSightingsFromFowView` (`memory.ts:277-290`), `synthesizeFallbackStandingDirectives` never verifies that `majorPowerId` exists in `fowView.diplomacy.major_powers` and has `side_id === fowView.viewing_side`. If `fowView` belongs to `"allies"` and lists `"germany"` as `"axis"` (or omits `"germany"`), while a mismatched `roleTopology`/`strategicBank` pairs `"germany"` with `"allies"`, the function returns `{ ok: true }` instead of `CROSS_FACTION_ISOLATION_VIOLATION`.
  2. **Missing well-formedness and duplicate-theater validation on carried-forward directives**: `synthesizeFallbackStandingDirectives` checks `fallbackReason.isWellFormed()` (line 922) but omits `hasWellFormedStringsDeep(strategicBank)` and `validateTheaterDirectivesStructure(priorActive.theater_directives, ...)` (enforced in `applyStrategicMemoryUpdate` at lines 594 and 623), letting malformed UTF-16 strings or duplicate theater directives in `strategicBank.active_standing_directives` propagate into downstream agent directives.
* **How to Fix**: Look up `const viewPowerEntry = getOwnProperty(fowView.diplomacy.major_powers, majorPowerId);` and return `CROSS_FACTION_ISOLATION_VIOLATION` if absent or if `viewPowerEntry.side_id !== fowView.viewing_side`. Also run `hasWellFormedStringsDeep(strategicBank)` (`INVALID_JSON`) and `validateTheaterDirectivesStructure(priorActive.theater_directives, ...)` (`SCHEMA_VALIDATION_FAILED`) before carrying forward directives.
* **Tests to Add**: Add tests in `memory_and_envelope.test.js` covering mismatched/missing `fowView.diplomacy.major_powers[majorPowerId]`, lone surrogates in `strategicBank`, and duplicate `theater_command_id` in `active_standing_directives`.

### [🟡 Major] CODE-009: `projectProviderStructuredOutputSchema` Breaks Optional `enum` Nullability, Nullable Containers, and Bare `additionalProperties` Guards
* **Location**: `packages/agent-prompts-and-memory/src/provider_projection.ts:129-155, 245-268` (`makeProjectedSchemaNullable`, `projectNode`, `projectProviderStructuredOutputSchema`)
* **Contributing Lenses**: `authenticity / general`
* **Verbatim Evidence**:
  ```ts
  // packages/agent-prompts-and-memory/src/provider_projection.ts:148-154
    if (typeof projected.type === "string") {
      return { ...projected, type: [projected.type, "null"] };
    }
    return { anyOf: [projected, { type: "null" }] };
  }
  ```
  ```ts
  // packages/agent-prompts-and-memory/src/provider_projection.ts:245-251
    if (schemaNode.type === "array") {
      return projectArrayNode(schemaNode, nodePath);
    }

    if (schemaNode.type === "object" || Object.hasOwn(schemaNode, "properties")) {
      return projectObjectNode(schemaNode, nodePath, preferredFirstProperty);
    }
  ```
* **What's Wrong**:
  1. **Optional `enum`/`const` fields reject `null`**: When `projectObjectNode` promotes an optional property `{ type: "string", enum: ["fast", "slow"] }` (or rewritten `const` / collapsed string `oneOf`) to a required nullable field, `makeProjectedSchemaNullable` rewrites it to `{ type: ["string", "null"], enum: ["fast", "slow"] }` without allowing `null` in `enum` or wrapping in `anyOf`. Because Draft 2020-12 evaluates `enum` independently of `type`, `{ mode: null }` fails validation with `ENUM_MISMATCH`.
  2. **Nullable arrays drop `items`**: `{ type: ["array", "null"], items: { type: "string" } }` misses `schemaNode.type === "array"` and silently drops `items`, producing an invalid item-less array schema `{ type: ["array", "null"] }`.
  3. **Nullable objects lose `"null"`**: `{ type: ["object", "null"], properties: { a: { type: "string" } }, required: ["a"], additionalProperties: false }` enters `projectObjectNode`, which hardcodes `projected.type = "object"` and strips `"null"`.
  4. **Bare schema-valued `additionalProperties` bypasses fail-closed guard**: `{ additionalProperties: { type: "string" } }` or `{ additionalProperties: true }` (omitting `type: "object"` and `properties`) skips `projectObjectNode`, silently strips `additionalProperties`, and returns `{ ok: true, value: {} }` instead of `INVALID_CONFIGURATION`.
* **How to Fix**:
  1. In `makeProjectedSchemaNullable`, when `Array.isArray(projected.enum)` (and `null` is not already an element), wrap `{ anyOf: [projected, { type: "null" }] }` (or append `null` alongside `"null"` in `type`).
  2. Hoist the `Object.hasOwn(schemaNode, "additionalProperties") && schemaNode.additionalProperties !== false` fail-closed check to the top of `projectNode` alongside `propertyNames`.
  3. Handle array-valued `type` containing `"array"` or `"object"` in `projectNode` by projecting the structured container branch and combining with `{ type: "null" }` via `anyOf`.
* **Tests to Add**: Add unit tests in `schema_and_validator.test.js` validating `{ mode: null }` on projected optional `enum`/`const` schemas, projecting `{ type: ["array", "null"], items: ... }` and `{ type: ["object", "null"], properties: ... }`, and rejecting bare `{ additionalProperties: { type: "string" } }` with `INVALID_CONFIGURATION`.

### [🟡 Major] CODE-010: `validateAgainstJsonSchema` `const`/`enum` Checks Falsely Accept `NaN`, `Infinity`, `undefined`, and Extra `undefined` Keys
* **Location**: `packages/agent-prompts-and-memory/src/json_schema_validator.ts:589-615`, `packages/agent-prompts-and-memory/src/results.ts:323-328` (`validateAgainstJsonSchema`, `canonicalJsonStringify`)
* **Contributing Lenses**: `authenticity / general`
* **Verbatim Evidence**:
  ```ts
    if (Object.hasOwn(schemaNode, "const")) {
      try {
        if (canonicalJsonStringify(value) !== canonicalJsonStringify(schemaNode.const)) {
          return candidateFail(path, "CONST_MISMATCH", "Value does not match the required constant.");
        }
  ```
* **What's Wrong**: `canonicalJsonStringify` (`results.ts:323-328, 351`) serializes non-finite numbers (`NaN`, `Infinity`, `-Infinity`) and non-JSON primitives (`undefined`, functions, symbols) as `"null"` and drops object properties whose value is `undefined`. Consequently, `validateAgainstJsonSchema({ const: null }, undefined)`, `validateAgainstJsonSchema({ const: null }, NaN)`, `validateAgainstJsonSchema({ enum: [null, "a"] }, Infinity)`, and `validateAgainstJsonSchema({ const: { a: 1 } }, { a: 1, extra: undefined })` all falsely return `{ ok: true }` instead of `SCHEMA_VALIDATION_FAILED` (`CONST_MISMATCH` / `ENUM_MISMATCH`).
* **How to Fix**: Implement a strict JSON-value deep-equality helper (checking exact primitive types, `Number.isFinite` on numbers, exact own-key equality including rejecting own `undefined`/non-JSON values) for `const`, `enum`, and `uniqueItems` comparisons rather than relying on lossy `"null"` stringification.
* **Tests to Add**: Add negative unit tests in `schema_and_validator.test.js` testing `NaN`, `Infinity`, `undefined`, and `{ a: 1, extra: undefined }` against `{ const: null }`, `{ enum: [null, "a"] }`, and `{ const: { a: 1 } }`.

### [🟡 Major] CODE-011: Strategic Memory Compaction and Sealing Ignore Count/Text Caps, Evict Unsorted Notes, and Skip Truncating Default Directives
* **Location**: `packages/agent-prompts-and-memory/src/memory.ts:705-712, 799-805, 1120-1129`, `packages/agent-prompts-and-memory/src/memory_compaction.ts:648-708` (`applyStrategicMemoryUpdate`, `sealMemoryEnvelope`, `compactStrategicMemoryBank`)
* **Contributing Lenses**: `authenticity / general`
* **Verbatim Evidence**:
  ```ts
  // packages/agent-prompts-and-memory/src/memory.ts:799-805
          if (priorDirective !== undefined) {
            reconciledDirectives.push(truncateTheaterDirective(priorDirective, maxText));
          } else {
            reconciledDirectives.push(buildDefaultDefensiveDirective(theaterId));
          }
  ```
  ```ts
  // packages/agent-prompts-and-memory/src/memory_compaction.ts:693-705
  } else {
    while (measureBytes() > maxBytes && mutable.directive_history.length > 0) {
      mutable.directive_history.shift();
    }
    while (measureBytes() > maxBytes && mutable.strategic_notes.length > 0) {
      mutable.strategic_notes.pop();
    }
  ```
* **What's Wrong**:
  1. **Default directives bypass `maxEntryTextBytes`**: In `applyStrategicMemoryUpdate` (`memory.ts:803`), newly synthesized directives for omitted active theaters call `buildDefaultDefensiveDirective(theaterId)` without `truncateTheaterDirective(..., maxText)`. Its 58-byte `objectives_summary` violates `maxEntryTextBytes` whenever `maxEntryTextBytes < 58` (even in existing `memory_and_envelope.test.js:527-555`, which configures `maxEntryTextBytes: 48`).
  2. **`sealMemoryEnvelope` ignores strategic count and text caps**: For `StrategicMemoryBank`, `sealMemoryEnvelope` (`memory.ts:1120-1129`) only calls `compactStrategicMemoryBank(..., "combined")`, which enforces only `maxStrategicBankBytes`. When the bank fits within `maxStrategicBankBytes`, `maxStrategicEntries`, `maxDirectiveHistoryEntries`, and `maxEntryTextBytes` are silently ignored (unlike `IntelMemoryBank`, which enforces all caps).
  3. **Unsorted `strategic_notes` eviction in `"combined"` mode**: When a sealed `StrategicMemoryBank` exceeds `maxStrategicBankBytes`, `compactStrategicMemoryBank` pops from the tail of `strategic_notes` without sorting by `(priority DESC, turn_recorded DESC, id ASC)`, evicting a high-priority note placed at the end while retaining a lower-priority note at index 0.
  4. **Uncapped pre-existing `directive_history` when `active_standing_directives === null`**: In `applyStrategicMemoryUpdate` (`memory.ts:705-712`), slicing `directive_history` to `maxDirectiveHistoryEntries` runs only inside `if (bank.active_standing_directives !== null)`, leaving oversized pre-existing history untrimmed when `active_standing_directives` was `null`.
* **How to Fix**:
  1. Wrap `buildDefaultDefensiveDirective(theaterId)` with `truncateTheaterDirective(..., maxText)` in `applyStrategicMemoryUpdate`.
  2. In `"combined"` mode of `compactStrategicMemoryBank` (and prior to note eviction in all modes), enforce `maxEntryTextBytes` truncation on directive/note strings, trim `directive_history` to the newest `maxDirectiveHistoryEntries`, and sort/cap `strategic_notes` by `(priority DESC, turn_recorded DESC, id ASC)` to `maxStrategicEntries` before byte-cap eviction.
  3. Apply the `maxDirectiveHistoryEntries` slice in `applyStrategicMemoryUpdate` whenever `hasDirectivesUpdate` is true regardless of whether `bank.active_standing_directives` was `null`.
* **Tests to Add**: Add assertions in `memory_and_envelope.test.js` verifying `utf8ByteLength(entry.objectives_summary) <= maxEntryTextBytes` on default directives, sealing a strategic bank with explicit `maxStrategicEntries`/`maxDirectiveHistoryEntries`/`maxEntryTextBytes` and reverse-priority notes, and updating directives when `active_standing_directives === null` with oversized `directive_history`.

### [🟡 Major] CODE-012: Retry-Feedback Capping Omits `\n` Join Cost and Combined Budget Ceiling, Causing False `PROMPT_BUDGET_INSUFFICIENT`
* **Location**: `packages/agent-prompts-and-memory/src/prompt_packing.ts:1087-1190, 1337-1370` (`serializeCappedRetryFeedback`, `packRolePromptContext`)
* **Contributing Lenses**: `authenticity / general`
* **Verbatim Evidence**:
  ```ts
    dynamicContext = `${bucketsContext}\n${retryResult.value.text}`;
    retryTokens = retryResult.value.tokens;
    retryTruncated = retryResult.value.truncated;
  }
  ...
  if (finalTotalTokensResult.value > budgetConfig.maxPromptTokens) {
  ```
* **What's Wrong**: `packRolePromptContext` packs Buckets 1–4 up to `bucketsMaxCeiling = maxPromptTokens - retryReserveTokens` using `${staticPrefix}\n${bucketsContext}`, then calls `serializeCappedRetryFeedback` to cap `retryResult.value.text` standalone to `<= retryReserveTokens` without counting the `"\n"` separator prepended at line 1346 or measuring the combined prompt total. Under the default estimator (`Math.ceil(utf8Bytes / 4)`), when `utf8ByteLength(`${staticPrefix}\n${bucketsContext}`) === 4 * bucketsMaxCeiling` (e.g., `1600` bytes for ceiling `400`) and `utf8ByteLength(retryText) === 4 * retryReserveTokens` (`400` bytes for reserve `100`), the joined prompt is `2001` bytes (`501 > 500`), causing Attempt 2 to fail with `PROMPT_BUDGET_INSUFFICIENT` even though Attempt 1 succeeded and `retryFeedback` fit its reserve. The same failure occurs for super-additive custom `estimateTokens` callbacks.
* **How to Fix**: Pass `${staticPrefix}\n${bucketsContext}` and `maxPromptTokens` into `serializeCappedRetryFeedback` and validate every candidate serialization (including minimal framing) against both `estimateTokens("\n" + candidateText) <= retryReserveTokens` and `estimateTokens(`${staticPrefix}\n${bucketsContext}\n${candidateText}`) <= maxPromptTokens`, leaving Buckets 1–4 untouched for KV-cache prefix reuse.
* **Tests to Add**: Add a tight-ceiling Attempt 1 vs. Attempt 2 boundary test in `prompt_assembly_and_hygiene.test.js` where `${staticPrefix}\n${bucketsContext}` hits exact `4 * (maxPromptTokens - retryReserveTokens)` bytes plus a super-additive custom `estimateTokens` test.

### [🟡 Major] CODE-013: Empty Truncated Bucket Shells Bloat Framing, Displace Bucket 2 Items, and Fail Valid Tight Budgets
* **Location**: `packages/agent-prompts-and-memory/src/prompt_packing.ts:491-508, 1243-1331` (`renderPackableBucket`, `packRolePromptContext`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
    if (section.kind === "list") {
      if (section.items.length > 0 || bucket.omittedCount > 0) {
        payload[section.key] = section.items;
      }
    } else if (section.value !== null && section.value !== undefined) {
  ```
* **What's Wrong**: When a bucket is truncated (`bucket.omittedCount > 0`), `renderPackableBucket` emits every list section key as an empty array (`"combat_reports":[]`, `"directive_history":[]`, `"strategic_notes":[]`, `"turn_events":[]`, `"allied_powers_read_only":[]`, etc.) alongside `omitted_count` and `truncation_reason`, and `packRolePromptContext` does not reserve minimal omission-marker framing upfront for Buckets 2–4. As a result:
  1. Calling `buildCivilianLeadershipPrompt` with `maxPromptTokens = staticTokens + bucket1Tokens + retryReserveTokens + 40` passes the Bucket 1 check (`line 1243`), empties Buckets 2–4, yet emits ~95 tokens of empty shells and fails at line 1297 with `PROMPT_BUDGET_INSUFFICIENT` despite 40 tokens of headroom.
  2. When remaining tokens fit Bucket 2 (`100` of `110` tokens) with little slack for Buckets 3–4, the ~63 tokens of empty Buckets 3–4 shells push the combined prompt over `bucketsMaxCeiling`, causing lines 1291–1295 to evict higher-priority Bucket 2 frontline/report items just to pay for empty list keys in Buckets 3–4.
* **How to Fix**: Omit empty list keys (`section.items.length === 0`) in `renderPackableBucket` even when `omittedCount > 0`, and account for minimal bucket omission-marker framing upfront before allocating Bucket 2 (or omit fully emptied trailing bucket blocks when remaining budget after Bucket 1 cannot fit their framing).
* **Tests to Add**: Add tight-budget unit tests in `prompt_assembly_and_hygiene.test.js` verifying that Bucket 1 + `retryReserveTokens` + small headroom succeeds without failing on empty Bucket 2–4 shells and that empty Buckets 3–4 never displace Bucket 2 items.

### [🟡 Major] CODE-014: Prompt Packing Drops Bucket 4 `secondary_sightings` for Non-Intel National Roles and Omits Theater Bucket 1 `own_diplomacy_summary`
* **Location**: `packages/agent-prompts-and-memory/src/prompt_packing.ts:708-741, 837-859` (`buildNationalBuckets`, `buildTheaterBuckets`)
* **Contributing Lenses**: `authenticity / general`
* **Verbatim Evidence**:
  ```ts
  // packages/agent-prompts-and-memory/src/prompt_packing.ts:708-722
  const bucket4Sections: BucketSection[] = [];
  if (archetype === "intelligence_office" && input.intelBank !== undefined && input.intelBank !== null) {
    bucket4Sections.push({
      key: "intel_analytical",
      kind: "value",
      value: input.intelBank.analytical
    });
    if (secondarySightings.length > 0) {
      bucket4Sections.push({
        key: "secondary_sightings",
        kind: "list",
        items: [...secondarySightings]
      });
    }
  } else if (
  ```
* **What's Wrong**: Two documented `design.md` §2.3.3 bucket projections are silently dropped:
  1. In `buildNationalBuckets`, `secondarySightings` (sightings beyond index 15) is nested inside `if (archetype === "intelligence_office")`. Calling `buildCivilianLeadershipPrompt` or `buildHighCommandPrompt` with an `intelBank` holding >16 sightings silently discards sightings `16..` without recording an `omitted_count` or `"bucket4"` truncation—even though only `intelBank.analytical` is restricted to `intelligence_office`.
  2. In `buildTheaterBuckets`, Bucket 1 includes `header` and `own_pending_decisions` but omits the compact `own_diplomacy_summary` specified for Bucket 1 in `design.md` §2.3.3 despite `activeView.diplomacy.major_powers` being available on both `FowView` and `TheaterFowSlice`.
* **How to Fix**: Move the `if (secondarySightings.length > 0)` push outside the `archetype === "intelligence_office"` branch in `buildNationalBuckets` (keeping `intel_analytical` exclusive to `intelligence_office`), and factor `majorPowerSummary` construction into a shared helper used in Bucket 1 of both `buildNationalBuckets` and `buildTheaterBuckets`.
* **Tests to Add**: Add unit tests in `prompt_assembly_and_hygiene.test.js` supplying 20 sightings to `buildCivilianLeadershipPrompt`/`buildHighCommandPrompt` (verifying `secondary_sightings` in Bucket 4) and asserting `own_diplomacy_summary` presence in Stage 1 and Stage 3 theater Bucket 1.

### [🟡 Major] CODE-015: `parseAndTranslateStage2Output` Reports Root Path `"$"` Instead of `$.strategic_actions[i]` on Action Validation Failure
* **Location**: `packages/agent-prompts-and-memory/src/parsers.ts:502-507` (`parseAndTranslateStage2Output`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
  for (let index = 0; index < rawActions.length; index += 1) {
    const candidateAction = rawActions[index];
    const canonicalCheck = validateAgainstJsonSchema(TURN_ACTION_SCHEMA, candidateAction);
    if (!canonicalCheck.ok) {
      return canonicalCheck;
    }
  ```
* **What's Wrong**: When `strategic_actions[1]` fails `TURN_ACTION_SCHEMA` (e.g., `{ domain: "economy", action: { kind: "develop_mine", hex: { x: -1, y: 0 } } }`), `validateAgainstJsonSchema(TURN_ACTION_SCHEMA, candidateAction)` evaluates the element at root `"$"` and returns `details: [{ path: "$", ... }]` verbatim. When Cut 7 forwards these diagnostics into `RetryErrorFeedback`, the LLM is told the top-level JSON root failed rather than `$.strategic_actions[1]`.
* **How to Fix**: Re-prefix every detail `path` in `canonicalCheck.error.details` by replacing the leading `"$"` with `` `$.strategic_actions[${index}]` `` before returning the error result.
* **Tests to Add**: Add a unit test in `stage_parsers_and_subtree.test.js` with a malformed action at index `1` of `strategic_actions` and assert that returned `error.details[*].path` begins with `$.strategic_actions[1]`.

### [🟡 Major] CODE-016: Hand-Rolled Comment and String Scanners in `scripts/lint.mjs` Have Parser-Differential Bypasses and False Positives
* **Location**: `packages/agent-prompts-and-memory/scripts/lint.mjs:19-118` (`stripComments`, `stripStringLiterals`)
* **Contributing Lenses**: `authenticity / security / general`
* **Verbatim Evidence**:
  ```js
    if (current === "\"" || current === "'" || current === "`") {
      stringQuote = current;
      output += current;
      index += 1;
      continue;
    }
  ```
  ```js
    if (current === "/" && next === "/") {
      while (index < sourceText.length && sourceText[index] !== "\n") {
        index += 1;
      }
      continue;
    }
  ```
* **What's Wrong**: `scripts/lint.mjs` is the sole deterministic verifier for `INV-7` (browser CSP safety: zero `node:*`, zero `eval`/`new Function`, zero network I/O), yet it relies on hand-rolled character scanners with four concrete parser differentials:
  1. **Template literal `${...}` interpolations stripped & nested backticks desync**: `stripStringLiterals` discards everything between matching backticks without parsing `${...}`, so `` `${eval("1+1")}:${fetch(url)}:${new Function("return 1")()}` `` passes with exit `0`; nested template literals (`` `Hint: ${flag ? `avoid eval(x)` : ""}` ``) trigger false positives; and quoted backticks (`` `v=${text.replace("`", "'")}` ``) invert quote parity and hide subsequent `fetch(...)` calls.
  2. **Unrecognized RegExp literals**: A valid regex containing a quote (`const RE = /"/g;`) flips `stringQuote`, either hiding subsequent `fetch(...)`/`eval(...)` calls (false negative) or exposing harmless strings as live code (false positive); a regex containing `/*` (`/[/*]/`) enters block-comment mode and discards the rest of the file.
  3. **Single-line block comments fuse adjacent tokens**: `stripComments` (lines 56–69) strips `/* ... */` to `""` rather than `" "`, turning `new/*c*/Function(...)`, `return/*c*/eval(s)`, `await/*c*/fetch(u)`, and `from/*c*/"node:fs"` into `newFunction(...)`, `returneval(s)`, `awaitfetch(u)`, and `from"node:fs"`, bypassing every downstream regex.
  4. **ECMAScript line terminators ignored**: `stripComments` (lines 49–54) terminates `//` comments only on `"\n"`, ignoring `\r`, `\u2028`, and `\u2029`, so code after `// note\u2028import fs from "node:fs"; eval(x);` executes in TS/Node/browsers while `stripComments` strips it completely.
* **How to Fix**: Replace `stripComments`, `stripStringLiterals`, and regex scanning with TypeScript's real AST parser (`typescript` is already installed in root `devDependencies`): parse each file via `ts.createSourceFile(filePath, rawSource, ts.ScriptTarget.Latest, true)` and walk AST nodes (`ts.forEachChild`) so comments, regex literals, template expressions, and Unicode line terminators are handled identically to `tsc`/V8.
* **Tests to Add**: Covered with `CODE-020`—add negative and positive fixtures covering `${eval(...)}`, nested template literals, `/["']/` and `/[/*]/` regexes, `new/*c*/Function(...)`, and `\u2028` line terminators.

### [🟡 Major] CODE-017: Regex Denylist in `scripts/lint.mjs` Misses Global `Function`, Node Imports, Indirect Calls, and DOM Network APIs, and False-Positives on Safe Code
* **Location**: `packages/agent-prompts-and-memory/scripts/lint.mjs:170-196` (`scanFileForForbiddenUsage`)
* **Contributing Lenses**: `authenticity / security / general`
* **Verbatim Evidence**:
  ```js
  const forbiddenNodeImportPattern =
    /\b(?:from\s+["']node:|import\s*\(\s*["']node:|require\s*\(\s*["']node:)/g;
  ...
    { label: "eval", pattern: /\beval\s*\(/ },
    { label: "indirect eval", pattern: /\b(?:globalThis|window|self)\s*\.\s*eval\b/ },
    { label: "new Function", pattern: /\bnew\s+Function\s*\(/ },
    { label: "Function constructor", pattern: /(?:^|[^\w.$])Function\s*\(/ },
    { label: "fetch", pattern: /\bfetch\s*\(/ },
  ```
* **What's Wrong**:
  1. **`globalThis.Function` / `new globalThis.Function` missed**: Unlike `eval` and `fetch`, there is no `(?:globalThis|window|self)\s*\.\s*Function\b` rule, and line 186 actively excludes `.`, so `globalThis.Function(...)`, `new globalThis.Function(...)`, `window.Function(...)`, and `self.Function(...)` pass undetected.
  2. **Indirect, optional, aliased, and bracket dynamic calls missed**: `(0, eval)(code)`, `eval?.(code)`, `fetch?.(url)`, `Function?.(code)`, `const fn = eval`, `globalThis["eval"]`/`["Function"]`/`["fetch"]`, and `(() => {}).constructor(code)` all bypass `\s*\(`.
  3. **Node built-in import bypasses & string false positives**: `forbiddenNodeImportPattern` misses side-effect imports (`import "node:fs"`), whitespace-free `from"node:fs"`, template/computed dynamic imports (`` import(`node:fs`) ``, `import(spec)`), bare Node built-ins (`from "fs"`, `from "crypto"`, `require("child_process")`), and `process.getBuiltinModule("fs")`; meanwhile, scanning `commentFree` triggers false positives on harmless string constants like `'Avoid import("node:fs")'`.
  4. **DOM network APIs unchecked**: Because `tsconfig.json:4` sets `"lib": ["ES2024", "DOM"]`, `XMLHttpRequest`, `WebSocket`, `EventSource`, `navigator.sendBeacon`, `Worker`, `SharedWorker`, and `importScripts` compile cleanly yet are never checked despite `INV-7` forbidding all network I/O.
  5. **Safe method-call false positives**: `/\bfetch\s*\(/` and `/\beval\s*\(/` match member calls like `cache.fetch(key)` or `evaluator.eval(expr)` (and emit duplicate violations for `globalThis.fetch(url)`).
* **How to Fix**: In the AST-based linter, enforce a strict **allowlist** on static `ImportDeclaration` / `ExportDeclaration` module specifiers (only relative `./`/`../` and `@open-hex/protocol-types` / `@open-hex/protocol-types/*`), forbid all dynamic `import(...)` and `require(...)` calls, reject identifier references or global/bracket property accesses targeting `eval`, `Function`, `AsyncFunction`, `GeneratorFunction`, `fetch`, `XMLHttpRequest`, `WebSocket`, `EventSource`, `sendBeacon`, `Worker`, `SharedWorker`, `importScripts`, `process`, or `getBuiltinModule` (plus `.constructor(...)` and string-arg `setTimeout`/`setInterval`), while ignoring ordinary non-global property accesses (`obj.fetch(...)`) and string literal text.
* **Tests to Add**: Add unit tests covering each forbidden form above plus safe `'Avoid import("node:fs")'` and `cache.fetch(key)` false-positive regressions.

### [🟡 Major] CODE-018: `scripts/lint.mjs` Fails Open When `dist/` Is Missing/Empty and Silently Skips Symlinks and `.cts`/Uppercase Extensions
* **Location**: `packages/agent-prompts-and-memory/scripts/lint.mjs:123-139, 205-228` (`collectCodeFiles`, `main`)
* **Contributing Lenses**: `authenticity / security`
* **Verbatim Evidence**:
  ```js
  const distFiles = collectCodeFiles(distDirectory);

  if (sourceFiles.length === 0) {
    violations.push("src/ contains zero TypeScript source files");
  }
  ```
* **What's Wrong**:
  1. `design.md` §2.2.1, §4.3.1, and `scripts/lint.mjs:2-3` require scanning both `src/**` and compiled `dist/**`, yet `collectCodeFiles(distDirectory)` returns `[]` when `dist/` is missing or empty and `main()` only guards `sourceFiles.length === 0`. Running `pnpm lint` before `build` or against a cleaned `dist/` prints `Lint passed: checked N src file(s), 0 dist file(s)` and exits `0` without checking compiled output.
  2. `collectCodeFiles` (lines 129–137) uses `Dirent.isDirectory()` / `Dirent.isFile()`, both of which return `false` for symbolic links (silently skipping symlinked files/directories that `tsc` and Node still resolve), checks `path.extname(entry.name)` case-sensitively (missing uppercase extensions on Windows/macOS), and omits `.cts` (valid under `NodeNext`).
* **How to Fix**: Fail closed when `distFiles.length === 0` (recording a violation if `dist/` is missing or has zero compiled JS files), reject or resolve symbolic links safely within `PACKAGE_ROOT` via `fs.lstatSync`/`fs.realpathSync`, normalize `path.extname(entry.name).toLowerCase()`, and add `.cts` to `SOURCE_EXTENSIONS`.
* **Tests to Add**: Add unit tests exercising missing/empty `dist/`, symlinked entries, `.cts`, and uppercase extensions.

### [🟡 Major] CODE-019: `validatePackageManifest` Omits `peerDependencies`, `bundledDependencies`, and `bundleDependencies` Checks
* **Location**: `packages/agent-prompts-and-memory/scripts/lint.mjs:145-164` (`validatePackageManifest`)
* **Contributing Lenses**: `authenticity / security / general`
* **Verbatim Evidence**:
  ```js
  if (manifest.optionalDependencies && Object.keys(manifest.optionalDependencies).length > 0) {
    violations.push("package.json must not declare optionalDependencies");
  }
  ```
* **What's Wrong**: `validatePackageManifest` checks only `dependencies` and `optionalDependencies`, ignoring `peerDependencies`, `bundledDependencies`, and `bundleDependencies` (and assuming `manifest.dependencies` is a plain object rather than an array/primitive). Adding `"peerDependencies": { "ajv": "^8.17.1" }` or `"bundledDependencies": ["ajv"]` passes `lint.mjs` with exit `0` despite violating `INV-7`.
* **How to Fix**: Assert `manifest.dependencies` is a non-null plain object and push a violation whenever `peerDependencies`, `bundledDependencies`, or `bundleDependencies` is present and non-empty (object with keys or array with length > 0).
* **Tests to Add**: Add negative manifest tests covering non-empty `peerDependencies`, `bundledDependencies`, `bundleDependencies`, and non-object `dependencies`.

### [🟡 Major] CODE-020: Zero Unit Test Coverage for `scripts/lint.mjs` Violation Branches and `INV-7` Hygiene Enforcement
* **Location**: `packages/agent-prompts-and-memory/scripts/lint.mjs:201-231` (`main`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```js
  if (violations.length > 0) {
    for (const violation of violations) {
      console.error(`LINT VIOLATION: ${violation}`);
    }
    process.exitCode = 1;
  ```
* **What's Wrong**: None of the six files in `TargetTestFiles` exercise `scripts/lint.mjs` or verify `INV-7` (`design.md` §3.1 specifies an offline `node --test` suite verifying every invariant `INV-1`..`INV-7` and the zero-`node:*` static import check). Every violation branch in `scripts/lint.mjs` is untested—which allowed `CODE-016`–`CODE-019` to slip through—and line 231 invokes `main()` unconditionally at module load without exporting checking functions (contrary to `AGENTS.md` §Layout: "Keep command-line entry points thin: parse arguments, call the library code, print the result").
* **How to Fix**: Export the scanner and manifest-validation functions from `scripts/lint.mjs` (or a small helper module), guard CLI execution with `fileURLToPath(import.meta.url) === path.resolve(process.argv[1] ?? "")`, and add a dedicated `tests/lint_and_hygiene.test.js` suite testing the live package plus negative/positive fixtures for every `INV-7` rule.
* **Tests to Add**: New `packages/agent-prompts-and-memory/tests/lint_and_hygiene.test.js` covering clean pass on live `src/`/`dist/`/`package.json` and all failure branches of `CODE-016`–`CODE-019`.

### [🟡 Major] CODE-021: Dead Internal Exports (`truncateSectorBrief`, `DIGEST_HEX_PATTERN`, `isSafeUint16`) and Duplicated Truncation Logic
* **Location**: `packages/agent-prompts-and-memory/src/memory_compaction.ts:405-414, 710-723`, `packages/agent-prompts-and-memory/src/results.ts:19, 109-117` (`truncateSectorBrief`, `compactIntelAnalyticalLayer`, `DIGEST_HEX_PATTERN`, `isSafeUint16`)
* **Contributing Lenses**: `authenticity / contract_readability`
* **Verbatim Evidence**:
  ```ts
  /** Truncates all free-text fields on a `TheaterSectorBrief` to `maxEntryTextBytes` (helper export). */
  export function truncateSectorBrief(
    brief: TheaterSectorBrief,
    maxEntryTextBytes: number
  ): TheaterSectorBrief {
  ```
  ```ts
  /** Lowercase 64-character hexadecimal SHA-256 digest regex. */
  export const DIGEST_HEX_PATTERN = /^[0-9a-f]{64}$/u;
  ```
* **What's Wrong**:
  1. `truncateSectorBrief` is exported from internal module `memory_compaction.ts` with zero callers anywhere while `compactIntelAnalyticalLayer` (lines 407–414) repeats the identical field-truncation mapping inline (`AGENTS.md` Layout rule: factor repeated logic into one function and remove dead helpers).
  2. `DIGEST_HEX_PATTERN` and `isSafeUint16` in internal module `results.ts` have zero callers across the entire package and are not re-exported by `index.ts`.
* **How to Fix**: Call `truncateSectorBrief` from `compactIntelAnalyticalLayer` (dropping the `export` keyword if internal-only), and remove unused `DIGEST_HEX_PATTERN` and `isSafeUint16` (or wire `isSafeUint16` into coordinate/map-bounds checks).

### [🟡 Major] CODE-022: Repeated Subtree-Entity Filtering, Spotted-Contact, and Report-Capping Loops in `prompt_packing.ts`
* **Location**: `packages/agent-prompts-and-memory/src/prompt_packing.ts:267-287, 393-424, 926-965, 984-1007` (`sortAndCapStage1Reports`, `buildNationalTheaterAggregates`, `buildTheaterBuckets`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  const airWingsList = Object.keys(rawAirWings)
    .sort(compareCodePoints)
    .map((id) => rawAirWings[id]!)
    .filter(
      (wing) =>
        subtreeIds.has(wing.command_node_id) &&
        isNationControlledByMajorPower(wing.owner_nation, majorPowerId, activeView.diplomacy)
    );
  ```
* **What's Wrong**: `prompt_packing.ts` repeats three blocks of logic in breach of `AGENTS.md` §Layout: (1) subtree + controlling-power filtering across `friendly_air_wings`, `friendly_task_forces`, and `friendly_port_ships` in both `buildNationalTheaterAggregates` (lines 393–424) and `buildTheaterBuckets` (lines 984–1007); (2) the identical `spottedContacts.push({ distance: findMinimumHexDistance(...), kind, id, entry })` loop 5 times across the 5 spotted-entity collections in `buildTheaterBuckets` (lines 926–965); and (3) the reverse Stage 1 byte-capping loop twice in `sortAndCapStage1Reports` (lines 267–287).
* **How to Fix**: Extract a generic `filterSubtreeControlledEntities` helper, a shared spotted-contact collection helper over the 5 spotted entity maps, and a parameterized pass helper in `sortAndCapStage1Reports`.

### [🟡 Major] CODE-023: Public Doc Comments in `results.ts` Omit Thrown `RangeError` on `canonicalJsonStringify` and Edge-Case Contracts
* **Location**: `packages/agent-prompts-and-memory/src/results.ts:55, 134, 182, 220, 268, 308` (`canonicalJsonStringify`, `compareCodePoints`, `utf8ByteLength`, `truncateUtf8ToBytes`, `hasWellFormedStringsDeep`, `exceedsJsonDepth`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  /** Serializes a JSON-compatible value deterministically with UTF-16 code-point sorted object keys. */
  export function canonicalJsonStringify(
    value: unknown,
    maxDepth: number = MAX_JSON_DEPTH
  ): string {
  ```
* **What's Wrong**: `AGENTS.md` §Doc comments requires every public function's doc comment to state inputs, result, and errors raised. `canonicalJsonStringify` (L308) throws `RangeError` when container nesting exceeds `maxDepth` or a reference cycle is encountered, yet its JSDoc omits `maxDepth`, does not warn callers about `RangeError`, and omits non-finite/`undefined` serialization rules. The sibling exports `compareCodePoints` (L55), `utf8ByteLength` (L134), `truncateUtf8ToBytes` (L182), `hasWellFormedStringsDeep` (L220), and `exceedsJsonDepth` (L268) likewise omit parameter/return edge cases (such as `exceedsJsonDepth` returning `true` on cycles).
* **How to Fix**: Expand JSDoc on `canonicalJsonStringify` and the listed `results.ts` exports to document all parameters, return semantics, and `RangeError` throw conditions.

### [🟡 Major] CODE-024: Public Function Doc Comments Across 11 `src/` Modules Omit Required Input, Result, and Error-Code Contracts
* **Location**: `packages/agent-prompts-and-memory/src/{audit,memory,memory_compaction,parsers,prompt_packing,stage3_validator,json_schema_validator,hex_grid,role_schemas,subtree,topology}.ts` (39 exported functions)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  // packages/agent-prompts-and-memory/src/audit.ts:752
  /** Audits `TurnEventLog` keys, viewing_side isolation, and `minor_*` command_node_id redaction. */
  export function auditTurnEventLog(
    turnEventLog: TurnEventLog,
    targetSideId: SideId,
    diplomacy: FowDiplomacyView
  ): PromptMemoryResult<void> {
  ```
* **What's Wrong**: `AGENTS.md` §Doc comments requires every public function's JSDoc to state what a caller must know—inputs, result, and errors raised/returned. The following 39 exported functions across 11 modules omit parameter contracts, result shapes, preconditions, and/or returned `PromptMemoryErrorCode` values:
  1. **`audit.ts` (8 symbols)**: `auditAgainstAllowlist` (L65), `auditFowView` (L542), `auditTheaterFowSlice` (L657), `auditTurnEventLog` (L752), `auditCombatReportLog` (L810), `auditStage2aDeltaSummary` (L868), `auditStrategicBankNestedScopes` (L909), `verifyDualViewParity` (L956).
  2. **`memory.ts` (6 symbols)**: `syncIntelSightingsFromFowView` (L248), `applyIntelligenceAnalyticalUpdate` (L464), `applyStrategicMemoryUpdate` (L567), `synthesizeFallbackStandingDirectives` (L915), `sealMemoryEnvelope` (L1020), `unsealMemoryEnvelope` (L1170).
  3. **`memory_compaction.ts` (8 symbols)**: `resolveMemoryCompactionConfig` (L86), `validateIntelBankTurnOrdering` (L183), `validateTheaterDirectivesStructure` (L223), `validateStrategicBankTurnOrdering` (L254), `sortAndCompactSightings` (L303), `compactIntelAnalyticalLayer` (L366), `compactStrategicMemoryBank` (L648), `truncateSectorBrief` (L711).
  4. **`parsers.ts` (3 symbols)**: `parseIntelligenceOfficeOutput` (L283), `parseAndTranslateStage2Output` (L392), `parseAndValidateTheaterOperationalOutput` (L582).
  5. **`prompt_packing.ts` (4 symbols)**: `resolvePromptBudgetConfig` (L82), `safeEstimateTokens` (L138), `sortAndCapStage1Reports` (L246), `packRolePromptContext` (L1196).
  6. **`stage3_validator.ts` (3 symbols)**: `normalizeTheaterOperationalOutput` (L72), `validateStage3Context` (L121), `validateStage3OperationalPlan` (L822).
  7. **`json_schema_validator.ts` (2 symbols)**: `resolveLocalDefReference` (L85), `validateSchemaStructure` (L127).
  8. **`hex_grid.ts`, `role_schemas.ts`, `subtree.ts`, `topology.ts` (5 symbols)**: `packHexKey` (`hex_grid.ts:28`, omits `uint16` `[0, 65535]` precondition), `findNearestHexDistanceInSet` (`hex_grid.ts:65`, omits empty-set `maxRadius` return), `buildRoleOutputSchema` (`role_schemas.ts:496`), `resolveViewingPlayableSide` (`subtree.ts:75`), and `validatePowerRoleTopology` (`topology.ts:362`).
* **How to Fix**: Update the JSDoc comments on all listed exported functions (matching the style already used on `createEmptyIntelMemoryBank` and `parseTheaterStaffReport`) to document parameters, preconditions, return shapes, and returned `PromptMemoryErrorCode` values.

### [🟡 Major] CODE-025: Oversized Functions Exceeding Single-Screen Readability Across 10 `src/` Modules (`AGENTS.md` Layout Rule)
* **Location**: `packages/agent-prompts-and-memory/src/{prompts,json_schema_validator,memory,prompt_packing,provider_projection,topology,memory_compaction,parsers,stage3_validator,audit}.ts` (26 functions)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  // packages/agent-prompts-and-memory/src/prompts.ts:224
  /** Audits and verifies scope alignment across views, handoffs, memory banks, logs, and retry feedback. */
  function auditAndValidatePromptInputs(params: {
    readonly input: BuildRolePromptInput;
    readonly archetype: RoleArchetype;
    readonly phase: StaffStagePhase;
  ```
* **What's Wrong**: `AGENTS.md` §Layout requires keeping functions short enough to read on one screen and splitting ones that are not. Twenty-six functions across 10 source modules span 100–386 lines:
  1. **`prompts.ts`**: `auditAndValidatePromptInputs` (386L, L224–609), `buildRolePromptInternal` (139L, L612–750).
  2. **`json_schema_validator.ts`**: `validateAgainstJsonSchema` (352L, L523–874), `inspectNodeKeywordValues` (199L, L203–401).
  3. **`memory.ts`**: `applyStrategicMemoryUpdate` (343L, L567–909), `syncIntelSightingsFromFowView` (211L, L248–458), `unsealMemoryEnvelope` (182L, L1170–1351), `sealMemoryEnvelope` (144L, L1020–1163), `synthesizeFallbackStandingDirectives` (100L, L915–1014).
  4. **`prompt_packing.ts`**: `buildTheaterBuckets` (319L, L766–1084), `buildNationalBuckets` (211L, L553–763), `packRolePromptContext` (208L, L1196–1403), `buildNationalTheaterAggregates` (150L, L327–476), `serializeCappedRetryFeedback` (104L, L1087–1190).
  5. **`provider_projection.ts`**: `projectProviderStructuredOutputSchema` (290L, L204–493, nesting 4 inner helpers).
  6. **`topology.ts`**: `validatePowerRoleTopology` (228L, L362–589), `validateStaffCycleStages` (129L, L231–359), `validateStage2ActionPartition` (123L, L106–228).
  7. **`memory_compaction.ts`**: `compactIntelAnalyticalLayer` (198L, L366–563).
  8. **`parsers.ts`**: `parseAndTranslateStage2Output` (184L, L392–575), `parseIntelligenceOfficeOutput` (104L, L283–386).
  9. **`stage3_validator.ts`**: `validateStage3Context` (175L, L121–295), `validateNavalSubPlan` (165L, L652–816), `validateOperationalSubPlan` (101L, L503–603).
  10. **`audit.ts`**: `auditAgainstAllowlist` (156L, L65–220), `auditFowView` (110L, L542–651).
* **How to Fix**: Promote nested inner helpers to focused module-level private functions and split each multi-stage orchestrator into single-screen phase/artifact helpers (e.g., per-artifact prompt audits, per-bucket builders, per-mission naval checks, and per-stage compaction steps).

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| `CODE-026` | `packages/agent-prompts-and-memory/src/json_schema_validator.ts:73-74, 112-124, 203-401, 701-855` (`compileSchemaPattern`, `inspectNodeKeywordValues`, `validateAgainstJsonSchema`) | Unbounded module-level `PATTERN_CACHE` retains every dynamic regex indefinitely; auxiliary schema keywords (`required`, `enum`, `minimum`/`maximum`, `minItems`/`maxItems`, `minLength`/`maxLength`, `uniqueItems`) lack type/finiteness checks; open schemas do not enforce `exceedsJsonDepth` / prototype-key checks inside unvalidated subtrees. (`runtime_resilience / security`) | Cap `PATTERN_CACHE` size (e.g., 256–1,024 entries with FIFO eviction), validate all keyword types/finiteness in `inspectNodeKeywordValues`, and enforce `exceedsJsonDepth(candidate, MAX_JSON_DEPTH)` at entry to `validateAgainstJsonSchema`. |
| `CODE-027` | `packages/agent-prompts-and-memory/src/memory.ts:277-290, 497-505, 604-612, 956-968` (`syncIntelSightingsFromFowView`, `applyIntelligenceAnalyticalUpdate`, `applyStrategicMemoryUpdate`, `synthesizeFallbackStandingDirectives`) | The four memory mutation/synthesis entrypoints do not assert `bank.bank_kind === "intel"` or `"strategic"`, silently overwriting corrupted `bank_kind` instead of failing closed. (`agentic_security`) | Explicitly verify `bank.bank_kind` on entry and return `CROSS_FACTION_ISOLATION_VIOLATION` (or `MEMORY_SCOPE_MISMATCH`) on mismatch, matching `prompts.ts` and `sealMemoryEnvelope`. |
| `CODE-028` | `packages/agent-prompts-and-memory/src/memory_compaction.ts:64, 120-121, 178` (`resolveMemoryCompactionConfig`) | `MemoryCompactionConfig.frontlineDistanceHexes` is parsed and stored on `ResolvedMemoryCompactionConfig` but never consumed because `priority_score` fixes the proximity clamp at `20` (`MAX_SIGHTING_PROXIMITY_RADIUS`). (`authenticity`) | Remove the unread field from `ResolvedMemoryCompactionConfig` while retaining input validation for `design.md` §2.2.6 compatibility (with a brief why-comment citing §2.3.5's fixed radius-20 formula). |
| `CODE-029` | `packages/agent-prompts-and-memory/src/subtree.ts:117-223` (`resolveCommandSubtree`) | Borderline function length (107 lines) for single-screen readability under `AGENTS.md`. (`contract_readability`) | Extract the per-`FieldHq` parent-chain cycle traversal loop into a small private helper. |
| `CODE-030` | `packages/agent-prompts-and-memory/src/results.ts:134-159, 182-217` (`utf8ByteLength`, `truncateUtf8ToBytes`) | Duplicated UTF-16 surrogate-pair decoding and UTF-8 byte-width branching across both functions. (`contract_readability`) | Factor a shared private helper (e.g., `measureCodePointUtf8Step`) called by both functions. |

---

## 3. Recommended Action Plan

1. **Phase 1 — Resolve All 3 `🔴 Blocker` Findings First (Security & Crash Safety)**:
   * **`CODE-001` (`src/audit.ts`)**: Enforce the closed `HexVisibility` allowlist (`"unseen" | "transient" | "persistent"`) in `auditHexViews` so missing or unrecognized visibility values fail closed with `TAINTED_GROUND_TRUTH_FIELD`.
   * **`CODE-002` (`src/json_schema_validator.ts`, `src/provider_projection.ts`, `src/results.ts`)**: Switch `validateSchemaStructure` to active-ancestor cycle tracking, validate `const`/`enum`/`default` values for cycles/depth/prototype keys, add cycle/depth guards to `projectNode`, `collectReachableDefinitionNames`, and `cloneJsonValue`, and make `cloneJsonValue` prototype-safe via `Object.defineProperty`.
   * **`CODE-003` (`src/audit.ts`, `src/memory.ts`, `src/prompts.ts`)**: Encode explicit `nullable?: boolean` metadata on `ProtocolAllowlistNode` (rejecting `null`/`undefined` on required containers/elements), validate `isValidIdentifier(viewing_side)` in view audits, and validate `IntelMemoryBank`/`StrategicMemoryBank`/role inputs structurally before dereferencing.
2. **Phase 2 — Fix High-Impact Correctness & Parity `🟡 Major` Findings (`src/`)**:
   * **`CODE-004` (`src/prompt_packing.ts`)**: Fix `hex.supply_level` thresholds from `7_000`/`3_000` to the `0..=100` simulation scale (`>= 70`, `>= 30`).
   * **`CODE-005` (`src/parsers.ts`, `src/memory.ts`)**: Run `hasWellFormedStringsDeep` *after* `JSON.parse` in `parseRawLlmJsonObject` and `unsealMemoryEnvelope`.
   * **`CODE-006` & `CODE-007` (`src/stage3_validator.ts`, `src/subtree.ts`)**: Audit `fowView` before dereferencing `map_width`/`map_height`, validate `fowView` map bounds to `1..=65_535`, and require `minorView.spawned && !minorView.capitulated` on `assemble_fleet`.
   * **`CODE-008` (`src/memory.ts`)**: Add `fowView.diplomacy.major_powers[majorPowerId].side_id`, `hasWellFormedStringsDeep`, and `validateTheaterDirectivesStructure` checks to `synthesizeFallbackStandingDirectives`.
   * **`CODE-009` & `CODE-010` (`src/provider_projection.ts`, `src/json_schema_validator.ts`)**: Fix optional `enum` nullability, nullable array/object container projection, bare `additionalProperties` fail-closed checks, and strict JSON equality for `const`/`enum`.
   * **`CODE-011` (`src/memory.ts`, `src/memory_compaction.ts`)**: Truncate synthesized default directives, enforce strategic count/text caps and priority-sorted eviction in `sealMemoryEnvelope`/`compactStrategicMemoryBank`, and always cap `directive_history` on directive updates.
   * **`CODE-012`, `CODE-013`, `CODE-014`, `CODE-015` (`src/prompt_packing.ts`, `src/parsers.ts`)**: Include `\n` and combined prompt ceiling in retry capping, omit empty list shells in truncated buckets, restore `secondary_sightings` for non-intel national roles and `own_diplomacy_summary` for theater Bucket 1, and prefix `$.strategic_actions[i]` paths on Stage 2 action errors.
3. **Phase 3 — Replace Hand-Rolled Linter & Add `INV-7` Test Suite (`scripts/lint.mjs`)**:
   * **`CODE-016`–`CODE-020`**: Rewrite `scripts/lint.mjs` scanning with TypeScript's AST parser (`ts.createSourceFile`), allowlist imports (`./`, `../`, `@open-hex/protocol-types`), reject `globalThis.Function`/DOM network APIs/dynamic imports, fail closed on empty/missing `dist/` and symlinks, validate `peerDependencies`/`bundledDependencies`/`bundleDependencies`, export library functions with a thin CLI guard, and add `tests/lint_and_hygiene.test.js`.
4. **Phase 4 — Clean Up Maintainability Majors & Nits (`CODE-021`–`CODE-030`)**:
   * Remove dead internal exports, factor repeated loops in `prompt_packing.ts` and UTF-8 logic in `results.ts`, complete JSDoc contracts (especially `canonicalJsonStringify`'s thrown `RangeError`), split the 26 oversized functions to single-screen helpers, bound `PATTERN_CACHE`, and validate `bank_kind` on memory mutation entrypoints.
   * Re-run `pnpm --filter @open-hex/agent-prompts-and-memory build`, `pnpm --filter @open-hex/agent-prompts-and-memory test`, and `pnpm --filter @open-hex/agent-prompts-and-memory lint`, then request Iteration 2 re-audit.
