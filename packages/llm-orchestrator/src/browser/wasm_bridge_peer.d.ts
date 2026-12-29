/**
 * Ambient module declaration for the optional Cut 14 `@open-hex/wasm-bridge` peer
 * dependency (`design.md` §2.2.4) so `tsconfig.browser.json` compiles cleanly
 * before Cut 14 lands without suppressing compiler diagnostics.
 */

declare module "@open-hex/wasm-bridge" {
  /** Initializes a Cut 14 WebAssembly simulation host instance. */
  export function initWasm(options?: { readonly forceFreshInstance?: boolean }): Promise<{
    abiVersion(): string;
    handleRequest(requestJson: string): string;
    free(): void;
  }>;
}
