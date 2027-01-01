---
sdd_report_id: CCR-match_protocol
sdd_subsystem_id: match_protocol
sdd_status: OK
review_dispatch: "rolling; peak 4/4; eligible 5; none"
sdd_code_verdict: CHANGES_REQUESTED
active_agents: ["sdd_egm_code_auditor_authenticity", "sdd_egm_code_auditor_runtime_resilience", "sdd_egm_code_auditor_general", "sdd_egm_code_auditor_security", "sdd_egm_code_auditor_contract_readability"]
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: ["crates/match_protocol/src/codec.rs", "crates/match_protocol/src/error.rs", "crates/match_protocol/src/hash_chain.rs", "crates/match_protocol/src/lib.rs", "crates/match_protocol/src/replay.rs", "crates/match_protocol/src/scanner.rs", "crates/match_protocol/src/session.rs", "crates/match_protocol/src/wire.rs"]
iteration: 1
---

# Code Critic Report: `match_protocol`

## 1. Executive Summary

* **Verdict:** `CHANGES_REQUESTED` (**2** `🔴 Blocker`, **13** `🟡 Major`, **7** `🟢 Nit`).
* **Status:** `OK` (all 5 eligible critics completed cleanly; zero dropouts).
* **ReviewDispatch:** `rolling; peak 4/4; eligible 5; none`.
* **Pruned Lenses (`FAST_PASS`):**
  * `sdd_egm_code_auditor_agentic_security`: `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` (`design.md` declares `Eval Scope: None`, and all 8 target files are pure Rust).
  * `sdd_egm_code_auditor_prompt_governance`: `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected`.
* **Compaction & Full-Audit Rollup:**
  * `CompactedAgents`: `[]`
  * `UnknownCompactionAgents`: `[]`
  * `CleanFullAuditedFiles`: all 8 `new_in_cut` target files (`codec.rs`, `error.rs`, `hash_chain.rs`, `lib.rs`, `replay.rs`, `scanner.rs`, `session.rs`, `wire.rs`) were audited in `full` mode by every dispatched non-pruned lens with explicit `compacted: false`.
* **Scope Note:** All 8 target production files are `new_in_cut` (zero `brownfield` pre-existing code). All 22 findings are active Iteration 1 findings (zero `[PRE-EXISTING]`, zero `[EARLIER-ROUND MISS]`).
* **Positive Verification Highlights:**
  * `authenticity` audited all 8 production files and all 19 test files (`ModifiedTestFiles: []`) and found zero mock traps, hardcoded stubs, fake implementations, or test tampering.
  * `contract_readability` found zero dead production helpers and zero hand-rolled nested-grammar parsers across the 8 production files.
  * `error.rs`, `hash_chain.rs`, `lib.rs`, and `wire.rs` had zero Blocker or Major correctness/security defects.
* **Core Themes Requiring Fix:**
  1. **End-of-turn victory sealing and fail-open gate (`CODE-001`, `CODE-003`):** `validate_step_list_structure` rejects trailing `EndTurn {}` on terminal turns, causing `MatchSession::end_turn()` to irreversibly corrupt session state, fail open `is_sealed_victory()`, and block reloading saved end-of-turn victories. Premature `std::mem::take(&mut self.pending_steps)` compounds failure atomicity in both `end_turn` and `seal_terminal_turn`.
  2. **`CINV-3` scanner gaps and DoS cap (`CODE-002`, `CODE-006`, `CODE-007`, `CODE-008`):** `MemoryEnvelope::payload_utf8` JSON object keys are not scanned for URLs/secrets/API-key prefixes, odd slash runs bypass `contains_url_userinfo`, unvalidated `role_id`/`stage_id` slugs skip `CINV-3` scanning, and `set_memory_envelope_json` lacks a pre-parse byte cap.
  3. **`§2.4` validation error precedence (`CODE-004`, `CODE-005`):** Version prechecks misclassify truncated/malformed JSON as `IncompatibleVersion`, and Step 11's checkpoint-aligned `turn_records` metadata check runs inside Step 10.
  4. **Repository readability and layout rules (`CODE-009`–`CODE-015`):** `AGENTS.md` / `DefaultRules` violations across naming, module decomposition, function length, duplication, and `# Errors` doc comments on `MatchSession` and `ReplaySession`.

---

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| `CODE-001` | 🔴 Blocker | `authenticity / general / runtime_resilience / security` | `codec.rs:173-179,642-644`; `session.rs:480-493,1034-1036,1132-1133` | End-of-turn victory fails, corrupts session, fails open, and blocks reload. |
| `CODE-002` | 🔴 Blocker | `general / security` | `scanner.rs:265-271` | `CINV-3` scanner ignores URLs and secrets in `payload_utf8` object keys. |
| `CODE-003` | 🟡 Major | `runtime_resilience / security` | `session.rs:472-485,517-540,1098-1155` | Premature `pending_steps` drain breaks failure atomicity in turn sealing. |
| `CODE-004` | 🟡 Major | `authenticity / general` | `scanner.rs:630-638,747-753` | Version prechecks report `IncompatibleVersion` on truncated or malformed JSON. |
| `CODE-005` | 🟡 Major | `authenticity / general` | `codec.rs:584-611` | Step 11 checkpoint metadata check runs inside Step 10. |
| `CODE-006` | 🟡 Major | `authenticity / general / security` | `scanner.rs:181-194` | `contains_url_userinfo` misses `//userinfo@` after odd runs of three-plus slashes. |
| `CODE-007` | 🟡 Major | `general / security` | `scanner.rs:157-166` | Dispatch scanner omits `CINV-3` checks on `role_id` and `stage_id`. |
| `CODE-008` | 🟡 Major | `runtime_resilience / security` | `session.rs:970-991` | `set_memory_envelope_json` lacks pre-parse byte cap before heap allocation. |
| `CODE-009` | 🟡 Major | `contract_readability` | `codec.rs:131-745` | Abbreviated local names violate `AGENTS.md` naming rules in `codec.rs`. |
| `CODE-010` | 🟡 Major | `contract_readability` | `codec.rs:319-698` | `codec.rs` mixes four jobs and has three oversized functions. |
| `CODE-011` | 🟡 Major | `contract_readability` | `scanner.rs:435-754` | `scanner.rs` mixes jobs, embeds undocumented visitors, and repeats boilerplate. |
| `CODE-012` | 🟡 Major | `contract_readability` | `session.rs:451-931` | `session.rs` mixes jobs, has oversized functions, and duplicates validation. |
| `CODE-013` | 🟡 Major | `contract_readability` | `replay.rs:268-385` | `jump_to_turn` is oversized and LRU clock increment repeats thrice. |
| `CODE-014` | 🟡 Major | `contract_readability` | `session.rs` (`MatchSession` API) | Fallible `MatchSession` public methods omit `# Errors` and side-effect docs. |
| `CODE-015` | 🟡 Major | `contract_readability` | `replay.rs` (`ReplaySession` API) | Fallible `ReplaySession` public methods omit `# Errors` and cursor docs. |
| `CODE-016` | 🟢 Nit | `authenticity / runtime_resilience / security` | `replay.rs:288-298,354-384` | `jump_to_turn` checks clock overflow after mutating `observer` and cache. |
| `CODE-017` | 🟢 Nit | `runtime_resilience` | `codec.rs:419-437` | `decompress_save_body` `read_to_end` can double-allocate past 256 MiB ceiling. |
| `CODE-018` | 🟢 Nit | `authenticity` | `session.rs:394-401` | Redundant untested poison check in `MatchSession::validate_action`. |
| `CODE-019` | 🟢 Nit | `contract_readability` | `replay.rs:78,82`; `session.rs:459,518`; `scanner.rs:210`; `hash_chain.rs:111` | Isolated abbreviated local names in four source files. |
| `CODE-020` | 🟢 Nit | `contract_readability` | `error.rs:143-171`; `hash_chain.rs:102-150` | Secondary helper placement in `error.rs` and `hash_chain.rs`. |
| `CODE-021` | 🟢 Nit | `contract_readability` | `error.rs:159-169`; `codec.rs:212,742,870,884`; `scanner.rs:71,90,136,154` | Internal Rust constant names leak into user-safe error messages. |
| `CODE-022` | 🟢 Nit | `contract_readability` | `codec.rs:802-839` | Redundant step-summary comments in `decode_save_container`. |

---

### [🔴 Blocker] CODE-001: End-of-Turn Victory Fails, Corrupts `MatchSession`, Fails Open `is_sealed_victory()`, and Blocks Save Reload
* **Location**: `crates/match_protocol/src/codec.rs:173-179,642-644` (`validate_step_list_structure`, `validate_turn_records_step11`) & `crates/match_protocol/src/session.rs:480-493,1034-1036,1132-1133` (`MatchSession::end_turn`, `MatchSession::is_sealed_victory`, `MatchSession::commit_sealed_turn`)
* **Contributing Lenses**: `authenticity / general / runtime_resilience / security`
* **Verbatim Evidence**:
  ```rust
  // crates/match_protocol/src/session.rs:480-482 & 1132-1133
  let mut sealed_steps = std::mem::take(&mut self.pending_steps);
  sealed_steps.push(ProtocolReplayStep::EndTurn {});
  ...
  validate_step_list_structure(&record.steps, self.engine.victor().is_none())?;

  // crates/match_protocol/src/codec.rs:173-179
  if !require_trailing_end_turn && has_trailing_end_turn {
      return Err(MatchProtocolError::new(
          MatchProtocolErrorCode::InvalidBoundary,
          "sealed terminal turn record must omit trailing EndTurn",
      ));
  }
  ```
* **What's Wrong**:
  1. `TurnEngine::end_turn()` (`crates/turn_engine/src/lifecycle.rs`) legitimately sets `victor = Some(...)` during four normal end-of-turn paths: `max_rounds` tiebreak/VP evaluation (`resolve_step_4_next_cursor` -> `evaluate_victory`), expired pending decisions (`resolve_expired_pending_decisions`), end-of-turn capitulation/victory evaluation (`evaluate_capitulations_and_victory`), and Phase B round-start campaign events (`run_end_turn_phase_b`).
  2. When any such victory occurs in `MatchSession::end_turn()`, `self.engine.end_turn()` succeeds and mutates `self.engine` to `victor = Some(...)`. `MatchSession::end_turn()` then clears `self.pending_steps`, appends `ProtocolReplayStep::EndTurn {}`, and calls `commit_sealed_turn`, which invokes `validate_step_list_structure(&record.steps, false)` and fails with `InvalidBoundary`.
  3. The session is left permanently corrupted and unpoisoned: `self.engine` is advanced and victorious while `current_turn_seq`, `latest_chain_hash`, `turn_records`, and `checkpoints` remain stale. `end_turn()` rejects on `victor().is_some()`, `seal_terminal_turn()` rejects on empty `pending_steps`, and `recover_last_clean_turn()` rejects on `!is_poisoned()`.
  4. Because `is_sealed_victory()` checks only `!self.is_poisoned() && self.pending_steps.is_empty() && self.victor().is_some()`, the sealed-victory authorization gate **fails open** on this unsealed session, unlocking `observer_view`, `observer_render_slice`, `all_staff_dispatches`, `all_memory_envelopes`, and `ReplaySession::from_completed_session`, while `to_save_bytes()` writes a self-contradictory save whose `header.victor`/`latest_state_hash` disagree with `checkpoints.last()`.
  5. Even when an end-of-turn victory `PbemTurnBundle` is accepted by `MatchSession::import_turn_bundle()` (which permits trailing `EndTurn {}` when `outcome.victor.is_some()` at `session.rs:800`) and saved via `to_save_bytes()`, `decode_save_container` Step 11 (`codec.rs:642-644`) passes `require_trailing_end_turn = false` for the terminal final turn and permanently rejects reloading the save via `MatchSession::from_save_bytes()` or `ReplaySession::from_save_bytes()`.
* **How to Fix**:
  1. Remove the `if !require_trailing_end_turn && has_trailing_end_turn` rejection from `validate_step_list_structure` (or replace the bool with an explicit enum such as `TrailingEndTurnPolicy { Required, Optional }`) so terminal final turns may either include trailing `EndTurn {}` (end-of-turn victory via `end_turn`) or omit it (mid-turn victory via `seal_terminal_turn`), while non-terminal turns still require trailing `EndTurn {}` and interior `EndTurn {}` remains forbidden everywhere. `import_turn_bundle` and `ReplaySession::jump_to_turn` already reject spurious post-victory `EndTurn {}` steps during replay via `MatchEnded`.
  2. Enforce explicitly inside `seal_terminal_turn()` that `pending_steps` contains no `EndTurn {}` before mutating state.
  3. Strengthen `is_sealed_victory()` (e.g., track an explicit sealed state invariant or verify `self.checkpoints.last()` matches `self.engine.state_hash()` and `self.victor()`) so an unsealed post-victory engine state can never fail open into sealed-victory accessors.
* **Tests to Add**: Add integration tests exercising `MatchSession::end_turn()` on both a `max_rounds` victory and an expired-decision victory, asserting clean sealing with trailing `EndTurn {}`, peer `import_turn_bundle()` parity, `to_save_bytes()`/`from_save_bytes()` round-trip, `ReplaySession` replay, and that an unsealed victorious session never satisfies `is_sealed_victory()`.

### [🔴 Blocker] CODE-002: `CINV-3` Credential/URL Scanner Bypass via JSON Object Keys in `MemoryEnvelope::payload_utf8`
* **Location**: `crates/match_protocol/src/scanner.rs:265-271` (`StreamingJsonScanState::visit_key`)
* **Contributing Lenses**: `general / security`
* **Verbatim Evidence**:
  ```rust
  impl StreamingJsonScanState {
      /// Records whether `key` matches the canonical forbidden key set.
      fn visit_key(&mut self, key: &str) {
          if is_forbidden_key(key) {
              self.credential_rejected = true;
          }
      }
  ```
* **What's Wrong**: When `scan_memory_payload_strict_json` validates untrusted/LLM-generated `MemoryEnvelope::payload_utf8` JSON (with `scan_values: true`), `StreamingJsonScanState::visit_key` checks only exact membership in the 19-entry `FORBIDDEN_KEYS` denylist and never runs `scan_string_value(key)`. Any endpoint URL, `userinfo@` authority, query secret, auth header, or API key placed in a JSON object key—such as `{"https://api.openai.com/v1?api_key=sk-proj-SECRET123": true}`, `{"sk-proj-SECRET123": 1}`, `{"AIzaSyD-SECRET-KEY": 1}`, `{"ghp_1234567890abcdef": 1}`, or `{"Authorization: Bearer eyJ...": 1}`—bypasses `CINV-3` on both writes (`MatchSession::set_memory_envelope` / `set_memory_envelope_json`) and loads (`decode_save_container` Step 12), persisting plaintext credentials and URLs directly into `SaveContainer` archives.
* **How to Fix**: In `StreamingJsonScanState::visit_key`, invoke `scan_string_value(key)` whenever `self.scan_values` is `true`: `if is_forbidden_key(key) || (self.scan_values && scan_string_value(key).is_err()) { self.credential_rejected = true; }`. Benign WWII keys (`"task-force"`, `"Kursk-Orel"`, `"secret_orders"`, `"token_resistance"`) continue to pass `scan_string_value`.
* **Tests to Add**: Add write (`set_memory_envelope`) and load (`from_save_bytes`) regression tests in `cinv3_scanner.rs` / `memory_envelopes.rs` verifying `CredentialRejected` when URLs, `userinfo@`, query secrets, auth headers, or `sk-`/`AIza`/`ghp_` tokens appear as JSON object keys inside `payload_utf8`, while benign WWII object keys still pass.

### [🟡 Major] CODE-003: Premature `std::mem::take(&mut self.pending_steps)` Breaks Failure Atomicity in Turn Sealing
* **Location**: `crates/match_protocol/src/session.rs:472-485,517-540,1098-1155` (`MatchSession::end_turn`, `MatchSession::seal_terminal_turn`, `MatchSession::commit_sealed_turn`)
* **Contributing Lenses**: `runtime_resilience / security`
* **Verbatim Evidence**:
  ```rust
  // crates/match_protocol/src/session.rs:517-528
  let sealed_steps = std::mem::take(&mut self.pending_steps);
  self.commit_sealed_turn(
      next_turn_seq,
      campaign_turn,
      active_side,
      active_power,
      idempotency_key,
      prev_state_hash,
      post_state_hash,
      sealed_steps,
  )
  ```
* **What's Wrong**: Both `end_turn` and `seal_terminal_turn` drain `self.pending_steps` before `commit_sealed_turn` performs its fallible calls (`validate_step_list_structure`, `compute_turn_chain_hash`, and `self.engine.world()`). If any of those calls returns `Err`, the unsealed turn's recorded steps are permanently lost. In `seal_terminal_turn`, clearing `pending_steps` while `victor().is_some()` flips `is_sealed_victory()` to `true` and fails open on post-victory cross-side and observer APIs even though the winning turn was never committed.
* **How to Fix**: Run `validate_step_list_structure`, `compute_turn_chain_hash`, `self.engine.world()`, and `bundle_from_record` over a borrowed or candidate step slice before mutating session state; clear `self.pending_steps` and commit `current_turn_seq`, `latest_chain_hash`, `turn_records`, and `checkpoints` only in the final infallible commit block.
* **Tests to Add**: Add a unit test verifying that if `commit_sealed_turn` fails during `seal_terminal_turn` or `end_turn`, `pending_steps` remains intact and `is_sealed_victory()` stays `false`.

### [🟡 Major] CODE-004: Version Prechecks Misclassify Truncated/Malformed JSON as `IncompatibleVersion`
* **Location**: `crates/match_protocol/src/scanner.rs:630-638` (`precheck_save_header_versions`), `crates/match_protocol/src/scanner.rs:747-753` (`precheck_pbem_bundle_versions`)
* **Contributing Lenses**: `authenticity / general`
* **Verbatim Evidence**:
  ```rust
  let mut deserializer = serde_json::Deserializer::from_slice(bytes);
  let _ = deserializer.deserialize_map(&mut state);
  if state.version_mismatch
      || (state.saw_positive_memory_count
          && (!state.saw_memory_schema_version || !state.memory_schema_version_valid))
  ```
* **What's Wrong**:
  1. Both `precheck_save_header_versions` and `precheck_pbem_bundle_versions` discard the `Result` of `deserializer.deserialize_map(...)` and never call `deserializer.end()`. Per `design.md` `§2.4`, malformed UTF-8 or malformed JSON must fall through to strict parse (`SerializationError`).
  2. Any truncated or syntactically malformed `SaveHeader` JSON where `"memory_envelope_count": 1` appears before the syntax error and before `"memory_schema_version": "1.0"` (e.g., `{"memory_envelope_count":1,"schema_version":"1.0"`) leaves `saw_positive_memory_count == true` and `saw_memory_schema_version == false`, returning `IncompatibleVersion` instead of falling through to Step 4 `SerializationError`.
  3. Similarly, malformed or trailing-token JSON with a mismatched version field before the syntax error (e.g., `{"schema_version":"2.0",` or `{"header":{"protocol_version":"2.0"}} trailing`) returns `IncompatibleVersion` instead of `SerializationError` in both precheckers.
* **How to Fix**: In both `precheck_save_header_versions` and `precheck_pbem_bundle_versions`, check `if deserializer.deserialize_map(...).is_err() || deserializer.end().is_err() { return Ok(()); }` before evaluating mismatch flags so only syntactically complete JSON objects trigger `IncompatibleVersion` ahead of `deny_unknown_fields`.
* **Tests to Add**: Add tests in `save_container_validation.rs` and `pbem_bundles_and_hash_chain.rs` covering truncated `SaveHeader` JSON after `"memory_envelope_count": 1`, mismatched version followed by syntax error, and valid version-mismatched JSON followed by trailing tokens, asserting `SerializationError`.

### [🟡 Major] CODE-005: Step 11 Checkpoint-Aligned `turn_records` Check Runs Inside Step 10, Inverting `§2.4` Precedence
* **Location**: `crates/match_protocol/src/codec.rs:584-611` (`validate_checkpoints_step10`)
* **Contributing Lenses**: `authenticity / general`
* **Verbatim Evidence**:
  ```rust
  let next_record_index = checkpoint.turn_seq as usize;
  if let Some(next_record) = turn_records.get(next_record_index)
      && (next_record.campaign_turn != meta.turn
          || next_record.active_side != meta.active_side
          || next_record.active_power != meta.active_power)
  ```
* **What's Wrong**: `design.md` `§2.4` places all retained-checkpoint checks and `latest_checkpoint_world.turn_meta().victor == header.victor` (`InvalidFormat`) in Step 10, and places all `turn_records` checks—starting with contiguous 1-based `1..=header.turn_seq` (`InvalidFormat`) ahead of checkpoint-aligned pre-turn metadata (`InvalidBoundary`)—in Step 11. Because `validate_checkpoints_step10` compares against `turn_records[checkpoint.turn_seq]` inside the Step 10 checkpoint loop, a Step 11 metadata mismatch on an earlier turn preempts later checkpoints' `StateHashMismatch`/`InvalidFormat`, Step 10's `header.victor` `InvalidFormat` check, and Step 11's contiguous `turn_seq` `InvalidFormat` check.
* **How to Fix**: Have `validate_checkpoints_step10` return `(latest_world, checkpoint_turn_meta)` where `checkpoint_turn_meta` captures `(meta.turn, meta.active_side, meta.active_power)` for each interior checkpoint (`turn_seq < header.turn_seq`) only after all Step 10 checks pass; move the checkpoint-aligned comparison into `validate_turn_records_step11` after contiguous `turn_seq` and step-list validation.
* **Tests to Add**: Add precedence tests in `save_container_validation.rs` confirming that Step 10 checkpoint hash/`header.victor` errors and Step 11 contiguous `turn_seq` errors take precedence over a checkpoint-aligned `InvalidBoundary`.

### [🟡 Major] CODE-006: `contains_url_userinfo` Misses `//[^/\s]*@` After Odd Runs of 3+ Slashes
* **Location**: `crates/match_protocol/src/scanner.rs:181-194` (`contains_url_userinfo`)
* **Contributing Lenses**: `authenticity / general / security`
* **Verbatim Evidence**:
  ```rust
  fn contains_url_userinfo(text: &str) -> bool {
      for (byte_index, _) in text.match_indices("//") {
          let Some(after_slashes) = text.get(byte_index + 2..) else {
              continue;
          };
          for character in after_slashes.chars() {
              if character == '@' {
                  return true;
              }
              if character == '/' || character.is_whitespace() {
                  break;
              }
          }
      }
      false
  }
  ```
* **What's Wrong**: `str::match_indices("//")` yields non-overlapping matches. On any odd run of three or more slashes before `userinfo@host`—such as `"///admin:s3cr3t@proxy.internal"`, `"ftp:///user:pass@host"`, or `"socks5:///admin:token@10.0.0.1"`—`match_indices("//")` matches bytes `0..2`, breaks immediately on the third `'/'`, and resumes at byte `2`, skipping the overlapping `"//"` right before `user:pass@`. Detection therefore depends on slash-count parity (2 or 4 slashes reject, 3 or 5 pass).
* **How to Fix**: Scan runs of consecutive `'/'` bytes in a single `O(n)` pass (or iterate overlapping `text.as_bytes().windows(2).enumerate()` checking `window == b"//"`), inspecting the slice immediately after the final `'/'` for `'@'` before the next `'/'` or whitespace.
* **Tests to Add**: Add table-driven test cases in `cinv3_scanner.rs` for 2, 3, 4, and 5 slashes preceding `user:pass@host` (including `ftp:///user:pass@host`).

### [🟡 Major] CODE-007: `validate_dispatch_caps_and_scan` Omits `CINV-3` Scanning on `role_id` and `stage_id`
* **Location**: `crates/match_protocol/src/scanner.rs:157-166` (`validate_dispatch_caps_and_scan`)
* **Contributing Lenses**: `general / security`
* **Verbatim Evidence**:
  ```rust
  scan_string_value(&dispatch.summary_text)?;
  scan_string_value(&dispatch.provenance.provider_id)?;
  scan_string_value(&dispatch.provenance.model_id)?;
  if let Some(fallback_cause) = &dispatch.provenance.fallback_cause {
      scan_string_value(fallback_cause)?;
  }
  Ok(())
  ```
* **What's Wrong**: Per `design.md` `§2.2.2`, `StaffDispatchRecord::role_id` and `stage_id` are not validated against `role_topology()` membership; any slug matching `^[a-z][a-z0-9_-]{0,63}$` is accepted. Because `validate_dispatch_caps_and_scan` never scans `dispatch.role_id.as_str()` or `dispatch.stage_id.as_str()`, lowercase token strings such as `RoleId("sk-live1234567890abcdef")`, `StageId("ghp_1234567890abcdefghij")`, or `RoleId("aizasy1234567890")` pass both `MatchSession::record_staff_dispatch` and `decode_save_container` Step 13 without triggering `CredentialRejected`.
* **How to Fix**: Call `scan_string_value(dispatch.role_id.as_str())?;` and `scan_string_value(dispatch.stage_id.as_str())?;` inside `validate_dispatch_caps_and_scan`.
* **Tests to Add**: Add write and save-load tests in `staff_dispatches.rs` / `cinv3_scanner.rs` asserting `CredentialRejected` when `role_id` or `stage_id` contains `sk-`, `ghp_`, or `aiza` prefixes.

### [🟡 Major] CODE-008: Missing Pre-Parse Byte Cap in `MatchSession::set_memory_envelope_json`
* **Location**: `crates/match_protocol/src/session.rs:970-991` (`MatchSession::set_memory_envelope_json`)
* **Contributing Lenses**: `runtime_resilience / security`
* **Verbatim Evidence**:
  ```rust
  pub fn set_memory_envelope_json(
      &mut self,
      caller_side: &SideId,
      raw_json: &str,
  ) -> Result<(), MatchProtocolError> {
      if self.is_poisoned() {
          return Err(poisoned_session_error());
      }
      scan_raw_json_keys_fallthrough(raw_json.as_bytes())?;
      let unverified: UnverifiedMemoryEnvelope =
          serde_json::from_str(raw_json).map_err(|_| {
  ```
* **What's Wrong**: Unlike `decode_turn_bundle_json` (`MAX_PBEM_BUNDLE_BYTES`) and `parse_save_frame` (`MAX_SAVE_HEADER_BYTES`), `set_memory_envelope_json` applies no pre-parse byte cap before scanning and allocating an owned `UnverifiedMemoryEnvelope` (including `payload_utf8`). Although `verify_for_world` later enforces `MAX_MEMORY_PAYLOAD_BYTES` (4 MiB), oversized untrusted JSON triggers full scanning and heap allocation before rejection, risking OOM / `wasm32` trap.
* **How to Fix**: Enforce an explicit pre-parse byte ceiling on `raw_json.len()` (e.g., `MAX_PBEM_BUNDLE_BYTES` or a tight constant derived from `MAX_MEMORY_PAYLOAD_BYTES` plus JSON escaping/envelope overhead), returning `MatchProtocolErrorCode::InvalidFormat` prior to `scan_raw_json_keys_fallthrough` and `serde_json::from_str`.
* **Tests to Add**: Add a test in `memory_envelopes.rs` asserting `InvalidFormat` on an oversized `raw_json` string passed to `set_memory_envelope_json`.

### [🟡 Major] CODE-009: Abbreviated Local Names Violate Naming Rules in `codec.rs`
* **Location**: `crates/match_protocol/src/codec.rs:131-745` (`scenario_power_side`, `parse_save_frame`, `encode_save_container`, `validate_checkpoints_step10`, `validate_turn_records_step11`, `validate_dispatches_step13`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  let (Some(&b0), Some(&b1), Some(&b2), Some(&b3)) =
      (prefix.get(5), prefix.get(6), prefix.get(7), prefix.get(8))
  else {
      return Err(MatchProtocolError::new(
  ```
* **What's Wrong**: `AGENTS.md` forbids dropped vowels and abbreviations unless the design or an external interface uses that exact term. `codec.rs` contains 12 offending local names across 6 functions (excluding design/upstream names `header_len_le`, `prev_state_hash`, `prev_chain_hash`, and `turn_meta`): `power_def` (`:131`), `b0`, `b1`, `b2`, `b3` (`:201`), `header_len` (`:209`), `total_len` (`:416`), `latest_world_opt` (`:528`), `prev_campaign_turn` (`:529`, `:626`), `prev_action_seq` (`:530`), `meta` (`:565`), and `prev_sequence` (`:745`). `prev_*` is also inconsistent with `previous` (`:106`) and `previous_key` (`:655`) in the same file.
* **How to Fix**: Expand locals to `power_definition`, `header_length`, `total_length`, `latest_world`, `previous_campaign_turn`, `previous_action_seq`, `turn_metadata`, and `previous_sequence`; replace `b0..b3` with `<[u8; 4]>::try_from(prefix.get(5..9))`.

### [🟡 Major] CODE-010: Multi-Job File and Oversized Functions in `codec.rs`
* **Location**: `crates/match_protocol/src/codec.rs:319-698` (`encode_save_container`, `validate_checkpoints_step10`, `validate_turn_records_step11`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  pub(crate) fn encode_save_container(
      input: SaveEncodeInput<'_>,
  ) -> Result<Vec<u8>, MatchProtocolError> {
      let body = SaveBody {
  ```
* **What's Wrong**: `AGENTS.md` requires one job per file and screen-sized functions. `codec.rs` (903 lines) mixes four jobs: (1) `OHSV` binary framing and raw DEFLATE codec, (2) the `§2.4` Steps 1–13 save validation pipeline, (3) the `PbemTurnBundle` JSON codec, and (4) shared checkpoint-retention (`prune_checkpoints`) and scenario/step helpers. Three functions exceed one screen: `encode_save_container` (`:319-425`, 107 lines), `validate_checkpoints_step10` (`:508-613`, 106 lines), and `validate_turn_records_step11` (`:617-698`, 82 lines).
* **How to Fix**: Split `codec.rs` by responsibility (save framing/DEFLATE codec, save validation steps, `PBEM` bundle codec, shared checkpoint/scenario helpers) and decompose `encode_save_container` (`build_save_header` / `compress_save_body` / `frame_save_container`), `validate_checkpoints_step10` (per-checkpoint helper), and `validate_turn_records_step11` (per-record helper).

### [🟡 Major] CODE-011: Multi-Job File, 111-Line Function, Undocumented Local Structs, and Repeated `Visitor` Boilerplate in `scanner.rs`
* **Location**: `crates/match_protocol/src/scanner.rs:435-754` (`VersionMatchSeed`, `PositiveCountSeed`, `precheck_save_header_versions`, `precheck_pbem_bundle_versions`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  pub(crate) fn precheck_pbem_bundle_versions(bytes: &[u8]) -> Result<(), MatchProtocolError> {
      struct InnerHeaderVersionVisitor<'flag>(&'flag mut bool);

      impl<'de> Visitor<'de> for InnerHeaderVersionVisitor<'_> {
  ```
* **What's Wrong**: `scanner.rs` (754 lines) mixes identifier/seed grammar validators, the `CINV-3` credential/URL scanner, and raw-JSON version pre-checkers (~330 lines). `precheck_pbem_bundle_versions` (`:644-754`, 111 lines) embeds three undocumented local structs (`InnerHeaderVersionVisitor`, `HeaderFieldSeed`, `BundleRootVisitor`); `SaveHeaderVersionVisitor` inside `precheck_save_header_versions` is also undocumented. `VersionMatchSeed`, `PositiveCountSeed`, and `HeaderFieldSeed` duplicate identical `Visitor` primitive no-op stubs and `IgnoredAny` sequence/map skip loops.
* **How to Fix**: Move raw-JSON version pre-checkers (and optionally identifier/seed grammars) to dedicated module(s), lift local visitor structs to documented module-private structs so `precheck_pbem_bundle_versions` fits on one screen, and factor shared skip/ignore `Visitor` boilerplate into a helper macro or trait.

### [🟡 Major] CODE-012: Multi-Job File, Oversized Functions, and Duplicated Validation Logic in `session.rs`
* **Location**: `crates/match_protocol/src/session.rs:451-931` (`end_turn`, `seal_terminal_turn`, `import_turn_bundle`, `record_staff_dispatch`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  pub fn import_turn_bundle(
      &mut self,
      bundle: &PbemTurnBundle,
  ) -> Result<ImportBundleOutcome, MatchProtocolError> {
      // Step 1: only poison is checked ahead of Step 6 idempotency.
  ```
* **What's Wrong**: `session.rs` (1,270 lines) mixes lifecycle/save/recover, 17 read-only forwarders, turn mutation/sealing, `PBEM` export/codec/atomic import, dispatch/memory management, and `RecordingSimulationEngine`. `import_turn_bundle` (`:611-837`, 227 lines) and `record_staff_dispatch` (`:852-931`, 80 lines) exceed one screen. Three validation blocks are duplicated:
  1. `end_turn` (`:451-467`) and `seal_terminal_turn` (`:510-526`) repeat idempotency-key validation, `checked_add(1)`, baseline checkpoint lookup, and `(campaign_turn, active_side, active_power)` snapshotting.
  2. `import_turn_bundle` (`:650-663`) repeats the non-empty and zero-interior-`EndTurn` check from `codec::validate_step_list_structure`.
  3. `record_staff_dispatch` (`:895-914`) repeats the sealed-dispatch attribution check from `codec::validate_dispatches_step13` (`codec.rs:765-780`).
* **How to Fix**: Split `session.rs` into focused submodules (core session/forwarders, `PBEM` import/export, dispatches/memories, `RecordingSimulationEngine`), decompose `import_turn_bundle` by step (`verify_bundle_header`, `check_idempotency`, `replay_and_commit_bundle`), extract `prepare_turn_seal`, and share `validate_no_interior_end_turns` and `validate_dispatch_against_record` with `codec.rs`.

### [🟡 Major] CODE-013: Oversized `jump_to_turn` Function and Repeated LRU Clock Increment in `replay.rs`
* **Location**: `crates/match_protocol/src/replay.rs:268-385` (`jump_to_turn`, `seed_unified_lru_cache`, `touch_entry_recency`, `insert_target_keyframe`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  pub fn jump_to_turn(&mut self, turn_seq: u32) -> Result<(), MatchProtocolError> {
      if turn_seq > self.latest_turn_seq {
          return Err(MatchProtocolError::new(
              MatchProtocolErrorCode::ReplayTurnOutOfRange,
  ```
* **What's Wrong**: `jump_to_turn` (`:268-385`, 118 lines) mixes bounds checks, exact-hit restoration, base-checkpoint lookup/Turn-0 regeneration, replay loop, canonical byte sizing, atomic observer swap, and LRU commit. Checked `lru_clock` increment + `IntegerOverflow` error construction is repeated three times (`seed_unified_lru_cache`, `touch_entry_recency`, `insert_target_keyframe`).
* **How to Fix**: Split `jump_to_turn` into helpers for exact-hit restoration, miss replay reconstruction, and atomic commit; extract a shared `next_lru_clock` helper (coordinated with `CODE-016`'s pre-check).

### [🟡 Major] CODE-014: Public Fallible Methods Omit Caller-Required Error and Side-Effect Contracts in `session.rs`
* **Location**: `crates/match_protocol/src/session.rs` (`MatchSession` public API)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  /// Decodes, verifies, and restores a [`MatchSession`] from framed `OHSV` `save_bytes`.
  pub fn from_save_bytes(
      scenario: Arc<StaticScenario>,
      save_bytes: &[u8],
  ) -> Result<Self, MatchProtocolError> {
  ```
* **What's Wrong**: `AGENTS.md` requires every public function's doc comment to state inputs, result, and errors raised. All 32 fallible public methods on `MatchSession` lack `# Errors` documentation, and several omit critical state-transition contracts: `new`, `from_save_bytes` (omits `FowTracker` `state_revision` reset to `1`), `inspect_save_header`, `to_save_bytes`, `victory_points`, `fow_view`, `active_fow_view`, `theater_fow_slice`, `render_slice`, `stage2_validation_view`, `observer_view` (`ObserverNotAllowed`), `observer_render_slice`, `turn_event_log`, `combat_reports`, `validate_action`, `begin_stage2`, `finish_stage2`, `apply_action` (`StageViolation` when poisoned, `MatchEnded` post-victory), `end_turn`, `seal_terminal_turn`, `recover_last_clean_turn` (unpoisoned rejection with `InvalidBoundary`, discarded unsealed dispatches, `state_revision` reset to `1`), `export_turn_bundle` (`UnknownTurn`), `encode_turn_bundle_json`, `decode_turn_bundle_json`, `import_turn_bundle` (`ImportBundleOutcome`, `state_revision` reset, errors), `import_turn_bundle_json`, `record_staff_dispatch`, `set_memory_envelope` (side-ownership `InvalidBoundary`, digest/version/size/credential errors), `set_memory_envelope_json`, `memory_envelope` (side-ownership `InvalidBoundary`), `all_staff_dispatches`, and `all_memory_envelopes`.
* **How to Fix**: Add concise `# Errors` sections and critical side-effect/precondition notes to every fallible public method doc comment on `MatchSession`.

### [🟡 Major] CODE-015: Public Fallible Methods Omit Caller-Required Error and Contract Details in `replay.rs`
* **Location**: `crates/match_protocol/src/replay.rs` (`ReplaySession` public API)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  /// Opens a read-only [`ReplaySession`] at `current_turn_seq == 0` from a sealed victorious
  /// [`MatchSession`].
  pub fn from_completed_session(
      session: &MatchSession,
      max_cache_bytes: u64,
  ) -> Result<Self, MatchProtocolError> {
  ```
* **What's Wrong**: All 9 fallible public methods on `ReplaySession` omit `# Errors` documentation: `from_save_bytes`, `from_completed_session` (`SessionPoisoned`, `InvalidBoundary` for non-terminal/unsealed sessions or unsealed dispatches), `jump_to_turn` (`ReplayTurnOutOfRange`, `InvalidBoundary`, `StateHashMismatch`, `ScenarioMismatch`, `IntegerOverflow`, `EngineError`, and no-op behavior when `turn_seq == current_turn_seq`), `step_forward`, `step_backward` (`ReplayTurnOutOfRange`), `observer_view`, `observer_render_slice`, `fow_view`, and `render_slice`.
* **How to Fix**: Add concise `# Errors` sections (and document `jump_to_turn`'s no-op cursor behavior) on all 9 fallible public methods of `ReplaySession`.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| `CODE-016` | `replay.rs:288-298,354-384` (`jump_to_turn`) | Exact-hit and miss paths invoke fallible `lru_clock.checked_add(1)` (and cache eviction before checking clock) *after* `self.observer.load_replay_snapshot(target_world)` mutates `self.observer`; `hits`/`misses` also use `saturating_add` instead of checked `u64` math. | Pre-check `self.lru_clock.checked_add(needed_ticks)` (1 on hit, up to 2 on miss) and `hits`/`misses` `checked_add(1)` before `load_replay_snapshot`, then commit clock/cache/cursor infallibly. |
| `CODE-017` | `codec.rs:419-437` (`decompress_save_body`) | `(&mut decoder).take(read_limit).read_to_end(&mut plain_bytes)` can double `Vec` capacity (~512 MiB) when probing the `+ 1` byte past `MAX_SAVE_BODY_UNCOMPRESSED_BYTES` (256 MiB), raising peak RAM on `wasm32`. | Read in bounded fixed-size chunks (e.g., 64 KiB) appending only up to `read_limit` bytes, or use capped `try_reserve`. |
| `CODE-018` | `session.rs:394-401` (`MatchSession::validate_action`) | Duplicates `TurnEngine::validate_action`'s poison check (`ValidationErrorCode::RuleViolation`), and the existing poisoned-session test does not exercise `validate_action`. | Either delegate directly to `self.engine.validate_action(action)` or assert `ValidationErrorCode::RuleViolation` on both `MatchSession` and `RecordingSimulationEngine` in the poisoned-session test. |
| `CODE-019` | `replay.rs:78,82`; `session.rs:459,518`; `scanner.rs:210`; `hash_chain.rs:111` | Isolated abbreviated local names: `genesis_cp`, `latest_cp`, `cp`, `prior_char`, and `chunk_len`. | Rename to `genesis_checkpoint`, `latest_checkpoint`, `checkpoint`, `prior_character`, and `chunk_length`. |
| `CODE-020` | `error.rs:143-171`; `hash_chain.rs:102-150` | Secondary helper placement: `encode_checked_u32_length` is only used by `hash_chain.rs`, `validate_save_frame_sizes` only by `codec.rs`, and `ByteCountingWriter`/`measure_canonical_json_bytes` only by `replay.rs`. | Move each helper into its single consuming module (or a small shared canonical-JSON module) during module reorganization. |
| `CODE-021` | `error.rs:159-169`; `codec.rs:212,742,870,884`; `scanner.rs:71,90,136,154` | User-safe static error message templates embed raw Rust constant identifiers (`MAX_SAVE_HEADER_BYTES`, `MAX_PBEM_BUNDLE_BYTES`, etc.) instead of human-readable limits. | Replace constant names with plain limits (e.g., `"64 KiB"`, `"256 MiB"`, `"16 MiB"`, `"128 bytes"`, `"256 records"`). |
| `CODE-022` | `codec.rs:802-839` (`decode_save_container`) | Inline comments for Steps 7, 9, 10, and 13 restate the immediately following function names. | Retain only comments that explain *why* (e.g., `"before DEFLATE decompression"`, `"drop plain JSON buffer"`, `"no O(T) replay"`). |

---

## 3. Recommended Action Plan

1. **Fix Blocker correctness/security defects first:**
   * Resolve `CODE-001` and `CODE-003` together in `codec.rs` and `session.rs`: permit trailing `EndTurn {}` on sealed terminal turns, keep `seal_terminal_turn` forbidding `EndTurn {}` in `pending_steps`, defer clearing `pending_steps` to the final infallible commit block, harden `is_sealed_victory()`, and add end-of-turn victory round-trip tests.
   * Resolve `CODE-002` in `scanner.rs` so `StreamingJsonScanState::visit_key` runs `scan_string_value(key)` when `self.scan_values` is `true`, plus regression tests covering secrets/URLs in `payload_utf8` object keys.
2. **Close remaining `CINV-3`, DoS, and `§2.4` precedence Majors:**
   * Fix `CODE-004` (`deserialize_map` + `end()` completion checks in version precheckers), `CODE-005` (defer Step 11 checkpoint-aligned comparison out of Step 10), `CODE-006` (overlapping `//` scan in `contains_url_userinfo`), `CODE-007` (scan `role_id` and `stage_id` in `validate_dispatch_caps_and_scan`), and `CODE-008` (pre-parse byte cap in `set_memory_envelope_json`).
3. **Bring readability, modularity, and docs in line with `AGENTS.md` / `DefaultRules`:**
   * Execute `CODE-009`–`CODE-015` (and fold in `CODE-016`–`CODE-022` while touching the same files): rename abbreviated locals, split multi-job files and oversized functions, deduplicate shared validation/clock helpers, lift/document local JSON visitor structs, and add `# Errors` and side-effect doc comments across `MatchSession` and `ReplaySession`.
4. **Re-verify:** Run `cargo test -p match_protocol`, `cargo test --target wasm32-unknown-unknown -p match_protocol`, `cargo fmt --all -- --check`, `cargo clippy -p match_protocol --all-targets -- -D warnings`, `cargo clippy --target wasm32-unknown-unknown -p match_protocol --lib -- -D warnings`, and `RUSTDOCFLAGS=-D warnings cargo doc -p match_protocol --no-deps`, then submit Iteration 2 re-audit.
