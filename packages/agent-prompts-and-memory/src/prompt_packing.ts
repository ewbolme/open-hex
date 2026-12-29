/**
 * Prompt budget configuration, `estimateTokens` safety wrapper, Stage 1 report UTF-8
 * byte capping, priority-bucketed prompt packing, and tail retry-feedback capping
 * (`design.md` §2.3.3, `G-2`, `INV-6`).
 */

import type {
  CommandNodeId,
  PowerRoleTopology,
  RoleArchetype,
  StaffStagePhase
} from "@open-hex/protocol-types";
import {
  DEFAULT_FRONTLINE_DISTANCE_HEXES,
  DEFAULT_MAX_PROMPT_TOKENS,
  DEFAULT_MAX_STAGE1_REPORTS_TOTAL_BYTES,
  DEFAULT_MAX_STAGE1_REPORT_BYTES,
  DEFAULT_RETRY_RESERVE_TOKENS
} from "./constants.js";
import {
  type BuiltRoleBuckets,
  type PackableBucket,
  buildNationalBuckets,
  buildTheaterBuckets
} from "./prompt_buckets.js";
import {
  canonicalJsonStringify,
  cloneJsonValue,
  compareCodePoints,
  isPlainObject,
  isSafeIntegerInRange,
  okResult,
  singleDetailError,
  truncateUtf8ToBytes,
  utf8ByteLength
} from "./results.js";
import type {
  BuildRolePromptInput,
  PromptBudgetConfig,
  PromptBudgetReport,
  PromptMemoryResult,
  RetryErrorFeedback,
  RetryErrorItem,
  SectorStatus,
  TheaterStaffReportOutput,
  TruncatablePromptBucket
} from "./types.js";

/** Validated and defaulted prompt budget configuration. */
export interface ResolvedPromptBudgetConfig {
  readonly maxPromptTokens: number;
  readonly retryReserveTokens: number;
  readonly schemaInPrompt: "omit" | "compact";
  readonly maxStage1ReportBytes: number;
  readonly maxStage1ReportsTotalBytes: number;
  readonly frontlineDistanceHexes: number;
  readonly estimateTokens: (text: string) => number;
}

/** Input contract for `packRolePromptContext`. */
export interface PackRolePromptContextRequest {
  readonly input: BuildRolePromptInput;
  readonly archetype: RoleArchetype;
  readonly phase: StaffStagePhase;
  readonly powerTopology: PowerRoleTopology;
  readonly commandNodeId: CommandNodeId;
  readonly activeTheaterIds: readonly CommandNodeId[];
  readonly staticPrefix: string;
  readonly budgetConfig: ResolvedPromptBudgetConfig;
}

/** Mutable copy of a Stage 1 report used during deterministic UTF-8 byte capping. */
interface MutableStage1Report {
  side_id: string;
  major_power_id: string;
  theater_command_id: string;
  role_id: string;
  turn: number;
  sector_status: SectorStatus;
  frontline_assessment: string;
  logistics_and_supply_summary: string;
  enemy_activity_summary: string;
  recommended_priorities: string[];
  resource_requests: string[];
}

/** Combined ceiling and estimator context for capping tail `retryFeedback`. */
interface RetryFeedbackBudgetContext {
  readonly promptPrefix: string;
  readonly maxPromptTokens: number;
  readonly retryReserveTokens: number;
  readonly estimator: (text: string) => number;
}

/** Dual-bound fit evaluation for one candidate `RETRY_FEEDBACK:` block. */
interface EvaluatedRetryCandidate {
  readonly fitsReserve: boolean;
  readonly fitsTotal: boolean;
  readonly reserveTokens: number;
}

/** Serialized bucket text and standalone token counts produced by `packTrailingBuckets`. */
interface PackedTrailingBuckets {
  readonly bucketsContext: string;
  readonly bucketTwoTokens: number;
  readonly bucketThreeTokens: number;
  readonly bucketFourTokens: number;
}

/** Severity rank for sorting Stage 1 theater staff reports descending. */
const SECTOR_STATUS_SEVERITY: Readonly<Record<SectorStatus, number>> = {
  critical: 4,
  pressured: 3,
  advancing: 2,
  holding: 1,
  inactive: 0
};

/** Default deterministic offline token estimator (`Math.ceil(utf8Bytes / 4)`). */
function defaultEstimateTokens(text: string): number {
  return Math.ceil(utf8ByteLength(text) / 4);
}

/**
 * Validates and resolves an optional `PromptBudgetConfig` against normative defaults.
 *
 * @param config - Optional caller-supplied prompt budget, schema embedding, and estimator overrides.
 * @returns Fully populated `ResolvedPromptBudgetConfig` on success, or `INVALID_CONFIGURATION`
 * when `config` is not a plain object, any integer bound is out of range, `schemaInPrompt` is
 * neither `"omit"` nor `"compact"`, or `estimateTokens` is not a function.
 */
export function resolvePromptBudgetConfig(
  config?: PromptBudgetConfig
): PromptMemoryResult<ResolvedPromptBudgetConfig> {
  if (config !== undefined && !isPlainObject(config)) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "PromptBudgetConfig must be an object.",
      "$.budgetConfig",
      "INVALID_CONFIGURATION",
      "Expected a plain object for budgetConfig."
    );
  }
  const typedConfig: PromptBudgetConfig = config ?? {};
  const maxPromptTokens = typedConfig.maxPromptTokens ?? DEFAULT_MAX_PROMPT_TOKENS;
  const retryReserveTokens = typedConfig.retryReserveTokens ?? DEFAULT_RETRY_RESERVE_TOKENS;
  const schemaInPrompt = typedConfig.schemaInPrompt ?? "omit";
  const maxStage1ReportBytes =
    typedConfig.maxStage1ReportBytes ?? DEFAULT_MAX_STAGE1_REPORT_BYTES;
  const maxStage1ReportsTotalBytes =
    typedConfig.maxStage1ReportsTotalBytes ?? DEFAULT_MAX_STAGE1_REPORTS_TOTAL_BYTES;
  const frontlineDistanceHexes =
    typedConfig.frontlineDistanceHexes ?? DEFAULT_FRONTLINE_DISTANCE_HEXES;
  const estimateTokens: (text: string) => number =
    typedConfig.estimateTokens ?? defaultEstimateTokens;

  if (
    !isSafeIntegerInRange(maxPromptTokens, 1, Number.MAX_SAFE_INTEGER) ||
    !isSafeIntegerInRange(retryReserveTokens, 0, Number.MAX_SAFE_INTEGER) ||
    !isSafeIntegerInRange(maxStage1ReportBytes, 1, Number.MAX_SAFE_INTEGER) ||
    !isSafeIntegerInRange(maxStage1ReportsTotalBytes, 1, Number.MAX_SAFE_INTEGER) ||
    !isSafeIntegerInRange(frontlineDistanceHexes, 0, Number.MAX_SAFE_INTEGER) ||
    (schemaInPrompt !== "omit" && schemaInPrompt !== "compact") ||
    typeof estimateTokens !== "function"
  ) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "PromptBudgetConfig contains invalid budget or schema option values.",
      "$.budgetConfig",
      "INVALID_CONFIGURATION",
      "Budget limits must be valid non-negative integers and estimateTokens must be a function."
    );
  }

  return okResult({
    maxPromptTokens,
    retryReserveTokens,
    schemaInPrompt,
    maxStage1ReportBytes,
    maxStage1ReportsTotalBytes,
    frontlineDistanceHexes,
    estimateTokens
  });
}

/**
 * Invokes an `estimateTokens` callback safely and fails closed on thrown exceptions or
 * non-finite, negative, or non-integer outputs.
 *
 * @param estimator - Caller-supplied or default token estimator callback.
 * @param text - Prompt text segment to measure.
 * @returns Validated non-negative integer token count on success, or `INVALID_CONFIGURATION`
 * (`ESTIMATOR_EXCEPTION` or `INVALID_ESTIMATOR_OUTPUT`) on failure.
 */
export function safeEstimateTokens(
  estimator: (text: string) => number,
  text: string
): PromptMemoryResult<number> {
  let rawEstimate: unknown;
  try {
    rawEstimate = estimator(text);
  } catch {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Configured estimateTokens callback threw an exception.",
      "$.budgetConfig.estimateTokens",
      "ESTIMATOR_EXCEPTION",
      "estimateTokens callback must return a finite non-negative integer without throwing."
    );
  }
  if (
    typeof rawEstimate !== "number" ||
    !Number.isFinite(rawEstimate) ||
    !Number.isInteger(rawEstimate) ||
    rawEstimate < 0
  ) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "Configured estimateTokens callback returned an invalid token count.",
      "$.budgetConfig.estimateTokens",
      "INVALID_ESTIMATOR_OUTPUT",
      "estimateTokens callback must return a finite non-negative integer."
    );
  }
  return okResult(rawEstimate);
}

/** Orders Stage 1 reports by `sector_status` severity DESC, then `theater_command_id` ASC. */
function compareStage1Reports(
  left: TheaterStaffReportOutput,
  right: TheaterStaffReportOutput
): number {
  const rightRank = SECTOR_STATUS_SEVERITY[right.sector_status] ?? 0;
  const leftRank = SECTOR_STATUS_SEVERITY[left.sector_status] ?? 0;
  const severityDifference = rightRank - leftRank;
  if (severityDifference !== 0) {
    return severityDifference;
  }
  return compareCodePoints(
    typeof left.theater_command_id === "string" ? left.theater_command_id : "",
    typeof right.theater_command_id === "string" ? right.theater_command_id : ""
  );
}

/** Shrinks one string field on a mutable Stage 1 report on UTF-8 boundaries to fit `targetTotalBytes`. */
function shrinkReportStringField(
  report: MutableStage1Report,
  fieldName: "enemy_activity_summary" | "logistics_and_supply_summary" | "frontline_assessment",
  targetTotalBytes: number
): boolean {
  const currentValue = report[fieldName];
  if (typeof currentValue !== "string" || currentValue.length === 0) {
    return false;
  }
  const currentBytes = utf8ByteLength(JSON.stringify(report));
  if (currentBytes <= targetTotalBytes) {
    return false;
  }
  const excessBytes = currentBytes - targetTotalBytes;
  const fieldBytes = utf8ByteLength(currentValue);
  const nextFieldBudget = Math.max(0, fieldBytes - excessBytes);
  report[fieldName] = truncateUtf8ToBytes(currentValue, nextFieldBudget);
  while (
    report[fieldName].length > 0 &&
    utf8ByteLength(JSON.stringify(report)) > targetTotalBytes
  ) {
    const shrunkBudget = Math.max(0, utf8ByteLength(report[fieldName]) - 8);
    report[fieldName] = truncateUtf8ToBytes(report[fieldName], shrunkBudget);
  }
  return true;
}

/** Trims secondary lists and narrative fields of one Stage 1 report until it fits within `byteCap`. */
function capSingleStage1Report(
  report: MutableStage1Report,
  byteCap: number,
  allowFrontlineTruncation: boolean
): void {
  while (utf8ByteLength(JSON.stringify(report)) > byteCap) {
    if (Array.isArray(report.resource_requests) && report.resource_requests.length > 0) {
      report.resource_requests.pop();
      continue;
    }
    if (Array.isArray(report.recommended_priorities) && report.recommended_priorities.length > 0) {
      report.recommended_priorities.pop();
      continue;
    }
    if (shrinkReportStringField(report, "enemy_activity_summary", byteCap)) {
      continue;
    }
    if (shrinkReportStringField(report, "logistics_and_supply_summary", byteCap)) {
      continue;
    }
    if (
      allowFrontlineTruncation &&
      shrinkReportStringField(report, "frontline_assessment", byteCap)
    ) {
      continue;
    }
    break;
  }
}

/** Runs one reverse-priority capping pass across `reports` to fit combined UTF-8 bytes within `maxTotalBytes`. */
function runReverseReportCappingPass(
  reports: MutableStage1Report[],
  maxTotalBytes: number,
  allowFrontlineTruncation: boolean
): void {
  for (let index = reports.length - 1; index >= 0; index -= 1) {
    const currentTotal = utf8ByteLength(JSON.stringify(reports));
    if (currentTotal <= maxTotalBytes) {
      break;
    }
    const excessBytes = currentTotal - maxTotalBytes;
    const itemBytes = utf8ByteLength(JSON.stringify(reports[index]!));
    const desiredItemBytes = Math.max(0, itemBytes - excessBytes);
    capSingleStage1Report(reports[index]!, desiredItemBytes, allowFrontlineTruncation);
  }
}

/** Measures the minimum serialized UTF-8 byte floor of `reports` with empty `frontline_assessment` fields. */
function measureReportsWithoutFrontlineBytes(reports: readonly MutableStage1Report[]): number {
  const flooredReports = reports.map((report) => ({ ...report, frontline_assessment: "" }));
  return utf8ByteLength(JSON.stringify(flooredReports));
}

/**
 * Sorts Stage 1 theater staff reports by `sector_status` severity DESC then `theater_command_id`
 * code-point ASC and enforces both per-report and combined UTF-8 byte caps without mutating `reports`.
 * Preserves `theater_command_id`, `sector_status`, and `frontline_assessment` ahead of secondary
 * details, dropping unfittable trailing low-severity reports before truncating surviving
 * `frontline_assessment` text on UTF-8 code-point boundaries.
 *
 * @param reports - Audited Stage 1 theater staff reports to project into Stage 2 Bucket 2.
 * @param maxPerReportBytes - Positive UTF-8 byte cap applied to each individual serialized report.
 * @param maxTotalBytes - Positive combined UTF-8 byte cap applied to the serialized report array.
 * @returns Newly cloned, deterministically sorted and byte-capped report list (never throws on valid inputs).
 */
export function sortAndCapStage1Reports(
  reports: readonly TheaterStaffReportOutput[],
  maxPerReportBytes: number,
  maxTotalBytes: number
): readonly TheaterStaffReportOutput[] {
  const sorted = [...reports]
    .sort(compareStage1Reports)
    .map((report) => cloneJsonValue(report) as unknown as MutableStage1Report);

  for (let index = 0; index < sorted.length; index += 1) {
    capSingleStage1Report(sorted[index]!, maxPerReportBytes, true);
  }

  runReverseReportCappingPass(sorted, maxTotalBytes, false);

  while (
    sorted.length > 0 &&
    measureReportsWithoutFrontlineBytes(sorted) > maxTotalBytes
  ) {
    sorted.pop();
  }

  runReverseReportCappingPass(sorted, maxTotalBytes, true);

  while (sorted.length > 0 && utf8ByteLength(JSON.stringify(sorted)) > maxTotalBytes) {
    sorted.pop();
  }

  return sorted as unknown as readonly TheaterStaffReportOutput[];
}

/** Renders a packable bucket deterministically, omitting empty list keys even after truncation. */
function renderPackableBucket(bucket: PackableBucket): string {
  const payload: Record<string, unknown> = {};
  for (let index = 0; index < bucket.sections.length; index += 1) {
    const section = bucket.sections[index]!;
    if (section.kind === "list") {
      if (section.items.length > 0) {
        payload[section.key] = section.items;
      }
    } else if (section.value !== null && section.value !== undefined) {
      payload[section.key] = section.value;
    }
  }
  if (bucket.omittedCount > 0) {
    payload.omitted_count = bucket.omittedCount;
    payload.truncation_reason = "max_prompt_tokens";
  }
  return `${bucket.label}\n${canonicalJsonStringify(payload)}`;
}

/** Drops one lowest-priority item or optional section from `bucket`, returning `false` when exhausted. */
function dropOneFromBucket(bucket: PackableBucket): boolean {
  for (let index = bucket.sections.length - 1; index >= 0; index -= 1) {
    const section = bucket.sections[index]!;
    if (section.kind === "list") {
      if (section.items.length > 0) {
        section.items.pop();
        bucket.omittedCount += 1;
        return true;
      }
    } else if (section.value !== null && section.value !== undefined) {
      section.value = null;
      bucket.omittedCount += 1;
      return true;
    }
  }
  return false;
}

/** Empties every remaining item in `bucket` so `omittedCount` accurately tracks skipped lower-priority items. */
function drainPackableBucket(bucket: PackableBucket): void {
  while (dropOneFromBucket(bucket)) {
    // Intentionally empty; `dropOneFromBucket` increments `omittedCount` per removed item.
  }
}

/**
 * Packs one priority bucket against the cumulative `prefixText` and `bucketsMaxCeiling`,
 * omitting its empty shell cleanly when remaining headroom cannot fit framing.
 */
function packBucketWithinCeiling(
  prefixText: string,
  bucket: PackableBucket,
  bucketsMaxCeiling: number,
  estimator: (text: string) => number
): PromptMemoryResult<{ readonly text: string | null; readonly tokens: number }> {
  let rendered = renderPackableBucket(bucket);
  let combinedResult = safeEstimateTokens(estimator, `${prefixText}\n${rendered}`);
  if (!combinedResult.ok) {
    return combinedResult;
  }

  while (combinedResult.value > bucketsMaxCeiling && dropOneFromBucket(bucket)) {
    rendered = renderPackableBucket(bucket);
    combinedResult = safeEstimateTokens(estimator, `${prefixText}\n${rendered}`);
    if (!combinedResult.ok) {
      return combinedResult;
    }
  }

  if (combinedResult.value > bucketsMaxCeiling) {
    return okResult({ text: null, tokens: 0 });
  }

  const standaloneTokens = safeEstimateTokens(estimator, rendered);
  if (!standaloneTokens.ok) {
    return standaloneTokens;
  }
  return okResult({ text: rendered, tokens: standaloneTokens.value });
}

/** Packs Buckets 2, 3, and 4 strictly in priority order without allowing empty trailing shells to displace earlier buckets. */
function packTrailingBuckets(
  staticPrefix: string,
  bucketOneText: string,
  buckets: readonly [PackableBucket, PackableBucket, PackableBucket],
  bucketsMaxCeiling: number,
  estimator: (text: string) => number
): PromptMemoryResult<PackedTrailingBuckets> {
  const assembledParts: string[] = [bucketOneText];
  const bucketTokenCounts: [number, number, number] = [0, 0, 0];
  let budgetExhaustedByHigherPriority = false;

  for (let index = 0; index < buckets.length; index += 1) {
    const bucket = buckets[index]!;
    if (budgetExhaustedByHigherPriority) {
      drainPackableBucket(bucket);
      continue;
    }
    const currentPrefix = `${staticPrefix}\n${assembledParts.join("\n")}`;
    const packedResult = packBucketWithinCeiling(
      currentPrefix,
      bucket,
      bucketsMaxCeiling,
      estimator
    );
    if (!packedResult.ok) {
      return packedResult;
    }
    if (packedResult.value.text !== null) {
      assembledParts.push(packedResult.value.text);
      bucketTokenCounts[index] = packedResult.value.tokens;
    }
    if (bucket.omittedCount > 0) {
      budgetExhaustedByHigherPriority = true;
    }
  }

  return okResult({
    bucketsContext: assembledParts.join("\n"),
    bucketTwoTokens: bucketTokenCounts[0],
    bucketThreeTokens: bucketTokenCounts[1],
    bucketFourTokens: bucketTokenCounts[2]
  });
}

/** Evaluates one `RETRY_FEEDBACK:` block against both `retryReserveTokens` (with `\n` join) and `maxPromptTokens`. */
function evaluateRetryCandidate(
  candidateText: string,
  context: RetryFeedbackBudgetContext
): PromptMemoryResult<EvaluatedRetryCandidate> {
  const reserveResult = safeEstimateTokens(context.estimator, `\n${candidateText}`);
  if (!reserveResult.ok) {
    return reserveResult;
  }
  const totalResult = safeEstimateTokens(
    context.estimator,
    `${context.promptPrefix}\n${candidateText}`
  );
  if (!totalResult.ok) {
    return totalResult;
  }
  return okResult({
    fitsReserve: reserveResult.value <= context.retryReserveTokens,
    fitsTotal: totalResult.value <= context.maxPromptTokens,
    reserveTokens: reserveResult.value
  });
}

/** Formats a truncated `RETRY_FEEDBACK:` JSON payload carrying deterministic omission metadata. */
function formatTruncatedRetryFeedback(
  errors: readonly RetryErrorItem[],
  omittedCount: number
): string {
  return `RETRY_FEEDBACK:\n${canonicalJsonStringify({
    errors,
    omitted_count: omittedCount,
    truncation_reason: "max_prompt_tokens"
  })}`;
}

/** Selects the longest leading prefix of `errors` fitting both retry-reserve and total-prompt ceilings. */
function selectFittingRetryErrors(
  errors: readonly RetryErrorItem[],
  context: RetryFeedbackBudgetContext
): PromptMemoryResult<{ readonly text: string | null; readonly tokens: number }> {
  const keptErrors: RetryErrorItem[] = [];
  let bestText: string | null = null;
  let bestTokens = 0;

  for (let index = 0; index < errors.length; index += 1) {
    const candidateErrors = [...keptErrors, errors[index]!];
    const candidateText = formatTruncatedRetryFeedback(
      candidateErrors,
      errors.length - candidateErrors.length
    );
    const evaluation = evaluateRetryCandidate(candidateText, context);
    if (!evaluation.ok) {
      return evaluation;
    }
    if (evaluation.value.fitsReserve && evaluation.value.fitsTotal) {
      keptErrors.push(errors[index]!);
      bestText = candidateText;
      bestTokens = evaluation.value.reserveTokens;
    } else {
      break;
    }
  }

  return okResult({ text: bestText, tokens: bestTokens });
}

/** Clamps the first `RetryErrorItem`'s `summary` and `path` on UTF-8 boundaries until it fits both ceilings. */
function tryClampSingleRetryError(
  firstItem: RetryErrorItem,
  totalErrorCount: number,
  context: RetryFeedbackBudgetContext
): PromptMemoryResult<{ readonly text: string; readonly tokens: number } | null> {
  const safePath = typeof firstItem.path === "string" ? firstItem.path : "";
  const safeSummary = typeof firstItem.summary === "string" ? firstItem.summary : "";
  const clampedPath = truncateUtf8ToBytes(safePath, 64);

  let summaryLimit = utf8ByteLength(safeSummary);
  while (summaryLimit >= 0) {
    const clampedItem: RetryErrorItem = {
      code: firstItem.code,
      path: clampedPath,
      summary: truncateUtf8ToBytes(safeSummary, summaryLimit)
    };
    const candidateText = formatTruncatedRetryFeedback([clampedItem], totalErrorCount - 1);
    const evaluation = evaluateRetryCandidate(candidateText, context);
    if (!evaluation.ok) {
      return evaluation;
    }
    if (evaluation.value.fitsReserve && evaluation.value.fitsTotal) {
      return okResult({ text: candidateText, tokens: evaluation.value.reserveTokens });
    }
    if (summaryLimit === 0) {
      break;
    }
    summaryLimit = Math.floor(summaryLimit / 2);
  }

  let pathLimit = Math.floor(utf8ByteLength(clampedPath) / 2);
  while (pathLimit >= 0) {
    const clampedItem: RetryErrorItem = {
      code: firstItem.code,
      path: truncateUtf8ToBytes(clampedPath, pathLimit),
      summary: ""
    };
    const candidateText = formatTruncatedRetryFeedback([clampedItem], totalErrorCount - 1);
    const evaluation = evaluateRetryCandidate(candidateText, context);
    if (!evaluation.ok) {
      return evaluation;
    }
    if (evaluation.value.fitsReserve && evaluation.value.fitsTotal) {
      return okResult({ text: candidateText, tokens: evaluation.value.reserveTokens });
    }
    if (pathLimit === 0) {
      break;
    }
    pathLimit = Math.floor(pathLimit / 2);
  }

  return okResult(null);
}

/** Maps a failed retry-feedback floor check to `INVALID_CONFIGURATION` or `PROMPT_BUDGET_INSUFFICIENT`. */
function buildRetryBudgetFailure(evaluation: EvaluatedRetryCandidate): PromptMemoryResult<never> {
  if (!evaluation.fitsReserve) {
    return singleDetailError(
      "INVALID_CONFIGURATION",
      "retryReserveTokens is too small to fit the minimal retry feedback framing floor.",
      "$.budgetConfig.retryReserveTokens",
      "RETRY_RESERVE_TOO_SMALL",
      "Increase retryReserveTokens when supplying retryFeedback."
    );
  }
  return singleDetailError(
    "PROMPT_BUDGET_INSUFFICIENT",
    "Configured maxPromptTokens cannot fit retryFeedback alongside the preserved Buckets 1-4 prefix.",
    "$.budgetConfig.maxPromptTokens",
    "PROMPT_BUDGET_INSUFFICIENT",
    "Increase maxPromptTokens or reduce retryReserveTokens."
  );
}

/** Truncates `retryFeedback` by keeping leading errors, clamping the first error, or emitting an omitted-count envelope. */
function serializeTruncatedRetryFeedback(
  retryFeedback: RetryErrorFeedback,
  minimalFraming: string,
  minimalReserveTokens: number,
  context: RetryFeedbackBudgetContext
): PromptMemoryResult<{ readonly text: string; readonly tokens: number; readonly truncated: boolean }> {
  const selectedErrors = selectFittingRetryErrors(retryFeedback.errors, context);
  if (!selectedErrors.ok) {
    return selectedErrors;
  }
  if (selectedErrors.value.text !== null) {
    return okResult({
      text: selectedErrors.value.text,
      tokens: selectedErrors.value.tokens,
      truncated: true
    });
  }

  if (retryFeedback.errors.length === 0) {
    return okResult({
      text: minimalFraming,
      tokens: minimalReserveTokens,
      truncated: true
    });
  }

  const clampedSingle = tryClampSingleRetryError(
    retryFeedback.errors[0]!,
    retryFeedback.errors.length,
    context
  );
  if (!clampedSingle.ok) {
    return clampedSingle;
  }
  if (clampedSingle.value !== null) {
    return okResult({
      text: clampedSingle.value.text,
      tokens: clampedSingle.value.tokens,
      truncated: true
    });
  }

  const emptyTruncatedText = formatTruncatedRetryFeedback([], retryFeedback.errors.length);
  const emptyEvaluation = evaluateRetryCandidate(emptyTruncatedText, context);
  if (!emptyEvaluation.ok) {
    return emptyEvaluation;
  }
  if (!emptyEvaluation.value.fitsReserve || !emptyEvaluation.value.fitsTotal) {
    return buildRetryBudgetFailure(emptyEvaluation.value);
  }
  return okResult({
    text: emptyTruncatedText,
    tokens: emptyEvaluation.value.reserveTokens,
    truncated: true
  });
}

/** Serializes and caps `retryFeedback` strictly within both `retryReserveTokens` and `maxPromptTokens`. */
function serializeCappedRetryFeedback(
  retryFeedback: RetryErrorFeedback,
  context: RetryFeedbackBudgetContext
): PromptMemoryResult<{
  readonly text: string;
  readonly tokens: number;
  readonly truncated: boolean;
}> {
  const minimalFraming = `RETRY_FEEDBACK:\n${canonicalJsonStringify({ errors: [] })}`;
  const floorEvaluation = evaluateRetryCandidate(minimalFraming, context);
  if (!floorEvaluation.ok) {
    return floorEvaluation;
  }
  if (!floorEvaluation.value.fitsReserve || !floorEvaluation.value.fitsTotal) {
    return buildRetryBudgetFailure(floorEvaluation.value);
  }

  const fullText = `RETRY_FEEDBACK:\n${canonicalJsonStringify({
    errors: retryFeedback.errors,
    phase: retryFeedback.phase,
    role_id: retryFeedback.role_id,
    theater_command_id: retryFeedback.theater_command_id,
    turn: retryFeedback.turn
  })}`;
  const fullEvaluation = evaluateRetryCandidate(fullText, context);
  if (!fullEvaluation.ok) {
    return fullEvaluation;
  }
  if (fullEvaluation.value.fitsReserve && fullEvaluation.value.fitsTotal) {
    return okResult({
      text: fullText,
      tokens: fullEvaluation.value.reserveTokens,
      truncated: false
    });
  }

  return serializeTruncatedRetryFeedback(
    retryFeedback,
    minimalFraming,
    floorEvaluation.value.reserveTokens,
    context
  );
}

/** Collects the deterministic list of buckets that experienced truncation during packing. */
function collectTruncatedBuckets(
  bucketTwo: PackableBucket,
  bucketThree: PackableBucket,
  bucketFour: PackableBucket,
  retryTruncated: boolean
): readonly TruncatablePromptBucket[] {
  const truncatedBuckets: TruncatablePromptBucket[] = [];
  if (bucketTwo.omittedCount > 0) {
    truncatedBuckets.push("bucket2");
  }
  if (bucketThree.omittedCount > 0) {
    truncatedBuckets.push("bucket3");
  }
  if (bucketFour.omittedCount > 0) {
    truncatedBuckets.push("bucket4");
  }
  if (retryTruncated) {
    truncatedBuckets.push("retryFeedback");
  }
  return truncatedBuckets;
}

/** Measures mandatory static prefix and Bucket 1 and verifies they fit within `bucketsMaxCeiling`. */
function measureMandatoryPrefixAndBucketOne(
  staticPrefix: string,
  bucketOne: Record<string, unknown>,
  bucketsMaxCeiling: number,
  estimator: (text: string) => number
): PromptMemoryResult<{
  readonly staticTokens: number;
  readonly bucketOneText: string;
  readonly bucketOneTokens: number;
}> {
  const staticTokensResult = safeEstimateTokens(estimator, staticPrefix);
  if (!staticTokensResult.ok) {
    return staticTokensResult;
  }
  const bucketOneText = `BUCKET_1:\n${canonicalJsonStringify(bucketOne)}`;
  const bucketOneTokensResult = safeEstimateTokens(estimator, bucketOneText);
  if (!bucketOneTokensResult.ok) {
    return bucketOneTokensResult;
  }
  const mandatoryCombinedResult = safeEstimateTokens(
    estimator,
    `${staticPrefix}\n${bucketOneText}`
  );
  if (!mandatoryCombinedResult.ok) {
    return mandatoryCombinedResult;
  }
  if (
    bucketsMaxCeiling < 0 ||
    staticTokensResult.value > bucketsMaxCeiling ||
    bucketOneTokensResult.value > bucketsMaxCeiling ||
    mandatoryCombinedResult.value > bucketsMaxCeiling
  ) {
    return singleDetailError(
      "PROMPT_BUDGET_INSUFFICIENT",
      "Configured maxPromptTokens cannot fit staticPrefix, mandatory Bucket 1, and retryReserveTokens.",
      "$.budgetConfig.maxPromptTokens",
      "PROMPT_BUDGET_INSUFFICIENT",
      "Increase maxPromptTokens or reduce retryReserveTokens."
    );
  }
  return okResult({
    staticTokens: staticTokensResult.value,
    bucketOneText,
    bucketOneTokens: bucketOneTokensResult.value
  });
}

/** Builds role-specific Buckets 1–4 payloads for either a theater commander or a national role. */
function buildBucketsForRole(
  request: PackRolePromptContextRequest
): PromptMemoryResult<BuiltRoleBuckets> {
  const { input, archetype, phase, powerTopology, commandNodeId, activeTheaterIds, budgetConfig } =
    request;
  if (archetype === "theater_branch_commander") {
    return buildTheaterBuckets({
      input,
      phase,
      powerTopology,
      theaterCommandId: commandNodeId,
      frontlineDistanceHexes: budgetConfig.frontlineDistanceHexes
    });
  }
  return buildNationalBuckets({
    input,
    archetype,
    phase,
    powerTopology,
    activeTheaterIds,
    frontlineDistanceHexes: budgetConfig.frontlineDistanceHexes,
    cappedStage1Reports:
      input.stage1Reports !== undefined
        ? sortAndCapStage1Reports(
            input.stage1Reports,
            budgetConfig.maxStage1ReportBytes,
            budgetConfig.maxStage1ReportsTotalBytes
          )
        : []
  });
}

/** Appends capped optional `retryFeedback` at the tail and enforces final post-serialization token bounds. */
function appendRetryAndMeasureTotals(
  staticPrefix: string,
  bucketsContext: string,
  retryFeedback: RetryErrorFeedback | null | undefined,
  budgetConfig: ResolvedPromptBudgetConfig
): PromptMemoryResult<{
  readonly dynamicContext: string;
  readonly retryTokens: number;
  readonly retryTruncated: boolean;
  readonly finalDynamicTokens: number;
  readonly finalTotalTokens: number;
}> {
  let dynamicContext = bucketsContext;
  let retryTokens = 0;
  let retryTruncated = false;

  if (retryFeedback !== undefined && retryFeedback !== null) {
    const retryResult = serializeCappedRetryFeedback(retryFeedback, {
      promptPrefix: `${staticPrefix}\n${bucketsContext}`,
      maxPromptTokens: budgetConfig.maxPromptTokens,
      retryReserveTokens: budgetConfig.retryReserveTokens,
      estimator: budgetConfig.estimateTokens
    });
    if (!retryResult.ok) {
      return retryResult;
    }
    dynamicContext = `${bucketsContext}\n${retryResult.value.text}`;
    retryTokens = retryResult.value.tokens;
    retryTruncated = retryResult.value.truncated;
  }

  const finalDynamicResult = safeEstimateTokens(budgetConfig.estimateTokens, dynamicContext);
  if (!finalDynamicResult.ok) {
    return finalDynamicResult;
  }
  const finalTotalResult = safeEstimateTokens(
    budgetConfig.estimateTokens,
    `${staticPrefix}\n${dynamicContext}`
  );
  if (!finalTotalResult.ok) {
    return finalTotalResult;
  }
  if (finalTotalResult.value > budgetConfig.maxPromptTokens) {
    return singleDetailError(
      "PROMPT_BUDGET_INSUFFICIENT",
      "Final assembled prompt exceeds maxPromptTokens after serialization.",
      "$.budgetConfig.maxPromptTokens",
      "PROMPT_BUDGET_INSUFFICIENT",
      "Total prompt token estimate exceeds configured maxPromptTokens."
    );
  }
  return okResult({
    dynamicContext,
    retryTokens,
    retryTruncated,
    finalDynamicTokens: finalDynamicResult.value,
    finalTotalTokens: finalTotalResult.value
  });
}

/**
 * Packs Buckets 1–4 and optional tail `retryFeedback` strictly within `budgetConfig.maxPromptTokens`.
 * Reserves `retryReserveTokens` upfront on both Attempt 1 and retries so Buckets 1–4 remain
 * byte-identical across retries for KV-cache reuse, and enforces final post-serialization token bounds.
 *
 * @param request - Audited prompt inputs, resolved role seat/topology, static prefix, and budget config.
 * @returns Serialized `dynamicContext` and `PromptBudgetReport` on success; `SUBTREE_OWNERSHIP_VIOLATION`
 * on corrupted command subtrees; `INVALID_CONFIGURATION` when `estimateTokens` fails or `retryReserveTokens`
 * cannot accommodate the retry framing floor; or `PROMPT_BUDGET_INSUFFICIENT` when `maxPromptTokens` cannot
 * accommodate mandatory reserves or the final assembled prompt.
 */
export function packRolePromptContext(
  request: PackRolePromptContextRequest
): PromptMemoryResult<{
  readonly dynamicContext: string;
  readonly budgetReport: PromptBudgetReport;
}> {
  const { input, staticPrefix, budgetConfig } = request;
  const builtBuckets = buildBucketsForRole(request);
  if (!builtBuckets.ok) {
    return builtBuckets;
  }

  const { bucket1, bucket2, bucket3, bucket4 } = builtBuckets.value;
  const bucketsMaxCeiling = budgetConfig.maxPromptTokens - budgetConfig.retryReserveTokens;
  const mandatoryResult = measureMandatoryPrefixAndBucketOne(
    staticPrefix,
    bucket1,
    bucketsMaxCeiling,
    budgetConfig.estimateTokens
  );
  if (!mandatoryResult.ok) {
    return mandatoryResult;
  }

  const packedTrailing = packTrailingBuckets(
    staticPrefix,
    mandatoryResult.value.bucketOneText,
    [bucket2, bucket3, bucket4],
    bucketsMaxCeiling,
    budgetConfig.estimateTokens
  );
  if (!packedTrailing.ok) {
    return packedTrailing;
  }

  const finalized = appendRetryAndMeasureTotals(
    staticPrefix,
    packedTrailing.value.bucketsContext,
    input.retryFeedback,
    budgetConfig
  );
  if (!finalized.ok) {
    return finalized;
  }

  return okResult({
    dynamicContext: finalized.value.dynamicContext,
    budgetReport: {
      maxPromptTokens: budgetConfig.maxPromptTokens,
      retryReserveTokens: budgetConfig.retryReserveTokens,
      estimatedStaticPrefixTokens: mandatoryResult.value.staticTokens,
      estimatedDynamicTokens: finalized.value.finalDynamicTokens,
      estimatedTotalTokens: finalized.value.finalTotalTokens,
      bucketTokens: {
        bucket1: mandatoryResult.value.bucketOneTokens,
        bucket2: packedTrailing.value.bucketTwoTokens,
        bucket3: packedTrailing.value.bucketThreeTokens,
        bucket4: packedTrailing.value.bucketFourTokens,
        retryFeedback: finalized.value.retryTokens
      },
      truncatedBuckets: collectTruncatedBuckets(
        bucket2,
        bucket3,
        bucket4,
        finalized.value.retryTruncated
      )
    }
  });
}
