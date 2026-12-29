/**
 * Deterministic zero-network mock LLM provider adapter (`design.md` §2.3.2).
 */

import type {
  LlmCallRequest,
  LlmCallResponse,
  LlmProviderAdapter,
  MockProviderHandler,
  OrchestratorResult,
  ProviderProfileConfig
} from "./types.js";

/**
 * Constructs an in-memory `LlmProviderAdapter` backed by `handler` with zero network I/O.
 *
 * @param handler - Synchronous or async callback producing structured mock responses.
 * @param profile - Optional partial provider metadata (`providerId`, `kind`).
 * @returns Configured `LlmProviderAdapter`.
 */
export function createMockProviderAdapter(
  handler: MockProviderHandler,
  profile?: Partial<ProviderProfileConfig>
): LlmProviderAdapter {
  const providerId = profile?.providerId ?? "mock";
  const kind = profile?.kind ?? "mock";
  return {
    providerId,
    kind,
    async invokeStructured(request: LlmCallRequest): Promise<OrchestratorResult<LlmCallResponse>> {
      return await handler(request);
    }
  };
}
