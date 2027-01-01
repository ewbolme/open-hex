---
sdd_report_id: CCR-match_protocol
sdd_subsystem_id: match_protocol
sdd_status: OK
review_dispatch: "rolling; peak 4/4; eligible 5; none"
sdd_code_verdict: APPROVED
active_agents: ["sdd_egm_code_auditor_authenticity", "sdd_egm_code_auditor_runtime_resilience", "sdd_egm_code_auditor_general", "sdd_egm_code_auditor_security", "sdd_egm_code_auditor_contract_readability"]
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: ["crates/match_protocol/src/hash_chain.rs", "crates/match_protocol/src/pbem_codec.rs", "crates/match_protocol/src/replay.rs", "crates/match_protocol/src/save_codec.rs", "crates/match_protocol/src/save_validation.rs", "crates/match_protocol/src/scanner.rs", "crates/match_protocol/src/session/mod.rs", "crates/match_protocol/src/session/pbem.rs", "crates/match_protocol/src/session/recording.rs", "crates/match_protocol/src/session/records.rs", "crates/match_protocol/src/version_precheck.rs"]
iteration: 2
---

# Code Critic Report: `match_protocol` (Iteration 2)

## 1. Executive Summary

* **Verdict:** `APPROVED` (**0** `🔴 Blocker`, **2** `🟡 Major`, **7** `🟢 Nit`).
* **Status:** `OK` (all 5 eligible critics completed cleanly; zero dropouts).
* **ReviewDispatch:** `rolling; peak 4/4; eligible 5; none`.
* **Pruned Lenses (`FAST_PASS`):**
  * `sdd_egm_code_auditor_agentic_security`: `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` (`design.md` declares `Eval Scope: None`, and all 13 target files are pure Rust).
  * `sdd_egm_code_auditor_prompt_governance`: `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected`.
* **Prior-Finding Closure (Iteration 1 -> Iteration 2):** **21** of **22** Iteration 1 findings are `RESOLVED` with concrete current-code evidence across all relevant lenses (including both prior `🔴 Blocker`s `CODE-001` and `CODE-002`, and all prior `🟡 Major`s `CODE-003`–`CODE-015`). Iteration 1 `CODE-017` (`🟢 Nit`) is `PARTIAL` (the 64 KiB chunked read loop is in place; its residual `Vec` capacity overshoot gap is tracked actively as Iteration 2 `CODE-004`).
* **In-Delta / Repair vs. `[EARLIER-ROUND MISS]` Breakdown:**
  * **All files are `new_in_cut`** (zero `brownfield` pre-existing legacy files; zero `[PRE-EXISTING]` items).
  * **`[EARLIER-ROUND MISS]` active findings:** **2** `🟡 Major` (`CODE-001`, `CODE-002`), **0** `🔴 Blocker`.
  * **Other active findings (repair residual / readability / allocation nits):** **7** `🟢 Nit` (`CODE-004` partial residual of Iteration 1 `CODE-017`; `CODE-003`, `CODE-005`–`CODE-009` new low-severity nits).
* **Compaction & Full-Audit Rollup:**
  * `CompactedAgents`: `[]`
  * `UnknownCompactionAgents`: `[]`
  * `CleanFullAuditedFiles`: all 11 `"full"`-mode target files (`hash_chain.rs`, `pbem_codec.rs`, `replay.rs`, `save_codec.rs`, `save_validation.rs`, `scanner.rs`, `session/mod.rs`, `session/pbem.rs`, `session/recording.rs`, `session/records.rs`, `version_precheck.rs`) were audited end-to-end by every dispatched non-pruned lens with explicit `compacted: false`.
  * `crates/match_protocol/src/error.rs` and `crates/match_protocol/src/lib.rs` were audited in `"delta"` mode this round and are therefore excluded from `clean_full_audited_files` so the caller retains their prior clean mark (neither appeared in `CompactedAgents`, `UnknownCompactionAgents`, or `dropped_agents`).
* **Positive Verification Highlights:**
  * `authenticity` audited all 13 production files and `TestDiff` (+611 lines, 0 deleted/weakened assertions, 0 skipped tests, 0 mock traps) and returned `🟢 PASS`.
  * `general` traced all 13 production files against `design.md` and returned `🟢 PASS` with zero demonstrated defects.
  * `security` verified zero `🔴 Blocker` or `🟡 Major` defects across all 13 production files (closing prior `CODE-001`, `CODE-002`, `CODE-003`, `CODE-004`, `CODE-005`, `CODE-006`, `CODE-007`, `CODE-008`, and `CODE-016`).
  * `contract_readability` verified zero `🔴 Blocker` or `🟡 Major` findings after the module decomposition into `pbem_codec.rs`, `save_codec.rs`, `save_validation.rs`, `version_precheck.rs`, and `session/{mod,pbem,recording,records}.rs`, with `# Errors` and side-effect doc comments restored across all 32 `MatchSession` and 9 `ReplaySession` fallible public methods.

---

## 2. Findings Matrix

### Prior-Finding Closure (Iteration 1 `CODE-001`–`CODE-022`)

*(Prior IDs refer to Iteration 1 findings in `match_protocol_prior_code_critic_iter1.md`. Current active Iteration 2 findings below are indexed fresh starting at `CODE-001`.)*

| Prior ID | Disposition | Status | Evidence |
| :--- | :--- | :--- | :--- |
| `CODE-001` | `ACCEPTED` | `RESOLVED` | `save_codec.rs:39-45,175-189` (`TrailingEndTurnPolicy::Optional`), `session/mod.rs:524-533` (`end_turn`), `session/mod.rs:621-632` (`is_sealed_victory` verifying latest checkpoint `turn_seq`/`state_hash`/`victor`), `save_validation.rs:276-281` (`validate_single_turn_record`), and `session/pbem.rs:167,324-338` allow trailing `EndTurn {}` on terminal turns; tested in `tests/session_lifecycle_and_privacy.rs:882-978` (`authenticity`, `general`, `runtime_resilience`, `security`). |
| `CODE-002` | `ACCEPTED` | `RESOLVED` | `scanner.rs:300-304` (`StreamingJsonScanState::visit_key`) invokes `scan_string_value(key)` whenever `self.scan_values` is `true` (used by `scan_memory_payload_strict_json` at `scanner.rs:419-439`); tested on write and load in `tests/cinv3_scanner.rs:455-523` (`authenticity`, `general`, `security`). |
| `CODE-003` | `ACCEPTED` | `RESOLVED` | `session/mod.rs:519-533,565-571` clones `self.pending_steps` instead of calling `std::mem::take`, and `commit_sealed_turn` (`session/mod.rs:719-770`) clears `self.pending_steps` only in its final infallible commit block (line 763–768). Residual pre-commit `self.engine.end_turn()` mutation is tracked separately as active Iteration 2 `CODE-002` (`authenticity`, `general`, `runtime_resilience`, `security`). |
| `CODE-004` | `ACCEPTED` | `RESOLVED` | `version_precheck.rs:295-332` (`precheck_save_header_versions`, `precheck_pbem_bundle_versions`) checks `deserializer.deserialize_map(...).is_err() || deserializer.end().is_err()` and returns `Ok(())` so strict parse emits `SerializationError`; tested in `tests/save_container_validation.rs:970-1024` and `tests/pbem_bundles_and_hash_chain.rs:912-954` (`authenticity`, `general`, `security`). |
| `CODE-005` | `ACCEPTED` | `RESOLVED` | `save_validation.rs:184-248` (`validate_checkpoints_step10`) records interior `CheckpointTurnMetadata` and defers pre-turn `turn_records` alignment to Step 11 (`save_validation.rs:292-301`) after contiguous `turn_seq` validation (`269-274`); tested in `tests/save_container_validation.rs:1029-1103` (`authenticity`, `general`, `security`). |
| `CODE-006` | `ACCEPTED` | `RESOLVED` | `scanner.rs:185-211` (`contains_url_userinfo`) scans contiguous slash runs of length `>= 2` in `O(n)` time, catching 3+ odd slash runs; tested in `tests/cinv3_scanner.rs:527-574` (`authenticity`, `general`, `security`). |
| `CODE-007` | `ACCEPTED` | `RESOLVED` | `scanner.rs:155-160` (`validate_dispatch_caps_and_scan`) scans `dispatch.role_id.as_str()` and `dispatch.stage_id.as_str()` on both write (`session/records.rs:42`) and load (`save_validation.rs:442`); tested in `tests/staff_dispatches.rs:660-755` (`authenticity`, `general`, `security`). |
| `CODE-008` | `ACCEPTED` | `RESOLVED` | `session/records.rs:119-125` (`MatchSession::set_memory_envelope_json`) rejects `raw_json.len() > MAX_PBEM_BUNDLE_BYTES` (16 MiB) with `InvalidFormat` prior to key scanning and JSON parsing; tested in `tests/memory_envelopes.rs:552-603` (`authenticity`, `general`, `runtime_resilience`, `security`). |
| `CODE-009` | `ACCEPTED` | `RESOLVED` | All 12 non-design abbreviated locals from `codec.rs` are renamed to full descriptive names across `pbem_codec.rs`, `save_codec.rs`, and `save_validation.rs` (`power_definition`, `header_length_bytes`, `header_length`, `body_plain_length`, `previous_campaign_turn`, `checkpoint_metadata`, `recomputed_chain`). Residual `header_len_le` / `plain_len` observation is tracked as Iteration 2 `CODE-005` (`contract_readability`, `authenticity`). |
| `CODE-010` | `ACCEPTED` | `RESOLVED` | `codec.rs` split into `pbem_codec.rs` (106 lines), `save_codec.rs` (527 lines), and `save_validation.rs` (512 lines) with single-screen functions (`contract_readability`, `authenticity`). |
| `CODE-011` | `ACCEPTED` | `RESOLVED` | Extracted `version_precheck.rs` (332 lines); `precheck_save_header_versions` (19 lines) and `precheck_pbem_bundle_versions` (15 lines) fit on one screen, all local structs carry `///` docs, and `impl_skip_visitor_methods!` deduplicates `VersionMatchSeed` and `BundleHeaderFieldSeed` (`contract_readability`, `authenticity`). |
| `CODE-012` | `ACCEPTED` | `RESOLVED` | `session.rs` split into `session/mod.rs` (791 lines), `session/pbem.rs` (366 lines), `session/recording.rs` (136 lines), and `session/records.rs` (260 lines); core validation duplicated in Iteration 1 now flows through `ensure_live_mutable_fow`, `prepare_turn_seal`, `commit_sealed_turn`, and `validate_dispatch_against_record` (`contract_readability`, `authenticity`). |
| `CODE-013` | `ACCEPTED` | `RESOLVED` | Extracted `checked_lru_clock` (`replay.rs:75-82`) and decomposed `jump_to_turn` (`replay.rs:299-314`, 16 lines) into `commit_exact_hit`, `reconstruct_target_on_miss`, `commit_target_miss`, and `evict_to_fit` (`contract_readability`, `authenticity`). |
| `CODE-014` | `ACCEPTED` | `RESOLVED` | All 32 fallible public methods across `session/mod.rs` (21), `session/pbem.rs` (5), and `session/records.rs` (6) include `# Errors` and side-effect doc comments (`contract_readability`, `authenticity`). |
| `CODE-015` | `ACCEPTED` | `RESOLVED` | All 9 fallible public methods on `ReplaySession` include `# Errors` doc comments, and `jump_to_turn` (`replay.rs:289-292`) documents its self-cursor no-op contract (`contract_readability`, `authenticity`). |
| `CODE-016` | `ACCEPTED` | `RESOLVED` | `replay.rs:541-560` (`commit_exact_hit`) and `replay.rs:649-682` (`commit_target_miss`) pre-check `checked_lru_clock` and `checked_add(1)` on `hits`/`misses` before calling `self.observer.load_replay_snapshot(...)` or mutating cache/stats (`authenticity`, `contract_readability`, `general`, `runtime_resilience`, `security`). |
| `CODE-017` | `ACCEPTED` | `PARTIAL` | `save_codec.rs:486-527` (`decompress_save_body`) replaced `read_to_end` with a 64 KiB chunked read loop checking `MAX_SAVE_BODY_UNCOMPRESSED_BYTES` before extending `plain_bytes` plus `decoder.total_in()` verification. However, `flate2::read::DeflateDecoder`'s internal 8 KiB `BufReader` can produce non-power-of-two reads, letting `Vec`'s 2x growth overshoot 256 MiB capacity (`security`). Retained at `🟢 Nit` as active Iteration 2 `CODE-004` (not double-counted). |
| `CODE-018` | `ACCEPTED` | `RESOLVED` | `session/mod.rs:434-436` (`MatchSession::validate_action`) delegates directly to `self.engine.validate_action(action)`; poisoned `ValidationErrorCode::RuleViolation` and post-recovery success are tested on both `MatchSession` and `RecordingSimulationEngine` in `tests/session_lifecycle_and_privacy.rs:983-1019` (`authenticity`, `general`). |
| `CODE-019` | `ACCEPTED` | `RESOLVED` | `chunk_length` (`replay.rs:35`), `checkpoint` (`replay.rs:150-190`), and `prior_character` (`scanner.rs:223`) are renamed; zero residual abbreviations found in `replay.rs`, `session/*`, `scanner.rs`, or `hash_chain.rs` (`contract_readability`, `authenticity`). |
| `CODE-020` | `ACCEPTED (MODIFIED)` | `RESOLVED` | `encode_checked_u32_length` moved to `hash_chain.rs:19-27`, `validate_save_frame_sizes` to `save_codec.rs:84-101`, and `ByteCountingWriter`/`measure_canonical_json_bytes` to `replay.rs:26-72`; `#[cfg(test)] pub(crate) use` re-exports retained in `error.rs:9-12` for locked tests (`authenticity`, `contract_readability`, `general`, `security`). |
| `CODE-021` | `ACCEPTED` | `RESOLVED` | User-safe static error messages across all 13 files replace raw Rust constant names with plain numeric/byte limits (`4 MiB`, `64 KiB`, `256 MiB`, `16 MiB`, `2048 bytes`, `128 bytes`, `64 bytes`, `256 records`, `4 GiB`) (`authenticity`, `contract_readability`, `general`, `security`). |
| `CODE-022` | `ACCEPTED` | `RESOLVED` | `decode_save_container` (`save_validation.rs:449-512`) retains only 3 concise "why" comments (lines 454, 468, 485) with zero restating step comments (`contract_readability`, `authenticity`). |

### Active Iteration 2 Findings Index

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| `CODE-001` | 🟡 Major | `runtime_resilience` | `save_codec.rs:356-388` | `compress_save_body` clones and buffers JSON before 256 MiB cap. |
| `CODE-002` | 🟡 Major | `runtime_resilience` | `session/mod.rs:510-531` | `end_turn` mutates live `TurnEngine` before fallible commit checks. |
| `CODE-003` | 🟢 Nit | `runtime_resilience` | `pbem_codec.rs:64-82` | `encode_turn_bundle_json` allocates full JSON before 16 MiB cap. |
| `CODE-004` | 🟢 Nit | `security` | `save_codec.rs:486-520` | `decompress_save_body` `Vec` capacity can overshoot 256 MiB cap. |
| `CODE-005` | 🟢 Nit | `contract_readability` | `save_codec.rs:356,448-462` | Residual abbreviated `header_len_le` local and `plain_len` doc token. |
| `CODE-006` | 🟢 Nit | `contract_readability` | `version_precheck.rs:134-168` | `PositiveCountSeed` duplicates skip visitor boilerplate in `version_precheck.rs`. |
| `CODE-007` | 🟢 Nit | `contract_readability` | `session/pbem.rs:275-365`; `save_validation.rs:251-334`; `replay.rs:564-642` | Three decomposed functions exceed ~60 lines; one takes 9 parameters. |
| `CODE-008` | 🟢 Nit | `contract_readability` | `session/records.rs:77-89,149-162` | Repeated major-power side ownership guard in `session/records.rs`. |
| `CODE-009` | 🟢 Nit | `contract_readability` | `scanner.rs:284-296` | Inaccurate "Stateless" adjective in `StreamingJsonScanState` doc comment. |

### [🟡 Major] CODE-001: `[EARLIER-ROUND MISS]` `compress_save_body` Clones Slices and Buffers Unbounded Plain JSON Before Enforcing 256 MiB Cap
* **Location**: `crates/match_protocol/src/save_codec.rs:356-388` (`compress_save_body`)
* **Contributing Lenses**: `runtime_resilience`
* **Verbatim Evidence**:
  ```rust
      let body = SaveBody {
          turn_records: input.turn_records.to_vec(),
          checkpoints: input.checkpoints.to_vec(),
          staff_dispatches: input.staff_dispatches.to_vec(),
  ```
* **What's Wrong**: On save encoding, `compress_save_body` clones `turn_records`, `checkpoints`, and `staff_dispatches` into an owned `SaveBody` (`wire.rs:308-317`) and serializes the entire structure via `serde_json::to_vec(&body)` (line 368) **before** calling `validate_save_frame_sizes(0, body_plain_bytes.len())?` (line 374). On memory-constrained or `wasm32` targets, a large session near the 256 MiB uncompressed ceiling incurs unnecessary peak memory amplification (live session + cloned `SaveBody` + uncompressed `body_plain_bytes` + `compressed_body`) and can OOM before the cap check rejects it.
* **How to Fix**: Introduce a borrowed `SaveBodyRef<'a>` serializer struct and stream `serde_json::to_writer` directly into a size-bounded `std::io::Write` wrapper feeding `DeflateEncoder`, returning `InvalidFormat` immediately as soon as emitted bytes exceed `MAX_SAVE_BODY_UNCOMPRESSED_BYTES`.
* **Tests to Add**: Add a unit test exercising the streaming bounded writer rejecting output immediately at `MAX_SAVE_BODY_UNCOMPRESSED_BYTES + 1` (or with a small configurable limit on the internal helper) without buffering the full payload.

### [🟡 Major] CODE-002: `[EARLIER-ROUND MISS]` `MatchSession::end_turn` Mutates Live `TurnEngine` Before Fallible `commit_sealed_turn` Checks
* **Location**: `crates/match_protocol/src/session/mod.rs:510-531` (`MatchSession::end_turn`)
* **Contributing Lenses**: `runtime_resilience`
* **Verbatim Evidence**:
  ```rust
          let seal_context = self.prepare_turn_seal(idempotency_key)?;
          let end_turn_result = self.engine.end_turn().map_err(|fow_error| {
              let code = if self.engine.is_poisoned() {
                  MatchProtocolErrorCode::SessionPoisoned
              } else if fow_error.code == FowErrorCode::StageViolation {
  ```
* **What's Wrong**: Although Iteration 1 `CODE-003` prevented premature clearing of `self.pending_steps`, `self.engine.end_turn()` still mutates `self.engine` before `commit_sealed_turn()` executes fallible `validate_step_list_structure`, `compute_turn_chain_hash` (JSON serialization + 4 GiB length-prefix check), and `self.engine.world()`. If any of those post-`end_turn` checks return `Err`, `self.engine` has already advanced to the next turn or victor while `current_turn_seq`, `turn_records`, `checkpoints`, `latest_chain_hash`, and `pending_steps` remain at the prior turn; because `self.is_poisoned()` remains `false`, `recover_last_clean_turn()` refuses to roll back. (Live observer and save gates stay fail-closed because `pending_steps` remains non-empty, keeping this at `🟡 Major` rather than `🔴 Blocker`.)
* **How to Fix**: Run `validate_step_list_structure` and pre-check serialization of `candidate_steps` before calling `self.engine.end_turn()` — or execute `end_turn` against a cloned world state (as `replay_and_commit_bundle` does in `session/pbem.rs:285-359`) and swap `self.engine` only after `chain_hash` and checkpoint construction succeed.
* **Tests to Add**: Add a unit test simulating or triggering a failure in step validation / chain-hash computation during `end_turn` and asserting `self.engine` turn/state hash, `pending_steps`, and `current_turn_seq` remain unchanged.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| `CODE-003` | `pbem_codec.rs:64-82` (`encode_turn_bundle_json`) | Allocates the full serialized JSON `String` before checking `MAX_PBEM_BUNDLE_BYTES` (16 MiB), causing unnecessary heap allocation on an oversized caller-constructed `PbemTurnBundle`. | Check output size via a capped `std::io::Write` sink (or reuse `ByteCountingWriter` from `replay.rs`) before allocating the full `String`. |
| `CODE-004` | `save_codec.rs:486-520` (`decompress_save_body`) *(partial residual of Iter 1 `CODE-017`)* | `flate2::read::DeflateDecoder` wraps `&[u8]` in an internal 8 KiB `BufReader`, so non-power-of-two reads let `Vec::extend_from_slice`'s 2x capacity growth overshoot 256 MiB (~400–512 MiB peak on `wasm32`) before the logical ceiling trips. | Switch to `flate2::bufread::DeflateDecoder::new(compressed_body)` directly over `&[u8]` and cap `Vec` reservation explicitly at `MAX_SAVE_BODY_UNCOMPRESSED_BYTES` before extending. |
| `CODE-005` | `save_codec.rs:356,448-462` (`frame_save_container`, `compress_save_body` doc) | Residual abbreviated local `header_len_le` (inconsistent with `header_length_bytes`/`header_length` in the same file; note `design.md` §2.2.2 uses `header_len_le` as the wire-format term) and `plain_len` in line 356's doc comment. | Align `plain_len` to `plain_length`, and optionally rename `header_len_le` to `header_length_little_endian` (or `header_length_bytes`) if local naming consistency is preferred over the wire-layout label. |
| `CODE-006` | `version_precheck.rs:134-168` (`PositiveCountSeed`) | Manually repeats `visit_bool`, `visit_f64`, `visit_none`, `visit_unit`, `visit_seq`, `visit_str`, and `visit_map` instead of reusing `impl_skip_visitor_methods!` (lines 15–43). | Factor a non-integer skip macro so `VersionMatchSeed`, `BundleHeaderFieldSeed`, and `PositiveCountSeed` share the boilerplate without repetition. |
| `CODE-007` | `session/pbem.rs:275-365` (`replay_and_commit_bundle`); `save_validation.rs:251-334` (`validate_single_turn_record`); `replay.rs:564-642` (`reconstruct_target_on_miss`) | Borderline function lengths (91, 83, and 79 lines) and 9 parameters (`#[allow(clippy::too_many_arguments)]`) on `validate_single_turn_record`. All three are linear and readable. | Pass a small context struct to `validate_single_turn_record`, separate replay from commit construction in `replay_and_commit_bundle`, and extract base-engine init from `reconstruct_target_on_miss`. |
| `CODE-008` | `session/records.rs:77-89,149-162` (`set_memory_envelope`, `memory_envelope`) | Repeats the same 13-line `scenario_power_side` lookup and `*caller_side != immutable_side_id` check with near-identical error messages. | Extract a private `ensure_memory_owner(&self, caller_side: &SideId, major_power_id: &MajorPowerId)` helper shared by both methods. |
| `CODE-009` | `scanner.rs:284-296` (`StreamingJsonScanState`) | Doc comment calls `StreamingJsonScanState` `"Stateless"`, though it holds the mutable `credential_rejected` latch (it is zero-DOM / `O(depth)` space, not stateless). | Change `"Stateless streaming JSON scanner"` to `"Streaming zero-DOM JSON scanner state"`. |

### Pre-Existing (Untouched, Non-Blocking)

None — all 14 files in `CutFileOrigin` are `new_in_cut` (zero `brownfield` legacy files).

---

## 3. Recommended Action Plan

Because `BlockerCount == 0` and all 21 prior Iteration 1 Blockers/Majors are verified closed, `match_protocol` is **`APPROVED`** for proceeding. Address the remaining non-blocking Majors and Nits in a follow-up cleanup pass (or before shipping large-save `wasm32` targets):

1. **Pre-commit atomicity & peak-RAM hygiene (`CODE-001`, `CODE-002`, `CODE-003`, `CODE-004`):**
   * Stream `SaveBodyRef<'a>` directly through a size-bounded writer into `DeflateEncoder` in `compress_save_body` (`CODE-001`), and mirror the bounded pre-allocation pattern in `encode_turn_bundle_json` (`CODE-003`).
   * Validate/pre-check candidate steps (or run `end_turn` against a cloned world state) before mutating `self.engine` in `MatchSession::end_turn` (`CODE-002`).
   * Switch `decompress_save_body` to `flate2::bufread::DeflateDecoder` and explicitly cap `Vec` reservation at `MAX_SAVE_BODY_UNCOMPRESSED_BYTES` (`CODE-004`).
2. **Opportunistic readability polish (`CODE-005`–`CODE-009`):**
   * Clean up `plain_len`/`header_len_le` wording, factor the non-integer skip visitor macro in `version_precheck.rs`, extract `ensure_memory_owner` in `session/records.rs`, fix `"Stateless"` in `scanner.rs`, and optionally trim `validate_single_turn_record`'s parameter list via a context struct.
3. **If edited, re-verify:** `cargo test -p match_protocol`, `cargo test --target wasm32-unknown-unknown -p match_protocol`, `cargo fmt --all -- --check`, `cargo clippy -p match_protocol --all-targets -- -D warnings`, `cargo clippy --target wasm32-unknown-unknown -p match_protocol --lib -- -D warnings`, and `RUSTDOCFLAGS=-D warnings cargo doc -p match_protocol --no-deps`.
