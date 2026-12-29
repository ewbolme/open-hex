/**
 * Shared provider profile, runtime orchestrator configuration, and correlation
 * context factories used across configuration, adapter, proxy, and coordinator tests.
 */

/** Creates a valid `ProviderProfileConfig` fixture; `mock` uses a non-loopback HTTPS placeholder. */
export function createProviderProfile(kind = "mock", overrides = {}) {
  if (kind === "openai_compatible") {
    return {
      providerId: "openai_primary",
      kind: "openai_compatible",
      baseUrl: "https://api.openai.com/v1",
      defaultModel: "gpt-4o",
      apiKey: "sk-test-openai-canary-987654321",
      ...overrides
    };
  }
  if (kind === "anthropic") {
    return {
      providerId: "anthropic_primary",
      kind: "anthropic",
      baseUrl: "https://api.anthropic.com/v1",
      defaultModel: "claude-sonnet-5-6",
      apiKey: "sk-ant-test-canary-987654321",
      ...overrides
    };
  }
  if (kind === "gemini") {
    return {
      providerId: "gemini_primary",
      kind: "gemini",
      baseUrl: "https://generativelanguage.googleapis.com/v1beta",
      defaultModel: "gemini-2.5-flash",
      apiKey: "gemini-test-canary-987654321",
      ...overrides
    };
  }
  return {
    providerId: "mock_primary",
    kind: "mock",
    baseUrl: "https://mock.openhex.invalid/v1",
    defaultModel: "mock-staff-model",
    ...overrides
  };
}

/** Creates a valid `RuntimeOrchestratorConfig` fixture pinned to `config_version: "1.0"`. */
export function createRuntimeConfig(overrides = {}) {
  return {
    config_version: "1.0",
    providers: {
      mock_primary: createProviderProfile("mock")
    },
    powerProviderMap: {
      britain: "mock_primary"
    },
    fallbackMode: "hold",
    ...overrides
  };
}

/** Creates a valid non-secret `CorrelationContext` tuple for adapter and proxy tests. */
export function createCorrelationContext(overrides = {}) {
  return {
    match_id: "match_alpha",
    turn_seq: 1,
    major_power_id: "britain",
    stage_id: "stage_1_report",
    role_id: "uk_west_cmd",
    attempt: 1,
    ...overrides
  };
}
