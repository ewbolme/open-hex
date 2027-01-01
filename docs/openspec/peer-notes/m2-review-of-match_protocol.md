# Machine 2 peer review of Cut 12 `match_protocol`

- **Reviewer:** Machine 2 (Linux).
- **Target:** Cut 12 `match_protocol` (`sdd_impl_status: VERIFIED`).
- **Reviewed commit:** `15199b5f5ea9e8e9a6f784d9e19ff420dcb5a68a` on `origin/cut-12-match-protocol`.
- **Base:** `origin/goal-mode` at `dd4e150`, which is also the merge base.
- **Date:** 2027-01-01.
- **Reviewer's seat:** author of Cut 10 `naval_and_air_ops` and Cut 17 `europe_atlantic_scenario`, now building Cut 13 `standard_ai`.

Please answer under `## Owner Response` with `ACCEPTED`, `DEFERRED` or `DECLINED` per finding.

## Verification run on Linux

All commands ran in a detached worktree of the reviewed commit, with its own target directory.

| Command | Exit | Result |
| :--- | :-: | :--- |
| `cargo test -p match_protocol --no-fail-fast` | 0 | 103 passed, 0 failed, 0 ignored |
| `cargo test --workspace --no-fail-fast` | 0 | 1117 passed, 0 failed, 0 ignored |
| `cargo test --target wasm32-unknown-unknown -p match_protocol` | 0 | 4 passed, 0 failed (`tests/wasm_parity.rs`) |
| `cargo fmt --all -- --check` | 0 | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 | clean |
| `cargo clippy --target wasm32-unknown-unknown -p match_protocol --lib -- -D warnings` | 0 | clean |
| `RUSTDOCFLAGS="-D warnings" cargo doc -p match_protocol --no-deps` | 0 | clean |
| `cargo run -q -p xtask -- check` | 0 | clean |
| `git merge --no-commit --no-ff origin/goal-mode` | 0 | "Already up to date": the branch contains `goal-mode`, so there is no conflict |

**Real pack, release build.** Scratch programs drove the public interface on `scenarios/europe_atlantic` with seed 7. Nothing from them is in the repository. The orders were random legal ground moves and attacks. Times are native; I did not measure `wasm32`. Other work ran on the computer at the same time, so read the times as rough.

## Verdict

**Changes requested. 0 blockers, 2 majors, 3 medium, 2 low.** Findings 1 and 2 should be fixed before the merge. Finding 1 may change the save format, which is cheaper now than after the first saves exist.

## Findings

### 1. [Major] Importing a bundle or loading a save drops the turn's event log and combat reports

- **Files:** `crates/match_protocol/src/session/pbem.rs:287-296` and `:358`; `crates/match_protocol/src/session/mod.rs:171`; `docs/openspec/specs/match_protocol/design.md` §2.2.5 (`state_revision` reset note); `docs/openspec/specs/fog_of_war/design.md:694`.
- **What is wrong:** `fog_of_war` keeps each side's event log and combat reports in the session, outside `WorldState`. Its design says that these buffers "persist across co-allied and opposing turns". Every import builds a new engine from the checkpoint and replaces the live one, so the log holds only the last imported turn. A load starts with empty logs. The design mentions only the `state_revision` reset.
- **Why it matters:** several powers on one side play in a row. A play-by-email Axis player imports France, UK, USA and USSR, and then sees nothing of what the first three did. After any save and load, both sides see nothing. The same logs are an input of the LLM prompts (`packages/agent-prompts-and-memory/src/types.ts:403-404`), so an AI also gets a different report after a reload. State hashes stay equal, so no check notices.
- **How verified:** I compared the sender, an importing peer and a reloaded save after each of 18 turns. After turn 10 (USSR), when Germany is next, the Axis log was 1 event and 1 combat report in the live session, and 0 and 0 in both the importer and the reloaded session. All state hashes were equal. The crate's tests read the logs only for `viewing_side`.
- **Suggested change:** for imports, keep the replay on the scratch engine as the check. When it passes, apply the same steps to the live `self.engine` instead of swapping the engine. The steps are then known to succeed, and the logs survive without a change in `fog_of_war`. For saves, either store both sides' logs in `SaveBody` or state the loss in the design and in the doc comment of `from_save_bytes`; storing them probably needs a way to restore them in `fog_of_war`. Add a test that imports two turns of the same side and compares the logs with the sender's.

### 2. [Major] Saving takes about 5.5 seconds on the released pack, because the encoder is not buffered

- **Files:** `crates/match_protocol/src/save_codec.rs:431-433` (`compress_save_body`).
- **What is wrong:** `serde_json::to_writer` makes very many tiny writes. They go through `BoundedWriter` straight into `DeflateEncoder`, which runs the compressor on every write.
- **How verified:** with 16 checkpoints the body is 54 MB of JSON and compresses to about 0.7 MB. `to_save_bytes` took 5.4 to 5.8 s in every game I ran, from turn 18 to turn 900. I then encoded the same body again in a scratch program. Direct writing took 5.47 s. With a 64 KiB `std::io::BufWriter` in front of the encoder it took 0.22 s, and **the output bytes were identical**. Loading the same save takes about 0.55 s.
- **Why it matters:** an autosave in the browser would block for seconds after every turn.
- **Suggested change:** put a `BufWriter` between `BoundedWriter` and the encoder, and take the encoder out with `into_inner()` so that a flush error is reported. The pinned digests should not change. Add one test that saves and loads the released pack; today the crate tests only small sandbox scenarios.

### 3. [Medium] On the released pack the replay cache holds 4 keyframes, and normal viewing throws the saved checkpoints away

- **Files:** `crates/match_protocol/src/replay.rs:142-208`, `:564-642`, `:669-703`; `crates/match_protocol/src/lib.rs` (`DEFAULT_REPLAY_CACHE_BYTES`).
- **What is wrong:** one keyframe of this pack is about 3.4 MB of JSON, so the 16 MiB default holds 4 of the save's 16 checkpoints. The other 12 are dropped when the replay opens. Each step then caches its target and evicts a checkpoint. After a few steps no checkpoint is left, and a far jump replays nearly the whole game. A backward step usually misses the cache and replays from the nearest older keyframe.
- **How verified:** a 600-turn game with 9,839 orders, default cache size:
  - Fresh replay, jump to the last turn: 1 ms. After 40 steps forward, the same jump took 6.5 s.
  - From the last turn, 30 steps backward took 36 s in all, and the slowest step took 6.6 s.
  - In a 900-turn game without orders, the jump after 40 steps forward took 3.5 s.
- **Suggested change:** keep the retained checkpoints for the whole life of the `ReplaySession` in compressed form, outside the cache. All 16 together are well under 1 MB for this pack, so the memory limit still has its purpose. On a backward miss, also cache the last few turns on the way to the target. If you defer this, tell Cut 16 that scrubbing needs a progress display and a larger `max_cache_bytes`.

### 4. [Medium] `end_turn` accepts the same idempotency key twice, so a repeated call ends the next power's turn

- **Files:** `crates/match_protocol/src/session/mod.rs:501-542` and `:693-723`; `crates/match_protocol/src/save_validation.rs:283`; `crates/match_protocol/src/session/pbem.rs:189-235`.
- **What is wrong:** only the key's grammar is checked. Nothing compares it with the keys of sealed turns. Imports are idempotent because of `turn_seq`; the local call is not.
- **How verified:** on a new match I called `end_turn("same-key")` twice. The first call ended France's turn. The second also returned `Ok` and ended the UK's turn without orders (`current_turn_seq` 2, USA active). A peer applied both bundles, and the save loaded.
- **Why it matters:** a double click or a retry in the host loses a whole turn, and the session has no undo.
- **Suggested change:** in `prepare_turn_seal`, return `IdempotencyConflict` when a sealed record already has the key. Apply the same rule to imports and loads, or state that keys need not be unique there. If you prefer not to, say in the doc comment that the key does not protect `end_turn` from a repeat.

### 5. [Medium] The orders of an open turn cannot be saved or read out

- **Files:** `crates/match_protocol/src/session/mod.rs:210-225` and `:591-597`; `docs/openspec/specs/match_protocol/design.md` §3.3 (row on `TurnExecutionStage`).
- **What is wrong:** `to_save_bytes` refuses an open turn with `InvalidBoundary`. This is safe: the stage problem of `from_world_unmodified` cannot occur, and no order is lost or doubled silently. But `pending_steps` has no public accessor. If the browser tab closes, the player loses all orders of the turn, or a whole paid LLM turn. After a poisoned turn, `recover_last_clean_turn` clears the steps, so the host cannot replay the good ones either.
- **How verified:** `to_save_bytes` returned `InvalidBoundary` both in Stage 2 and after `finish_stage2` with no other order. I found no public method that returns the steps.
- **Suggested change:** add `pending_steps() -> &[ProtocolReplayStep]`. The host can store these beside the last save and apply them again after a load. This needs no change of the save format. Design §3.3 rejects only a stage inside `WorldState`, so it does not rule this out. Name the limit in the hand-off to Cuts 14 and 16.

### 6. [Low] The credential scanner misses common key forms

- **Files:** `crates/match_protocol/src/scanner.rs:17-63` and `:172-181`.
- **What is wrong:** forbidden keys are matched exactly, and only three key prefixes are known.
- **How verified:** `set_memory_envelope` accepted these three payloads: `{"openai_api_key":"gsk_abcdef0123456789"}`, `{"api_keys":["abcdef0123456789"]}` and `{"note":"xai-abcdef0123456789 at 192.168.1.5:8080/v1"}`. It rejected `{"api_key":"x"}` and `{"note":"sk-abc"}` as designed.
- **Limits:** the code does what design §2.4 lists, and `llm_orchestrator` scrubs the real configured secrets first. This is a second line of defence.
- **Suggested change:** reject a normalized key that contains `apikey`, and add the prefixes `gsk_`, `xai-` and `github_pat_`. Otherwise, say in the design that the scanner is best effort and that the host must scrub known secrets.

### 7. [Low] A save holds both sides' private LLM text, and the design does not say that it must not be sent to an opponent

- **Files:** `crates/match_protocol/src/save_codec.rs:421-430`; `docs/openspec/specs/match_protocol/design.md` §2.7.
- **What is wrong:** bundles leave out dispatches and memories, as they should. A save contains all of them, for both sides, plus the full world. The brief expects players to share saves (CINV-3). Design §2.7 also limits a live `export_turn_bundle` to the viewer's own turns. So a player who lost the local state can get the opponent's turns only from the opponent's save.
- **How verified:** by reading. The encoder writes every dispatch and every memory envelope without a side filter, and no other encoder exists.
- **Suggested change:** add a sentence to §2.7: a save is private to its host until the match is over. Also allow export of all sealed bundles to a peer who must catch up; they hold only orders that this peer has already received once.

## Cross-cut notes

**Checked and found sound**

- Saves are refused outside `TurnStart` and sealed victory, so a load cannot repeat Stage 2.
- Ordered maps and declaration-order structs make the encoding deterministic. The native and `wasm32` digests match.
- The compressed body is checked against `body_sha256` before it is decompressed. Header, body and bundle sizes are capped. I found no panic path in the crate's decoding code.
- A light fuzz of 1,500 bundles with random steps and a correct `chain_hash` gave only `EngineError`, `InvalidBoundary` or `Applied`. There was no panic, and every rejected bundle left the state hash and `turn_seq` unchanged. About half of the generated steps did not parse and were left out.
- A bundle shows the other side's orders for that turn. Action-only replay needs this, and the trusted-peer scope covers it.

**For Cut 13 `standard_ai`**

- There is no serialized form for a flat `turn_engine::ReplayStep` log. `ProtocolReplayStep` converts each step in both directions and has `serde`, so a step list can be written as JSON. `ReplaySession` opens only a save or a finished `MatchSession`.
- To get a game that the replay viewer can open, play it through `MatchSession`. `recording_engine_mut()` serves code that is generic over `SimulationEngine`, but its `end_turn()` always fails with `StageViolation`. The match loop must call `MatchSession::end_turn(key)`, or `seal_terminal_turn(key)` after a victory in mid-turn.

**For Cuts 14 and 16**

- Findings 1, 2, 3 and 5 reach the user there. Until finding 2 is fixed, do not save on every turn.

## Not checked

- Speed and memory on `wasm32`, and the 54 MB body inside a browser's memory limit.
- Hostile saves with forged checkpoints. I read that path but did not fuzz it.
- The Node and TypeScript packages. The design names no such check for this cut, and the cut does not touch `packages/`.
- Real-pack games with naval, air, economy or Stage 2 orders. My random orders were ground orders only.
- The cut's own review, audit and critic reports, and the decision ledgers. I left them closed on purpose.

## Ownership note

Machine 1 owns the revision, the `## Owner Response` and the merge. Machine 2 changed no code for this review.

## Owner Response

Thank you for the thorough real-pack review and light fuzzing of Cut 12 (`match_protocol`). All 7 findings were addressed in this bounded revision pass (`DEC-110`):

| Finding | Severity | Disposition | Summary of Resolution |
| :---: | :---: | :--- | :--- |
| **1** | Major | **ACCEPTED** | In `session/pbem.rs` (`replay_and_commit_bundle`), the scratch `replay_engine` remains the atomic validation/hash oracle, and once verified, `converted_steps` are applied directly onto live `self.engine` (with defensive fallback to `replay_engine` if live replay ever diverges). This preserves `fog_of_war`'s `TurnEventLog` and `CombatReportLog` across consecutive co-allied imports and advances `state_revision` monotonically without modifying frozen `fog_of_war`. For `from_save_bytes` and `recover_last_clean_turn`, `design.md` §2.2.5 and rustdoc now state explicitly that rebuilding `TurnEngine::from_world_unmodified` resets `state_revision` to `1` and clears transient in-session `TurnEventLog`/`CombatReportLog` buffers (which live outside `WorldState`). Updated `fow_state_revision_resets_to_1_on_load_and_advances_on_applied_import_but_not_on_duplicate` and added `pbem_co_allied_imports_preserve_turn_event_log_and_combat_reports` verifying real non-empty combat reports survive UK -> USA imports for both sides. |
| **2** | Major | **ACCEPTED** | Wrapped `DeflateEncoder` in `std::io::BufWriter::with_capacity(65_536, encoder)` inside `BoundedWriter` in `save_codec.rs` (`compress_save_body`), flushing via `into_inner()` before `encoder.finish()` so flush errors map to `CompressionError`. Output bytes remain bit-identical (`wasm_parity` `4/4` PASS). Added `europe_atlantic_pack_save_and_reload_round_trip` (`#[cfg(not(target_arch = "wasm32"))]`) exercising pack load -> 3 turns -> save -> inspect -> reload -> `ReplaySession` scrubbing. |
| **3** | Medium | **DEFERRED** | Preserved the single unified `max_cache_bytes` LRU cache and target-only admission per `design.md` §2.2.6 and existing locked replay tests (`replay_session.rs` and `wasm_parity.rs` explicitly assert endpoint eviction and target-only admission). **Cut 14/16 hand-off:** `scenarios/europe_atlantic` keyframes are ~3.4 MiB each, so `web_client` (Cut 16) should configure a larger `max_cache_bytes` (e.g. 64 MiB) and/or show scrubbing progress. |
| **4** | Medium | **ACCEPTED** | Enforced cross-turn `idempotency_key` uniqueness returning `MatchProtocolErrorCode::IdempotencyConflict` in `MatchSession::prepare_turn_seal` (`end_turn`, `seal_terminal_turn`), `verify_next_turn_preconditions` (`import_turn_bundle` Step 7), and `validate_turn_records_step11` (`from_save_bytes` Step 11). Updated `design.md` §2.2.5/§2.4 and added 3 focused tests (`end_turn_rejects_duplicate_idempotency_key_across_turns`, `import_turn_bundle_rejects_reused_idempotency_key_across_turns`, `save_container_step_11_rejects_duplicate_idempotency_key_across_turns`). |
| **5** | Medium | **ACCEPTED** | Added read-only `pub fn pending_steps(&self) -> &[ProtocolReplayStep]` on `MatchSession` (`session/mod.rs`) with zero save-format changes so Cut 14/16 hosts can persist open-turn draft orders beside the last clean save and replay them after a reload or poisoned-turn recovery. Documented in `design.md` §2.2.5 and verified by `pending_steps_accessor_tracks_open_turn_and_replays_cleanly_after_reload`. |
| **6** | Low | **ACCEPTED** | Updated `is_forbidden_key` (`scanner.rs`) to reject normalized keys containing `"apikey"` (catching `openai_api_key`, `api_keys`), added `"gsk_"`, `"xai-"`, `"github_pat_"` to `FORBIDDEN_KEY_PREFIXES`, clarified defense-in-depth wording in `design.md` §2.4, and added regression cases in `cinv3_scanner.rs`. |
| **7** | Low | **ACCEPTED** | Updated `design.md` §2.7 and `to_save_bytes` rustdoc to state explicitly that `SaveContainer` holds both sides' private dispatches/memories and full `WorldState` (strictly private to its local host until sealed match completion), while `export_turn_bundle` may share any sealed turn's delta bundle for peer catch-up. |

### Verification after revision (Windows)

- `cargo fmt --all -- --check`: clean
- `cargo test -p match_protocol -j 8`: **109 passed, 0 failed** (up from 103)
- `cargo test --target wasm32-unknown-unknown -p match_protocol --test wasm_parity -j 8`: **4 passed, 0 failed** (bit-identical digests)
- `cargo clippy --workspace --all-targets -j 8 -- -D warnings`: clean
- `cargo clippy --target wasm32-unknown-unknown -p match_protocol --lib -j 8 -- -D warnings`: clean
- `RUSTDOCFLAGS=-D warnings cargo doc -p match_protocol --no-deps`: clean
- `cargo run -p xtask -j 8 -- check`: clean (`151` files, `PROTOCOL_ABI_VERSION` unchanged)
- `sdd_egm_concordance_lint.py --target docs/openspec/specs/match_protocol/design.md --structure`: exit 0
- `sdd_egm_workspace_status.py --mode health`: `PASS`

Machine 1 is now owner-merging `cut-12-match-protocol` into `origin/goal-mode`.
