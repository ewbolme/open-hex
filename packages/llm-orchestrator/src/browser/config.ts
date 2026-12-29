/**
 * Strict fail-closed validation for `RuntimeOrchestratorConfig`,
 * `ProviderProfileConfig`, `OrchestratorLimitsConfig`, and browser `proxyUrl`
 * (`design.md` §2.2.3; covers `G-1`, `INV-2`, `INV-5`).
 */

import {
  ALL_ROLE_ARCHETYPES,
  MAX_STAFF_STAGES,
  MAX_THEATERS_PER_POWER,
  validateStage2ActionPartition
} from "@open-hex/agent-prompts-and-memory";
import type { RoleArchetype } from "@open-hex/protocol-types";
import {
  AUTH_HEADER_NAME_SET,
  CONFIG_VERSION,
  DEFAULT_MAX_LLM_MAJOR_POWERS,
  DEFAULT_POWER_TOKEN_BUDGET,
  DEFAULT_POWER_TURN_TIMEOUT_MS,
  DEFAULT_ROUND_TOKEN_BUDGET,
  DEFAULT_ROUND_TIMEOUT_MS,
  MAX_CALL_TIMEOUT_MS,
  MAX_INT32_TIMEOUT_MS
} from "./constants.js";
import {
  containsAsciiControlCharacter,
  extractRawUrlAuthority,
  validateOutboundUrl
} from "./security.js";
import {
  errorResult,
  findUnknownObjectKey,
  formatUntrustedPrimitiveSafely,
  isPlainObject,
  isSafeIntegerInRange,
  isValidHttpHeaderName,
  isValidHttpHeaderValue,
  okResult
} from "./shared_helpers.js";
import type {
  OrchestratorLimitsConfig,
  OrchestratorResult,
  ProviderKind,
  ProviderProfileConfig,
  RuntimeOrchestratorConfig
} from "./types.js";

/** Allowed top-level keys on `RuntimeOrchestratorConfig`. */
const RUNTIME_CONFIG_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "config_version",
  "providers",
  "powerProviderMap",
  "fallbackMode",
  "stage2ActionPartition",
  "promptBudget",
  "memoryCompaction",
  "limits",
  "proxyUrl"
]);

/** Allowed keys on `ProviderProfileConfig`. */
const PROVIDER_PROFILE_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "providerId",
  "kind",
  "baseUrl",
  "defaultModel",
  "roleModels",
  "apiKey",
  "apiKeyEnv",
  "extraHeaders",
  "maxTokensField",
  "apiVersion",
  "maxConcurrency",
  "callTimeoutMs",
  "maxOutputTokensByRole"
]);

/** Allowed keys on `OrchestratorLimitsConfig`. */
const LIMITS_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "maxLlmMajorPowers",
  "maxTheatersPerPower",
  "maxStaffStages",
  "powerTurnTimeoutMs",
  "roundTimeoutMs",
  "powerTokenBudget",
  "roundTokenBudget",
  "maxSemanticRetries",
  "maxTransportRetries",
  "retryAfterCapMs",
  "outageConsecutiveFailures",
  "benchmarkMaxFallbackRate"
]);

/** Allowed keys on `PromptBudgetConfig`. */
const PROMPT_BUDGET_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "maxPromptTokens",
  "retryReserveTokens",
  "schemaInPrompt",
  "maxStage1ReportBytes",
  "maxStage1ReportsTotalBytes",
  "frontlineDistanceHexes",
  "estimateTokens"
]);

/** Allowed keys on `MemoryCompactionConfig`. */
const MEMORY_COMPACTION_ALLOWED_KEYS: ReadonlySet<string> = new Set([
  "maxIntelBankBytes",
  "maxIntelSightingsBytes",
  "maxIntelAnalyticalBytes",
  "maxStrategicBankBytes",
  "maxSightingEntries",
  "maxAnalyticalEntries",
  "maxStrategicEntries",
  "maxDirectiveHistoryEntries",
  "maxEntryTextBytes",
  "maxSightingStalenessTurns",
  "frontlineDistanceHexes"
]);

/** Supported `ProviderKind` values. */
const VALID_PROVIDER_KINDS: ReadonlySet<string> = new Set<ProviderKind>([
  "openai_compatible",
  "anthropic",
  "gemini",
  "mock"
]);

/** Valid `RoleArchetype` set imported from Cut 6. */
const VALID_ROLE_ARCHETYPE_SET: ReadonlySet<string> = new Set<RoleArchetype>(ALL_ROLE_ARCHETYPES);

/** Strict identifier syntax required for `ProviderProfileConfig.apiKeyEnv`. */
export const API_KEY_ENV_PATTERN = /^[A-Za-z_][A-Za-z0-9_]*$/;

/**
 * Reports whether `modelName` is safe to interpolate into a Gemini `:generateContent` path.
 *
 * Rejects empty/whitespace strings, path separators, traversal sequences, query/fragment
 * delimiters, and ASCII control characters.
 *
 * @param modelName - Candidate Gemini model identifier.
 * @returns `true` when `modelName` is safe for URL path interpolation.
 */
export function isValidGeminiModelName(modelName: string): boolean {
  if (modelName.trim().length === 0) {
    return false;
  }
  if (
    modelName.includes("/") ||
    modelName.includes("\\") ||
    modelName.includes("?") ||
    modelName.includes("#") ||
    modelName.includes("..") ||
    containsAsciiControlCharacter(modelName)
  ) {
    return false;
  }
  return true;
}

/**
 * Validates a browser `proxyUrl` against the strict canonical `127.0.0.1` allowlist
 * (`design.md` §2.2.3).
 *
 * Accepts strictly `"/api/llm/proxy"` or canonical `"http://127.0.0.1:<port>/api/llm/proxy"`
 * where `<port>` is an unpadded decimal integer in `1024..=65535`.
 *
 * @param rawProxyUrl - Candidate browser proxy URL value.
 * @returns Validated canonical proxy URL string, or `INVALID_CONFIGURATION` on any mismatch.
 */
export function validateProxyUrl(rawProxyUrl: unknown): OrchestratorResult<string> {
  if (typeof rawProxyUrl !== "string" || rawProxyUrl.length === 0) {
    return errorResult("INVALID_CONFIGURATION", "proxyUrl must be a non-empty string.", false);
  }
  if (rawProxyUrl === "/api/llm/proxy") {
    return okResult(rawProxyUrl);
  }
  if (
    containsAsciiControlCharacter(rawProxyUrl) ||
    rawProxyUrl.includes("?") ||
    rawProxyUrl.includes("#")
  ) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "proxyUrl must not contain control characters, query parameters, or fragments.",
      false
    );
  }
  const rawAuthority = extractRawUrlAuthority(rawProxyUrl);
  if (rawAuthority === null || rawAuthority.includes("@")) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "proxyUrl must equal '/api/llm/proxy' or canonical 'http://127.0.0.1:<port>/api/llm/proxy'.",
      false
    );
  }

  let parsedUrl: URL;
  try {
    parsedUrl = new URL(rawProxyUrl);
  } catch {
    return errorResult(
      "INVALID_CONFIGURATION",
      "proxyUrl must equal '/api/llm/proxy' or canonical 'http://127.0.0.1:<port>/api/llm/proxy'.",
      false
    );
  }
  if (!/^\d+$/.test(parsedUrl.port)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "proxyUrl must specify an explicit numeric port in 1024..=65535.",
      false
    );
  }
  const portNumber = Number(parsedUrl.port);
  if (!isSafeIntegerInRange(portNumber, 1024, 65535)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "proxyUrl port must be an integer in 1024..=65535.",
      false
    );
  }
  const canonicalProxyUrl = `http://127.0.0.1:${portNumber}/api/llm/proxy`;
  if (rawProxyUrl !== canonicalProxyUrl) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "proxyUrl must equal '/api/llm/proxy' or canonical 'http://127.0.0.1:<port>/api/llm/proxy'.",
      false
    );
  }
  return okResult(rawProxyUrl);
}

/** Validates `ProviderProfileConfig.baseUrl` for both mock and network provider kinds. */
function validateProviderBaseUrl(
  rawBaseUrl: unknown,
  kind: ProviderKind
): OrchestratorResult<{ readonly canonicalBaseUrl: string; readonly isLoopback: boolean }> {
  if (kind === "mock") {
    if (typeof rawBaseUrl !== "string" || rawBaseUrl.trim().length === 0) {
      return errorResult(
        "INVALID_CONFIGURATION",
        "Mock provider profile requires a non-empty baseUrl string.",
        false
      );
    }
    return okResult({ canonicalBaseUrl: rawBaseUrl.trim(), isLoopback: false });
  }
  if (typeof rawBaseUrl !== "string") {
    return errorResult(
      "TRANSPORT_SECURITY_VIOLATION",
      "Provider baseUrl must be a valid outbound URL string.",
      false
    );
  }
  const urlCheck = validateOutboundUrl(rawBaseUrl);
  if (!urlCheck.ok) {
    return urlCheck;
  }
  return okResult({
    canonicalBaseUrl: urlCheck.value.canonicalUrl,
    isLoopback: urlCheck.value.isLoopback
  });
}

/** Validates `ProviderProfileConfig.extraHeaders` and returns whether an auth header is supplied. */
function validateProviderExtraHeaders(
  rawExtraHeaders: unknown
): OrchestratorResult<{ readonly hasAuthHeader: boolean }> {
  if (rawExtraHeaders === undefined) {
    return okResult({ hasAuthHeader: false });
  }
  if (!isPlainObject(rawExtraHeaders)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Provider extraHeaders must be a plain object mapping header names to strings.",
      false
    );
  }
  let hasAuthHeader = false;
  for (const [headerName, headerValue] of Object.entries(rawExtraHeaders)) {
    if (!isValidHttpHeaderName(headerName)) {
      return errorResult(
        "INVALID_CONFIGURATION",
        "Provider extraHeaders contains an invalid HTTP header token name.",
        false
      );
    }
    if (
      typeof headerValue !== "string" ||
      headerValue.length === 0 ||
      !isValidHttpHeaderValue(headerValue)
    ) {
      return errorResult(
        "INVALID_CONFIGURATION",
        "Provider extraHeaders values must be non-empty strings free of control characters.",
        false
      );
    }
    if (AUTH_HEADER_NAME_SET.has(headerName.toLowerCase())) {
      if (headerValue.trim().length === 0) {
        return errorResult(
          "INVALID_CONFIGURATION",
          "Auth headers in extraHeaders must have a non-whitespace value.",
          false
        );
      }
      hasAuthHeader = true;
    }
  }
  return okResult({ hasAuthHeader });
}

/** Validates `roleModels` and `maxOutputTokensByRole` maps on a provider profile. */
function validateProviderRoleMaps(
  profileRecord: Record<string, unknown>,
  kind: ProviderKind
): OrchestratorResult<void> {
  if (profileRecord.roleModels !== undefined) {
    if (!isPlainObject(profileRecord.roleModels)) {
      return errorResult(
        "INVALID_CONFIGURATION",
        "Provider roleModels must be a plain object keyed by RoleArchetype.",
        false
      );
    }
    for (const [archetypeKey, modelName] of Object.entries(profileRecord.roleModels)) {
      if (!VALID_ROLE_ARCHETYPE_SET.has(archetypeKey)) {
        return errorResult(
          "INVALID_CONFIGURATION",
          `Unknown RoleArchetype "${archetypeKey}" in roleModels.`,
          false
        );
      }
      if (modelName === undefined) {
        continue;
      }
      if (typeof modelName !== "string" || modelName.trim().length === 0) {
        return errorResult(
          "INVALID_CONFIGURATION",
          "Provider roleModels entries must be non-empty strings.",
          false
        );
      }
      if (kind === "gemini" && !isValidGeminiModelName(modelName)) {
        return errorResult(
          "INVALID_CONFIGURATION",
          "Gemini roleModels entry contains forbidden path or control characters.",
          false
        );
      }
    }
  }

  if (profileRecord.maxOutputTokensByRole !== undefined) {
    if (!isPlainObject(profileRecord.maxOutputTokensByRole)) {
      return errorResult(
        "INVALID_CONFIGURATION",
        "Provider maxOutputTokensByRole must be a plain object keyed by RoleArchetype.",
        false
      );
    }
    for (const [archetypeKey, tokenLimit] of Object.entries(profileRecord.maxOutputTokensByRole)) {
      if (!VALID_ROLE_ARCHETYPE_SET.has(archetypeKey)) {
        return errorResult(
          "INVALID_CONFIGURATION",
          `Unknown RoleArchetype "${archetypeKey}" in maxOutputTokensByRole.`,
          false
        );
      }
      if (tokenLimit === undefined) {
        continue;
      }
      if (!isSafeIntegerInRange(tokenLimit, 1, Number.MAX_SAFE_INTEGER)) {
        return errorResult(
          "INVALID_CONFIGURATION",
          "maxOutputTokensByRole values must be positive integers.",
          false
        );
      }
    }
  }

  return okResult(undefined);
}

/** Validates dialect-specific optional fields and credentials on a provider profile. */
function validateProviderDialectFields(
  profileRecord: Record<string, unknown>,
  kind: ProviderKind,
  isLoopback: boolean
): OrchestratorResult<void> {
  if (profileRecord.apiKeyEnv !== undefined) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Browser runtime configuration forbids unresolved apiKeyEnv fields.",
      false
    );
  }
  if (profileRecord.maxTokensField !== undefined) {
    if (kind !== "openai_compatible") {
      return errorResult(
        "INVALID_CONFIGURATION",
        "maxTokensField is permitted only on openai_compatible providers.",
        false
      );
    }
    if (
      profileRecord.maxTokensField !== "max_completion_tokens" &&
      profileRecord.maxTokensField !== "max_tokens"
    ) {
      return errorResult(
        "INVALID_CONFIGURATION",
        "maxTokensField must be 'max_completion_tokens' or 'max_tokens'.",
        false
      );
    }
  }
  if (profileRecord.apiVersion !== undefined) {
    if (kind !== "anthropic") {
      return errorResult(
        "INVALID_CONFIGURATION",
        "apiVersion is permitted only on anthropic providers.",
        false
      );
    }
    if (
      typeof profileRecord.apiVersion !== "string" ||
      profileRecord.apiVersion.trim().length === 0 ||
      !isValidHttpHeaderValue(profileRecord.apiVersion)
    ) {
      return errorResult(
        "INVALID_CONFIGURATION",
        "Provider apiVersion must be a non-empty valid header value.",
        false
      );
    }
  }

  let hasApiKey = false;
  if (profileRecord.apiKey !== undefined) {
    if (
      typeof profileRecord.apiKey !== "string" ||
      profileRecord.apiKey.trim().length === 0 ||
      !isValidHttpHeaderValue(profileRecord.apiKey)
    ) {
      return errorResult(
        "INVALID_CONFIGURATION",
        "Provider apiKey must be a non-empty string free of control characters.",
        false
      );
    }
    hasApiKey = true;
  }

  const headersCheck = validateProviderExtraHeaders(profileRecord.extraHeaders);
  if (!headersCheck.ok) {
    return headersCheck;
  }
  const requiresCredentials =
    kind === "anthropic" || kind === "gemini" || (kind === "openai_compatible" && !isLoopback);
  if (requiresCredentials && !hasApiKey && !headersCheck.value.hasAuthHeader) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Provider kind "${kind}" requires apiKey or an auth header in extraHeaders.`,
      false
    );
  }

  return okResult(undefined);
}

/**
 * Validates one `ProviderProfileConfig` fail-closed against `design.md` §2.2.3 rules.
 *
 * @param rawProfile - Unvalidated provider profile payload.
 * @returns Validated profile with canonical URL and loopback flag, or `INVALID_CONFIGURATION` /
 * `TRANSPORT_SECURITY_VIOLATION` on invalid input.
 */
export function validateProviderProfile(rawProfile: unknown): OrchestratorResult<{
  readonly profile: ProviderProfileConfig;
  readonly canonicalBaseUrl: string;
  readonly isLoopback: boolean;
}> {
  if (!isPlainObject(rawProfile)) {
    return errorResult("INVALID_CONFIGURATION", "Provider profile must be a plain object.", false);
  }
  const unknownKey = findUnknownObjectKey(rawProfile, PROVIDER_PROFILE_ALLOWED_KEYS);
  if (unknownKey !== null) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Unknown key "${unknownKey}" in provider profile.`,
      false
    );
  }
  if (typeof rawProfile.providerId !== "string" || rawProfile.providerId.trim().length === 0) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Provider profile requires a non-empty providerId string.",
      false
    );
  }
  if (typeof rawProfile.kind !== "string" || !VALID_PROVIDER_KINDS.has(rawProfile.kind)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Provider kind must be one of openai_compatible, anthropic, gemini, or mock.",
      false
    );
  }
  const kind = rawProfile.kind as ProviderKind;
  if (typeof rawProfile.defaultModel !== "string" || rawProfile.defaultModel.trim().length === 0) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Provider profile requires a non-empty defaultModel string.",
      false
    );
  }
  if (kind === "gemini" && !isValidGeminiModelName(rawProfile.defaultModel)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Gemini defaultModel contains forbidden path or control characters.",
      false
    );
  }

  const baseUrlCheck = validateProviderBaseUrl(rawProfile.baseUrl, kind);
  if (!baseUrlCheck.ok) {
    return baseUrlCheck;
  }
  const dialectCheck = validateProviderDialectFields(
    rawProfile,
    kind,
    baseUrlCheck.value.isLoopback
  );
  if (!dialectCheck.ok) {
    return dialectCheck;
  }
  const roleMapsCheck = validateProviderRoleMaps(rawProfile, kind);
  if (!roleMapsCheck.ok) {
    return roleMapsCheck;
  }

  if (
    rawProfile.maxConcurrency !== undefined &&
    !isSafeIntegerInRange(rawProfile.maxConcurrency, 1, Number.MAX_SAFE_INTEGER)
  ) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Provider maxConcurrency must be an integer >= 1.",
      false
    );
  }
  if (
    rawProfile.callTimeoutMs !== undefined &&
    !isSafeIntegerInRange(rawProfile.callTimeoutMs, 1, MAX_CALL_TIMEOUT_MS)
  ) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Provider callTimeoutMs must be an integer in 1..=${MAX_CALL_TIMEOUT_MS}.`,
      false
    );
  }

  return okResult({
    profile: rawProfile as unknown as ProviderProfileConfig,
    canonicalBaseUrl: baseUrlCheck.value.canonicalBaseUrl,
    isLoopback: baseUrlCheck.value.isLoopback
  });
}

/** Validates `RuntimeOrchestratorConfig.providers` and key parity with `profile.providerId`. */
function validateProvidersMap(
  rawProviders: unknown
): OrchestratorResult<Record<string, unknown>> {
  if (!isPlainObject(rawProviders)) {
    return errorResult("INVALID_CONFIGURATION", "providers must be a plain object.", false);
  }
  for (const [providerKey, rawProfile] of Object.entries(rawProviders)) {
    const profileCheck = validateProviderProfile(rawProfile);
    if (!profileCheck.ok) {
      return profileCheck;
    }
    if (
      providerKey.trim().length === 0 ||
      providerKey !== profileCheck.value.profile.providerId
    ) {
      return errorResult(
        "INVALID_CONFIGURATION",
        `providers map key "${providerKey}" must be non-empty and match profile.providerId "${profileCheck.value.profile.providerId}".`,
        false
      );
    }
  }
  return okResult(rawProviders);
}

/** Validates `RuntimeOrchestratorConfig.powerProviderMap` references against `providers`. */
function validatePowerProviderMap(
  rawPowerProviderMap: unknown,
  providers: Record<string, unknown>
): OrchestratorResult<Record<string, unknown>> {
  if (!isPlainObject(rawPowerProviderMap)) {
    return errorResult("INVALID_CONFIGURATION", "powerProviderMap must be a plain object.", false);
  }
  for (const [powerId, providerKey] of Object.entries(rawPowerProviderMap)) {
    if (powerId.trim().length === 0 || typeof providerKey !== "string") {
      return errorResult(
        "INVALID_CONFIGURATION",
        "powerProviderMap entries must map non-empty power IDs to provider ID strings.",
        false
      );
    }
    if (!Object.hasOwn(providers, providerKey)) {
      return errorResult(
        "INVALID_CONFIGURATION",
        `powerProviderMap references undeclared provider "${providerKey}".`,
        false
      );
    }
  }
  return okResult(rawPowerProviderMap);
}

/** Validates `OrchestratorLimitsConfig` bounds and cross-field inequalities (`design.md` §2.2.3). */
function validateLimitsConfig(
  rawLimits: unknown
): OrchestratorResult<OrchestratorLimitsConfig | undefined> {
  if (rawLimits === undefined) {
    return okResult(undefined);
  }
  if (!isPlainObject(rawLimits)) {
    return errorResult("INVALID_CONFIGURATION", "limits must be a plain object.", false);
  }
  const unknownKey = findUnknownObjectKey(rawLimits, LIMITS_ALLOWED_KEYS);
  if (unknownKey !== null) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Unknown key "${unknownKey}" in limits configuration.`,
      false
    );
  }

  const integerBounds: readonly [string, number, number][] = [
    ["maxLlmMajorPowers", 1, Number.MAX_SAFE_INTEGER],
    ["maxTheatersPerPower", 1, MAX_THEATERS_PER_POWER],
    ["maxStaffStages", 1, MAX_STAFF_STAGES],
    ["powerTurnTimeoutMs", 1, MAX_INT32_TIMEOUT_MS],
    ["roundTimeoutMs", 1, MAX_INT32_TIMEOUT_MS],
    ["powerTokenBudget", 1, Number.MAX_SAFE_INTEGER],
    ["roundTokenBudget", 1, Number.MAX_SAFE_INTEGER],
    ["maxSemanticRetries", 0, Number.MAX_SAFE_INTEGER],
    ["maxTransportRetries", 0, Number.MAX_SAFE_INTEGER],
    ["retryAfterCapMs", 0, MAX_INT32_TIMEOUT_MS],
    ["outageConsecutiveFailures", 1, Number.MAX_SAFE_INTEGER]
  ];
  for (const [fieldName, minimum, maximum] of integerBounds) {
    const fieldValue = rawLimits[fieldName];
    if (fieldValue !== undefined && !isSafeIntegerInRange(fieldValue, minimum, maximum)) {
      return errorResult(
        "INVALID_CONFIGURATION",
        `limits.${fieldName} must be an integer in ${minimum}..=${maximum}.`,
        false
      );
    }
  }

  if (rawLimits.benchmarkMaxFallbackRate !== undefined) {
    const rate = rawLimits.benchmarkMaxFallbackRate;
    if (typeof rate !== "number" || !Number.isFinite(rate) || rate < 0 || rate > 1) {
      return errorResult(
        "INVALID_CONFIGURATION",
        "limits.benchmarkMaxFallbackRate must be a finite number in 0..=1.",
        false
      );
    }
  }

  const limits = rawLimits as OrchestratorLimitsConfig;
  const effectivePowerTurnTimeoutMs = limits.powerTurnTimeoutMs ?? DEFAULT_POWER_TURN_TIMEOUT_MS;
  const effectiveRoundTimeoutMs = limits.roundTimeoutMs ?? DEFAULT_ROUND_TIMEOUT_MS;
  if (effectivePowerTurnTimeoutMs > effectiveRoundTimeoutMs) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "limits.powerTurnTimeoutMs must not exceed limits.roundTimeoutMs.",
      false
    );
  }

  const effectivePowerTokenBudget = limits.powerTokenBudget ?? DEFAULT_POWER_TOKEN_BUDGET;
  const effectiveRoundTokenBudget = limits.roundTokenBudget ?? DEFAULT_ROUND_TOKEN_BUDGET;
  if (effectivePowerTokenBudget > effectiveRoundTokenBudget) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "limits.powerTokenBudget must not exceed limits.roundTokenBudget.",
      false
    );
  }

  return okResult(limits);
}

/** Validates optional Cut 6 nested config objects (`promptBudget`, `memoryCompaction`). */
function validateNestedOptionalConfigs(
  configRecord: Record<string, unknown>
): OrchestratorResult<void> {
  if (configRecord.promptBudget !== undefined) {
    if (!isPlainObject(configRecord.promptBudget)) {
      return errorResult("INVALID_CONFIGURATION", "promptBudget must be a plain object.", false);
    }
    const unknownBudgetKey = findUnknownObjectKey(
      configRecord.promptBudget,
      PROMPT_BUDGET_ALLOWED_KEYS
    );
    if (unknownBudgetKey !== null) {
      return errorResult(
        "INVALID_CONFIGURATION",
        `Unknown key "${unknownBudgetKey}" in promptBudget.`,
        false
      );
    }
  }
  if (configRecord.memoryCompaction !== undefined) {
    if (!isPlainObject(configRecord.memoryCompaction)) {
      return errorResult(
        "INVALID_CONFIGURATION",
        "memoryCompaction must be a plain object.",
        false
      );
    }
    const unknownCompactionKey = findUnknownObjectKey(
      configRecord.memoryCompaction,
      MEMORY_COMPACTION_ALLOWED_KEYS
    );
    if (unknownCompactionKey !== null) {
      return errorResult(
        "INVALID_CONFIGURATION",
        `Unknown key "${unknownCompactionKey}" in memoryCompaction.`,
        false
      );
    }
  }
  return okResult(undefined);
}

/**
 * Validates raw runtime orchestrator configuration fail-closed against `CONFIG_VERSION`
 * and every normative schema, credential, URL, and numeric ceiling rule in `design.md` §2.2.3.
 *
 * @param rawConfig - Untrusted configuration payload (typically parsed JSON or caller input).
 * @returns Validated `RuntimeOrchestratorConfig` on success, or `INCOMPATIBLE_CONFIG_VERSION`,
 * `INVALID_CONFIGURATION`, or `TRANSPORT_SECURITY_VIOLATION` on failure.
 */
export function validateRuntimeConfig(
  rawConfig: unknown
): OrchestratorResult<RuntimeOrchestratorConfig> {
  if (!isPlainObject(rawConfig)) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "Runtime orchestrator configuration must be a plain JSON object.",
      false
    );
  }
  if (rawConfig.config_version !== CONFIG_VERSION) {
    return errorResult(
      "INCOMPATIBLE_CONFIG_VERSION",
      `Unsupported config_version "${formatUntrustedPrimitiveSafely(rawConfig.config_version)}"; expected "${CONFIG_VERSION}".`,
      false
    );
  }
  const unknownTopLevelKey = findUnknownObjectKey(rawConfig, RUNTIME_CONFIG_ALLOWED_KEYS);
  if (unknownTopLevelKey !== null) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `Unknown top-level key "${unknownTopLevelKey}" in runtime configuration.`,
      false
    );
  }

  const providersCheck = validateProvidersMap(rawConfig.providers);
  if (!providersCheck.ok) {
    return providersCheck;
  }
  const powerMapCheck = validatePowerProviderMap(rawConfig.powerProviderMap, providersCheck.value);
  if (!powerMapCheck.ok) {
    return powerMapCheck;
  }

  if (
    rawConfig.fallbackMode !== undefined &&
    rawConfig.fallbackMode !== "hold" &&
    rawConfig.fallbackMode !== "repeat_prior_plan"
  ) {
    return errorResult(
      "INVALID_CONFIGURATION",
      "fallbackMode must be 'hold' or 'repeat_prior_plan'.",
      false
    );
  }
  if (rawConfig.stage2ActionPartition !== undefined) {
    const partitionCheck = validateStage2ActionPartition(
      rawConfig.stage2ActionPartition as Parameters<typeof validateStage2ActionPartition>[0]
    );
    if (!partitionCheck.ok) {
      return errorResult(
        "INVALID_CONFIGURATION",
        `Invalid stage2ActionPartition: ${partitionCheck.error.message}`,
        false
      );
    }
  }

  const nestedCheck = validateNestedOptionalConfigs(rawConfig);
  if (!nestedCheck.ok) {
    return nestedCheck;
  }
  const limitsCheck = validateLimitsConfig(rawConfig.limits);
  if (!limitsCheck.ok) {
    return limitsCheck;
  }
  const maxPowers = limitsCheck.value?.maxLlmMajorPowers ?? DEFAULT_MAX_LLM_MAJOR_POWERS;
  if (Object.keys(powerMapCheck.value).length > maxPowers) {
    return errorResult(
      "INVALID_CONFIGURATION",
      `powerProviderMap declares more major powers than maxLlmMajorPowers (${maxPowers}).`,
      false
    );
  }
  if (rawConfig.proxyUrl !== undefined) {
    const proxyCheck = validateProxyUrl(rawConfig.proxyUrl);
    if (!proxyCheck.ok) {
      return proxyCheck;
    }
  }

  return okResult(rawConfig as unknown as RuntimeOrchestratorConfig);
}
