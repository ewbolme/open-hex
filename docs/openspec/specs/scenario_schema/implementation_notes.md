---
sdd_spec_id: SPEC-scenario_schema
sdd_source_report: docs/openspec/specs/scenario_schema/goldfish_review_report.md
sdd_source_design: docs/openspec/specs/scenario_schema/design.md
sdd_source_brief: docs/openspec/architecture_brief.md
sdd_iterations_covered: 1-5
---

# Implementation Notes: `scenario_schema` (Distilled from Goldfish Review Iterations 1–5)

This document is the authoritative, self-contained distillation of **all 38** accepted `[DEFERRED_TO_IMPLEMENTATION]` and `ACCEPTED (MODIFIED)` `Implementation Notes` rulings across Iterations 1–5 of `goldfish_review_report.md` (plus preserved nuances from Table 3 relitigations and cross-iteration supersessions). All Phase 2+ implementation, codegen, test, and verification workers must build against `design.md` **together with** every active requirement below.

Cross-cut invariants upheld by `scenario_schema` (`architecture_brief.md`):
* **`CINV-1` (Determinism):** Bit-identical `ScenarioBundle` and SHA-256 `scenario_bundle_hash` across Windows `x86_64`, Linux `x86_64`, and `wasm32-unknown-unknown`; zero floats and zero `usize`/`isize` in hashed/serialized state; `BTreeMap`/`BTreeSet` canonical ordering; pinned `rust-toolchain.toml`.
* **`CINV-3` (Secret Hygiene / Non-Reflection):** `#[serde(deny_unknown_fields)]` across all deserialized structs; strictly non-reflecting `ScenarioError` and `ScenarioWarning` diagnostics (`INV-2`).
* **`CINV-5` (Safe Declarative Modding):** Strictly declarative JSON/TOML deserialization, PNG-only external art (`IHDR` + `<= 4096x4096`, zero `.svg`), relative-path/archive/filesystem containment, zero code execution under trusted-mods v1 scope.
* **`CINV-6` (Command-Tree & Conservation Integrity):** Acyclic 3-tier `MajorPower` command trees, single primary ground unit per hex, global `ShipId` conservation (`port_ships` XOR `task_forces`), immutable `MajorPower` `Side`s, and clean unaligned/`spawnable_midgame` `MinorNation` lifecycles.

---

## Critical Contract Subtleties for Phase 2 (`contracts`)

Several accepted implementation rulings **refine, tighten, or override** literal shorthand in `design.md`. Apply these exact contracts from the start:

1. **Private-Field Validating `*Id` Newtypes (`REV-072` vs. `design.md` §2.3):** `MaterialId` and all 18 public domain `*Id` newtypes MUST encapsulate a **private** inner `String`, expose `pub fn as_str(&self) -> &str` plus fallible `new`/`TryFrom<String>`, serialize transparently as JSON/TOML strings, and implement **custom validating `Deserialize`** enforcing their exact slug regex (`^[a-z][a-z0-9_-]{0,63}$` for the 18 domain `*Id` types; `^[a-z][a-z0-9_]{0,31}$` for `MaterialId`). Do **not** use naive `#[derive(Deserialize)] #[serde(transparent)]` with a `pub String` field.
2. **Sparse `MapBundle`, `HexDef`, `HexOverride`, and `CanonicalHexOverride` (`REV-051` vs. `design.md` §2.3):** Raw input `RawMapSpec::hex_overrides: Vec<HexOverride>` carries `coord: HexCoord` and `Option<...>` on `terrain`, `weather_zone_id`, and `sea_zone_id`. Canonical `MapBundle::hex_overrides` is `BTreeMap<HexId, CanonicalHexOverride>` (dropping redundant `coord`, serialized with base-10 string keys in ascending numeric `HexId` order). `MapBundle::hex_at(&self, coord: HexCoord) -> Option<HexDef>` returns `None` strictly on out-of-bounds coordinates and `Some(HexDef)` with resolved non-optional fields otherwise; `default_sea_zone_id` is inherited **only** when resolved terrain is `Ocean | Coastal`.
3. **Decouple `pack_dir_to_openhex` from `feature = "cli"` (`REV-039` vs. `design.md` §2.2):** Gate `mod pack;` and `pub fn pack_dir_to_openhex(root: &Path, out_path: &Path)` strictly on `#[cfg(not(target_arch = "wasm32"))]` (NOT `all(feature = "cli", ...)`). Keep `cli = ["dep:clap"]` exclusively on `[[bin]] name = "open-hex-scenario"`. Align the directory parameter name (`root`) with `load_from_dir(root)`.
4. **Strict Non-Reflecting `INV-2` Diagnostics (`REV-028`, `REV-048`, `REV-055`, `REV-071`, `REV-097`):** `REV-071` supersedes `REV-048`'s slug-validated unknown-key allowance and `REV-013`'s `toml::de::Error::message()` rule. Never forward `toml::de::Error::message()`, `serde_json::Error`, `std::io::Error`, or `zip::ZipError` `Display` strings; never echo rejected paths or unknown field/sprite keys even if slug-shaped (`sk_live_...`, `ghp_...`, `api_key`); type `line`/`column` as `Option<u32>`; keep `ScenarioWarning::UnknownSpriteKey` strictly to static override section + numeric index/count.
5. **Standard Derived `ConditionExpr` Deserialization (`REV-030` superseding `REV-003`):** Do **not** write a custom streaming `DeserializeSeed`, iterative `Drop`, or `MAX_EVENT_CONDITION_NODES` for `ConditionExpr`. Retain standard `#[serde(tag = "kind", rename_all = "snake_case")]` derive and validate `MAX_EVENT_CONDITION_DEPTH <= 8` (leaf depth `= 1`) post-parse in `validate.rs`.
6. **Canonical Precondition / Sealing & `PackSummary` Symmetry (`REV-055`, `REV-075`):** Either document the canonical-normalized-bundle precondition explicitly on `compute_bundle_hash` (preserving direct `pub` field reads matching `design.md` §2.3) or seal `ScenarioBundle`/`LoadedScenario`/`ValidatedAssets` behind crate-private fields/`#[non_exhaustive]` + read-only accessors; align digest field naming (`bundle_hash` vs. `scenario_bundle_hash`) across `PackSummary` and CLI JSON envelopes, and decide optional `warnings: Vec<ScenarioWarning>` on `PackSummary`.
7. **Uniform `#[serde(default)]` on All `Option<T>` & `MaterialMap` Fields + `HexId` `Ord` (`REV-057`, `REV-073`, `REV-089`):** Annotate every `Option<T>` and `MaterialMap` field with `#[serde(default)]`, and derive `Ord` + `#[serde(transparent)]` on `HexId(pub u32)`.

---

## 1. Complete `REV-xxx` Traceability Table (Iterations 1–5)

Every accepted `[DEFERRED_TO_IMPLEMENTATION]` ruling (24 IDs) and `ACCEPTED (MODIFIED)` ruling carrying `Implementation Notes` (14 IDs) = **38 REV IDs total**, with supersessions and `design.md` resolutions explicitly flagged.

| REV ID | Iter | Resolution Status | Target File(s) | Concise Ruling & Supersession Status |
| :--- | :---: | :--- | :--- | :--- |
| **`REV-002`** | 1 | `ACCEPTED (MODIFIED)` + Impl Notes | `.cargo/config.toml`, `.gitattributes`, `crates/xtask/src/main.rs`, `packages/protocol-types/*` | `PROTOCOL_ABI_VERSION` uses `u64_be(path.len()) \|\| path \|\| u64_be(bytes.len()) \|\| bytes` length framing (domain sep locked in `REV-036`); `.cargo/config.toml` `TS_RS_IMPORT_EXTENSION = { value = "js", force = true }` (`ts-rs 12.0.1` auto-prepends `.`; authoritative config moved programmatic in `REV-036`/`REV-058`); in-memory `TS::export_to_string()` (zero stray `bindings/`); LF normalization + `.gitattributes` (`eol=lf`). |
| **`REV-003`** | 1 | `ACCEPTED (MODIFIED)` + Impl Notes *(partially superseded by `REV-030`)* | `crates/scenario_schema/src/{lib.rs, source.rs, loader.rs, types/map.rs}` | **Active:** widen `width * height` to `u32`; read ZIP entries via `Read::take(cap + 1)` without trusting header `uncompressed_size` for `Vec::with_capacity`; pre-check ZIP/ZIP64 EOCD entry counts before `ZipArchive::new`; move PNG `Vec<u8>` out of `PackSource` without cloning; expand non-test Clippy lints (`indexing_slicing`, `unreachable`, `todo`, `unimplemented`). **Superseded by `REV-030`:** `ConditionExpr` `DeserializeSeed` + iterative `Drop` dropped; retain `#[serde(tag = "kind")]` derive and validate `MAX_EVENT_CONDITION_DEPTH <= 8` post-parse in `validate.rs`. |
| **`REV-014`** | 1 | `ACCEPTED (MODIFIED)` + Impl Notes | `crates/scenario_schema/src/{source.rs, pack.rs}` | On Windows explicitly reject `FILE_ATTRIBUTE_REPARSE_POINT` (NTFS junctions/reparse points) in `load_from_dir`; traverse directories via bounded iterative worklist (no recursion stack overflow); write `pack` temp files with `OpenOptions::create_new(true)` + `sync_all()` + RAII drop cleanup prior to atomic rename (handle closed before rename per `REV-090`). |
| **`REV-015`** | 1 | `[DEFERRED_TO_IMPLEMENTATION]` | `crates/scenario_schema/src/validate.rs` | PNG `len >= 33` bytes (`REV-063` optional `>= 45` for `IEND`); `IHDR` byte ranges: bit depth in `{1,2,4,8,16}`, color type in `{0,2,3,4,6}`, compression `== 0`, filter `== 0`, interlace in `{0,1}` (no CRC-32 walker per §3.2); `SpriteRef.w > 0 && SpriteRef.h > 0` with `checked_add`; `stamp_overrides` canonical keys `{city, capital, port, airfield, depot, fort, mine, civilian_factory, military_factory, rail, road, river, strait}` (`REV-043` optional `field_hq`); on `major == 1` validate all `SpriteRef` atlas/bounds fail-closed, emit sorted non-reflecting `ScenarioWarning::UnknownSpriteKey`, and strip unknown keys from `ValidatedAssets.manifest`. |
| **`REV-016`** | 1 | `[DEFERRED_TO_IMPLEMENTATION]` | `crates/scenario_schema/src/{error.rs, bin/open_hex_scenario.rs}` | Use `Cli::try_parse()` mapping `DisplayHelp`/`DisplayVersion` -> Exit `0`, all other `clap::Error` kinds -> Exit `3` (emitting JSON when `--format json` requested; `--format` defaults to `text` per `REV-044`); define `validate <PATH>` auto-detection (`is_dir()` -> `load_from_dir`, `is_file()` -> archive load, missing/unreadable -> Exit `3`); align `pack --format text\|json`; define closed `ErrorCode`, `ScenarioWarning`, and JSON CLI envelopes. |
| **`REV-017`** | 1 | `[DEFERRED_TO_IMPLEMENTATION]` | `crates/scenario_schema/src/bin/open_hex_scenario.rs`, `crates/xtask/src/main.rs` | Format `--format text` outputs (`validate`, `pack`, `xtask check`) with plain-English takeaways for modders/developers: show `display_name` on valid packs, explain procedural NATO fallback on `UnknownSpriteKey` warnings, explicitly reassure modders that `<pack.openhex>` is untouched on `pack` Exit `2`/`3`, and provide corrective next steps. |
| **`REV-018`** | 1 | `[DEFERRED_TO_IMPLEMENTATION]` *(hex cap updated by `REV-003`)* | `crates/scenario_schema/tests/{validation_and_containment.rs, cli_integration.rs}` | Add explicit boundary and negative failure tests: `pack` untouched on Exit `2`/`3`, CLI bad-flag Exit `3` vs. validation Exit `2`, non-fatal `UnknownSpriteKey` Exit `0`, spoofed ZIP header `uncompressed_size` vs. `Read::take`, dual/missing root manifests (`scenario.toml` + `scenario.json` or neither), and exact caps (`1_024` vs. `1_025` entries, `1_048_576` vs. `1_048_577` hexes [updated from old `65_536` per `REV-003`], `4096x4096` vs. `4097x4096` PNG, depth `8` vs. `9` `ConditionExpr`). |
| **`REV-019`** | 1 | `[DEFERRED_TO_IMPLEMENTATION]` *(partly in `design.md` §2.1 via `REV-005`)* | `crates/scenario_schema/{Cargo.toml, src/lib.rs, src/bin/open_hex_scenario.rs, tests/*}` | `#![cfg_attr(not(test), deny(...))]` in `lib.rs` and `open_hex_scenario.rs` (now in `design.md` §2.1); inner `#![cfg(not(target_arch = "wasm32"))]` on native integration test files + `[[test]] name = "cli_integration" required-features = ["cli"]` in `Cargo.toml` (complemented by `REV-056` on `wasm_parity.rs`). |
| **`REV-020`** | 1 | `[DEFERRED_TO_IMPLEMENTATION]` *(constrained by `REV-048`/`REV-071`)* | `crates/scenario_schema/src/{loader.rs, error.rs}` | Use a regression-tested structured deserialization error mapper (or optional `wasm32`-clean `serde_path_to_error`; not mandated in `design.md` §2.6 per `REV-048`) to classify `UnknownField`/`DuplicateKey`/etc. without brittle Display string matching, while strictly obeying `REV-071` (never emitting unvalidated unknown field/map-key strings). |
| **`REV-021`** | 1 | `[DEFERRED_TO_IMPLEMENTATION]` *(`sha2` note updated by `REV-039`)* | `crates/scenario_schema/Cargo.toml` | Pin `flate2` explicitly to `features = ["miniz_oxide"]` (or switch `zip` to `features = ["deflate-flate2-zlib-rs"]` and drop redundant direct `flate2`, guarding `cargo tree` against C `*-sys` crates); optional `sha2` patch bump (`0.11.2` -> updated to `0.11.3` in `REV-039`; `0.11.1` remains valid per §2.6). |
| **`REV-028`** | 2 | `ACCEPTED (MODIFIED)` + Impl Notes *(tightened by `REV-048`/`REV-071`)* | `crates/scenario_schema/src/{error.rs, loader.rs}`, `tests/validation_and_containment.rs` | Ban `toml::de::Error::message()` and `serde_json::Error` Display forwarding (supersedes `REV-013`). Emit only fixed `ErrorCode` templates + normalized file path + numeric `(line, col)` + static/known-domain `field_path` (omitting unvalidated user map keys). Expand JSON/TOML canary-secret tests across type mismatches, unknown enum variants, unknown fields, invalid slugs, and syntax errors. |
| **`REV-029`** | 2 | `ACCEPTED (MODIFIED)` + Impl Notes | `crates/scenario_schema/src/validate.rs` | Enforce defensive `EventEffect` sanity checks uniformly across **both** `DeclarativeEventDef::effects` and `DecisionOptionDef::effects`: `AlignmentAtLeast::threshold_bps <= 10_000`, one-way `SetBelligerent` (`belligerent == true` on `MajorPower` or aligned `MinorNation` only), land-only `TransferHexes`, proleptic Gregorian `DateAtLeast` validation, and `GrantResources` `fuel >= 0 && manpower >= 0`. |
| **`REV-032`** | 2 | `ACCEPTED (MODIFIED)` + Impl Notes *(refined by `REV-070`)* | `crates/scenario_schema/src/validate.rs` | Enforce coastal adjacency (`>= 1` `Ocean`/`Coastal` `odd-q` neighbor) on `coastal_battery > 0` `FixedAttachmentPlacement`; endpoint `origin_port`/`dest_port` adjacency to `sea_zone_path`'s first/last sea zones; uniform land-hex, domain-matched `unit_type_id`, `initial_owner.is_some()`, and pair-wise `initial_belligerent == true` cross-power basing (`RSK-121`, evaluated by distinct controlling `MajorPower` per `REV-070`) across `ground_units`, `port_ships`, `air_wings`, `FieldHq`, and `fixed_attachments`; non-`spawnable_midgame` `capital_hex` ownership (`hex.initial_owner == Some(nation)`); zero opposing-side turn-0 `TaskForce` overlap (`REV-096`). |
| **`REV-035`** | 2 | `ACCEPTED (MODIFIED)` + Impl Notes *(`TS 7.0.2` superseded by `REV-052`)* | `package.json`, `packages/protocol-types/{package.json, tsconfig.json}` | **Active:** set `"packageManager": "pnpm@12.25.1"` in root `package.json`; set `"name": "@open-hex/protocol-types"` in `packages/protocol-types/package.json`; set `"rootDir": "./generated/ts"` and `"include": ["generated/ts/**/*.ts"]` in `packages/protocol-types/tsconfig.json`; defer browser bundler pinning to Cut 16 (`web_client`). **Superseded by `REV-052`:** TypeScript pin changed from `7.0.2` to `6.0.3`. |
| **`REV-036`** | 2 | `ACCEPTED (MODIFIED)` + Impl Notes *(clarified by `REV-058`)* | `crates/scenario_schema/src/types/assets.rs`, `crates/xtask/src/main.rs`, `.gitattributes` | Derive `schemars::JsonSchema` and `ts_rs::TS` under `codegen` **without** `#[ts(export)]` (prevents stray `bindings/*.ts` on `cargo test --all-features`); configure `ts_rs::Config::default().with_import_extension(Some("js"))` programmatically inside `xtask` (`ts-rs 12.0.1` auto-prepends `.` to emit `.js` specifiers); enforce exact directory file-set equality in `xtask -- check` (Exit `1` on stale extra files) and scope `xtask -- codegen` pruning strictly to `packages/protocol-types/generated/{schemas,ts}`; add `.gitattributes` (`eol=lf` for `packages/protocol-types/generated/**`); lock `PROTOCOL_ABI_VERSION` domain separator `b"open-hex:protocol-abi:v1\0"` + `u64_be` framing (`REV-101`). |
| **`REV-037`** | 2 | `[DEFERRED_TO_IMPLEMENTATION]` *(extended by `REV-054`)* | `crates/scenario_schema/src/{pack.rs, source.rs, bin/open_hex_scenario.rs}` | (1) In `pack_dir_to_openhex`, reject existing symlink/directory `--out` targets and validate `--out` containment by canonicalizing `--out`'s existing parent/ancestor **before** ingesting `<dir>` (avoids `NotFound` on fresh paths and Exit `2` stray-file misclassification), writing atomic temp file inside `out_path.parent()` with drop cleanup to prevent `EXDEV`; (2) bound CLI `validate <PATH>` archive reads with `Read::take(MAX_ARCHIVE_COMPRESSED_BYTES as u64 + 1)` before `load_from_zip_bytes`; (3) build `load_from_dir` relative paths segment-by-segment (`Path::components()`) so literal `\` on Linux fails validation rather than rewriting. *(Adversarial FIFO/device, nesting-depth, and spoofed zero-payload ZIP dir-header hardening skipped as YAGNI beyond `design.md` §2.4's regular-file/dir/zero-size rules.)* |
| **`REV-038`** | 2 | `[DEFERRED_TO_IMPLEMENTATION]` | `crates/xtask/*`, `crates/scenario_schema/tests/{cli_integration.rs, validation_and_containment.rs}` | Expose optional `--out-dir <DIR>` flag on `xtask` (defaulting to `packages/protocol-types/generated`) or a `crates/xtask/src/lib.rs` helper so `codegen_and_drift.rs` tests Exit `1` drift in a temp dir without mutating live generated files; place CLI `--format json` canary-secret assertions in `tests/cli_integration.rs` (keeping library `ScenarioError` tests in `tests/validation_and_containment.rs`); pass `--offline --locked` to §4.3.1 Cargo verification commands. |
| **`REV-039`** | 2 | `[DEFERRED_TO_IMPLEMENTATION]` | `Cargo.toml`, `package.json`, `crates/scenario_schema/src/{lib.rs, pack.rs, validate.rs}` | Gate `mod pack;` and `pack_dir_to_openhex` strictly on `#[cfg(not(target_arch = "wasm32"))]` (decoupling programmatic `.openhex` packing from `cli`/`clap`) and align `dir`/`root` param naming; optionally bump `sha2` to `0.11.3`; set `license = "MIT OR Apache-2.0"` in root `Cargo.toml` (`[workspace.package]`) and `package.json` per `RSK-016`; enforce shared proleptic Gregorian leap-year validation (`year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)`) across `CalendarSpec` and `DateAtLeast`; reject empty/whitespace-only display/key string fields. |
| **`REV-048`** | 3 | `ACCEPTED (MODIFIED)` + Impl Notes *(tightened by `REV-071`)* | `crates/scenario_schema/src/{error.rs, source.rs, validate.rs}`, `tests/validation_and_containment.rs` | Omit `ScenarioError.file` (or emit static slot tag) when `validate_rel_path` fails; type `ScenarioError.field_path` as `Option<String>` (or `Option<&'static str>` per `REV-097`); expand JSON/TOML canary tests across rejected paths, unknown fields, invalid map keys, and unknown `AssetManifest` keys. **Tightened by `REV-071`:** strict-slug `UnknownSpriteKey` emission and slug-shaped unknown keys in `field_path` are **disallowed** — emit only static override section + index/count and known-domain validated IDs. |
| **`REV-049`** | 3 | `ACCEPTED (MODIFIED)` + Impl Notes | `crates/scenario_schema/src/validate.rs` | Reject unused `Neutral` `SideId`s (not referenced by any unaligned/`spawnable_midgame` minor); validate naval `SpawnUnit` hexes have `port_level > 0` (land port hex); enforce land-only `ConditionExpr::HexControlledBy`; validate `AdjustMorale`/`AdjustMobilization` `delta_bps` in `-10_000..=10_000`; verify `fixed_attachments.owner_power` exists in `FactionsSpec::major_powers`; validate aligned-minor vs. controlling-power `initial_belligerent` consistency. |
| **`REV-051`** | 3 | `[DEFERRED_TO_IMPLEMENTATION]` | `crates/scenario_schema/src/{types/map.rs, loader.rs, validate.rs}` | (1) Define resolved `HexDef` (non-optional `terrain`, `weather_zone_id`, infra/factory/edge fields + `sea_zone_id: Option<SeaZoneId>`, `initial_owner: Option<NationId>`, `city_name: Option<String>`); type `HexOverride::{terrain, weather_zone_id, sea_zone_id}` as `Option<...>`; drop redundant `coord` in `MapBundle::hex_overrides` values (`CanonicalHexOverride`); `MapBundle::hex_at(HexCoord)` returns `None` strictly on `x >= width \|\| y >= height` and `Some(HexDef)` otherwise. (2) Inherit `default_sea_zone_id` **only** when resolved terrain is `Ocean \| Coastal` (land overrides resolve `sea_zone_id` strictly from `override.sea_zone_id`, rejecting `Some(_)`). (3) During sparse normalization, reset default-matching `terrain`, `weather_zone_id`, and sea-hex `sea_zone_id` to `None` before stripping wholly no-op overrides. |
| **`REV-052`** | 3 | `ACCEPTED (MODIFIED)` + Impl Notes *(resolved in `design.md` §2.6)* | `package.json`, `pnpm-lock.yaml`, `packages/protocol-types/tsconfig.json` | Replaced `TypeScript 7.0.2` (`REV-035`) with **`TypeScript 6.0.3`** directly in `design.md` §2.6 (preserves programmatic JS compiler API for Cuts 6, 7, 15, 16 alongside strict `NodeNext` ESM). Reaffirmed `REV-035` Implementation Notes: explicit `"rootDir": "./generated/ts"` and `"include": ["generated/ts/**/*.ts"]` are mandatory under TS 6.0 emit defaults. |
| **`REV-053`** | 3 | `[DEFERRED_TO_IMPLEMENTATION]` | `crates/scenario_schema/src/loader.rs` | Wrap `serde_json::Deserializer` at the `loader.rs` ingestion boundary in a single recursive unique-key `serde::Deserializer`/`MapAccess` wrapper (or pre-parse JSON duplicate-key scanner) rejecting duplicate keys across outer maps, nested `BTreeMap`s (`national_affinities`, `power_roles`), structs, `AssetManifest`, and internally-tagged enums (`EventEffect::GrantResources::materials`), recording typed `ErrorCode::DuplicateKey` directly without parsing `serde_json::Error` Display text. |
| **`REV-054`** | 3 | `[DEFERRED_TO_IMPLEMENTATION]` | `crates/scenario_schema/src/{source.rs, loader.rs, pack.rs}` | (1) Check `written_archive_bytes <= MAX_ARCHIVE_COMPRESSED_BYTES` before atomic rename in `pack_dir_to_openhex` (delete temp file and fail on overflow); (2) normalize empty bare `--out` parent (`Path::parent() == Some("")`) to `.`, Exit `3` if parent dir is missing, and handle cross-OS atomic overwrite of existing regular `--out` cleanly; (3) use single-slash `strip_suffix('/')` on ZIP dir entries (reject `"assets//"`), count plain dirs in `load_from_dir` toward `MAX_ARCHIVE_ENTRIES`, and reject file-vs-directory path-prefix collisions (`"assets"` vs. `"assets/ui.png"`); (4) evict/consume parsed domain byte buffers from `PackSource` as each file parses and guard `hex_overrides.len() <= MAX_HEX_COUNT` early. |
| **`REV-055`** | 3 | `[DEFERRED_TO_IMPLEMENTATION]` | `crates/scenario_schema/src/{error.rs, validate.rs, bin/open_hex_scenario.rs}` | Type `ScenarioError` `line`/`column` as `Option<u32>` (zero `usize`); align digest field naming (`bundle_hash` vs. `scenario_bundle_hash`) consistently across CLI/`PackSummary`; route Exit `0` outputs and `--format json` Exit `2`/runtime Exit `3` envelopes to `stdout` while routing `--format text` errors and pre-parse `clap` errors to `stderr`; reject NUL (`\0`), C0–C1 control characters (including ANSI `\x1b`), and enforce bounded UTF-8 byte lengths on display/key strings (`display_name`, `license`, `attribution`, `SeaZoneDef::name`, `WeatherZoneDef::name`, `city_name` [rejecting `Some("")` per `REV-080`], `prompt_key`, `label_key`, `DecisionFlagSet::flag`, `SetDecisionFlag::flag` [per `REV-080`], `SpriteRef::atlas`/`atlases` keys). |
| **`REV-056`** | 3 | `[DEFERRED_TO_IMPLEMENTATION]` | `crates/scenario_schema/tests/wasm_parity.rs` | Add inner `#![cfg(target_arch = "wasm32")]` at the top of `crates/scenario_schema/tests/wasm_parity.rs` so native `cargo test` and `cargo clippy --all-targets -- -D warnings` compile cleanly without `wasm-bindgen-test`. |
| **`REV-057`** | 3 | `[DEFERRED_TO_IMPLEMENTATION]` | `crates/scenario_schema/src/{types/*.rs, validate.rs}` | Scope `RoleId` uniqueness explicitly **per `MajorPower`** (matching nested `BTreeMap<MajorPowerId, BTreeMap<RoleId, RoleBindingDef>>` and `CINV-1` keying); annotate all `MaterialMap` fields with `#[serde(default)]` so omitted empty maps deserialize identically to `{}`. |
| **`REV-058`** | 3 | `[DEFERRED_TO_IMPLEMENTATION]` | `.gitignore`, `.cargo/config.toml`, `crates/xtask/src/main.rs` | Commit root `.gitignore` ignoring `target/`, `node_modules/`, and `packages/protocol-types/dist/`; optionally smoke-test importing `@open-hex/protocol-types/schemas/AssetManifest.schema.json` in Step 5; note `ts-rs 12.0.1` `Config::default()` ignores `TS_RS_IMPORT_EXTENSION` unless `Config::from_env()` is called and auto-prepends `.` — programmatic `ts_rs::Config::default().with_import_extension(Some("js"))` in `xtask` is authoritative (with `.cargo/config.toml` aligned to `value = "js"`); emit an explicit CRLF drift hint when `xtask -- check` detects `\r\n`. |
| **`REV-070`** | 4 | `ACCEPTED (MODIFIED)` + Impl Notes | `crates/scenario_schema/src/validate.rs` | Restrict `EventEffect::AlignMinor` strictly to unaligned non-`spawnable_midgame` minors (`controlling_major_power == None && !spawnable_midgame`); require `initial_alignment == None` on aligned `MinorNation`s (`controlling_major_power.is_some()`); evaluate `RSK-121` pair-wise `initial_belligerent == true` cross-power basing by distinct controlling `MajorPower` (permitting pre-war intra-power basing between a `MajorPower` and its own aligned `MinorNation`); require `origin_port != dest_port` on `ConvoyRouteDef`. |
| **`REV-071`** | 4 | `ACCEPTED (MODIFIED)` + Impl Notes *(tightens `REV-028`/`REV-048`)* | `crates/scenario_schema/src/{error.rs, source.rs, loader.rs, validate.rs}` | Emit `field_path` strictly from static schema field paths, numeric indices, and already-validated IDs from known domain tables — **never** rejected unknown field names or unknown `AssetManifest` sprite keys even when slug-shaped (`sk_live_...`, `ghp_...`, `xoxb-...`, `api_key`); keep `ScenarioWarning::UnknownSpriteKey` strictly to static override category + index/count; never forward raw `std::io::Error` or `zip::ZipError` `Display` text via `#[from]` into `ScenarioError`. *(Optional stricter alternative per `REV-097`: `Option<&'static str>` with zero interpolated IDs.)* |
| **`REV-072`** | 4 | `ACCEPTED (MODIFIED)` + Impl Notes | `crates/scenario_schema/src/types/mod.rs` | `PackMetadata` carries `#[serde(deny_unknown_fields)]` (resolved into `design.md` §2.3). Encapsulate `MaterialId` and all 18 exported domain `*Id` newtypes with a **private** inner `String`, `as_str(&self) -> &str`, fallible `TryFrom<String>` / `new`, and custom validating `Deserialize` enforcing their slug regex uniformly across all downstream cuts. |
| **`REV-073`** | 4 | `[DEFERRED_TO_IMPLEMENTATION]` | `crates/scenario_schema/src/{types/mod.rs, types/map.rs, validate.rs}` | Reject `river_edges`/`strait_edges` on `Ocean`/`Coastal` hexes and reject simultaneous river + strait on the same `(hex, HexDir)` edge; enforce `TurnAtLeast::turn >= 1` and non-empty `All`/`Any` `conditions`; bound `CalendarSpec::start_year` and `DateAtLeast::year` to `1..=9999`; use checked integer arithmetic in `odd-q` neighbor helpers; derive `Ord` and `#[serde(transparent)]` on `HexId`. |
| **`REV-074`** | 4 | `[DEFERRED_TO_IMPLEMENTATION]` | `crates/scenario_schema/src/pack.rs`, `.gitattributes`, `packages/protocol-types/package.json` | Pin Unix host-OS `version_made_by` and `large_file(false)` in `pack_dir_to_openhex` (deterministic `< 4 GiB` archives across Windows/Linux); add `*.json` and `*.toml` `eol=lf` rules in `.gitattributes`; add `"scripts": { "build": "tsc -p tsconfig.json" }` to `packages/protocol-types/package.json` (for `pnpm -r build`); run `cargo clippy -p scenario_schema --features codegen --all-targets -- -D warnings` alongside §4.3.1 Step 4 lints. |
| **`REV-075`** | 4 | `[DEFERRED_TO_IMPLEMENTATION]` | `crates/scenario_schema/src/{hash.rs, types/mod.rs, pack.rs}` | Document the canonical-normalized-bundle precondition on `compute_bundle_hash` (or seal `ScenarioBundle`/`LoadedScenario`/`ValidatedAssets` construction behind crate-private fields/`#[non_exhaustive]` with read-only accessors), and optionally add `pub warnings: Vec<ScenarioWarning>` to `PackSummary` for symmetry with `validate`. |
| **`REV-089`** | 5 | `[DEFERRED_TO_IMPLEMENTATION]` | `crates/scenario_schema/src/types/{factions.rs, oob.rs, economy_events.rs}`, `tests/hash_and_determinism.rs` | Annotate all `Option<T>` fields uniformly with defensive `#[serde(default)]` (`MinorNationDef::{controlling_major_power, default_command_node_id}`, `{Ground,Naval,Air}UnitTypeDef::tech_track`, `CommandNodeDef::parent`, `DeclarativeEventDef::decision_prompt`, `EventEffect::SpawnUnit::command_node_id`) and add `.toml` omitted-`None` round-trip tests in `tests/hash_and_determinism.rs`. |
| **`REV-090`** | 5 | `[DEFERRED_TO_IMPLEMENTATION]` | `crates/scenario_schema/src/{hash.rs, source.rs, loader.rs, pack.rs}` | Implement local `struct Sha256Writer<'a>(&'a mut Sha256)` (`impl std::io::Write` forwarding to `Digest::update`, zero extra crates) in `src/hash.rs` because `sha2 0.11` (`digest 0.11`) removed `impl std::io::Write for Sha256`; gate root manifest existence and exact version headers before inflating remaining `.openhex` entries in `source.rs`/`loader.rs`; flush, `sync_all()`, and explicitly drop/close the temp file handle before `std::fs::rename` in `pack.rs` for Windows (`ERROR_SHARING_VIOLATION`). |
| **`REV-091`** | 5 | `[DEFERRED_TO_IMPLEMENTATION]` | `crates/xtask/src/main.rs`, `packages/protocol-types/generated/ts/index.ts` | Run the §4.3.1 Step 2 isolation probe with `-e normal`: `cargo tree -p scenario_schema --target wasm32-unknown-unknown -e normal` (prevents `wasm-bindgen-test` -> `js-sys` dev-dep false positive); emit `export type { AssetManifest, AssetVersion, AtlasDef, SpriteRef }` separately from value `export { PROTOCOL_ABI_VERSION }` in `generated/ts/index.ts` for strict TS 6 (`verbatimModuleSyntax`/`isolatedModules`) + Node 22 ESM. |
| **`REV-092`** | 5 | `[DEFERRED_TO_IMPLEMENTATION]` | `crates/scenario_schema/src/{lib.rs, validate.rs}` | Document `MAX_STAFF_STAGES = 16` as forward-compatible headroom above v1's effective 5-wave bound (check `staff_cycle.len() <= MAX_STAFF_STAGES` prior to `(phase, RoleArchetype)` uniqueness in `validate.rs`); preserve `REV-031`'s `0..=1` national-archetype flexibility in `power_roles` (allowing sparse synthetic scenarios without forcing unused national roles) while enforcing strict `TheaterBranchCommander <-> TheaterBranchCommand` 1:1 bijection. |

### Preserved Nuances from Table 3 Relitigation Entries

| Source REV | Attached Ruling | Preserved Nuance / Optional Tightening |
| :--- | :--- | :--- |
| `REV-043` | `REV-015` | Consider adding `field_hq` to the canonical `stamp_overrides` key list if `map_renderer` Cut 15 renders Field HQ stamps via `stamp_overrides` (keep validator & tests aligned). |
| `REV-044` | `REV-016` | `--format` CLI option defaults to `text`. |
| `REV-063` | `REV-015` | Optionally check PNG minimum length `>= 45` bytes for minimal `IEND` presence (mandatory floor is `>= 33` bytes per `design.md` §2.4 & `REV-015`; ensure synthetic fixtures match). |
| `REV-077` | `REV-015`, `REV-055` | Optionally cap retained `ScenarioWarning` count during implementation to prevent unbounded warning vectors. |
| `REV-078` | `REV-051` | Include golden hash-parity tests in `tests/hash_and_determinism.rs` for explicit-default vs. omitted-default `HexOverride`s and `Ocean`-default maps with land overrides. |
| `REV-079` | `REV-053` | Assert duplicate-key JSON rejection in `tests/validation_and_containment.rs` on inner maps of `TechSpec::national_affinities` and `RolesSpec::power_roles`, `EventEffect::GrantResources::materials`, `AssetManifest`, and duplicate JSON struct fields. |
| `REV-080` | `REV-039`, `REV-055` | Apply non-empty/control-char/length checks to `EventEffect::SetDecisionFlag::flag` alongside `ConditionExpr::DecisionFlagSet::flag`, and explicitly reject `city_name: Some("")`. |
| `REV-096` | `REV-032` | Turn-0 static validation still forbids opposing-side `TaskForce` overlap on the same sea hex (distinct from `RSK-121`'s runtime non-combat sea pass-through for pre-war neutral ships). |
| `REV-097` | `REV-071` | Implementers may optionally type `ScenarioError.field_path` strictly as `Option<&'static str>` with zero interpolated IDs if maximum non-reflection simplicity is preferred over per-ID known-domain paths. |

---

## 2. Actionable Implementation Checklists by Subsystem / File

### 2.1 Workspace, Toolchain, Dependencies & Feature Isolation
*Applies to: `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `.cargo/config.toml`, `.gitignore`, `.gitattributes`, `package.json`, `pnpm-workspace.yaml`, `pnpm-lock.yaml`, `crates/scenario_schema/Cargo.toml`, `crates/scenario_schema/src/lib.rs`, `crates/scenario_schema/src/bin/open_hex_scenario.rs`.*

- [ ] **Root Cargo Workspace (`Cargo.toml`):** Set `[workspace] resolver = "2"`, `members = ["crates/scenario_schema", "crates/xtask"]`, `default-members = ["crates/scenario_schema"]`, and `[workspace.package] license = "MIT OR Apache-2.0"` (`REV-039`, `RSK-016`, `RSK-124`).
- [ ] **Toolchain & Crate Pins (`rust-toolchain.toml`, `Cargo.toml`):** Pin Rust `1.100.1` (Edition `2024`) with `targets = ["wasm32-unknown-unknown"]`. Pin `serde 1.0.229`, `serde_json 1.0.154`, `toml 1.2.3+spec-1.1.0`, `zip 9.8.2` (`default-features = false, features = ["deflate-flate2"]`), `flate2 1.1.11` (`default-features = false, features = ["miniz_oxide"]` — explicit `miniz_oxide` pin per `REV-021`, or `zip` `deflate-flate2-zlib-rs` without direct `flate2`), `sha2 0.11.1` (or optional patch bump `0.11.3` per `REV-021`/`REV-039`), `thiserror 2.0.21`, `clap 4.6.10` (`features = ["derive"]`, optional), `schemars 1.2.3`, `ts-rs 12.0.1`, `wasm-bindgen 0.2.130`, `wasm-bindgen-test 0.3.80`.
- [ ] **Feature Isolation (`crates/scenario_schema/Cargo.toml`):**
  - `default = []` (strictly `wasm32`-clean: zero `clap`, zero `schemars`, zero `ts-rs`, zero C `*-sys` crates).
  - `clap = { workspace = true, optional = true }` in standard `[dependencies]` (never target-specific optional) with `cli = ["dep:clap"]` (`REV-004`).
  - `codegen = ["dep:schemars", "dep:ts-rs"]` enabled solely by `crates/xtask`.
  - `autobins = false` and explicit `[[bin]] name = "open-hex-scenario" path = "src/bin/open_hex_scenario.rs" required-features = ["cli"]` (`REV-004`).
  - Explicit `[[test]] name = "cli_integration" required-features = ["cli"]` (`REV-005`, `REV-019`).
  - `[target.'cfg(target_arch = "wasm32")'.dev-dependencies]` for `wasm-bindgen` and `wasm-bindgen-test` (`REV-056`).
- [ ] **Expanded Non-Test Panic-Safety Lints (`src/lib.rs`, `src/bin/open_hex_scenario.rs`):** Apply `#![cfg_attr(not(test), deny(clippy::panic, clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::unreachable, clippy::todo, clippy::unimplemented))]` to **both** `src/lib.rs` and `src/bin/open_hex_scenario.rs` (`REV-003`, `REV-005`, `REV-019`). Include a native-only `#[cfg(target_arch = "wasm32")] compile_error!("open-hex-scenario CLI is native-only");` guard in `src/bin/open_hex_scenario.rs` (`REV-004`).
- [ ] **`.cargo/config.toml`:** Configure `[target.wasm32-unknown-unknown] runner = "wasm-bindgen-test-runner"` and `[env] TS_RS_IMPORT_EXTENSION = { value = "js", force = true }` (`REV-002`; `ts-rs 12.0.1` auto-prepends `.` to emit `.js` imports, and programmatic `ts_rs::Config` in `xtask` remains authoritative per `REV-036`/`REV-058`).
- [ ] **Root JS/pnpm & Repo Hygiene (`package.json`, `pnpm-workspace.yaml`, `.gitignore`, `.gitattributes`):**
  - Root `package.json`: `"license": "MIT OR Apache-2.0"` (`REV-039`), `"packageManager": "pnpm@12.25.1"` (`REV-035`), pinned `typescript` **`6.0.3`** (`REV-052`, superseding `REV-035`'s `7.0.2`). Browser bundler pinning stays deferred to Cut 16 (`REV-035`).
  - `pnpm-workspace.yaml`: `packages: ["packages/*"]`.
  - `.gitignore`: ignore `target/`, `node_modules/`, `packages/protocol-types/dist/` (`REV-058`).
  - `.gitattributes`: enforce `eol=lf` on `packages/protocol-types/generated/**`, `*.json`, and `*.toml` (`REV-002`, `REV-036`, `REV-074`).
- [ ] **Node.js Baseline:** Keep **Node 22 LTS** (`REV-022`, `REV-040`, `REV-059`, `REV-076`, `REV-093`).

---

### 2.2 Diagnostics & Non-Reflection (`error.rs`, `INV-2` / `CINV-3`)
*Applies to: `crates/scenario_schema/src/error.rs`, `src/loader.rs`, `src/source.rs`, `src/validate.rs`.*

- [ ] **Closed `ScenarioError` & `ErrorCode` (`REV-016`, `REV-048`, `REV-055`, `REV-071`):**
  - Struct shape: `ScenarioError` with `pub code: ErrorCode`, `pub message: &'static str` (or fixed template string derived solely from `code`), `pub file: Option<String>` (ONLY normalized pack-relative paths — `None` or static slot tag like `"manifest.files.map"` / `"archive.entry[0]"` when `validate_rel_path` itself fails), `pub line: Option<u32>`, `pub column: Option<u32>` (strictly `u32`, zero `usize` per `REV-055`), and `pub field_path: Option<String>` (or `Option<&'static str>` per `REV-097`).
  - Closed `#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)] #[serde(rename_all = "SCREAMING_SNAKE_CASE")] pub enum ErrorCode` covering every failure class: `MissingManifest`, `AmbiguousManifest`, `VersionMismatch`, `UnsupportedFormat`, `PathInvalid`, `SymlinkRejected`, `CaseCollision`, `DuplicateEntry`, `StrayFile`, `SizeLimitExceeded`, `EntryLimitExceeded`, `DuplicateKey`, `UnknownField`, `ParseError`, `InvalidAsset`, `ValidationFailed`, `IoError`, `UsageError` (plus any finer structural parse codes such as `SyntaxError`/`MissingField`/`TypeMismatch` if used).
- [ ] **Absolute Non-Reflection Rule (`REV-028`, `REV-048`, `REV-071` — supersedes `REV-013`):**
  - **NEVER** call or forward `toml::de::Error::to_string()`, `toml::de::Error::message()`, `serde_json::Error` `Display` text, `std::io::Error` `Display` text, or `zip::ZipError` `Display` text into `ScenarioError` (do NOT use `#[from]` forwarding `Display` strings on `thiserror`).
  - Compute `(line, column)` (`Option<u32>`, 1-based) strictly from `toml::de::Error::span()` (scanning UTF-8 newlines in the input slice) or `serde_json::Error::line()` / `.column()` (`u32::try_from(...).ok()`).
  - Restrict `field_path` strictly to static schema field names, numeric indices (`[i]`), and already-validated IDs from **known domain tables** — **NEVER** echo rejected unknown field names, unvalidated user map keys, raw scalar values, or unknown `AssetManifest` sprite keys even when they match `^[a-z][a-z0-9_-]{0,63}$` (blocks `sk_live_...`, `ghp_...`, `xoxb-...`, `api_key`).
- [ ] **Structured Deserialization Error Classification (`REV-020`, `REV-053`, `REV-071`):** Classify `DuplicateKey` via typed flag on the recursive JSON wrapper (`REV-053`), and map `UnknownField` / `ParseError` via a regression-tested structured error classifier (or optional pure-Rust `serde_path_to_error` if adopted) without reflecting offending input tokens or brittle `Display` substrings.
- [ ] **Closed Non-Reflecting `ScenarioWarning` (`REV-015`, `REV-016`, `REV-048`, `REV-071`, `REV-077`):**
  - `ScenarioWarning::UnknownSpriteKey { section: AssetOverrideSection, index: u32 }` (or static section + count) — **NEVER** include the raw unknown key string (even if slug-shaped).
  - Emit warnings in deterministic sorted order; optionally cap retained warning count (`REV-077`).

---

### 2.3 Public Types, Private-Field `*Id` Newtypes & `HexDef`/`CanonicalHexOverride` (`types/*`)
*Applies to: `crates/scenario_schema/src/types/{mod.rs, map.rs, factions.rs, oob.rs, economy_events.rs, assets.rs}`, `src/lib.rs`.*

- [ ] **Private-Field Validating `*Id` Newtypes (`REV-072`):**
  - Encapsulate `MaterialId` (`^[a-z][a-z0-9_]{0,31}$`) and all **18** public domain `*Id` types (`WeatherZoneId`, `SeaZoneId`, `SideId`, `MajorPowerId`, `MinorNationId`, `UnitTypeId`, `CommandNodeId`, `UnitId`, `ShipId`, `TaskForceId`, `AirWingId`, `AttachmentId`, `ConvoyRouteId`, `TechTrackId`, `EventId`, `DecisionOptionId`, `StageId`, `RoleId` — each `^[a-z][a-z0-9_-]{0,63}$`) with:
    - Private inner `String` (`struct FooId(String);` — NOT `pub String`).
    - `pub fn new(value: impl Into<String>) -> Result<Self, ScenarioError>` (or `TryFrom<String>`), `pub fn as_str(&self) -> &str`, `Display`, `AsRef<str>`, `Borrow<str>`, `Ord`/`PartialOrd`/`Eq`/`PartialEq`/`Hash`.
    - Transparent string `Serialize` (`serializer.serialize_str(&self.0)`).
    - Custom validating `Deserialize` enforcing the exact slug regex at deserialization time so downstream cuts (`sim_core`, `match_protocol`, `wasm_bridge`) cannot construct invalid IDs.
- [ ] **`PackMetadata` & `ScenarioBundleHash` & `HexId` (`REV-033`, `REV-072`, `REV-073`):**
  - `PackMetadata` MUST carry `#[serde(deny_unknown_fields)]` (`REV-072`).
  - `ScenarioBundleHash(pub [u8; 32])` implements manual 64-char lowercase hex `Serialize`/`Deserialize` (NOT derived `[u8; 32]` array!), `Display`, and `to_hex(&self) -> String` (`REV-033`).
  - `HexId(pub u32)` derives `Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize` with `#[serde(transparent)]`, and `BTreeMap<HexId, ...>` (`MapBundle::hex_overrides`, `EconomySpec::deposit_hexes`) serializes base-10 string keys in ascending numeric `HexId` order for `serde_json` compatibility (`REV-033`, `REV-073`).
- [ ] **Sparse `MapBundle`, `HexDef`, `HexOverride`, and `CanonicalHexOverride` (`REV-051`, `REV-073`):**
  - `RawMapSpec::hex_overrides: Vec<HexOverride>` where `HexOverride` has `coord: HexCoord`, `#[serde(default)] terrain: Option<TerrainType>`, `#[serde(default)] weather_zone_id: Option<WeatherZoneId>`, `#[serde(default)] sea_zone_id: Option<SeaZoneId>`, plus per-field `#[serde(default)]` on `initial_owner`, `city_name`, `victory_points`, `civilian_factories`, `military_factories`, `port_level`, `airfield_level`, `depot_level`, `fort_level`, `rail`, `road`, `river_edges`, `strait_edges`.
  - `MapBundle::hex_overrides: BTreeMap<HexId, CanonicalHexOverride>` where `CanonicalHexOverride` omits redundant `coord: HexCoord` (same fields as `HexOverride` minus `coord`).
  - `pub struct HexDef`: fully resolved non-optional fields (`terrain: TerrainType`, `weather_zone_id: WeatherZoneId`, `victory_points: u16`, `civilian_factories: u16`, `military_factories: u16`, `port_level: u8`, `airfield_level: u8`, `depot_level: u8`, `fort_level: u8`, `rail: bool`, `road: bool`, `river_edges: BTreeSet<HexDir>`, `strait_edges: BTreeSet<HexDir>`) plus `sea_zone_id: Option<SeaZoneId>`, `initial_owner: Option<NationId>`, `city_name: Option<String>`.
  - `MapBundle::hex_at(&self, coord: HexCoord) -> Option<HexDef>` returns `None` **strictly** when `coord.x >= self.width || coord.y >= self.height`, and `Some(resolved_hex)` otherwise, inheriting `default_sea_zone_id` **only** when resolved terrain is `Ocean | Coastal`.
  - `HexDir` uses `#[serde(rename_all = "lowercase")]` so wire values serialize as `"n"`, `"ne"`, `"se"`, `"s"`, `"sw"`, `"nw"` (`CODE-011`; all other unit enums remain `snake_case`).
  - Checked `odd-q` neighbor helper (`types/map.rs`): use checked integer arithmetic (`i32` / `checked_add` / `checked_sub`) with zero `u16` underflow/overflow traps (`REV-073`), and widen `u32::from(width) * u32::from(height)` (`REV-003`).
- [ ] **Defensive `#[serde(default)]` Across All `Option<T>` & `MaterialMap` Fields (`REV-057`, `REV-089`):**
  - Annotate every `Option<T>` field with `#[serde(default)]`, specifically including: `MinorNationDef::{controlling_major_power, default_command_node_id}`, `{Ground,Naval,Air}UnitTypeDef::tech_track`, `CommandNodeDef::parent`, `DeclarativeEventDef::decision_prompt`, and `EventEffect::SpawnUnit::command_node_id` (`REV-089`).
  - Annotate every `MaterialMap` field (`UnitTypesSpec` cost/refit fields, `NationEconomyInit::materials`, `FactoryRules::input_recipe`, `DepositPlacement::yield_per_turn`, `ConvoyRouteDef::materials`, `EventEffect::GrantResources::materials`) with `#[serde(default)]` (`REV-057`).
- [ ] **`AssetManifest` Codegen Derives (`REV-036`):** In `src/types/assets.rs`, gate `#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]` on `AssetManifest`, `AssetVersion`, `AtlasDef`, `SpriteRef` — **NEVER** add `#[ts(export)]` (prevents hidden tests writing stray `crates/scenario_schema/bindings/*.ts`).
- [ ] **Canonical Precondition / Sealing & Constants Doc (`REV-075`, `REV-092`):**
  - Document the canonical-normalized-bundle precondition on `compute_bundle_hash` (or seal `ScenarioBundle`/`LoadedScenario`/`ValidatedAssets` behind crate-private fields/`#[non_exhaustive]` + read-only accessors) (`REV-075`).
  - Optionally add `pub warnings: Vec<ScenarioWarning>` to `PackSummary` (`REV-075`).
  - Document `MAX_STAFF_STAGES = 16` in `src/lib.rs` as forward-compatible headroom above v1's effective 5-wave bound (`REV-092`).

---

### 2.4 Recursive Unique-Key JSON Deserializer & TOML/JSON Parity (`loader.rs` / `types/*`)
*Applies to: `crates/scenario_schema/src/loader.rs`, `crates/scenario_schema/src/types/*`.*

- [ ] **Global Recursive Unique-Key JSON Deserializer (`REV-053`):**
  - Wrap `serde_json::Deserializer` at the `loader.rs` ingestion boundary in a single recursive unique-key `serde::Deserializer` + `MapAccess` wrapper (or pre-parse JSON object-key duplicate scanner) covering:
    - Outer `BTreeMap`s
    - Doubly-nested `BTreeMap`s (`TechSpec::national_affinities`, `TechSpec::initial_tech_tiers`, `RolesSpec::power_roles`)
    - Maps nested inside internally-tagged `#[serde(tag = "kind")]` enums (`EventEffect::GrantResources::materials`, inside both `DeclarativeEventDef::effects` and `DecisionOptionDef::effects`)
    - `AssetManifest` maps and regular struct fields (duplicate JSON struct keys)
  - Record a typed `DuplicateKey` flag directly on the wrapper state so `loader.rs` returns `ErrorCode::DuplicateKey` without parsing `serde_json::Error` Display text (`INV-2`, `REV-053`).
- [ ] **Manifest-First Fail-Fast & Buffer Eviction (`REV-003`, `REV-054`, `REV-090`):**
  - In `load_from_zip_bytes`, validate root manifest (`scenario.toml` XOR `scenario.json`) existence and exact version equality (`schema_version`, `ruleset_version`, `canonical_hash_version`) **before** inflating remaining domain/PNG entries (`REV-090`).
  - Consume/remove each parsed domain file's byte buffer from `PackSource` as soon as it is deserialized, and move verified PNG `Vec<u8>` buffers out of `PackSource` without cloning (`REV-003`, `REV-054`).
  - Guard `RawMapSpec::hex_overrides.len() <= MAX_HEX_COUNT` early (`REV-054`).
- [ ] **Complete Pre-Hash Canonical Normalization (`REV-030`, `REV-034`, `REV-051`, `REV-088`):**
  - **Map (`REV-051`):** After validation, for every `HexOverride`, reset `terrain` to `None` if `Some(default_terrain)`, reset `weather_zone_id` to `None` if `Some(default_weather_zone)`, and (for resolved `Ocean | Coastal` hexes) reset `sea_zone_id` to `None` if `Some(default_sea_zone_id)`. Convert to `CanonicalHexOverride` (dropping `coord`), and strip the entry from `MapBundle::hex_overrides` if wholly default/no-op.
  - **Materials:** Strip explicit `0`-valued entries from every `MaterialMap` (unit costs/refits, `initial_stockpiles`, `factory_rules.input_recipe`, `deposit_hexes`, `convoy_routes`, and `GrantResources::materials` across both `DeclarativeEventDef::effects` and `DecisionOptionDef::effects`).
  - **Factions (`REV-088`):** Normalize `MinorNationDef::initial_alignment: Some(InitialAlignment { bps: 0, .. })` to `None`.
  - **OOB (`REV-034`):** Sort `fixed_attachments` by `id` (rejecting duplicates); sort each `minor_mobilization_forces` `Vec` by `(hex.y, hex.x, unit_type_id)` and strip empty `Vec` entries.
  - **Tech (`REV-034`):** Strip explicit `0` entries from `national_affinities` and `initial_tech_tiers`, and strip resulting empty per-power inner `BTreeMap`s.
  - **Events (`REV-034`, `REV-088`):** Uniformly across **both** top-level `DeclarativeEventDef::effects` and nested `DecisionOptionDef::effects`, reject duplicate coords and sort `EventEffect::TransferHexes::hexes` by `(y, x)`, and zero-strip `GrantResources::materials`.
- [ ] **`ConditionExpr` Deserialization (`REV-030`):** Keep standard derived `#[serde(tag = "kind", rename_all = "snake_case")]` (do NOT implement `REV-003`'s superseded `DeserializeSeed` / iterative `Drop`); enforce `MAX_EVENT_CONDITION_DEPTH <= 8` in `validate.rs`.

---

### 2.5 Source Ingestion, Path Containment & Windows Edge Cases (`source.rs`)
*Applies to: `crates/scenario_schema/src/source.rs`.*

- [ ] **Path Normalization (`validate_rel_path`) (`REV-014`, `REV-037`, `REV-054`, `CODE-001`):**
  - Enforce bounded relative-path length (`<= 1_024` UTF-8 bytes, `MAX_REL_PATH_BYTES`) and segment depth (`<= 32` segments, `MAX_REL_PATH_SEGMENTS`), and reject empty string, leading `/`, trailing `/`, empty segments (`a//b`), ASCII control chars (`< 0x20` or `0x7F`), Unicode Bidi override/isolate and invisible format characters (`U+202A..=U+202E`, `U+2066..=U+2069`, `U+200E..=U+200F`, `U+061C`, `U+200B..=U+200D`, `U+FEFF`), `\`, `:` (Windows drive letters/schemes), NUL (`\0`), and `.` or `..` segments.
  - Enforce ASCII case-insensitive collision rejection across the entire pack (`Map.json` vs. `map.json`) AND file-vs-directory path-prefix collision rejection (`"assets"` vs. `"assets/ui.png"`) (`REV-014`, `REV-054`).
  - Never reflect the raw rejected path inside `ScenarioError.file` (`REV-048`, `REV-071`).
- [ ] **ZIP / `.openhex` Ingestion (`load_from_zip_bytes`) (`REV-003`, `REV-014`, `REV-037`, `REV-054`, `REV-090`):**
  - Check `bytes.len() <= MAX_ARCHIVE_COMPRESSED_BYTES` (`256 MiB`) before opening.
  - Pre-check ZIP / ZIP64 EOCD entry counts (`<= MAX_ARCHIVE_ENTRIES`, `1_024`) before calling `ZipArchive::new` to prevent unbounded Central Directory allocation on `wasm32` (`REV-003`).
  - Validate every entry name via `std::str::from_utf8(entry.name_raw())` (never lossy `entry.name()`).
  - Reject any `entry.is_symlink()` immediately.
  - For ZIP directory entries (`entry.is_dir()`): count toward `MAX_ARCHIVE_ENTRIES`, strip strictly a **single** trailing slash via `strip_suffix('/')` (rejecting `"assets//"` per `REV-054`), validate via `validate_rel_path`, reject symlinks and non-zero payload size, track normalized dir path in ASCII case-collision & prefix-collision checks, and skip file-map insertion (`REV-014`, `REV-037`, `REV-054`).
  - Read file payloads strictly via `Read::take(cap + 1)` (where `cap = min(MAX_SINGLE_FILE_BYTES, remaining_total_budget)`) — **NEVER** trust ZIP header `uncompressed_size` for `Vec::with_capacity` (`REV-003`). Reject immediately if read exceeds `cap`.
  - Gate root manifest (`scenario.toml` XOR `scenario.json`) + exact versions before inflating remaining entries (`REV-090`).
- [ ] **Native Directory Ingestion (`load_from_dir`) (`REV-014`, `REV-037`, `REV-054`):**
  - Traverse via a **bounded iterative worklist** (no recursive stack overflow on deep nesting) (`REV-014`).
  - Build normalized relative paths **segment-by-segment** from `Path::components()` / `OsStr::to_str()` so literal `\` inside a Linux filename fails `validate_rel_path` rather than silently rewriting into `/` (`REV-037`).
  - Use `symlink_metadata()` accepting strictly regular files and plain directories; reject symlinks, non-UTF-8 paths, Unix special files (FIFOs/sockets/devices per `design.md` §2.4), and on Windows explicitly reject `FILE_ATTRIBUTE_REPARSE_POINT` (`0x0400`, covering NTFS junctions and reparse points) via `std::os::windows::fs::MetadataExt::file_attributes()` (`REV-014`).
  - Count traversed plain directories toward `MAX_ARCHIVE_ENTRIES` (`<= 1_024`) matching ZIP ingestion, enforce ASCII case-insensitive and file-vs-dir prefix collision checks, and read files strictly via bounded `Read::take(cap + 1)` (`REV-014`, `REV-054`).
- [ ] **Stray-File Timing (`REV-087`):** Execute stray-file rejection **after** Step 2 parses optional `AssetManifest` so declared `.png` atlas paths (plus `PackFiles`, root manifest, and optional root `LICENSE`, `NOTICE`, `README.md`) are allowlisted.

---

### 2.6 Static Validation, Asset Manifest & PNG IHDR (`validate.rs`)
*Applies to: `crates/scenario_schema/src/validate.rs`.*

- [ ] **Calendar & String Hygiene (`REV-039`, `REV-055`, `REV-073`, `REV-080`):**
  - Share proleptic Gregorian leap-year validator (`year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)`) across `CalendarSpec` and `ConditionExpr::DateAtLeast`, with `year` bounded to `1..=9999` (`REV-039`, `REV-073`).
  - Reject empty/whitespace-only values, NUL (`\0`), C0–C1 control chars (including ANSI `\x1b`), Unicode Bidi override/isolate/direction controls (`U+061C`, `U+200E..=U+200F`, `U+202A..=U+202E`, `U+2066..=U+2069`) plus zero-width space/BOM (`U+200B`, `U+FEFF`), and oversized UTF-8 byte lengths (e.g., bounded `<= 256` / `<= 1024` bytes) on: `display_name`, `SeaZoneDef::name`, `WeatherZoneDef::name`, `HexOverride::city_name` (explicitly reject `Some("")` or whitespace-only `Some(...)` per `REV-080`), `DecisionSpec::prompt_key`, `DecisionOptionDef::label_key`, `ConditionExpr::DecisionFlagSet::flag`, `EventEffect::SetDecisionFlag::flag` (`REV-080`), and `AssetManifest::atlases` / `SpriteRef::atlas` keys (also rejecting `U+200C`/`U+200D` on key/flag/atlas identifiers); apply the same control/Bidi/UTF-8-length bounds to optional `license`/`attribution` when `Some(...)` (`REV-039`, `REV-055`).
- [ ] **Map & Sea-Edge Checks (`REV-051`, `REV-073`):**
  - Reject `river_edges` or `strait_edges` on `Ocean`/`Coastal` hexes, and reject simultaneous river + strait on the same `(hex, HexDir)` edge (`REV-073`).
  - Reject `sea_zone_id: Some(_)` on land overrides (even when `default_terrain` is `Ocean`/`Coastal`) (`REV-051`).
- [ ] **Factions & Minor Lifecycle (`REV-049`, `REV-070`):**
  - Reject unused `Neutral` `SideId`s (every `SideDef::Neutral` must be owned 1:1 by an unaligned or `spawnable_midgame` `MinorNation`) (`REV-049`).
  - Require `initial_alignment == None` on already-aligned `MinorNation`s (`controlling_major_power.is_some()`) (`REV-070`).
  - Validate aligned-minor vs. controlling `MajorPower` `initial_belligerent` consistency (`REV-049`).
  - Require non-`spawnable_midgame` `capital_hex` ownership: `hex.initial_owner == Some(nation)` (`REV-032`).
- [ ] **OOB, Basing, Attachments & Task Forces (`REV-032`, `REV-049`, `REV-070`, `REV-096`):**
  - Enforce coastal adjacency (`>= 1` `odd-q` `Ocean`/`Coastal` neighbor) on `FixedAttachmentPlacement` with `coastal_battery > 0` (`REV-032`), and verify `fixed_attachments.owner_power` exists in `FactionsSpec::major_powers` (`REV-049`).
  - Uniformly enforce land-hex, domain-matched `unit_type_id` table (`ground`/`naval`/`air`), `hex.initial_owner.is_some()`, and pair-wise `initial_belligerent == true` same-side cross-power basing (`RSK-121`) across `ground_units`, `port_ships`, `air_wings`, `FieldHq`, and `fixed_attachments` — evaluated by **distinct controlling `MajorPower`** so a pre-war `MajorPower` (`initial_belligerent == false`) and its own pre-aligned `MinorNation` share intra-power basing (`REV-032`, `REV-070`).
  - Forbid opposing-side turn-0 `TaskForce` overlap on the same sea hex (`REV-032`, `REV-096`).
- [ ] **Economy & Convoy Routes (`REV-032`, `REV-070`):**
  - Enforce `origin_port != dest_port` (`REV-070`).
  - Enforce `origin_port` has an `odd-q` neighbor in `sea_zone_path[0]` and `dest_port` has an `odd-q` neighbor in `sea_zone_path[last]` (`REV-032`).
- [ ] **Hardware R&D (`TechSpec`):**
  - Validate `national_affinities` (`0..=MAX_TECH_AFFINITY_BPS`) and `#[serde(default)]` `initial_tech_tiers` (`0..=track.max_tier`) against valid `MajorPowerId` (`FactionsSpec::major_powers`) and `TechTrackId` (`TechSpec::tracks`) keys, and strip explicit `0` entries and resulting empty per-power maps after validation (with recursive duplicate-key JSON coverage on inner maps).
- [ ] **Declarative Events & Nested `DecisionOptionDef::effects` (`REV-029`, `REV-049`, `REV-070`, `REV-073`):**
  - Validate `ConditionExpr`: `MAX_EVENT_CONDITION_DEPTH <= 8` (leaf = 1), `TurnAtLeast::turn >= 1`, non-empty `All`/`Any` `conditions` (`REV-073`), proleptic Gregorian `DateAtLeast` in `1..=9999` (`REV-029`, `REV-039`, `REV-073`), land-only `HexControlledBy` (`REV-049`), and `AlignmentAtLeast::threshold_bps <= 10_000` (`REV-029`).
  - Validate every `EventEffect` uniformly across **both** top-level `DeclarativeEventDef::effects` and nested `DecisionOptionDef::effects` (`REV-029`):
    - `SetBelligerent`: one-way war entry only (`belligerent == true`) targeting a `MajorPower` or aligned `MinorNation` (`REV-029`).
    - `AlignMinor`: strictly targets unaligned non-`spawnable_midgame` `MinorNation` (`controlling_major_power == None && !spawnable_midgame`) (`REV-070`).
    - `TransferHexes`: land-only hexes, zero duplicate coords (`REV-029`).
    - `SpawnUnit`: naval unit types must target land hexes with `port_level > 0` (`REV-049`); `command_node_id: Some(cmd)` targets `TheaterBranchCommand` or `FieldHq` (never `NationalHighCommand`).
    - `AdjustMorale` / `AdjustMobilization`: `delta_bps` in `-10_000..=10_000` (`REV-049`).
    - `GrantResources`: `fuel >= 0 && manpower >= 0` (plus valid `MaterialMap >= 0`) (`REV-029`).
- [ ] **LLM Staff Topology (`RolesSpec`) (`REV-057`, `REV-092`):**
  - Check `staff_cycle.len() <= MAX_STAFF_STAGES` (`16`) prior to `(phase, RoleArchetype)` uniqueness (`REV-092`).
  - Scope `RoleId` uniqueness per `MajorPower` (`REV-057`).
  - Preserve `0..=1` national-archetype flexibility per `MajorPower` in `power_roles` while enforcing strict `TheaterBranchCommander <-> TheaterBranchCommand` 1:1 bijection (`REV-092`).
- [ ] **Asset Manifest & PNG IHDR (`REV-015`, `REV-043`, `REV-063`, `REV-071`):**
  - Require `asset_manifest_version.major == 1` (hard `ErrorCode::VersionMismatch` otherwise).
  - Every `AtlasDef.path` resolves from pack root, ends with `.png` (case-insensitive), passes `validate_rel_path`, and exists in `PackSource`.
  - PNG byte check: `len >= 33` bytes (optional `>= 45` per `REV-063`), exact 8-byte PNG signature (`[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]`), `IHDR` length `== 13` (`bytes[8..12]`), chunk tag `b"IHDR"` (`bytes[12..16]`), big-endian `width`/`height` in `1..=4_096` matching `AtlasDef.{width, height}`, plus `IHDR` metadata byte validation: bit depth in `{1, 2, 4, 8, 16}`, color type in `{0, 2, 3, 4, 6}`, compression `== 0`, filter `== 0`, interlace in `{0, 1}` (no CRC-32 walker per §3.2) (`REV-015`).
  - Every `SpriteRef` across `terrain_overrides`, `unit_overrides`, and `stamp_overrides` (including unknown keys on `major == 1`!) is validated fail-closed: `atlas` exists in `AssetManifest::atlases`, `w > 0 && h > 0`, and `x.checked_add(w) <= Some(atlas.width)` and `y.checked_add(h) <= Some(atlas.height)` (`REV-015`).
  - Canonical `stamp_overrides` key set: `city`, `capital`, `port`, `airfield`, `depot`, `fort`, `mine`, `civilian_factory`, `military_factory`, `rail`, `road`, `river`, `strait` (`REV-015`; optional `field_hq` per `REV-043`).
  - On `major == 1`, unknown override keys emit sorted non-reflecting `ScenarioWarning::UnknownSpriteKey` (static category + numeric index/count only per `REV-071`) and are **stripped** from `ValidatedAssets.manifest` (`REV-015`).

---

### 2.7 Canonical Hashing (`hash.rs`)
*Applies to: `crates/scenario_schema/src/hash.rs`.*

- [ ] **Local `Sha256Writer` Adapter for `sha2 0.11` (`REV-090`):** `sha2 0.11` (`digest 0.11`) removed `impl std::io::Write for Sha256`. Implement a local zero-dependency adapter:
  ```rust
  struct Sha256Writer<'a>(&'a mut Sha256);
  impl std::io::Write for Sha256Writer<'_> {
      fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
          self.0.update(buf);
          Ok(buf.len())
      }
      fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
  }
  ```
- [ ] **Domain-Separated Streaming Hash (`design.md` §2.4, `REV-075`, `REV-090`):** Initialize `Sha256::new()`, feed `b"open-hex:scenario-bundle:v1\0"`, stream compact JSON via `serde_json::to_writer(Sha256Writer(&mut hasher), bundle)` (mapping any serialization error into non-reflecting `ScenarioError`), and finalize into `ScenarioBundleHash(bytes)`. Document the canonical-normalized-bundle precondition on `compute_bundle_hash` (or seal `ScenarioBundle` construction per `REV-075`).

---

### 2.8 Reproducible Packer & CLI (`pack.rs`, `bin/open_hex_scenario.rs`)
*Applies to: `crates/scenario_schema/src/pack.rs`, `crates/scenario_schema/src/bin/open_hex_scenario.rs`, `crates/scenario_schema/src/lib.rs`.*

- [ ] **Non-`cli` Feature Gate (`REV-039`):** Gate `mod pack;` and `pub fn pack_dir_to_openhex(root: &Path, out_path: &Path) -> Result<PackSummary, ScenarioError>` strictly on `#[cfg(not(target_arch = "wasm32"))]` (decoupled from `feature = "cli"` / `clap`).
- [ ] **`--out` Containment & Pre-Ingest Validation (`REV-014`, `REV-037`, `REV-054`):**
  - Normalize bare `--out mod.openhex` (`out_path.parent() == Some("")`) to `.` (`REV-054`).
  - Verify parent directory exists (return `IoError` -> CLI Exit `3` if missing) and reject if `out_path` already exists as a symlink or directory (`REV-037`, `REV-054`).
  - Canonicalize `<root>` and `out_path`'s deepest existing parent/ancestor **before** ingesting `<root>`; reject with `IoError`/`UsageError` (CLI Exit `3`) if `out_path` resolves inside `<root>` (prevents `NotFound` on fresh paths and prevents Exit `2` stray-file misclassification) (`REV-037`).
- [ ] **Single-`PackSource` Deterministic ZIP Emission & Windows Atomic Replace (`REV-014`, `REV-037`, `REV-054`, `REV-074`, `REV-090`):**
  - Ingest `<root>` **once** into an in-memory `PackSource`, validate that exact `PackSource` (preventing TOCTOU drift), and write entries strictly from that `PackSource` (`REV-014`).
  - Write **file-only** entries (no directory entries), lexicographically sorted by canonical forward-slash relpath, fixed DOS timestamp `1980-01-01 00:00:00` with **no** extended UTC timestamp extra fields, Unix permissions `0o644`, Unix host-OS `version_made_by` (explicitly pinned to Unix via `zip 9.8.2` file options), `large_file(false)` (no unnecessary ZIP64 extra fields), and Deflate level `6` (`REV-014`, `REV-074`).
  - Create a unique sibling temporary file inside `out_path.parent()` using `OpenOptions::create_new(true)` wrapped in an RAII drop-cleanup guard (avoids `EXDEV` cross-device rename failures and cleans up on error) (`REV-014`, `REV-037`).
  - Check `written_archive_bytes <= MAX_ARCHIVE_COMPRESSED_BYTES` (`256 MiB`) **before** renaming (abort and clean up temp file if exceeded so `pack` never emits an archive `load_from_zip_bytes` would reject) (`REV-054`).
  - Flush, call `file.sync_all()`, and **explicitly drop/close the temp file handle before `std::fs::rename`** (prevents Windows `ERROR_SHARING_VIOLATION`), handling cross-OS atomic overwrite of an existing regular `--out` cleanly (on Windows where `rename` onto existing target or replace semantics need care, ensure target replacement succeeds atomically/cleanly without leaving `<out>` corrupt on prior validation failure) (`REV-054`, `REV-090`).
- [ ] **CLI Parsing, Exit Codes, Bounded Archive Reads & Stream Routing (`REV-016`, `REV-017`, `REV-037`, `REV-044`, `REV-055`):**
  - Default `--format` to `text` on both `validate` and `pack` (`REV-016`, `REV-044`).
  - Invoke `Cli::try_parse()`: map `ErrorKind::DisplayHelp` and `ErrorKind::DisplayVersion` to Exit **`0`**, and all other `clap::Error` kinds to Exit **`3`** (never `clap`'s default Exit `2`!). If `--format json` is detectable in args on a usage error, emit structured JSON on `stderr`/`stdout` consistently; per `REV-055`, route **Exit `0` outputs** and **`--format json` Exit `2` / runtime Exit `3` envelopes** to **`stdout`**, and route **`--format text` errors** and **pre-parse `clap` argument errors** to **`stderr`**.
  - `validate <PATH>` auto-detection (`REV-016`, `REV-037`): inspect via `symlink_metadata()` (rejecting symlinks/FIFOs/special files); `is_dir()` -> `load_from_dir`; `is_file()` -> read strictly with `Read::take(MAX_ARCHIVE_COMPRESSED_BYTES as u64 + 1)` (Exit `2` `SizeLimitExceeded` if over cap) -> `load_from_zip_bytes`; missing/unreadable -> Exit `3` (`IoError`).
  - Consistent JSON envelopes (`REV-016`, `REV-055`): align digest field naming (`bundle_hash` or `scenario_bundle_hash` — pick one canonical name and use it identically across `PackSummary` and CLI `validate`/`pack` JSON outputs), include `ok: bool`, `scenario_id`, `schema_version`, `ruleset_version`, `canonical_hash_version`, `warnings`, and on error `error: ScenarioError` (strictly non-reflecting).
  - Human-readable `--format text` prose (`REV-017`): address modders/developers in plain English — print `display_name` on valid packs, clarify that `UnknownSpriteKey` warnings safely fall back to procedural NATO counters (or indicate a typo), explicitly state `<pack.openhex>` was **not created/modified** on `pack` Exit `2`/`3`, and suggest actionable fixes.

---

### 2.9 Codegen & `xtask` (`crates/xtask`, `packages/protocol-types`)
*Applies to: `crates/xtask/{Cargo.toml, src/main.rs, src/lib.rs, tests/codegen_and_drift.rs}`, `packages/protocol-types/{package.json, tsconfig.json, generated/**}`.*

- [ ] **Programmatic `ts-rs 12` Export (`REV-002`, `REV-036`, `REV-058`):**
  - Export `AssetManifest` JSON Schema Draft 2020-12 (`schemars`) in memory -> `packages/protocol-types/generated/schemas/AssetManifest.schema.json`.
  - Export `AssetManifest`, `AssetVersion`, `AtlasDef`, `SpriteRef` in memory via `ts_rs::TS::export_to_string(&cfg)` with programmatic `ts_rs::Config::default().with_import_extension(Some("js"))` (remember `ts-rs 12.0.1` auto-prepends `.` to emit `.js` imports and `Config::default()` ignores env vars unless `Config::from_env()` is called — programmatic config guarantees `.js` ESM imports regardless of caller env!) (`REV-036`, `REV-058`).
  - Normalize all generated outputs to LF (`\n`) before hashing and writing (`REV-002`).
- [ ] **Deterministic Length-Framed `PROTOCOL_ABI_VERSION` (`REV-002`, `REV-036`, `REV-101`):**
  - Hash **strictly** the sorted `(forward_slash_rel_path, lf_normalized_bytes)` pairs of generated canonical schemas (`schemas/*.schema.json`) and `ts-rs` DTO files (`ts/*.ts` **excluding** `protocol_abi.ts` and `index.ts`).
  - Exact byte stream:
    1. Domain separator: `b"open-hex:protocol-abi:v1\0"` (`REV-036`).
    2. For each sorted `(path, bytes)` pair: `u64::to_be_bytes(path.len() as u64) || path.as_bytes() || u64::to_be_bytes(bytes.len() as u64) || bytes` (`REV-002`, `REV-036`; `u64_be` locked per `REV-101`).
  - Emit `PROTOCOL_ABI_VERSION` solely into `packages/protocol-types/generated/ts/protocol_abi.ts` (never into `crates/scenario_schema` per `REV-001` / `INV-6`).
- [ ] **Strict TypeScript 6 / Node 22 ESM Barrel (`REV-091`):**
  - Generate `packages/protocol-types/generated/ts/index.ts` using explicit type-only exports alongside the runtime value export:
    ```ts
    export type { AssetManifest } from "./AssetManifest.js";
    export type { AssetVersion } from "./AssetVersion.js";
    export type { AtlasDef } from "./AtlasDef.js";
    export type { SpriteRef } from "./SpriteRef.js";
    export { PROTOCOL_ABI_VERSION } from "./protocol_abi.js";
    ```
- [ ] **Scoped Pruning, Exact Directory Drift Check, CRLF Hint & `--out-dir` (`REV-036`, `REV-038`, `REV-058`):**
  - `xtask -- codegen`: prune stale files strictly inside `<out-dir>/schemas` and `<out-dir>/ts` (never touching `package.json` or `tsconfig.json`).
  - `xtask -- check`: assert **exact directory file-set equality** across `<out-dir>/{schemas,ts}` — exit **`1`** on missing files, modified bytes, OR stale extra files, listing drifted paths and emitting an explicit CRLF hint if `\r\n` bytes are detected on disk (`REV-036`, `REV-058`).
  - Expose optional `--out-dir <DIR>` CLI flag (defaulting to `packages/protocol-types/generated`) and/or `crates/xtask/src/lib.rs` helpers so `crates/xtask/tests/codegen_and_drift.rs` runs hermetic Exit-1 drift tests in a temp directory without mutating live generated files (`REV-038`).
- [ ] **`packages/protocol-types` Package & TypeScript 6 Config (`REV-035`, `REV-052`, `REV-074`):**
  - `packages/protocol-types/package.json`: `"name": "@open-hex/protocol-types"`, `"type": "module"`, `"scripts": { "build": "tsc -p tsconfig.json" }` (`REV-074`), `"exports": { ".": { "types": "./dist/index.d.ts", "import": "./dist/index.js" }, "./schemas/*": "./generated/schemas/*" }` (`REV-002`, `REV-035`).
  - `packages/protocol-types/tsconfig.json`: explicitly set `"rootDir": "./generated/ts"`, `"outDir": "./dist"`, `"include": ["generated/ts/**/*.ts"]`, `"declaration": true`, `"module": "NodeNext"`, `"moduleResolution": "NodeNext"` (mandatory under TS 6.0.3 emit defaults per `REV-035`/`REV-052`).

---

### 2.10 Verification Gates & Required Test Coverage (`tests/*`, §4.3.1 Additions)
*Applies to: `crates/scenario_schema/tests/{common/mod.rs, hash_and_determinism.rs, validation_and_containment.rs, cli_integration.rs, wasm_parity.rs}`, `crates/xtask/tests/codegen_and_drift.rs`, and §4.3.1 commands.*

- [ ] **Test Target `cfg` Gating (`REV-005`, `REV-019`, `REV-056`):**
  - `tests/hash_and_determinism.rs`: top-level `#![cfg(not(target_arch = "wasm32"))]`.
  - `tests/validation_and_containment.rs`: top-level `#![cfg(not(target_arch = "wasm32"))]`.
  - `tests/common/mod.rs`: keep in-memory `.openhex` fixture builders target-agnostic; gate disk/dir helpers with `#[cfg(not(target_arch = "wasm32"))]`.
  - `tests/cli_integration.rs`: `[[test]] name = "cli_integration" required-features = ["cli"]` in `Cargo.toml` + `#![cfg(not(target_arch = "wasm32"))]`.
  - `tests/wasm_parity.rs`: top-level `#![cfg(target_arch = "wasm32")]` (`REV-056`).
- [ ] **Required `tests/hash_and_determinism.rs` Coverage (`REV-034`, `REV-051`, `REV-078`, `REV-088`, `REV-089`):**
  - Directory vs. `.openhex` and JSON vs. TOML bit-identical `ScenarioBundle` & `scenario_bundle_hash`, plus hash invariance across `PackMetadata`, `AssetManifest`/PNG overrides, and root `LICENSE`/`NOTICE`/`README.md`.
  - Exact version equality rejections (`schema_version`, `ruleset_version`, `canonical_hash_version`).
  - Canonicalization equivalence: zero-stripped `MaterialMap` (including nested `DecisionOptionDef::effects` `GrantResources`), zero-stripped `TechSpec::national_affinities` & `TechSpec::initial_tech_tiers` (+ empty power maps), empty `minor_mobilization_forces` `Vec` stripped, unsorted `TransferHexes` (top-level & nested `DecisionOptionDef::effects`), `InitialAlignment { bps: 0 }` vs. `None` (`REV-088`), explicit-default vs. omitted-default `HexOverride`s and `Ocean`-default maps with land overrides (`REV-051`, `REV-078`), and `.toml` omitted-`None` round-trips for all `Option<T>` fields (`REV-089`).
- [ ] **Required `tests/validation_and_containment.rs` Coverage (`REV-018`, `REV-028`, `REV-048`, `REV-053`, `REV-071`, `REV-079`, `REV-080`):**
  - **Canary-secret `INV-2`/`CINV-3` non-reflection** across BOTH JSON and TOML for: type mismatches on integer fields, unknown enum variants, unknown fields (including slug-shaped `sk_live_canary123`), invalid slugs, syntax errors, rejected `validate_rel_path` URLs (`https://user:sk-canary@host/v1`), invalid map keys, and unknown `AssetManifest` keys (asserting zero canary substrings in `ScenarioError` and `ScenarioWarning`).
  - **Recursive duplicate JSON keys (`REV-053`, `REV-079`):** reject with `ErrorCode::DuplicateKey` on outer maps, inner maps of `TechSpec::national_affinities`, `TechSpec::initial_tech_tiers` & `RolesSpec::power_roles`, `EventEffect::GrantResources::materials` (including inside `DecisionOptionDef::effects`), `AssetManifest`, and duplicate JSON struct fields.
  - **Exact containment & failure boundaries (`REV-018`):** spoofed ZIP header `uncompressed_size` vs. `Read::take`, dual/missing root manifests (`scenario.toml` + `scenario.json` or neither), `1_024` vs. `1_025` entries, `1_048_576` vs. `1_048_577` hexes, `4096x4096` vs. `4097x4096` PNG, truncated `< 33`-byte PNG / bad `IHDR` bytes / zero-area `SpriteRef`, `ConditionExpr` depth `8` vs. `9`, Windows reparse points / symlinks / case collisions / prefix collisions / literal `\` segments.
  - **Static graph & domain rules (`REV-029`, `REV-032`, `REV-049`, `REV-070`, `REV-073`, `REV-080`, `REV-092`):** all command-tree, `staff_cycle` duplicate `(phase, RoleArchetype)`, `AlignMinor` on spawnable/aligned minor, aligned `initial_alignment`, intra-power vs. cross-power `RSK-121` basing, `origin_port == dest_port`, sea-edge/overlapping river+strait, `TurnAtLeast(0)`, empty `All`/`Any`, leap-year/out-of-range dates, `SetDecisionFlag::flag`, and `city_name: Some("")`.
- [ ] **Required `tests/cli_integration.rs` Coverage (`REV-016`, `REV-017`, `REV-018`, `REV-037`, `REV-038`, `REV-054`, `REV-055`):**
  - `validate` & `pack` Exit `0` / `2` / `3` under `--format text` and `--format json` (including `clap` bad-flag Exit `3` vs. validation Exit `2`, stdout vs. stderr routing, non-fatal `UnknownSpriteKey` Exit `0`).
  - `pack` leaves `<pack.openhex>` untouched on Exit `2`/`3`, rejects nested `--out` (fresh and existing) with Exit `3`, supports bare `--out mod.openhex`, and produces reproducible archives across repeated invocations.
  - CLI `--format json` canary-secret non-reflection assertions (`REV-038`).
- [ ] **Required `crates/xtask/tests/codegen_and_drift.rs` Coverage (`REV-002`, `REV-036`, `REV-038`, `REV-091`):**
  - Deterministic `PROTOCOL_ABI_VERSION` framing (`b"open-hex:protocol-abi:v1\0"` + `u64_be`), `.js` ESM import specifiers, `export type` in `index.ts`, hermetic `--out-dir` temp-dir Exit `1` drift detection on modified, missing, CRLF, and stale extra files.
- [ ] **Updated §4.3.1 Hermetic Offline Verification Commands (`REV-038`, `REV-058`, `REV-074`, `REV-091`):**
  1. `cargo test --offline --locked` and `cargo test --offline --locked -p scenario_schema --features cli`
  2. `cargo check --offline --locked --target wasm32-unknown-unknown -p scenario_schema`
  3. `cargo tree --offline --locked -p scenario_schema --target wasm32-unknown-unknown -e normal` *(assert zero `schemars`, `ts-rs`, `clap`, or `*-sys` crates — `-e normal` per `REV-091`)*
  4. `cargo test --offline --locked --target wasm32-unknown-unknown -p scenario_schema --test wasm_parity`
  5. `cargo fmt --all -- --check`
  6. `cargo clippy --offline --locked --all-targets -- -D warnings`
  7. `cargo clippy --offline --locked --target wasm32-unknown-unknown -p scenario_schema -- -D warnings`
  8. `cargo clippy --offline --locked -p scenario_schema --features cli --all-targets -- -D warnings`
  9. `cargo clippy --offline --locked -p scenario_schema --features codegen --all-targets -- -D warnings` *(added per `REV-074`)*
  10. `cargo clippy --offline --locked -p xtask --all-targets -- -D warnings`
  11. `cargo test --offline --locked -p xtask` and `cargo run --offline --locked -p xtask -- check`
  12. `pnpm install --offline --frozen-lockfile`
  13. `pnpm --filter @open-hex/protocol-types exec tsc -p tsconfig.json` *(or `pnpm -r build` per `REV-074`)*
  14. `pnpm --filter @open-hex/protocol-types exec node --input-type=module -e "import { PROTOCOL_ABI_VERSION } from '@open-hex/protocol-types'; if (!/^[0-9a-f]{64}$/.test(PROTOCOL_ABI_VERSION)) process.exit(1);"` *(plus optional `./schemas/AssetManifest.schema.json` import check per `REV-058`)*
