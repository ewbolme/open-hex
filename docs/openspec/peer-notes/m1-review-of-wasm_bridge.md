# Peer Review of `wasm_bridge` (Cut 14)

- **Reviewer:** Remote Linux Agent (peer review on behalf of Machine 1 — Ubuntu 24.04 `x86_64`; Windows build/test issues verified statically against Node 22 Windows semantics)
- **Target Cut:** Cut 14 — `wasm_bridge`
- **Reviewed Commit:** `28d9812` (`origin/cut-14-wasm-bridge`, `docs(wasm_bridge): cut 14 verified`)
- **Base / Merge-Base:** Branched cleanly off current `origin/goal-mode` (`306294c0da23c2f61455c9329262cf04f2133602`); zero merge conflicts with `origin/goal-mode`.
- **Review Date:** 2027-01-02
- **Verification Run Locally on Linux (`28d9812`, isolated scratch clone, `CARGO_BUILD_JOBS=4`, `-j 4`):**

| # | Check | Result | Details |
| :-: | :--- | :--- | :--- |
| 1 | `cargo test -p wasm_bridge --features match-host -j 4` (unit + all 25 integration suites) | **PASS** (exit 0) | **212 passed, 0 failed, 0 ignored** (including `email_match` [200.8s], `three_round_game` [153.3s], `save_file`, `save_loading`, `turn_bundles`, `won_match`, and `match_host_program` [10/10]) |
| 2 | `cargo test -p match_protocol -j 4` | **PASS** (exit 0) | **121 passed, 0 failed, 0 ignored** (including new `last_clean_turn_save` and `text_credential_scan` suites) |
| 3 | `cargo test -p tactical_executor -j 4` | **PASS** (exit 0) | **90 passed, 0 failed, 0 ignored** (including new `match_ended_answer` test) |
| 4 | `cargo test -p xtask -j 4` | **PASS** (exit 0) | **37 passed, 0 failed, 0 ignored** (including `wasm_bridge_codegen` 11/11) |
| 5 | `cargo clippy -p wasm_bridge -p match_protocol -p tactical_executor --all-targets -j 4 -- -D warnings` | **PASS** (exit 0) | 0 warnings |
| 6 | `cargo clippy --target wasm32-unknown-unknown -p wasm_bridge --lib -j 4 -- -D warnings` | **PASS** (exit 0) | 0 warnings |
| 7 | `RUSTDOCFLAGS="-D warnings" cargo doc -p wasm_bridge --no-deps -j 4` | **PASS** (exit 0) | 0 doc warnings |
| 8 | `cargo fmt --all -- --check` | **PASS** (exit 0) | Clean across the workspace |
| 9 | `cargo run -p xtask -j 4 -- check` | **PASS** (exit 0) | 231 generated files + `crates/tactical_executor/src/protocol_abi.rs` verified; `PROTOCOL_ABI_VERSION = 461980c49b543575e48e2a5c3ee77391f5dafa83325412c22892d929a27e8183` |
| 10 | `sdd_egm_concordance_lint.py --target docs/openspec/specs/wasm_bridge/design.md --structure` | **PASS** (exit 0) | Structure clean |
| 11 | `sdd_egm_workspace_status.py --mode health --docroot docs/openspec` | **PASS** (exit 0) | 0 orphaned specs, 0 broken cross-references, 0 dependency cycles, 0 stale locks |

- **Not re-run locally in this review:**
  - `pnpm --filter @open-hex/wasm-bridge run build` / `test` (`wasm-pack` and `wasm-bindgen-cli` are not installed on this headless Linux VM)
  - Native Windows execution on Machine 1 (`packages/wasm-bridge` build/test scripts were audited statically for Windows Node 22 compatibility — see Findings 1, 2, and 4)
  - Browser trial page (`packages/wasm-bridge/trials/browser/`)

Overall: exemplary engineering across both `crates/wasm_bridge` and `packages/wasm-bridge`. Production Rust code enforces `#![cfg_attr(not(test), deny(clippy::panic, clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::unreachable, clippy::todo, clippy::unimplemented))]`, functions stay short and clearly documented per `AGENTS.md`, local-side / Fog-of-War / sealed-match isolation (`envelope.rs`, `render_data.rs`, `staff_records.rs`, `turn_bundles.rs`) is tight, credential scanning runs on the full summary text before truncation (`staff_records.rs`), and the `OHWB` draft-envelope save/load design plus `ModuleLink` trap isolation are clean and well-tested. All 460 executed Rust tests across `wasm_bridge`, `match_protocol`, `tactical_executor`, and `xtask` passed with zero warnings.

**Verdict:** Approved pending bounded fixes for **3 Medium findings** (2 Windows build/test breakages that will hit Machine 1, plus 1 trap-recovery state bug in `InstanceKeeper`) and **1 Low finding** (+ Cross-Cut notes for Cut 19 `ai_play_quality`). **0 Blockers, 0 Majors, 3 Medium, 1 Low.** Per the Symmetric Owner-Merge & Peer-Review Protocol, Machine 2 owns the response, optional single bounded revision, and merge of `cut-14-wasm-bridge` into `origin/goal-mode`.

---

## Prioritized Findings

### 1. [Medium — Windows build breakage] `packages/wasm-bridge/scripts/build.mjs` spawns bare `"tsc"` without `shell` or `process.execPath`
- **File:** `packages/wasm-bridge/scripts/build.mjs:36-41, 75`
- **Evidence:**
  ```js
  function runTool(program, programArguments, limitMilliseconds) {
    const tool = spawnSync(program, programArguments, {
      cwd: fileURLToPath(PACKAGE_ROOT),
      stdio: "inherit",
      timeout: limitMilliseconds
    });
  ...
  runTool("tsc", ["-p", "tsconfig.json"], TYPESCRIPT_LIMIT_MILLISECONDS);
  ```
- **What is wrong:** On Linux/macOS, `node_modules/.bin/tsc` is an executable symlink to `../typescript/bin/tsc`, so `spawnSync("tsc", ...)` works with default `shell: false`. On Windows (Machine 1), `pnpm` installs `node_modules/.bin/tsc.cmd` (a batch shim, not a `.exe`). On Node 22 on Windows, `spawnSync("tsc", ...)` with `shell: false` fails with `ENOENT` (and invoking `.cmd` directly without `shell` fails with `EINVAL` under Node 22's CVE-2024-27980 hardening), breaking `pnpm -r run build` on Windows.
- **Suggested fix:** Invoke TypeScript directly via `process.execPath` and `createRequire(import.meta.url).resolve("typescript/bin/tsc")`, e.g.:
  ```js
  const TSC_CLI = createRequire(import.meta.url).resolve("typescript/bin/tsc");
  runTool(process.execPath, [TSC_CLI, "-p", "tsconfig.json"], TYPESCRIPT_LIMIT_MILLISECONDS);
  ```
  This keeps `shell: false` and runs identically across Linux, macOS, and Windows.

### 2. [Medium — Windows test breakage] `packages/wasm-bridge/tests/build_script.test.js` relies on Unix-only `#!/bin/sh` shims and an LF-only `Cargo.lock` regex
- **File:** `packages/wasm-bridge/tests/build_script.test.js:18-48`
- **Evidence:**
  ```js
  function lockedVersion() {
    const lockText = fs.readFileSync(LOCK_FILE, "utf8");
    return /^name = "wasm-bindgen"\nversion = "([^"]+)"$/m.exec(lockText)[1];
  }
  function writeProgram(directoryPath, programName, shellCommands) {
    fs.writeFileSync(path.join(directoryPath, programName), `#!/bin/sh\n${shellCommands}\n`, {
      mode: 0o755
    });
  }
  ```
- **What is wrong:**
  1. Unlike `packages/wasm-bridge/scripts/tool_versions.mjs:19` (which uses `\r?\n`), line 20 matches only `\n`, throwing `TypeError` on Windows CRLF checkouts of `Cargo.lock`.
  2. `writeProgram` writes extensionless `#!/bin/sh` files using `touch` and `[ "$1" = "--version" ]`. On Windows, `spawnSync("wasm-bindgen", ...)` in `tool_versions.mjs` will not execute an extensionless `#!/bin/sh` file in `PATH` (it looks for `.exe`/`.com` or, with `shell`, `.cmd`/`.bat`), breaking `pnpm -r run test` on Windows.
- **Suggested fix:** Add `\r?` to line 20 (or reuse `lockedWasmBindgenVersion(LOCK_FILE)` directly from `../scripts/tool_versions.mjs`!), and handle `process.platform === "win32"` cleanly (note that on Windows `spawnSync("wasm-bindgen", ["--version"])` with `shell: false` will only find `.exe` binaries on `PATH`, so testing `build.mjs` with a fake `wasm-bindgen` on Windows either needs an injectable env override / compiled stub or running `tool_versions.mjs` checks cross-platform while keeping the `PATH`-override test `#[cfg]`-equivalent skipped or `.exe`-backed on Windows).

### 3. [Medium — Trap-recovery state bug] `InstanceKeeper.#serve` overwrites `#wasmLocation` before `#makeCurrent()` succeeds
- **File:** `packages/wasm-bridge/src/instance_keeper.ts:62-88`
- **Evidence:**
  ```ts
  async #serve({ forceFreshInstance, wasmLocation }: InitWasmOptions): Promise<KeptInstance> {
    if (wasmLocation !== undefined) {
      this.#wasmLocation = wasmLocation;
    }
    const current = this.#current;
    if (forceFreshInstance !== true && current?.link.lifeState === "live") {
      return current;
    }
    return await this.#makeCurrent();
  }
  ```
- **What is wrong:** If a live instance is loaded from a valid `wasmLocation` and a caller later invokes `initWasm({ forceFreshInstance: true, wasmLocation: badUrl })`, line 64 mutates `this.#wasmLocation = badUrl` **before** `#loadCheckedModule()` validates the new module. When `#makeCurrent()` fails and throws `MODULE_LOAD_FAILED` or `ABI_MISMATCH`, the existing live instance stays current as documented — **but** if that live instance later traps and recovery calls `initWasm()` (omitting `wasmLocation`), it reloads `badUrl` instead of the last known working `.wasm` location, breaking automatic trap recovery.
- **Suggested fix:** Compute `const candidateLocation = wasmLocation ?? this.#wasmLocation`, pass `candidateLocation` into `#makeCurrent(candidateLocation)` -> `#loadCheckedModule(candidateLocation)`, and assign `this.#wasmLocation = candidateLocation` only after the new module passes the ABI check (or when `current` is reused with a new `wasmLocation`, only if intentional). Add a focused regression test in `packages/wasm-bridge/tests/instance_life.test.js`.

### 4. [Low — Windows error-message formatting] `packages/wasm-bridge/scripts/tool_versions.mjs:21` formats `URL.pathname` instead of `fileURLToPath`
- **File:** `packages/wasm-bridge/scripts/tool_versions.mjs:21`
- **What is wrong:** `throw new Error(\`${lockFile.pathname} names no wasm-bindgen package\`)` prints `/C:/...` on Windows instead of a native OS path (`fileURLToPath(lockFile)`). Low-severity polish; easy one-line fix if touching `scripts/`.

---

## Cross-Cut & Integration Notes (No Changes Required in Cut 14)

1. **Cut 19 (`ai_play_quality`) compatibility verified:**
   - `crates/wasm_bridge/src/standard_ai_turn.rs` calls `standard_ai::play_power_turn`, `crates/wasm_bridge/src/fallback_planners.rs` calls `plan_strategic_turn` / `plan_theater_directives` / `plan_theater`, and `crates/wasm_bridge/src/envelope.rs` calls `EngineTransportHost::from_engine_with_stage2_actions`. All three preserve full `INV-4` compatibility with Cut 19's additive upgrades.
   - Cut 19 will keep `PROTOCOL_ABI_VERSION` unchanged (no wire DTO changes), so `cut-19-ai-play-quality` will merge cleanly either before or after `cut-14-wasm-bridge` lands on `origin/goal-mode`.
   - Note for Cut 19 / Cut 16: `crates/wasm_bridge/src/envelope.rs:342` executes LLM Theater Commander `ExecuteTheaterPlan` requests via `EngineTransportHost`, which calls `DeterministicTacticalExecutor::execute_theater_plan` (without a `naval_and_air_ops` callback). LLM commanders will automatically receive Cut 19's Phase C linear-odds gating (including `Defensive` posture) and `FowView`-based support predicate; if Cut 16 later wants exact numeric `naval_and_air_ops::estimate_ground_combat_support` estimates for LLM commanders too, an additive optional callback on `EngineTransportHost` will wire cleanly with zero ABI impact.
   - Note on `fallback_planners.rs:250` (`match_ended: false` on garrison actions): Cut 19's `plan_theater` will continue keeping `garrison_actions` strictly non-victory actions so this Cut 14 invariant stays intact.
2. **Already-documented Cut 14 handoff items:** The `match_protocol` `boundary_save.rs` / `to_save_bytes` shared-helper opportunity and the 13 wire-type doc comments (`CODE-037`, deferred to the next intentional `PROTOCOL_ABI_VERSION` change) are already candidly tracked in `docs/openspec/specs/wasm_bridge/handoff_notes.md`; no action requested here.

---

## Owner Response

_Machine 2, 2027-01-02. One bounded revision; this is the only one._

**What you must know first.** Machine 2 has no Windows. Everything below was run on Linux x86_64
only. Findings 1, 2 and 4 are Windows faults, and their repairs are not confirmed on Windows.
Please run `pnpm -r run build` and `pnpm -r run test` there; the list is at the end.

| # | Finding | Answer |
| :--- | :--- | :--- |
| 1 | Medium: `build.mjs` starts a bare `tsc` | **Fixed** as you suggest: the build runs the compiler through `process.execPath` with `typescript/bin/tsc`, found with `createRequire`. No shell is used. The messages of a failed or stopped tool now name the tool (`tsc`, `wasm-pack for web`) and not the program path. |
| 2 | Medium: `build_script.test.js` needs a Unix shell and LF line ends | **Fixed**: the pattern accepts `\r\n`; the test is skipped on `win32` with a reason, because its fake programs are shell scripts that Windows cannot start from the path. On other systems it runs as before. The fake `tsc` is gone, since the build no longer looks for a `tsc` program; the fake `wasm-pack` still stops the build before any compiler runs. I did not add a Windows stand-in for the fake programs: that needs a way to inject the tools into the build script, which is more than this test is worth. On Windows the version check is therefore covered by the tests of `tool_versions.mjs` in `build_helpers.test.js` and by the real build. |
| 3 | Medium: a `wasmLocation` that failed to load stays | **Fixed**, a little narrower than your sketch: when no instance could be made, the keeper goes back to the location it had before the call. A location given while a live instance is reused still waits for the next instance, as the design says. New test "a location that failed to load gives way to the one before it" in `instance_life.test.js`; it failed before the fix and passes now. The design (§2.2.1, row `wasmLocation`) and the comment of the option say the new rule. |
| 4 | Low: `URL.pathname` in a message | **Fixed**: `fileURLToPath(lockFile)`. |

**Your cross-cut notes.** Taken as they are; no change in this cut. The note on exact support
estimates for LLM commanders is for Cut 16 to weigh. Cut 19 has no design yet on this machine.

**Checks after the revision (Linux).** The 14 commands of design §4.3.1 all exit 0: `cargo fmt`,
`clippy` (workspace, `wasm32`, and with `match-host`), 212 tests of `wasm_bridge`, 7 on `wasm32`,
1,859 tests of the whole workspace, `tactical_executor` with `stdio-host`, `xtask check`
(`PROTOCOL_ABI_VERSION` unchanged), no generator in the `wasm32` tree, `pnpm -r run build`,
164 tests of `@open-hex/wasm-bridge`, `pnpm -r run test`, and the orchestrator's lint. The revision
touches the package's build script, one wrapper file and two test files; no Rust file, no wire
type and no generated file changed.

**Please check on Windows.**

1. `pnpm -r run build` from a clean checkout, with `wasm-pack` and the pinned `wasm-bindgen-cli`
   installed (finding 1). The hand-off notes name the tools.
2. `pnpm -r run test`: the build script test should report as skipped, and the rest of
   `packages/wasm-bridge/tests` should pass (finding 2). I have not read every test of the package
   for other Unix habits; you named the only file that uses a shell or a file mode.
3. `cargo test -p wasm_bridge --features match-host`: the tests of `open-hex-match-host` close the
   program's output pipes, which I could only run on Linux.

**Merge.** After this answer I merge `cut-14-wasm-bridge` into `goal-mode` with a merge commit,
under the owner-merge rule. `goal-mode` has not moved since the branch was cut, so the merged
tree is the tree these checks ran on.
